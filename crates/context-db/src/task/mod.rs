//! SQLite TaskRepository implementation.

mod cursor;
mod queries;
mod support;
mod transition;

use sqlx::{Row, SqlitePool};

use self::support::{check_parent_depth, row_to_task, validate_task};
use super::helpers::{restore_row, soft_delete_row};

use context_core::{
    DbError, DbResult, ListResult, Task, TaskQuery, TaskRepository, TaskStats, TaskStatus,
    TransitionLog,
};
use context_core::{current_timestamp, generate_entity_id};

/// SQLx-backed task repository.
pub struct SqliteTaskRepository<'a> {
    pub(crate) pool: &'a SqlitePool,
}

/// Activity sort key: a parent's newest live child update, falling back to its own
/// `updated_at`. SQLite rejects a SELECT alias in WHERE, so a cursor read repeats
/// this expression instead of naming the `last_activity_at` alias.
const ACTIVITY_SORT_KEY: &str = "COALESCE((SELECT MAX(updated_at) FROM task AS child WHERE child.parent_id = task.id AND child.deleted_at IS NULL), task.updated_at)";

impl<'a> TaskRepository for SqliteTaskRepository<'a> {
    async fn create(&self, task: &Task) -> DbResult<Task> {
        // Validate task
        validate_task(task)?;

        // Depth guard: parent must be a top-level task
        if let Some(parent_id) = &task.parent_id {
            check_parent_depth(self.pool, parent_id).await?;
        }

        // Use provided ID if not empty, otherwise generate one
        let id = if task.id.is_empty() {
            generate_entity_id()
        } else {
            task.id.clone()
        };

        // Use provided timestamps or generate if None/empty (see utils.rs for policy)
        let created_at = task
            .created_at
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(current_timestamp);
        let updated_at = task
            .updated_at
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(current_timestamp);

        let status_str = task.status.to_string();
        let tags_json = serde_json::to_string(&task.tags).map_err(|e| DbError::Database {
            message: format!("Failed to serialize tags: {}", e),
        })?;

        let external_refs_json =
            serde_json::to_string(&task.external_refs).map_err(|e| DbError::Database {
                message: format!("Failed to serialize external_refs: {}", e),
            })?;

        sqlx::query(
            r#"
            INSERT INTO task (id, list_id, parent_id, title, description, status, priority, tags, external_refs, created_at, updated_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(&id)
        .bind(&task.list_id)
        .bind(&task.parent_id)
        .bind(&task.title)
        .bind(&task.description)
        .bind(status_str)
        .bind(task.priority)
        .bind(&tags_json)
        .bind(&external_refs_json)
        .bind(&created_at)
        .bind(&updated_at)
        .execute(self.pool)
        .await
        .map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        // Log initial transition
        let transition = TransitionLog {
            id: generate_entity_id(),
            task_id: id.clone(),
            status: task.status.clone(),
            transitioned_at: created_at.clone(),
        };

        sqlx::query(
            "INSERT INTO task_transition_log (id, task_id, status, transitioned_at)
             VALUES (?, ?, ?, ?)",
        )
        .bind(&transition.id)
        .bind(&transition.task_id)
        .bind(transition.status.to_string())
        .bind(&transition.transitioned_at)
        .execute(self.pool)
        .await
        .map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        self.get(&id).await
    }

    async fn get(&self, id: &str) -> DbResult<Task> {
        let row = sqlx::query(
            "SELECT id, list_id, parent_id, title, description, status, priority, tags, external_refs, created_at, updated_at
             FROM task WHERE id = ? AND deleted_at IS NULL",
        )
        .bind(id)
        .fetch_optional(self.pool)
        .await
        .map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        let row = row.ok_or(DbError::NotFound {
            entity_type: "Task".to_string(),
            id: id.to_string(),
        })?;

        Ok(row_to_task(&row))
    }

    async fn list(&self, query: Option<&TaskQuery>) -> DbResult<ListResult<Task>> {
        SqliteTaskRepository::list(self, query).await
    }

    async fn list_metadata_only(&self, query: Option<&TaskQuery>) -> DbResult<ListResult<Task>> {
        SqliteTaskRepository::list_metadata_only(self, query).await
    }

    async fn search(
        &self,
        search_term: &str,
        query: Option<&TaskQuery>,
    ) -> DbResult<ListResult<Task>> {
        SqliteTaskRepository::search(self, search_term, query).await
    }

    async fn count(&self) -> DbResult<usize> {
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM task WHERE deleted_at IS NULL")
            .fetch_one(self.pool)
            .await
            .map_err(|e| DbError::Database {
                message: e.to_string(),
            })?;
        Ok(count as usize)
    }

    async fn count_deleted(&self) -> DbResult<usize> {
        let count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM task WHERE deleted_at IS NOT NULL")
                .fetch_one(self.pool)
                .await
                .map_err(|e| DbError::Database {
                    message: e.to_string(),
                })?;
        Ok(count as usize)
    }

    async fn update(&self, task: &Task) -> DbResult<()> {
        // Validate task
        validate_task(task)?;

        // Depth guard: parent must be a top-level task
        if let Some(parent_id) = &task.parent_id {
            check_parent_depth(self.pool, parent_id).await?;
        }

        // Fetch current task to detect status changes
        let current = self.get(&task.id).await?;

        let task = task.clone();

        let status_str = task.status.to_string();
        let tags_json = serde_json::to_string(&task.tags).map_err(|e| DbError::Database {
            message: format!("Failed to serialize tags: {}", e),
        })?;

        // Use provided timestamp or generate if None
        let updated_at = task.updated_at.clone().unwrap_or_else(current_timestamp);

        // Update task (no transaction needed - single operation)
        let external_refs_json =
            serde_json::to_string(&task.external_refs).map_err(|e| DbError::Database {
                message: format!("Failed to serialize external_refs: {}", e),
            })?;

        let result = sqlx::query(
            r#"
            UPDATE task
            SET list_id = ?, parent_id = ?, title = ?, description = ?, status = ?, priority = ?, tags = ?, external_refs = ?, updated_at = ?
            WHERE id = ?
            "#,
        )
        .bind(&task.list_id)
        .bind(&task.parent_id)
        .bind(&task.title)
        .bind(&task.description)
        .bind(&status_str)
        .bind(task.priority)
        .bind(&tags_json)
        .bind(&external_refs_json)
        .bind(&updated_at)
        .bind(&task.id)
        .execute(self.pool)
        .await
        .map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        if result.rows_affected() == 0 {
            return Err(DbError::NotFound {
                entity_type: "Task".to_string(),
                id: task.id.clone(),
            });
        }

        // Log transition if status changed
        if task.status != current.status {
            let transition = TransitionLog {
                id: generate_entity_id(),
                task_id: task.id.clone(),
                status: task.status.clone(),
                transitioned_at: current_timestamp(),
            };

            sqlx::query(
                "INSERT INTO task_transition_log (id, task_id, status, transitioned_at)
                 VALUES (?, ?, ?, ?)",
            )
            .bind(&transition.id)
            .bind(&transition.task_id)
            .bind(transition.status.to_string())
            .bind(&transition.transitioned_at)
            .execute(self.pool)
            .await
            .map_err(|e| DbError::Database {
                message: e.to_string(),
            })?;
        }

        Ok(())
    }

    async fn delete(&self, id: &str) -> DbResult<()> {
        let mut tx = self.pool.begin().await.map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        let deleted = soft_delete_row(&mut tx, "task", "Task", id, true).await?;

        if !deleted {
            tx.commit().await.map_err(|e| DbError::Database {
                message: e.to_string(),
            })?;
            return Ok(());
        }

        // Cascade: soft-delete every descendant task, recursively.
        // UNION (not UNION ALL) discards rows already in the result set, so a
        // cyclic parent_id chain terminates instead of recursing forever.
        sqlx::query(
            "WITH RECURSIVE descendants(id) AS (
                 SELECT id FROM task WHERE parent_id = ?
                 UNION
                 SELECT t.id FROM task t JOIN descendants d ON t.parent_id = d.id
             )
             UPDATE task SET deleted_at = datetime('now'), updated_at = datetime('now')
             WHERE id IN (SELECT id FROM descendants) AND deleted_at IS NULL",
        )
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        // Hard-delete the transition log rows for the deleted task.
        sqlx::query("DELETE FROM task_transition_log WHERE task_id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DbError::Database {
                message: e.to_string(),
            })?;

        tx.commit().await.map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        Ok(())
    }

    async fn restore(&self, id: &str) -> DbResult<()> {
        let mut tx = self.pool.begin().await.map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        // Ancestor-consistency guard: never create a live task under a
        // soft-deleted task list.
        let list = sqlx::query(
            "SELECT tl.id, tl.deleted_at FROM task_list tl
             WHERE tl.id = (SELECT list_id FROM task WHERE id = ?)",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        if let Some(row) = list {
            let deleted_at: Option<String> = row.get("deleted_at");
            if deleted_at.is_some() {
                let list_id: String = row.get("id");
                return Err(DbError::Validation {
                    message: format!(
                        "Cannot restore task '{}': task list '{}' is soft-deleted",
                        id, list_id
                    ),
                });
            }
        }

        let Some(tombstone) = restore_row(&mut tx, "task", "Task", id, true).await? else {
            tx.commit().await.map_err(|e| DbError::Database {
                message: e.to_string(),
            })?;
            return Ok(());
        };

        // Cascade: restore the descendants deleted with this task. The
        // tombstone is captured before the clear; SQLite datetime('now') has
        // one-second granularity, so cascade descendants carry the same
        // timestamp or one second later. Descendants deleted earlier stay
        // deleted. A descendant deleted independently within the same second
        // as the cascade is indistinguishable and is restored.
        sqlx::query(
            "WITH RECURSIVE descendants(id) AS (
                 SELECT id FROM task WHERE parent_id = ?
                 UNION
                 SELECT t.id FROM task t JOIN descendants d ON t.parent_id = d.id
             )
             UPDATE task SET deleted_at = NULL, updated_at = datetime('now')
             WHERE id IN (SELECT id FROM descendants)
               AND deleted_at IS NOT NULL AND deleted_at >= ?",
        )
        .bind(id)
        .bind(&tombstone)
        .execute(&mut *tx)
        .await
        .map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        tx.commit().await.map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        Ok(())
    }

    async fn purge_deleted(&self, before: &str) -> DbResult<()> {
        let mut tx = self.pool.begin().await.map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        // Transition logs for the purged tasks.
        sqlx::query(
            "DELETE FROM task_transition_log
             WHERE task_id IN (
                 SELECT id FROM task WHERE deleted_at IS NOT NULL AND deleted_at < ?
             )",
        )
        .bind(before)
        .execute(&mut *tx)
        .await
        .map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        sqlx::query("DELETE FROM task WHERE deleted_at IS NOT NULL AND deleted_at < ?")
            .bind(before)
            .execute(&mut *tx)
            .await
            .map_err(|e| DbError::Database {
                message: e.to_string(),
            })?;

        tx.commit().await.map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        Ok(())
    }

    async fn get_stats_for_list(&self, list_id: &str) -> DbResult<TaskStats> {
        let rows = sqlx::query(
            r#"
            SELECT
                status,
                COUNT(*) as count
            FROM task
            WHERE list_id = ? AND deleted_at IS NULL
            GROUP BY status
            "#,
        )
        .bind(list_id)
        .fetch_all(self.pool)
        .await
        .map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        let mut backlog = 0;
        let mut todo = 0;
        let mut in_progress = 0;
        let mut review = 0;
        let mut done = 0;
        let mut cancelled = 0;
        let mut total = 0;

        for row in rows {
            let status: String = row.get("status");
            let count: i64 = row.get("count");
            let count = count as usize;

            total += count;

            match status.as_str() {
                "backlog" => backlog = count,
                "todo" => todo = count,
                "in_progress" => in_progress = count,
                "review" => review = count,
                "done" => done = count,
                "cancelled" => cancelled = count,
                _ => {}
            }
        }

        Ok(TaskStats {
            list_id: list_id.to_string(),
            total,
            backlog,
            todo,
            in_progress,
            review,
            done,
            cancelled,
        })
    }

    async fn transition_tasks(
        &self,
        task_ids: &[String],
        target_status: TaskStatus,
    ) -> DbResult<Vec<Task>> {
        SqliteTaskRepository::transition_tasks(self, task_ids, target_status).await
    }

    async fn get_transitions(
        &self,
        task_id: &str,
        limit: Option<usize>,
        offset: Option<usize>,
    ) -> DbResult<ListResult<TransitionLog>> {
        SqliteTaskRepository::get_transitions(self, task_id, limit, offset).await
    }
}
