use std::str::FromStr;

use sqlx::Row;

use super::SqliteTaskRepository;
use super::support::row_to_task;

use context_core::{DbError, DbResult, ListResult, Task, TaskStatus, TransitionLog};
use context_core::{current_timestamp, generate_entity_id};

impl<'a> SqliteTaskRepository<'a> {
    pub(super) async fn transition_tasks(
        &self,
        task_ids: &[String],
        target_status: TaskStatus,
    ) -> DbResult<Vec<Task>> {
        // Validate input
        if task_ids.is_empty() {
            return Err(DbError::Validation {
                message: "task_ids cannot be empty".to_string(),
            });
        }

        // Start transaction for atomic operation
        let mut tx = self.pool.begin().await.map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        // Build IN clause for SQL query
        let placeholders = task_ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
        let query_str = format!(
            "SELECT id, list_id, parent_id, title, description, status, priority, tags, external_refs, created_at, updated_at FROM task WHERE id IN ({})",
            placeholders
        );

        // Fetch all tasks
        let mut query = sqlx::query(sqlx::AssertSqlSafe(query_str.as_str()));
        for id in task_ids {
            query = query.bind(id);
        }

        let rows = query
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| DbError::Database {
                message: e.to_string(),
            })?;

        // Check all tasks were found
        if rows.len() != task_ids.len() {
            let found_ids: Vec<String> =
                rows.iter().map(|row| row.get::<String, _>("id")).collect();
            let missing: Vec<_> = task_ids
                .iter()
                .filter(|id| !found_ids.contains(id))
                .collect();
            return Err(DbError::NotFound {
                entity_type: "Task".to_string(),
                id: missing.first().unwrap().to_string(),
            });
        }

        // Parse tasks and validate they all have the same current status
        let tasks: Vec<Task> = rows.iter().map(row_to_task).collect();
        let first_status = &tasks[0].status;

        for task in &tasks {
            if task.status != *first_status {
                return Err(DbError::Validation {
                    message: format!(
                        "All tasks must have the same current status. Found mixed statuses: {:?} and {:?}",
                        first_status, task.status
                    ),
                });
            }
        }

        // No-op: already at target status - return tasks as-is without error
        if *first_status == target_status {
            tx.rollback().await.map_err(|e| DbError::Database {
                message: e.to_string(),
            })?;
            return Ok(tasks);
        }

        // Validate transition is allowed
        if !first_status.can_transition_to(target_status.clone()) {
            let rule = match target_status {
                TaskStatus::Done => "done is reachable only from review",
                TaskStatus::Review => "review is reachable only from in_progress",
                TaskStatus::Backlog
                | TaskStatus::Todo
                | TaskStatus::InProgress
                | TaskStatus::Cancelled => "the transition guard rules deny this transition",
            };
            return Err(DbError::Validation {
                message: format!(
                    "invalid_transition: Cannot transition from {:?} to {:?}: {}.",
                    first_status, target_status, rule
                ),
            });
        }

        // Guard: cannot mark done/cancelled while subtasks are still in flight
        if matches!(target_status, TaskStatus::Done | TaskStatus::Cancelled) {
            let in_flight_statuses = "'todo','in_progress','review'";
            for task in &tasks {
                let sql = format!(
                    "SELECT id FROM task WHERE parent_id = ? AND status IN ({})",
                    in_flight_statuses
                );
                let blocking: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(sql.as_str()))
                    .bind(&task.id)
                    .fetch_all(&mut *tx)
                    .await
                    .map_err(|e| DbError::Database {
                        message: e.to_string(),
                    })?;

                if !blocking.is_empty() {
                    return Err(DbError::Validation {
                        message: format!(
                            "Cannot transition task '{}' to {:?}: {} subtask(s) still in flight: {}. Complete or cancel them first.",
                            task.id,
                            target_status,
                            blocking.len(),
                            blocking.join(", ")
                        ),
                    });
                }
            }
        }

        let target_status_str = target_status.to_string();
        let updated_at = current_timestamp();

        // Update all tasks status
        let update_query = format!(
            r#"
            UPDATE task
            SET status = ?,
                updated_at = ?
            WHERE id IN ({})
            "#,
            placeholders
        );

        let mut update = sqlx::query(sqlx::AssertSqlSafe(update_query.as_str()))
            .bind(&target_status_str)
            .bind(&updated_at);

        for id in task_ids {
            update = update.bind(id);
        }

        update
            .execute(&mut *tx)
            .await
            .map_err(|e| DbError::Database {
                message: e.to_string(),
            })?;

        // Log transitions for all tasks
        let transition_timestamp = current_timestamp();
        for task_id in task_ids {
            let transition = TransitionLog {
                id: generate_entity_id(),
                task_id: task_id.clone(),
                status: target_status.clone(),
                transitioned_at: transition_timestamp.clone(),
            };

            sqlx::query(
                "INSERT INTO task_transition_log (id, task_id, status, transitioned_at)
                 VALUES (?, ?, ?, ?)",
            )
            .bind(&transition.id)
            .bind(&transition.task_id)
            .bind(transition.status.to_string())
            .bind(&transition.transitioned_at)
            .execute(&mut *tx)
            .await
            .map_err(|e| DbError::Database {
                message: e.to_string(),
            })?;
        }

        // Fetch updated tasks
        let mut fetch_query = sqlx::query(sqlx::AssertSqlSafe(query_str.as_str()));
        for id in task_ids {
            fetch_query = fetch_query.bind(id);
        }

        let updated_rows =
            fetch_query
                .fetch_all(&mut *tx)
                .await
                .map_err(|e| DbError::Database {
                    message: e.to_string(),
                })?;

        let updated_tasks: Vec<Task> = updated_rows.iter().map(row_to_task).collect();

        // Commit transaction
        tx.commit().await.map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        Ok(updated_tasks)
    }

    pub(super) async fn get_transitions(
        &self,
        task_id: &str,
        limit: Option<usize>,
        offset: Option<usize>,
    ) -> DbResult<ListResult<TransitionLog>> {
        let limit = limit.unwrap_or(20).min(100);
        let offset = offset.unwrap_or(0);

        // Get total count
        let count_row =
            sqlx::query("SELECT COUNT(*) as count FROM task_transition_log WHERE task_id = ?")
                .bind(task_id)
                .fetch_one(self.pool)
                .await
                .map_err(|e| DbError::Database {
                    message: e.to_string(),
                })?;
        let total: i64 = count_row.get("count");

        // Get transitions ordered by newest first
        let rows = sqlx::query(
            "SELECT id, task_id, status, transitioned_at
             FROM task_transition_log
             WHERE task_id = ?
             ORDER BY transitioned_at DESC
             LIMIT ? OFFSET ?",
        )
        .bind(task_id)
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(self.pool)
        .await
        .map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        let transitions: Vec<TransitionLog> = rows
            .iter()
            .map(|row| {
                let status_str: String = row.get("status");
                TransitionLog {
                    id: row.get("id"),
                    task_id: row.get("task_id"),
                    status: TaskStatus::from_str(&status_str).unwrap_or_default(),
                    transitioned_at: row.get("transitioned_at"),
                }
            })
            .collect();

        Ok(ListResult {
            items: transitions,
            total: total as usize,
            limit: Some(limit),
            offset,
            cursor: None,
        })
    }
}
