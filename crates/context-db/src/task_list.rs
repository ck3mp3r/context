//! SQLite TaskListRepository implementation.

use std::str::FromStr;

use sqlx::{Row, SqlitePool};

use super::helpers::{build_limit_offset_clause, build_order_clause, restore_row, soft_delete_row};
use context_core::{
    DbError, DbResult, ListResult, TaskList, TaskListQuery, TaskListRepository, TaskListStatus,
};
use context_core::{current_timestamp, generate_entity_id};

/// SQLx-backed task list repository.
pub struct SqliteTaskListRepository<'a> {
    pub(crate) pool: &'a SqlitePool,
}

impl<'a> TaskListRepository for SqliteTaskListRepository<'a> {
    async fn create(&self, task_list: &TaskList) -> DbResult<TaskList> {
        if task_list.title.trim().is_empty() {
            return Err(DbError::Validation {
                message: "Task list title must not be empty".to_string(),
            });
        }

        // Use provided ID if not empty, otherwise generate one
        let id = if task_list.id.is_empty() {
            generate_entity_id()
        } else {
            task_list.id.clone()
        };

        // Use provided timestamps or generate if None
        let created_at = task_list
            .created_at
            .clone()
            .unwrap_or_else(current_timestamp);
        let updated_at = task_list
            .updated_at
            .clone()
            .unwrap_or_else(|| created_at.clone());

        // Start a transaction for atomic operations
        let mut tx = self.pool.begin().await.map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        // Validate repo_ids exist
        for repo_id in &task_list.repo_ids {
            let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM repo WHERE id = ?)")
                .bind(repo_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| DbError::Database {
                    message: e.to_string(),
                })?;

            if !exists {
                return Err(DbError::NotFound {
                    entity_type: "Repo".to_string(),
                    id: repo_id.clone(),
                });
            }
        }

        // Validate project_id exists (REQUIRED - not optional)
        let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM project WHERE id = ?)")
            .bind(&task_list.project_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| DbError::Database {
                message: e.to_string(),
            })?;

        if !exists {
            return Err(DbError::NotFound {
                entity_type: "Project".to_string(),
                id: task_list.project_id.clone(),
            });
        }

        // Insert the task_list record
        let tags_json = serde_json::to_string(&task_list.tags).map_err(|e| DbError::Database {
            message: format!("Failed to serialize tags: {}", e),
        })?;
        let external_refs_json =
            serde_json::to_string(&task_list.external_refs).map_err(|e| DbError::Database {
                message: format!("Failed to serialize external_refs: {}", e),
            })?;

        sqlx::query(
            "INSERT INTO task_list (id, title, description, notes, tags, external_refs, status, project_id, created_at, updated_at, archived_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(&task_list.title)
        .bind(&task_list.description)
        .bind(&task_list.notes)
        .bind(&tags_json)
        .bind(&external_refs_json)
        .bind(task_list.status.to_string())
        .bind(&task_list.project_id)
        .bind(&created_at)
        .bind(&updated_at)
        .bind(&task_list.archived_at)
        .execute(&mut *tx)
        .await
        .map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        // Insert task_list <-> repo relationships
        for repo_id in &task_list.repo_ids {
            sqlx::query("INSERT INTO task_list_repo (task_list_id, repo_id) VALUES (?, ?)")
                .bind(&id)
                .bind(repo_id)
                .execute(&mut *tx)
                .await
                .map_err(|e| DbError::Database {
                    message: e.to_string(),
                })?;
        }

        // Commit transaction
        tx.commit().await.map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        Ok(TaskList {
            id,
            title: task_list.title.clone(),
            description: task_list.description.clone(),
            notes: task_list.notes.clone(),
            tags: task_list.tags.clone(),
            external_refs: task_list.external_refs.clone(),
            status: task_list.status.clone(),
            created_at: Some(created_at),
            updated_at: Some(updated_at),
            archived_at: task_list.archived_at.clone(),
            repo_ids: task_list.repo_ids.clone(),
            project_id: task_list.project_id.clone(),
            deleted_at: None,
        })
    }

    async fn get(&self, id: &str) -> DbResult<TaskList> {
        // Get the main task_list record
        let row = sqlx::query(
            "SELECT id, title, description, notes, tags, external_refs, status, project_id, created_at, updated_at, archived_at
             FROM task_list WHERE id = ? AND deleted_at IS NULL",
        )
        .bind(id)
        .fetch_optional(self.pool)
        .await
        .map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        let row = row.ok_or(DbError::NotFound {
            entity_type: "TaskList".to_string(),
            id: id.to_string(),
        })?;

        // Parse tags JSON
        let tags_json: String = row.get("tags");
        let tags: Vec<String> =
            serde_json::from_str(&tags_json).map_err(|e| DbError::Database {
                message: format!("Failed to parse tags JSON: {}", e),
            })?;

        // Parse external_refs JSON
        let external_refs_json: String = row.get("external_refs");
        let external_refs: Vec<String> =
            serde_json::from_str(&external_refs_json).unwrap_or_default();

        // Parse status
        let status_str: String = row.get("status");
        let status = TaskListStatus::from_str(&status_str).map_err(|_| DbError::Database {
            message: format!("Invalid status: {}", status_str),
        })?;

        // Get repo relationships
        let repo_ids: Vec<String> =
            sqlx::query_scalar("SELECT repo_id FROM task_list_repo WHERE task_list_id = ?")
                .bind(id)
                .fetch_all(self.pool)
                .await
                .map_err(|e| DbError::Database {
                    message: e.to_string(),
                })?;

        Ok(TaskList {
            id: row.get("id"),
            title: row.get("title"),
            description: row.get("description"),
            notes: row.get("notes"),
            tags,
            external_refs,
            status,
            repo_ids,
            project_id: row.get("project_id"),
            created_at: Some(row.get("created_at")),
            updated_at: Some(row.get("updated_at")),
            archived_at: row.get("archived_at"),
            deleted_at: None,
        })
    }

    async fn list(&self, query: Option<&TaskListQuery>) -> DbResult<ListResult<TaskList>> {
        let default_query = TaskListQuery::default();
        let query = query.unwrap_or(&default_query);
        let allowed_fields = ["title", "status", "created_at", "updated_at"];

        let order_clause = build_order_clause(&query.page, &allowed_fields, "created_at");
        let limit_clause = build_limit_offset_clause(&query.page);

        // Build filter conditions
        let mut conditions: Vec<String> = Vec::new();
        let mut bind_values: Vec<String> = Vec::new();

        // Soft-deleted rows are tombstones and must never appear in list results.
        conditions.push("tl.deleted_at IS NULL".to_string());

        if let Some(status) = &query.status {
            conditions.push("tl.status = ?".to_string());
            bind_values.push(status.clone());
        }

        if let Some(project_id) = &query.project_id {
            conditions.push("tl.project_id = ?".to_string());
            bind_values.push(project_id.clone());
        }

        // Tag filtering requires json_each join
        let needs_json_each = query.tags.as_ref().is_some_and(|t| !t.is_empty());

        if let Some(tags) = &query.tags
            && !tags.is_empty()
        {
            let placeholders: Vec<&str> = tags.iter().map(|_| "?").collect();
            conditions.push(format!("json_each.value IN ({})", placeholders.join(", ")));
            bind_values.extend(tags.clone());
        }

        let where_clause = if conditions.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", conditions.join(" AND "))
        };

        // Build SQL based on whether we need json_each
        let (sql, count_sql) = if needs_json_each {
            (
                format!(
                    "SELECT DISTINCT tl.id, tl.title, tl.description, tl.notes, tl.tags, tl.external_refs, tl.status, tl.project_id, tl.created_at, tl.updated_at, tl.archived_at
                     FROM task_list tl, json_each(tl.tags)
                     {} {} {}",
                    where_clause, order_clause, limit_clause
                ),
                format!(
                    "SELECT COUNT(DISTINCT tl.id) FROM task_list tl, json_each(tl.tags) {}",
                    where_clause
                ),
            )
        } else {
            (
                format!(
                    "SELECT id, title, description, notes, tags, external_refs, status, project_id, created_at, updated_at, archived_at
                     FROM task_list tl {} {} {}",
                    where_clause, order_clause, limit_clause
                ),
                format!("SELECT COUNT(*) FROM task_list tl {}", where_clause),
            )
        };

        // Get paginated results
        let mut query_builder = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()));
        for value in &bind_values {
            query_builder = query_builder.bind(value);
        }

        let rows = query_builder
            .fetch_all(self.pool)
            .await
            .map_err(|e| DbError::Database {
                message: e.to_string(),
            })?;

        let items: Vec<TaskList> = rows
            .into_iter()
            .map(|row| {
                let tags_json: String = row.get("tags");
                let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();

                let external_refs_json: String = row.get("external_refs");
                let external_refs: Vec<String> =
                    serde_json::from_str(&external_refs_json).unwrap_or_default();

                let status_str: String = row.get("status");
                let status = TaskListStatus::from_str(&status_str).unwrap_or_default();

                TaskList {
                    id: row.get("id"),
                    title: row.get("title"),
                    description: row.get("description"),
                    notes: row.get("notes"),
                    tags,
                    external_refs,
                    status,
                    repo_ids: vec![],
                    project_id: row.get("project_id"),
                    created_at: Some(row.get("created_at")),
                    updated_at: Some(row.get("updated_at")),
                    archived_at: row.get("archived_at"),
                    deleted_at: None,
                }
            })
            .collect();

        // Get total count
        let mut count_query = sqlx::query_scalar(sqlx::AssertSqlSafe(count_sql.as_str()));
        for value in &bind_values {
            count_query = count_query.bind(value);
        }

        let total: i64 = count_query
            .fetch_one(self.pool)
            .await
            .map_err(|e| DbError::Database {
                message: e.to_string(),
            })?;

        Ok(ListResult {
            items,
            total: total as usize,
            limit: query.page.limit,
            offset: query.page.offset.unwrap_or(0),
            cursor: None,
        })
    }

    async fn search(
        &self,
        search_term: &str,
        query: Option<&TaskListQuery>,
    ) -> DbResult<ListResult<TaskList>> {
        let default_query = TaskListQuery::default();
        let query = query.unwrap_or(&default_query);

        // Sanitize FTS5 search query to prevent syntax errors
        let fts_query = match super::helpers::sanitize_fts5_query(search_term) {
            Some(q) => q,
            None => {
                // Empty query returns empty results
                return Ok(ListResult {
                    items: vec![],
                    total: 0,
                    limit: query.page.limit,
                    offset: query.page.offset.unwrap_or(0),
                    cursor: None,
                });
            }
        };

        let mut bind_values: Vec<String> = vec![fts_query];
        let mut where_conditions: Vec<String> = vec![
            "task_list_fts MATCH ?".to_string(),
            "tl.deleted_at IS NULL".to_string(),
        ];

        // Add project filter if specified
        if let Some(ref project_id) = query.project_id {
            where_conditions.push("tl.project_id = ?".to_string());
            bind_values.push(project_id.clone());
        }

        // Add status filter if specified
        if let Some(ref status) = query.status {
            where_conditions.push("tl.status = ?".to_string());
            bind_values.push(status.to_string());
        }

        // Check if we need JOINs for tag filtering
        let needs_json_each = query.tags.as_ref().is_some_and(|t| !t.is_empty());

        // Add tag filter if specified
        if needs_json_each {
            let tags = query.tags.as_ref().unwrap();
            let placeholders: Vec<&str> = tags.iter().map(|_| "?").collect();
            where_conditions.push(format!("json_each.value IN ({})", placeholders.join(", ")));
            bind_values.extend(tags.clone());
        }

        let where_clause = format!("WHERE {}", where_conditions.join(" AND "));

        // Build ORDER BY clause
        let allowed_fields = ["title", "created_at", "updated_at", "archived_at"];
        let order_clause = {
            let sort_field = query
                .page
                .sort_by
                .as_deref()
                .filter(|f| allowed_fields.contains(f))
                .unwrap_or("created_at");

            let order = match query
                .page
                .sort_order
                .unwrap_or(context_core::SortOrder::Asc)
            {
                context_core::SortOrder::Asc => "ASC",
                context_core::SortOrder::Desc => "DESC",
            };

            format!("ORDER BY tl.{} {}", sort_field, order)
        };

        // Build FROM clause with necessary JOINs
        let from_clause = if needs_json_each {
            "FROM task_list tl INNER JOIN task_list_fts ON tl.id = task_list_fts.id, json_each(tl.tags)"
        } else {
            "FROM task_list tl INNER JOIN task_list_fts ON tl.id = task_list_fts.id"
        };

        // Count query
        let count_sql = format!(
            "SELECT COUNT(DISTINCT tl.id) {} {}",
            from_clause, where_clause
        );

        let mut count_query = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(count_sql.as_str()));
        for value in &bind_values {
            count_query = count_query.bind(value);
        }
        let total = count_query
            .fetch_one(self.pool)
            .await
            .map_err(|e| DbError::Database {
                message: e.to_string(),
            })? as usize;

        // Data query with LIMIT/OFFSET
        let limit_clause = super::helpers::build_limit_offset_clause(&query.page);
        let data_sql = format!(
            "SELECT DISTINCT tl.id, tl.title, tl.description, tl.notes, tl.tags, tl.external_refs, tl.status, tl.project_id, tl.created_at, tl.updated_at, tl.archived_at
             {} {} {} {}",
            from_clause, where_clause, order_clause, limit_clause
        );

        let mut data_query = sqlx::query(sqlx::AssertSqlSafe(data_sql.as_str()));
        for value in &bind_values {
            data_query = data_query.bind(value);
        }

        let rows = data_query
            .fetch_all(self.pool)
            .await
            .map_err(|e| DbError::Database {
                message: e.to_string(),
            })?;

        // Map rows to TaskList objects
        let items: Vec<TaskList> = rows
            .into_iter()
            .map(|row| {
                let tags_json: String = row.get("tags");
                let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();

                let external_refs_json: String = row.get("external_refs");
                let external_refs: Vec<String> =
                    serde_json::from_str(&external_refs_json).unwrap_or_default();

                let status_str: String = row.get("status");
                let status = TaskListStatus::from_str(&status_str).unwrap_or_default();

                TaskList {
                    id: row.get("id"),
                    title: row.get("title"),
                    description: row.get("description"),
                    notes: row.get("notes"),
                    tags,
                    external_refs,
                    status,
                    repo_ids: vec![], // Not loaded in search (performance)
                    project_id: row.get("project_id"),
                    created_at: Some(row.get("created_at")),
                    updated_at: Some(row.get("updated_at")),
                    archived_at: row.get("archived_at"),
                    deleted_at: None,
                }
            })
            .collect();

        Ok(ListResult {
            items,
            total,
            limit: query.page.limit,
            offset: query.page.offset.unwrap_or(0),
            cursor: None,
        })
    }

    async fn count(&self) -> DbResult<usize> {
        let count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM task_list WHERE deleted_at IS NULL")
                .fetch_one(self.pool)
                .await
                .map_err(|e| DbError::Database {
                    message: e.to_string(),
                })?;
        Ok(count as usize)
    }

    async fn count_deleted(&self) -> DbResult<usize> {
        let count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM task_list WHERE deleted_at IS NOT NULL")
                .fetch_one(self.pool)
                .await
                .map_err(|e| DbError::Database {
                    message: e.to_string(),
                })?;
        Ok(count as usize)
    }

    async fn update(&self, task_list: &TaskList) -> DbResult<()> {
        if task_list.title.trim().is_empty() {
            return Err(DbError::Validation {
                message: "Task list title must not be empty".to_string(),
            });
        }

        // Fetch current to detect status transitions
        let current = self.get(&task_list.id).await?;

        let mut task_list = task_list.clone();

        // Auto-manage archived_at timestamp based on status transitions
        if task_list.status != current.status {
            match task_list.status {
                TaskListStatus::Archived => {
                    // Archiving - set archived_at only if not already set (idempotent)
                    if task_list.archived_at.is_none() {
                        task_list.archived_at = Some(current_timestamp());
                    }
                }
                TaskListStatus::Active => {
                    // Unarchiving - clear archived_at
                    if current.status == TaskListStatus::Archived {
                        task_list.archived_at = None;
                    }
                }
            }
        }

        let mut tx = self.pool.begin().await.map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        // Update the main task_lists record
        let tags_json = serde_json::to_string(&task_list.tags).map_err(|e| DbError::Database {
            message: format!("Failed to serialize tags: {}", e),
        })?;
        let external_refs_json =
            serde_json::to_string(&task_list.external_refs).map_err(|e| DbError::Database {
                message: format!("Failed to serialize external_refs: {}", e),
            })?;

        let status_str = task_list.status.to_string();

        // Use provided timestamp or generate if None
        let updated_at = task_list
            .updated_at
            .clone()
            .unwrap_or_else(current_timestamp);

        sqlx::query(
            r#"
            UPDATE task_list
            SET title = ?, description = ?, notes = ?, tags = ?, external_refs = ?,
                status = ?, project_id = ?, updated_at = ?, archived_at = ?
            WHERE id = ?
            "#,
        )
        .bind(&task_list.title)
        .bind(&task_list.description)
        .bind(&task_list.notes)
        .bind(tags_json)
        .bind(&external_refs_json)
        .bind(status_str)
        .bind(&task_list.project_id)
        .bind(&updated_at)
        .bind(&task_list.archived_at)
        .bind(&task_list.id)
        .execute(&mut *tx)
        .await
        .map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        // Replace repo relationships (delete all, then insert new ones)
        sqlx::query("DELETE FROM task_list_repo WHERE task_list_id = ?")
            .bind(&task_list.id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DbError::Database {
                message: e.to_string(),
            })?;

        for repo_id in &task_list.repo_ids {
            sqlx::query("INSERT INTO task_list_repo (task_list_id, repo_id) VALUES (?, ?)")
                .bind(&task_list.id)
                .bind(repo_id)
                .execute(&mut *tx)
                .await
                .map_err(|e| DbError::Database {
                    message: e.to_string(),
                })?;
        }

        tx.commit().await.map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        Ok(())
    }

    async fn delete(&self, id: &str) -> DbResult<()> {
        let mut tx = self.pool.begin().await.map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        let deleted = soft_delete_row(&mut tx, "task_list", "TaskList", id, true).await?;

        if !deleted {
            tx.commit().await.map_err(|e| DbError::Database {
                message: e.to_string(),
            })?;
            return Ok(());
        }

        // Cascade: soft-delete the tasks in this list.
        sqlx::query(
            "UPDATE task SET deleted_at = datetime('now'), updated_at = datetime('now')
             WHERE list_id = ? AND deleted_at IS NULL",
        )
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        // Hard-delete task_list_repo relationships
        sqlx::query("DELETE FROM task_list_repo WHERE task_list_id = ?")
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

        // Ancestor-consistency guard: never create a live task list under a
        // soft-deleted project.
        let project = sqlx::query(
            "SELECT p.id, p.deleted_at FROM project p
             WHERE p.id = (SELECT project_id FROM task_list WHERE id = ?)",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        if let Some(row) = project {
            let deleted_at: Option<String> = row.get("deleted_at");
            if deleted_at.is_some() {
                let project_id: String = row.get("id");
                return Err(DbError::Validation {
                    message: format!(
                        "Cannot restore task list '{}': project '{}' is soft-deleted",
                        id, project_id
                    ),
                });
            }
        }

        let Some(tombstone) = restore_row(&mut tx, "task_list", "TaskList", id, true).await? else {
            tx.commit().await.map_err(|e| DbError::Database {
                message: e.to_string(),
            })?;
            return Ok(());
        };

        // Cascade: restore the tasks deleted with this list.
        sqlx::query(
            "UPDATE task SET deleted_at = NULL, updated_at = datetime('now')
             WHERE list_id = ? AND deleted_at IS NOT NULL AND deleted_at >= ?",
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

        // Transition logs for tasks in the purged lists.
        sqlx::query(
            "DELETE FROM task_transition_log
             WHERE task_id IN (
                 SELECT t.id FROM task t
                 JOIN task_list tl ON t.list_id = tl.id
                 WHERE tl.deleted_at IS NOT NULL AND tl.deleted_at < ?
             )",
        )
        .bind(before)
        .execute(&mut *tx)
        .await
        .map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        // Tasks in the purged lists.
        sqlx::query(
            "DELETE FROM task
             WHERE list_id IN (
                 SELECT id FROM task_list WHERE deleted_at IS NOT NULL AND deleted_at < ?
             )",
        )
        .bind(before)
        .execute(&mut *tx)
        .await
        .map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        // Repo links for the purged lists.
        sqlx::query(
            "DELETE FROM task_list_repo
             WHERE task_list_id IN (
                 SELECT id FROM task_list WHERE deleted_at IS NOT NULL AND deleted_at < ?
             )",
        )
        .bind(before)
        .execute(&mut *tx)
        .await
        .map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        sqlx::query("DELETE FROM task_list WHERE deleted_at IS NOT NULL AND deleted_at < ?")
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
}
