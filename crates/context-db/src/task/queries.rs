use std::str::FromStr;

use sqlx::Row;

use super::ACTIVITY_SORT_KEY;
use super::SqliteTaskRepository;
use super::cursor::{
    CursorBind, cursor_sort, fetch_task_rows, fetch_task_total, resolve_cursor, response_cursor,
};
use super::support::row_to_task;

use crate::helpers::{build_limit_offset_clause, build_order_clause, sanitize_fts5_query};

use context_core::{DbError, DbResult, ListResult, Task, TaskQuery, TaskStatus};

impl<'a> SqliteTaskRepository<'a> {
    pub(super) async fn list(&self, query: Option<&TaskQuery>) -> DbResult<ListResult<Task>> {
        let default_query = TaskQuery::default();
        let query = query.unwrap_or(&default_query);
        let allowed_fields = ["title", "status", "priority", "created_at", "updated_at"];

        // Check if we need last_activity_at computed column
        // - When sorting by updated_at, compute activity for proper ordering
        // - Only relevant for parent tasks (task_type=task or not filtering by parent_id)
        let is_sorting_by_updated = query.page.sort_by.as_deref() == Some("updated_at");
        let is_querying_parents = query.task_type.as_deref() == Some("task")
            || (query.parent_id.is_none() && query.task_type.is_none());
        let needs_activity_column = is_sorting_by_updated && is_querying_parents;

        let order_clause = build_order_clause(&query.page, &allowed_fields, "created_at");
        let limit_clause = build_limit_offset_clause(&query.page);
        let cursor_sort = cursor_sort(query, needs_activity_column);
        let cursor_read = resolve_cursor(query, cursor_sort.as_ref())?;

        // Build filter conditions
        let mut conditions: Vec<String> = Vec::new();
        let mut bind_values: Vec<String> = Vec::new();

        // Soft-deleted rows are tombstones and must never appear in list results.
        conditions.push("deleted_at IS NULL".to_string());

        if let Some(list_id) = &query.list_id {
            conditions.push("list_id = ?".to_string());
            bind_values.push(list_id.clone());
        }

        if let Some(parent_id) = &query.parent_id {
            conditions.push("parent_id = ?".to_string());
            bind_values.push(parent_id.clone());
        }

        // Filter by task type: "task" (parent_id IS NULL) or "subtask" (parent_id IS NOT NULL)
        if let Some(task_type) = &query.task_type {
            match task_type.as_str() {
                "task" => conditions.push("parent_id IS NULL".to_string()),
                "subtask" => conditions.push("parent_id IS NOT NULL".to_string()),
                _ => {} // Ignore invalid values
            }
        }

        if let Some(status) = &query.status {
            // Handle multiple statuses (comma-separated OR logic)
            let statuses: Vec<&str> = status.split(',').map(|s| s.trim()).collect();
            if statuses.len() == 1 {
                conditions.push("status = ?".to_string());
                bind_values.push(status.clone());
            } else {
                let placeholders: Vec<&str> = statuses.iter().map(|_| "?").collect();
                conditions.push(format!("status IN ({})", placeholders.join(", ")));
                bind_values.extend(statuses.iter().map(|s| s.to_string()));
            }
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

        let mut cursor_binds: Vec<CursorBind> = Vec::new();

        if let Some(cursor) = &cursor_read
            && let Some(sort) = &cursor_sort
        {
            let (condition, binds) = cursor.where_condition(&sort.sort_key);
            conditions.push(condition);
            cursor_binds = binds;
        }

        let where_clause = if conditions.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", conditions.join(" AND "))
        };

        // Build SQL based on whether we need json_each or activity column
        let (sql, count_sql) = if needs_json_each {
            let select_cols = if needs_activity_column {
                "DISTINCT t.id, t.list_id, t.parent_id, t.title, t.description, t.status, t.priority, t.tags, t.external_refs, t.created_at, t.updated_at, \
                 COALESCE((SELECT MAX(updated_at) FROM task WHERE parent_id = t.id AND deleted_at IS NULL), t.updated_at) AS last_activity_at"
            } else {
                "DISTINCT t.id, t.list_id, t.parent_id, t.title, t.description, t.status, t.priority, t.tags, t.external_refs, t.created_at, t.updated_at"
            };

            // Replace updated_at in ORDER BY with last_activity_at if we computed it
            let order_clause_adjusted = if needs_activity_column {
                order_clause.replace("updated_at", "last_activity_at")
            } else {
                order_clause.clone()
            };

            let sql = format!(
                "SELECT {}
                 FROM task t, json_each(t.tags)
                 {} {} {}",
                select_cols, where_clause, order_clause_adjusted, limit_clause
            );
            let count_sql = format!(
                "SELECT COUNT(DISTINCT t.id) FROM task t, json_each(t.tags) {}",
                where_clause
            );
            (sql, count_sql)
        } else {
            let select_cols = if needs_activity_column {
                format!(
                    "task.id, task.list_id, task.parent_id, task.title, task.description, task.status, task.priority, task.tags, task.external_refs, task.created_at, task.updated_at, \
                     {ACTIVITY_SORT_KEY} AS last_activity_at"
                )
            } else {
                "id, list_id, parent_id, title, description, status, priority, tags, external_refs, created_at, updated_at".to_string()
            };

            // Replace updated_at in ORDER BY with last_activity_at if we computed it
            let order_clause_adjusted = match &cursor_sort {
                Some(sort) => sort.order_by.clone(),
                None if needs_activity_column => {
                    order_clause.replace("updated_at", "last_activity_at")
                }
                None => order_clause.clone(),
            };
            let limit_clause_adjusted = match &cursor_read {
                Some(cursor) => cursor.limit_clause.clone(),
                None => limit_clause.clone(),
            };

            let sql = format!(
                "SELECT {}
                 FROM task
                 {} {} {}",
                select_cols, where_clause, order_clause_adjusted, limit_clause_adjusted
            );
            let count_sql = format!("SELECT COUNT(*) FROM task {}", where_clause);
            (sql, count_sql)
        };

        let rows = fetch_task_rows(self.pool, &sql, &bind_values, &cursor_binds).await?;
        let items: Vec<Task> = rows.iter().map(row_to_task).collect();
        let total = fetch_task_total(self.pool, &count_sql, &bind_values, &cursor_binds).await?;
        let cursor = response_cursor(&rows, cursor_sort.as_ref())?;

        let (limit, offset) = match &cursor_read {
            Some(cursor) => (cursor.reported_limit, 0),
            None => (query.page.limit, query.page.offset.unwrap_or(0)),
        };

        Ok(ListResult {
            items,
            total,
            limit,
            offset,
            cursor,
        })
    }

    pub(super) async fn list_metadata_only(
        &self,
        query: Option<&TaskQuery>,
    ) -> DbResult<ListResult<Task>> {
        let default_query = TaskQuery::default();
        let query = query.unwrap_or(&default_query);
        let allowed_fields = ["title", "status", "priority", "created_at", "updated_at"];

        // Check if we need last_activity_at computed column
        // - When sorting by updated_at, compute activity for proper ordering
        // - Only relevant for parent tasks (task_type=task or not filtering by parent_id)
        let is_sorting_by_updated = query.page.sort_by.as_deref() == Some("updated_at");
        let is_querying_parents = query.task_type.as_deref() == Some("task")
            || (query.parent_id.is_none() && query.task_type.is_none());
        let needs_activity_column = is_sorting_by_updated && is_querying_parents;

        let order_clause = build_order_clause(&query.page, &allowed_fields, "created_at");
        let limit_clause = build_limit_offset_clause(&query.page);
        let cursor_sort = cursor_sort(query, needs_activity_column);
        let cursor_read = resolve_cursor(query, cursor_sort.as_ref())?;

        // Build filter conditions
        let mut conditions: Vec<String> = Vec::new();
        let mut bind_values: Vec<String> = Vec::new();

        // Soft-deleted rows are tombstones and must never appear in list results.
        conditions.push("deleted_at IS NULL".to_string());

        if let Some(list_id) = &query.list_id {
            conditions.push("list_id = ?".to_string());
            bind_values.push(list_id.clone());
        }

        if let Some(parent_id) = &query.parent_id {
            conditions.push("parent_id = ?".to_string());
            bind_values.push(parent_id.clone());
        }

        // Filter by task type: "task" (parent_id IS NULL) or "subtask" (parent_id IS NOT NULL)
        if let Some(task_type) = &query.task_type {
            match task_type.as_str() {
                "task" => conditions.push("parent_id IS NULL".to_string()),
                "subtask" => conditions.push("parent_id IS NOT NULL".to_string()),
                _ => {} // Ignore invalid values
            }
        }

        if let Some(status) = &query.status {
            // Handle multiple statuses (comma-separated OR logic)
            let statuses: Vec<&str> = status.split(',').map(|s| s.trim()).collect();
            if statuses.len() == 1 {
                conditions.push("status = ?".to_string());
                bind_values.push(status.clone());
            } else {
                let placeholders: Vec<&str> = statuses.iter().map(|_| "?").collect();
                conditions.push(format!("status IN ({})", placeholders.join(", ")));
                bind_values.extend(statuses.iter().map(|s| s.to_string()));
            }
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

        let mut cursor_binds: Vec<CursorBind> = Vec::new();

        if let Some(cursor) = &cursor_read
            && let Some(sort) = &cursor_sort
        {
            let (condition, binds) = cursor.where_condition(&sort.sort_key);
            conditions.push(condition);
            cursor_binds = binds;
        }

        let where_clause = if conditions.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", conditions.join(" AND "))
        };

        // Build SQL based on whether we need json_each or activity column
        let (sql, count_sql) = if needs_json_each {
            let select_cols = if needs_activity_column {
                "DISTINCT t.id, t.list_id, t.parent_id, t.title, t.status, t.priority, t.tags, t.external_refs, t.created_at, t.updated_at, \
                 COALESCE((SELECT MAX(updated_at) FROM task WHERE parent_id = t.id AND deleted_at IS NULL), t.updated_at) AS last_activity_at"
            } else {
                "DISTINCT t.id, t.list_id, t.parent_id, t.title, t.status, t.priority, t.tags, t.external_refs, t.created_at, t.updated_at"
            };

            // Replace updated_at in ORDER BY with last_activity_at if we computed it
            let order_clause_adjusted = if needs_activity_column {
                order_clause.replace("updated_at", "last_activity_at")
            } else {
                order_clause.clone()
            };

            let sql = format!(
                "SELECT {}
                 FROM task t, json_each(t.tags)
                 {} {} {}",
                select_cols, where_clause, order_clause_adjusted, limit_clause
            );
            let count_sql = format!(
                "SELECT COUNT(DISTINCT t.id) FROM task t, json_each(t.tags) {}",
                where_clause
            );
            (sql, count_sql)
        } else {
            let select_cols = if needs_activity_column {
                format!(
                    "task.id, task.list_id, task.parent_id, task.title, task.status, task.priority, task.tags, task.external_refs, task.created_at, task.updated_at, \
                     {ACTIVITY_SORT_KEY} AS last_activity_at"
                )
            } else {
                "id, list_id, parent_id, title, status, priority, tags, external_refs, created_at, updated_at".to_string()
            };

            // Replace updated_at in ORDER BY with last_activity_at if we computed it
            let order_clause_adjusted = match &cursor_sort {
                Some(sort) => sort.order_by.clone(),
                None if needs_activity_column => {
                    order_clause.replace("updated_at", "last_activity_at")
                }
                None => order_clause.clone(),
            };
            let limit_clause_adjusted = match &cursor_read {
                Some(cursor) => cursor.limit_clause.clone(),
                None => limit_clause.clone(),
            };

            let sql = format!(
                "SELECT {}
                 FROM task
                 {} {} {}",
                select_cols, where_clause, order_clause_adjusted, limit_clause_adjusted
            );
            let count_sql = format!("SELECT COUNT(*) FROM task {}", where_clause);
            (sql, count_sql)
        };

        // Get paginated results
        let rows = fetch_task_rows(self.pool, &sql, &bind_values, &cursor_binds).await?;

        let items: Vec<Task> = rows
            .iter()
            .map(|row| Task {
                id: row.get("id"),
                list_id: row.get("list_id"),
                parent_id: row.get("parent_id"),
                title: row.get("title"),
                description: None, // metadata_only does not select descriptions
                status: {
                    let status_str: String = row.get("status");
                    TaskStatus::from_str(&status_str).unwrap_or_default()
                },
                priority: row.get("priority"),
                tags: {
                    let tags_json: Option<String> = row.get("tags");
                    tags_json
                        .and_then(|s| serde_json::from_str(&s).ok())
                        .unwrap_or_default()
                },
                external_refs: {
                    let external_refs_json: Option<String> = row.get("external_refs");
                    external_refs_json
                        .and_then(|s| serde_json::from_str(&s).ok())
                        .unwrap_or_default()
                },
                created_at: row.get("created_at"),
                updated_at: row.get("updated_at"),
                deleted_at: None,
            })
            .collect();

        let total = fetch_task_total(self.pool, &count_sql, &bind_values, &cursor_binds).await?;
        let cursor = response_cursor(&rows, cursor_sort.as_ref())?;

        let (limit, offset) = match &cursor_read {
            Some(cursor) => (cursor.reported_limit, 0),
            None => (query.page.limit, query.page.offset.unwrap_or(0)),
        };

        Ok(ListResult {
            items,
            total,
            limit,
            offset,
            cursor,
        })
    }

    pub(super) async fn search(
        &self,
        search_term: &str,
        query: Option<&TaskQuery>,
    ) -> DbResult<ListResult<Task>> {
        let default_query = TaskQuery::default();
        let query = query.unwrap_or(&default_query);

        // Cursor reads are keyset reads over the plain branch, so a search cannot
        // honour one. Reject the combination here, next to the cursor layer, so the
        // rules cannot drift from `list`.
        if query.after_cursor.is_some() || query.before_cursor.is_some() {
            return Err(DbError::Validation {
                message: "Cursor reads do not support search".to_string(),
            });
        }

        // Sanitize FTS5 search query to prevent syntax errors
        let fts_query = match sanitize_fts5_query(search_term) {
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
            "task_fts MATCH ?".to_string(),
            "t.deleted_at IS NULL".to_string(),
        ];

        // Add list_id filter if specified (REQUIRED for tasks)
        if let Some(ref list_id) = query.list_id {
            where_conditions.push("t.list_id = ?".to_string());
            bind_values.push(list_id.clone());
        }

        // Add status filter if specified
        if let Some(ref status) = query.status {
            // Handle multiple statuses (comma-separated OR logic)
            let statuses: Vec<&str> = status.split(',').map(|s| s.trim()).collect();
            if statuses.len() == 1 {
                where_conditions.push("t.status = ?".to_string());
                bind_values.push(status.clone());
            } else {
                let placeholders: Vec<&str> = statuses.iter().map(|_| "?").collect();
                where_conditions.push(format!("t.status IN ({})", placeholders.join(", ")));
                bind_values.extend(statuses.iter().map(|s| s.to_string()));
            }
        }

        // Add parent_id filter if specified
        if let Some(ref parent_id) = query.parent_id {
            where_conditions.push("t.parent_id = ?".to_string());
            bind_values.push(parent_id.clone());
        }

        // Filter by task type: "task" (parent_id IS NULL) or "subtask" (parent_id IS NOT NULL)
        if let Some(task_type) = &query.task_type {
            match task_type.as_str() {
                "task" => where_conditions.push("t.parent_id IS NULL".to_string()),
                "subtask" => where_conditions.push("t.parent_id IS NOT NULL".to_string()),
                _ => {} // Ignore invalid values
            }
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
        let allowed_fields = ["title", "status", "priority", "created_at", "updated_at"];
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

            format!("ORDER BY t.{} {}", sort_field, order)
        };

        // Build FROM clause with necessary JOINs
        let from_clause = if needs_json_each {
            "FROM task t INNER JOIN task_fts ON t.id = task_fts.id, json_each(t.tags)"
        } else {
            "FROM task t INNER JOIN task_fts ON t.id = task_fts.id"
        };

        // Count query
        let count_sql = format!(
            "SELECT COUNT(DISTINCT t.id) {} {}",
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
        let limit_clause = build_limit_offset_clause(&query.page);
        let data_sql = format!(
            "SELECT DISTINCT t.id, t.list_id, t.parent_id, t.title, t.description, t.status, t.priority, t.tags, t.external_refs, t.created_at, t.updated_at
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

        // Map rows to Task objects
        let items: Vec<Task> = rows.iter().map(row_to_task).collect();

        Ok(ListResult {
            items,
            total,
            limit: query.page.limit,
            offset: query.page.offset.unwrap_or(0),
            cursor: None,
        })
    }
}
