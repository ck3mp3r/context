//! SQLite TaskRepository implementation.

use std::str::FromStr;

use sqlx::query::Query;
use sqlx::sqlite::{Sqlite, SqliteArguments, SqliteRow};
use sqlx::{Row, SqlitePool};

use super::helpers::{build_limit_offset_clause, build_order_clause, restore_row, soft_delete_row};
use super::task_cursor::{self, CursorKey, CursorMode, TaskCursor};
use context_core::{
    DbError, DbResult, ListResult, PageSort, SortOrder, Task, TaskQuery, TaskRepository, TaskStats,
    TaskStatus, TransitionLog,
};
use context_core::{TASK_DESCRIPTION_MAX, current_timestamp, generate_entity_id};

/// SQLx-backed task repository.
pub struct SqliteTaskRepository<'a> {
    pub(crate) pool: &'a SqlitePool,
}

fn validate_task(task: &Task) -> DbResult<()> {
    let mut errors = Vec::new();

    // Validate title (required, not empty)
    if task.title.trim().is_empty() {
        errors.push("Task title cannot be empty".to_string());
    }

    // Validate priority (must be 1-5)
    if let Some(priority) = task.priority
        && (!(1..=5).contains(&priority))
    {
        errors.push(format!("Task priority must be 1-5, got {}", priority));
    }

    // Validate description size (bytes, matching the note size policy)
    if let Some(description) = &task.description
        && description.len() > TASK_DESCRIPTION_MAX
    {
        errors.push(format!(
            "Task description exceeds maximum size of {} characters (got {} characters). \
             Reduce the description or move detail to notes.",
            TASK_DESCRIPTION_MAX,
            description.len()
        ));
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(DbError::Validation {
            message: errors.join("; "),
        })
    }
}

/// Checks that the given parent_id refers to a top-level task (no grandparent nesting).
async fn check_parent_depth(pool: &SqlitePool, parent_id: &str) -> DbResult<()> {
    let grandparent: Option<String> = sqlx::query_scalar("SELECT parent_id FROM task WHERE id = ?")
        .bind(parent_id)
        .fetch_optional(pool)
        .await
        .map_err(|e| DbError::Database {
            message: e.to_string(),
        })?
        .flatten();

    if grandparent.is_some() {
        return Err(DbError::Validation {
            message: format!(
                "Task '{}' is already a subtask. Nesting subtasks more than one level deep is not allowed.",
                parent_id
            ),
        });
    }
    Ok(())
}

/// Activity sort key: a parent's newest live child update, falling back to its own
/// `updated_at`. SQLite rejects a SELECT alias in WHERE, so a cursor read repeats
/// this expression instead of naming the `last_activity_at` alias.
const ACTIVITY_SORT_KEY: &str = "COALESCE((SELECT MAX(updated_at) FROM task AS child WHERE child.parent_id = task.id AND child.deleted_at IS NULL), task.updated_at)";

/// Direction of a keyset read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CursorDirection {
    /// Rows strictly after the anchor.
    After,
    /// Rows from the top of the order through the anchor row, inclusive.
    Before,
}

/// A value bound into a cursor predicate.
enum CursorBind {
    Text(String),
    Int(i64),
}

/// A sort a read can mint and consume cursors for.
struct CursorSort {
    mode: CursorMode,
    /// Sort key expression; also the ORDER BY key.
    sort_key: String,
    /// True when the sort key is the computed `last_activity_at` column.
    activity_key: bool,
    /// ORDER BY clause with the `task.id` tiebreaker appended.
    order_by: String,
}

/// A keyset read: the anchor a request supplied, resolved against a cursor sort.
struct CursorRead {
    anchor: TaskCursor,
    direction: CursorDirection,
    /// LIMIT clause applied to the read.
    limit_clause: String,
    /// Limit reported to the caller; `None` for an unbounded range read.
    reported_limit: Option<usize>,
}

impl CursorRead {
    /// WHERE predicate of this read, plus the values it binds.
    fn where_condition(&self, sort_key: &str) -> (String, Vec<CursorBind>) {
        let id = CursorBind::Text(self.anchor.id.clone());
        match (&self.anchor.key, self.direction) {
            (CursorKey::Timestamp(key), CursorDirection::After) => (
                format!("({0} < ? OR ({0} = ? AND task.id > ?))", sort_key),
                vec![
                    CursorBind::Text(key.clone()),
                    CursorBind::Text(key.clone()),
                    id,
                ],
            ),
            (CursorKey::Timestamp(key), CursorDirection::Before) => (
                format!("({0} > ? OR ({0} = ? AND task.id <= ?))", sort_key),
                vec![
                    CursorBind::Text(key.clone()),
                    CursorBind::Text(key.clone()),
                    id,
                ],
            ),
            (CursorKey::Priority(Some(key)), CursorDirection::After) => (
                format!("({0} > ? OR ({0} = ? AND task.id > ?))", sort_key),
                vec![CursorBind::Int(*key), CursorBind::Int(*key), id],
            ),
            (CursorKey::Priority(None), CursorDirection::After) => (
                format!(
                    "({0} IS NOT NULL OR ({0} IS NULL AND task.id > ?))",
                    sort_key
                ),
                vec![id],
            ),
            (CursorKey::Priority(Some(key)), CursorDirection::Before) => (
                format!(
                    "({0} IS NULL OR {0} < ? OR ({0} = ? AND task.id <= ?))",
                    sort_key
                ),
                vec![CursorBind::Int(*key), CursorBind::Int(*key), id],
            ),
            (CursorKey::Priority(None), CursorDirection::Before) => (
                format!("({0} IS NULL AND task.id <= ?)", sort_key),
                vec![id],
            ),
        }
    }
}

/// Sort mode a cursor read requires, derived from the request's sort.
fn requested_cursor_mode(page: &PageSort) -> Option<CursorMode> {
    let sort_field = page.sort_by.as_deref().unwrap_or("created_at");
    let order = page.sort_order.unwrap_or(SortOrder::Asc);

    match (sort_field, order) {
        ("updated_at", SortOrder::Desc) => Some(CursorMode::UpdatedDesc),
        ("priority", SortOrder::Asc) => Some(CursorMode::PriorityAsc),
        _ => None,
    }
}

/// Cursor sort the query supports, if any.
///
/// Cursors run on the plain (non-`json_each`) branch only, so a tag filter — the
/// only `json_each` trigger — disables them.
fn cursor_sort(query: &TaskQuery, needs_activity_column: bool) -> Option<CursorSort> {
    if query.tags.as_ref().is_some_and(|tags| !tags.is_empty()) {
        return None;
    }

    let mode = requested_cursor_mode(&query.page)?;

    let (sort_key, activity_key, direction_sql) = match mode {
        CursorMode::UpdatedDesc if needs_activity_column => {
            (ACTIVITY_SORT_KEY.to_string(), true, "DESC")
        }
        CursorMode::UpdatedDesc => ("task.updated_at".to_string(), false, "DESC"),
        CursorMode::PriorityAsc => ("task.priority".to_string(), false, "ASC"),
    };

    let order_by = format!("ORDER BY {sort_key} {direction_sql}, task.id ASC");

    Some(CursorSort {
        mode,
        sort_key,
        activity_key,
        order_by,
    })
}

/// Resolve the query's cursor parameters into a keyset read.
fn resolve_cursor(query: &TaskQuery, sort: Option<&CursorSort>) -> DbResult<Option<CursorRead>> {
    let (raw, direction) = match (&query.after_cursor, &query.before_cursor) {
        (None, None) => return Ok(None),
        (Some(raw), None) => (raw.as_str(), CursorDirection::After),
        (None, Some(raw)) => (raw.as_str(), CursorDirection::Before),
        (Some(_), Some(_)) => {
            return Err(DbError::Validation {
                message: "Provide either after_cursor or before_cursor, not both".to_string(),
            });
        }
    };

    if query.tags.as_ref().is_some_and(|tags| !tags.is_empty()) {
        return Err(DbError::Validation {
            message: "Cursor reads do not support tag filters".to_string(),
        });
    }

    let sort = sort.ok_or(DbError::Validation {
        message: "Cursor reads require sort_by 'updated_at' with order 'desc', or \
                  sort_by 'priority' with order 'asc'"
            .to_string(),
    })?;

    if direction == CursorDirection::After && query.page.offset.is_some_and(|offset| offset > 0) {
        return Err(DbError::Validation {
            message: "after_cursor cannot be combined with a non-zero offset".to_string(),
        });
    }

    let anchor = task_cursor::decode(raw)?;

    if anchor.mode != sort.mode {
        return Err(DbError::Validation {
            message: format!(
                "Task cursor mode '{}' does not match the requested sort",
                anchor.mode.as_str()
            ),
        });
    }

    let (limit_clause, reported_limit) = match direction {
        CursorDirection::After => (
            match query.page.limit {
                Some(limit) => format!(" LIMIT {limit}"),
                None => " LIMIT -1".to_string(),
            },
            query.page.limit,
        ),
        CursorDirection::Before => (" LIMIT -1".to_string(), None),
    };

    Ok(Some(CursorRead {
        anchor,
        direction,
        limit_clause,
        reported_limit,
    }))
}

/// Bind the filter values, then the cursor values, onto a query.
fn bind_task_query<'q>(
    mut query: Query<'q, Sqlite, SqliteArguments>,
    filter_binds: &'q [String],
    cursor_binds: &'q [CursorBind],
) -> Query<'q, Sqlite, SqliteArguments> {
    for value in filter_binds {
        query = query.bind(value.as_str());
    }

    for value in cursor_binds {
        query = match value {
            CursorBind::Text(text) => query.bind(text.as_str()),
            CursorBind::Int(number) => query.bind(*number),
        };
    }

    query
}

/// Fetch the rows of a task list query.
async fn fetch_task_rows(
    pool: &SqlitePool,
    sql: &str,
    filter_binds: &[String],
    cursor_binds: &[CursorBind],
) -> DbResult<Vec<SqliteRow>> {
    bind_task_query(
        sqlx::query(sqlx::AssertSqlSafe(sql)),
        filter_binds,
        cursor_binds,
    )
    .fetch_all(pool)
    .await
    .map_err(|e| DbError::Database {
        message: e.to_string(),
    })
}

/// Count the rows a task list query matches.
async fn fetch_task_total(
    pool: &SqlitePool,
    sql: &str,
    filter_binds: &[String],
    cursor_binds: &[CursorBind],
) -> DbResult<usize> {
    let row = bind_task_query(
        sqlx::query(sqlx::AssertSqlSafe(sql)),
        filter_binds,
        cursor_binds,
    )
    .fetch_one(pool)
    .await
    .map_err(|e| DbError::Database {
        message: e.to_string(),
    })?;

    let total: i64 = row.get(0);
    Ok(total as usize)
}

/// Cursor of the last returned row, taken from the row the read selects the sort key
/// from.
fn response_cursor(rows: &[SqliteRow], sort: Option<&CursorSort>) -> DbResult<Option<String>> {
    let (Some(sort), Some(last)) = (sort, rows.last()) else {
        return Ok(None);
    };

    let key = match sort.mode {
        CursorMode::UpdatedDesc => {
            let column = if sort.activity_key {
                "last_activity_at"
            } else {
                "updated_at"
            };
            let timestamp: String = last.try_get(column).map_err(|e| DbError::Database {
                message: e.to_string(),
            })?;
            CursorKey::Timestamp(timestamp)
        }
        CursorMode::PriorityAsc => {
            let priority: Option<i32> =
                last.try_get("priority").map_err(|e| DbError::Database {
                    message: e.to_string(),
                })?;
            CursorKey::Priority(priority.map(i64::from))
        }
    };

    let id: String = last.try_get("id").map_err(|e| DbError::Database {
        message: e.to_string(),
    })?;

    let encoded = task_cursor::encode(&TaskCursor {
        mode: sort.mode,
        key,
        id,
    })?;

    Ok(Some(encoded))
}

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

    async fn list_metadata_only(&self, query: Option<&TaskQuery>) -> DbResult<ListResult<Task>> {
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

    async fn search(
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

    async fn get_transitions(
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

/// Convert a database row to a Task model.
fn row_to_task(row: &sqlx::sqlite::SqliteRow) -> Task {
    Task {
        id: row.get("id"),
        list_id: row.get("list_id"),
        parent_id: row.get("parent_id"),
        title: row.get("title"),
        description: row.get("description"),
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
    }
}
