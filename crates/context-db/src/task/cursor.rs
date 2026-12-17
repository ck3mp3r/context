use sqlx::query::Query;
use sqlx::sqlite::{Sqlite, SqliteArguments, SqliteRow};
use sqlx::{Row, SqlitePool};

use super::ACTIVITY_SORT_KEY;
use crate::task_cursor::{self, CursorKey, CursorMode, TaskCursor};

use context_core::{DbError, DbResult, PageSort, SortOrder, TaskQuery};

/// Direction of a keyset read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CursorDirection {
    /// Rows strictly after the anchor.
    After,
    /// Rows from the top of the order through the anchor row, inclusive.
    Before,
}

/// A value bound into a cursor predicate.
pub(super) enum CursorBind {
    Text(String),
    Int(i64),
}

/// A sort a read can mint and consume cursors for.
pub(super) struct CursorSort {
    mode: CursorMode,
    /// Sort key expression; also the ORDER BY key.
    pub(super) sort_key: String,
    /// True when the sort key is the computed `last_activity_at` column.
    activity_key: bool,
    /// ORDER BY clause with the `task.id` tiebreaker appended.
    pub(super) order_by: String,
}

/// A keyset read: the anchor a request supplied, resolved against a cursor sort.
pub(super) struct CursorRead {
    anchor: TaskCursor,
    direction: CursorDirection,
    /// LIMIT clause applied to the read.
    pub(super) limit_clause: String,
    /// Limit reported to the caller; `None` for an unbounded range read.
    pub(super) reported_limit: Option<usize>,
}

impl CursorRead {
    /// WHERE predicate of this read, plus the values it binds.
    pub(super) fn where_condition(&self, sort_key: &str) -> (String, Vec<CursorBind>) {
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
pub(super) fn requested_cursor_mode(page: &PageSort) -> Option<CursorMode> {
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
pub(super) fn cursor_sort(query: &TaskQuery, needs_activity_column: bool) -> Option<CursorSort> {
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
pub(super) fn resolve_cursor(
    query: &TaskQuery,
    sort: Option<&CursorSort>,
) -> DbResult<Option<CursorRead>> {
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
pub(super) fn bind_task_query<'q>(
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
pub(super) async fn fetch_task_rows(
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
pub(super) async fn fetch_task_total(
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
pub(super) fn response_cursor(
    rows: &[SqliteRow],
    sort: Option<&CursorSort>,
) -> DbResult<Option<String>> {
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
