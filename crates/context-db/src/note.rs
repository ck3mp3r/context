//! SQLite NoteRepository implementation.

use std::collections::HashMap;
use std::str::FromStr;

use sqlx::{Row, SqlitePool};

use super::helpers::{build_limit_offset_clause, restore_row, soft_delete_row};
use context_core::{DbError, DbResult, ListResult, Note, NoteQuery, NoteRepository, NoteStatus};
use context_core::{NOTE_HARD_MAX, NOTE_SOFT_MAX, NOTE_WARN_SIZE};
use context_core::{current_timestamp, generate_entity_id};

/// SQLx-backed note repository.
pub struct SqliteNoteRepository<'a> {
    pub(crate) pool: &'a SqlitePool,
}

/// Validates note content size.
///
/// Returns Ok(warning_message) if note is large but acceptable (WARN_SIZE to HARD_MAX).
/// Returns Ok(None) if note is within normal size.
/// Returns Err if note exceeds HARD_MAX.
fn validate_note_size(content: &str) -> DbResult<Option<String>> {
    let size = content.len();

    if size > NOTE_HARD_MAX {
        return Err(DbError::Validation {
            message: format!(
                "Note content exceeds maximum size of {} characters (got {} characters). \
                 Consider splitting into multiple notes using parent:NOTE_ID tags.",
                NOTE_HARD_MAX, size
            ),
        });
    }

    if size > NOTE_WARN_SIZE {
        let warning = if size > NOTE_SOFT_MAX {
            format!(
                "Note is very large ({} characters, soft max {}). \
                 Consider splitting for better performance.",
                size, NOTE_SOFT_MAX
            )
        } else {
            format!(
                "Note is large ({} characters, warning threshold {}). \
                 Consider splitting into related notes using parent:NOTE_ID tags.",
                size, NOTE_WARN_SIZE
            )
        };
        Ok(Some(warning))
    } else {
        Ok(None)
    }
}

/// Validates and sorts line ranges for reading or editing notes.
///
/// # Arguments
/// * `ranges` - Slice of (start_line, end_line) tuples where lines are 1-indexed
///
/// # Returns
/// * `Ok(Vec)` - Sorted ranges if valid (sorted by start line ascending)
/// * `Err` - If any ranges overlap
///
/// # Examples
/// ```
/// // Valid ranges: (1, 3) and (5, 7) -> no overlap
/// // Invalid ranges: (1, 3) and (2, 4) -> overlap on line 2-3
/// ```
fn validate_and_sort_ranges(ranges: &[(usize, usize)]) -> DbResult<Vec<(usize, usize)>> {
    if ranges.is_empty() {
        return Ok(vec![]);
    }

    // Sort ranges by start line (defensive programming - don't trust input order)
    let mut sorted: Vec<(usize, usize)> = ranges.to_vec();
    sorted.sort_by_key(|r| r.0);

    // Check for overlaps after sorting
    for i in 1..sorted.len() {
        let prev_end = sorted[i - 1].1;
        let curr_start = sorted[i].0;

        if curr_start <= prev_end {
            return Err(DbError::Validation {
                message: format!(
                    "Overlapping line ranges detected: ({}, {}) and ({}, {})",
                    sorted[i - 1].0,
                    sorted[i - 1].1,
                    sorted[i].0,
                    sorted[i].1
                ),
            });
        }
    }

    Ok(sorted)
}

impl<'a> NoteRepository for SqliteNoteRepository<'a> {
    async fn create(&self, note: &Note) -> DbResult<Note> {
        // Validate content size
        validate_note_size(&note.content)?;

        // Validate title is not empty
        if note.title.trim().is_empty() {
            return Err(DbError::Validation {
                message: "Note title must not be empty".to_string(),
            });
        }

        // Use provided ID if not empty, otherwise generate one
        let id = if note.id.is_empty() {
            generate_entity_id()
        } else {
            note.id.clone()
        };

        // Use provided timestamps or generate if None/empty
        let created_at = note
            .created_at
            .clone()
            .filter(|s| !s.is_empty()) // Treat empty string as None (backward compat)
            .unwrap_or_else(current_timestamp);
        let updated_at = note
            .updated_at
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(current_timestamp);

        let tags_json = serde_json::to_string(&note.tags).map_err(|e| DbError::Database {
            message: format!("Failed to serialize tags: {}", e),
        })?;

        // Begin transaction for atomicity
        let mut tx = self.pool.begin().await.map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        sqlx::query(
            r#"
            INSERT INTO note (id, title, content, tags, parent_id, idx, created_at, updated_at, status, archived_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(&id)
        .bind(&note.title)
        .bind(&note.content)
        .bind(tags_json)
        .bind(&note.parent_id)
        .bind(note.idx)
        .bind(&created_at)
        .bind(&updated_at)
        .bind(note.status.to_string())
        .bind(&note.archived_at)
        .execute(&mut *tx)
        .await
        .map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        // Insert repo relationships
        for repo_id in &note.repo_ids {
            sqlx::query("INSERT INTO note_repo (note_id, repo_id) VALUES (?, ?)")
                .bind(&id)
                .bind(repo_id)
                .execute(&mut *tx)
                .await
                .map_err(|e| DbError::Database {
                    message: e.to_string(),
                })?;
        }

        // Insert project relationships
        for project_id in &note.project_ids {
            sqlx::query("INSERT INTO project_note (project_id, note_id) VALUES (?, ?)")
                .bind(project_id)
                .bind(&id)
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

        Ok(Note {
            id,
            title: note.title.clone(),
            content: note.content.clone(),
            tags: note.tags.clone(),
            parent_id: note.parent_id.clone(),
            idx: note.idx,
            repo_ids: note.repo_ids.clone(),
            project_ids: note.project_ids.clone(),
            subnote_count: None, // Not computed for single note get
            status: note.status.clone(),
            created_at: Some(created_at),
            updated_at: Some(updated_at),
            archived_at: note.archived_at.clone(),
            deleted_at: None,
        })
    }

    async fn get(&self, id: &str) -> DbResult<Note> {
        let row = sqlx::query(
            "SELECT id, title, content, tags, parent_id, idx, created_at, updated_at, status, archived_at FROM note WHERE id = ? AND deleted_at IS NULL",
        )
        .bind(id)
        .fetch_optional(self.pool)
        .await
        .map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        if let Some(row) = row {
            let tags_json: String = row.get("tags");
            let tags: Vec<String> =
                serde_json::from_str(&tags_json).map_err(|e| DbError::Database {
                    message: format!("Failed to parse tags JSON: {}", e),
                })?;

            // Get repo relationships
            let repo_ids: Vec<String> =
                sqlx::query_scalar("SELECT repo_id FROM note_repo WHERE note_id = ?")
                    .bind(id)
                    .fetch_all(self.pool)
                    .await
                    .map_err(|e| DbError::Database {
                        message: e.to_string(),
                    })?;

            // Get project relationships
            let project_ids: Vec<String> =
                sqlx::query_scalar("SELECT project_id FROM project_note WHERE note_id = ?")
                    .bind(id)
                    .fetch_all(self.pool)
                    .await
                    .map_err(|e| DbError::Database {
                        message: e.to_string(),
                    })?;

            // Parse status
            let status_str: String = row.get("status");
            let status = NoteStatus::from_str(&status_str).map_err(|_| DbError::Database {
                message: format!("Invalid status: {}", status_str),
            })?;

            Ok(Note {
                id: row.get("id"),
                title: row.get("title"),
                content: row.get("content"),
                tags,
                parent_id: row.get("parent_id"),
                idx: row.get("idx"),
                repo_ids,
                project_ids,
                subnote_count: None, // Not computed for single note get
                status,
                created_at: row.get("created_at"),
                updated_at: row.get("updated_at"),
                archived_at: row.get("archived_at"),
                deleted_at: None,
            })
        } else {
            Err(DbError::NotFound {
                entity_type: "Note".to_string(),
                id: id.to_string(),
            })
        }
    }

    async fn list(&self, query: Option<&NoteQuery>) -> DbResult<ListResult<Note>> {
        let default_query = NoteQuery::default();
        let query = query.unwrap_or(&default_query);
        let allowed_fields = [
            "title",
            "status",
            "created_at",
            "updated_at",
            "last_activity_at",
            "idx",
        ];

        // Determine which JOINs are needed
        let needs_json_each = query.tags.as_ref().is_some_and(|t| !t.is_empty());
        let needs_project_join = query.project_id.is_some();

        // Build query conditionally based on what filters are needed
        let mut bind_values: Vec<String> = Vec::new();
        let mut where_conditions: Vec<String> = Vec::new();

        // Check if we need last_activity_at computed column for parent notes
        let needs_activity_column = query.note_type.as_deref() == Some("note");

        // Decide on table alias usage
        let (select_cols, from_clause, order_field_prefix) = if needs_json_each
            || needs_project_join
        {
            // Need aliases when doing JOINs
            let mut from = "FROM note n".to_string();

            if needs_project_join {
                from.push_str("\nINNER JOIN project_note pn ON n.id = pn.note_id");
                where_conditions.push("pn.project_id = ?".to_string());
                bind_values.push(query.project_id.as_ref().unwrap().clone());
            }

            if needs_json_each {
                from.push_str(", json_each(n.tags)");
                let tags = query.tags.as_ref().unwrap();
                let placeholders: Vec<&str> = tags.iter().map(|_| "?").collect();
                where_conditions.push(format!("json_each.value IN ({})", placeholders.join(", ")));
                bind_values.extend(tags.clone());
            }

            let select = if needs_activity_column {
                "DISTINCT n.id, n.title, n.content, n.tags, n.parent_id, n.idx, n.created_at, n.updated_at, n.status, n.archived_at, \
                 COALESCE((SELECT MAX(updated_at) FROM note WHERE parent_id = n.id AND deleted_at IS NULL), n.updated_at) AS last_activity_at, \
                 (SELECT COUNT(*) FROM note WHERE parent_id = n.id AND deleted_at IS NULL) AS subnote_count"
            } else {
                "DISTINCT n.id, n.title, n.content, n.tags, n.parent_id, n.idx, n.created_at, n.updated_at, n.status, n.archived_at"
            };

            (select, from, "n.")
        } else {
            // No joins, simple query
            let select = if needs_activity_column {
                // Explicitly reference outer table in subquery using table name
                "note.id, note.title, note.content, note.tags, note.parent_id, note.idx, note.created_at, note.updated_at, note.status, note.archived_at, \
                 COALESCE((SELECT MAX(updated_at) FROM note AS child WHERE child.parent_id = note.id AND child.deleted_at IS NULL), note.updated_at) AS last_activity_at, \
                 (SELECT COUNT(*) FROM note AS child WHERE child.parent_id = note.id AND child.deleted_at IS NULL) AS subnote_count"
            } else {
                "id, title, content, tags, parent_id, idx, created_at, updated_at, status, archived_at"
            };

            (
                select,
                "FROM note".to_string(),
                if needs_activity_column { "note." } else { "" },
            )
        };

        // Soft-deleted rows are tombstones and must never appear in results.
        where_conditions.push(format!("{}deleted_at IS NULL", order_field_prefix));

        // Filter by status (active / archived) when requested.
        if let Some(status) = &query.status {
            where_conditions.push(format!("{}status = ?", order_field_prefix));
            bind_values.push(status.clone());
        }

        // Add parent_id filter if specified (after we know the table prefix)
        if let Some(parent_id) = &query.parent_id {
            where_conditions.push(format!("{}parent_id = ?", order_field_prefix));
            bind_values.push(parent_id.clone());
        }

        // Filter by note type: "note" (parent_id IS NULL) or "subnote" (parent_id IS NOT NULL)
        if let Some(note_type) = &query.note_type {
            match note_type.as_str() {
                "note" => where_conditions.push(format!("{}parent_id IS NULL", order_field_prefix)),
                "subnote" => {
                    where_conditions.push(format!("{}parent_id IS NOT NULL", order_field_prefix))
                }
                _ => {} // Ignore invalid values
            }
        }

        // Build WHERE clause
        let where_clause = if !where_conditions.is_empty() {
            format!("WHERE {}", where_conditions.join(" AND "))
        } else {
            String::new()
        };

        // Build ORDER BY with proper prefixes
        // Special handling: when querying by parent_id, default to ordering by idx
        let order_clause = if query.parent_id.is_some() && query.page.sort_by.is_none() {
            // Default order for subnotes: idx ASC (lowest first), then updated_at DESC (latest first)
            format!(
                "ORDER BY {}idx ASC, {}updated_at DESC",
                order_field_prefix, order_field_prefix
            )
        } else if needs_activity_column && query.page.sort_by.is_none() {
            // Default order for parent notes: most recently active first
            "ORDER BY last_activity_at DESC".to_string()
        } else {
            let sort_field = query
                .page
                .sort_by
                .as_deref()
                .filter(|f| allowed_fields.contains(f))
                .unwrap_or("created_at");
            let sort_order = match query
                .page
                .sort_order
                .unwrap_or(context_core::SortOrder::Asc)
            {
                context_core::SortOrder::Asc => "ASC",
                context_core::SortOrder::Desc => "DESC",
            };

            // Handle last_activity_at sort field
            if sort_field == "last_activity_at" {
                format!("ORDER BY last_activity_at {}", sort_order)
            } else {
                format!(
                    "ORDER BY {}{} {}",
                    order_field_prefix, sort_field, sort_order
                )
            }
        };

        let limit_clause = build_limit_offset_clause(&query.page);

        // Build final SQL
        let sql = format!(
            "SELECT {} {} {} {} {}",
            select_cols, from_clause, where_clause, order_clause, limit_clause
        );

        let count_sql = if needs_json_each || needs_project_join {
            format!(
                "SELECT COUNT(DISTINCT n.id) {} {}",
                from_clause, where_clause
            )
        } else {
            format!("SELECT COUNT(*) FROM note {}", where_clause)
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

        let note_ids: Vec<String> = rows.iter().map(|row| row.get("id")).collect();

        // Batch-load project_ids and repo_ids for all fetched notes
        let (mut project_map, mut repo_map) = if note_ids.is_empty() {
            (HashMap::new(), HashMap::new())
        } else {
            let placeholders = note_ids.iter().map(|_| "?").collect::<Vec<_>>().join(", ");

            // Batch-load project_ids
            let project_sql = format!(
                "SELECT note_id, project_id FROM project_note WHERE note_id IN ({})",
                placeholders
            );
            let mut project_query =
                sqlx::query_as::<_, (String, String)>(sqlx::AssertSqlSafe(project_sql.as_str()));
            for id in &note_ids {
                project_query = project_query.bind(id);
            }
            let project_rows: Vec<(String, String)> = project_query
                .fetch_all(self.pool)
                .await
                .map_err(|e| DbError::Database {
                    message: e.to_string(),
                })?;

            let mut project_map: HashMap<String, Vec<String>> = HashMap::new();
            for (note_id, project_id) in project_rows {
                project_map.entry(note_id).or_default().push(project_id);
            }

            // Batch-load repo_ids
            let repo_sql = format!(
                "SELECT note_id, repo_id FROM note_repo WHERE note_id IN ({})",
                placeholders
            );
            let mut repo_query =
                sqlx::query_as::<_, (String, String)>(sqlx::AssertSqlSafe(repo_sql.as_str()));
            for id in &note_ids {
                repo_query = repo_query.bind(id);
            }
            let repo_rows: Vec<(String, String)> =
                repo_query
                    .fetch_all(self.pool)
                    .await
                    .map_err(|e| DbError::Database {
                        message: e.to_string(),
                    })?;

            let mut repo_map: HashMap<String, Vec<String>> = HashMap::new();
            for (note_id, repo_id) in repo_rows {
                repo_map.entry(note_id).or_default().push(repo_id);
            }

            (project_map, repo_map)
        };

        let items: Vec<Note> = rows
            .into_iter()
            .map(|row| {
                let id: String = row.get("id");
                let tags_json: String = row.get("tags");
                let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();

                // Try to get subnote_count if it exists in the result set
                let subnote_count = row.try_get::<i32, _>("subnote_count").ok();

                let status_str: String = row.get("status");
                let status = NoteStatus::from_str(&status_str).unwrap_or_default();

                Note {
                    id: id.clone(),
                    title: row.get("title"),
                    content: row.get("content"),
                    tags,
                    parent_id: row.get("parent_id"),
                    idx: row.get("idx"),
                    repo_ids: repo_map.remove(&id).unwrap_or_default(),
                    project_ids: project_map.remove(&id).unwrap_or_default(),
                    subnote_count,
                    status,
                    created_at: row.get("created_at"),
                    updated_at: row.get("updated_at"),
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

    async fn list_metadata_only(&self, query: Option<&NoteQuery>) -> DbResult<ListResult<Note>> {
        let default_query = NoteQuery::default();
        let query = query.unwrap_or(&default_query);
        let allowed_fields = [
            "title",
            "status",
            "created_at",
            "updated_at",
            "last_activity_at",
            "idx",
        ];

        // Check if we need last_activity_at computed column for parent notes
        let needs_activity_column = query.note_type.as_deref() == Some("note");

        // Tag filtering requires json_each join
        let needs_json_each = query.tags.as_ref().is_some_and(|t| !t.is_empty());
        let needs_project_join = query.project_id.is_some();
        let mut bind_values: Vec<String> = Vec::new();
        let mut where_conditions: Vec<String> = Vec::new();

        // Determine table prefix based on whether we need JOINs
        let order_field_prefix = if needs_json_each || needs_project_join {
            "n."
        } else if needs_activity_column {
            "note."
        } else {
            ""
        };

        // Build FROM clause and inject project/tag join conditions
        let from_clause = if needs_json_each || needs_project_join {
            let mut from = "FROM note n".to_string();
            if needs_project_join {
                from.push_str("\nINNER JOIN project_note pn ON n.id = pn.note_id");
                where_conditions.push("pn.project_id = ?".to_string());
                bind_values.push(query.project_id.as_ref().unwrap().clone());
            }
            if needs_json_each {
                from.push_str(", json_each(n.tags)");
                let tags = query.tags.as_ref().unwrap();
                let placeholders: Vec<&str> = tags.iter().map(|_| "?").collect();
                where_conditions.push(format!("json_each.value IN ({})", placeholders.join(", ")));
                bind_values.extend(tags.clone());
            }
            from
        } else {
            "FROM note".to_string()
        };

        // Soft-deleted rows are tombstones and must never appear in results.
        where_conditions.push(format!("{}deleted_at IS NULL", order_field_prefix));

        // Filter by status (active / archived) when requested.
        if let Some(status) = &query.status {
            where_conditions.push(format!("{}status = ?", order_field_prefix));
            bind_values.push(status.clone());
        }

        // Add parent_id filter if specified
        if let Some(parent_id) = &query.parent_id {
            where_conditions.push(format!("{}parent_id = ?", order_field_prefix));
            bind_values.push(parent_id.clone());
        }

        // Filter by note type: "note" (parent_id IS NULL) or "subnote" (parent_id IS NOT NULL)
        if let Some(note_type) = &query.note_type {
            match note_type.as_str() {
                "note" => where_conditions.push(format!("{}parent_id IS NULL", order_field_prefix)),
                "subnote" => {
                    where_conditions.push(format!("{}parent_id IS NOT NULL", order_field_prefix))
                }
                _ => {} // Ignore invalid values
            }
        }

        let where_clause = if !where_conditions.is_empty() {
            format!("WHERE {}", where_conditions.join(" AND "))
        } else {
            String::new()
        };

        // Build ORDER BY - special handling for different query types
        let order_clause = if query.parent_id.is_some() && query.page.sort_by.is_none() {
            // Default order for subnotes: idx ASC (lowest first), then updated_at DESC (latest first)
            format!(
                "ORDER BY {}idx ASC, {}updated_at DESC",
                order_field_prefix, order_field_prefix
            )
        } else if needs_activity_column && query.page.sort_by.is_none() {
            // Default order for parent notes: most recently active first
            "ORDER BY last_activity_at DESC".to_string()
        } else {
            let sort_field = query
                .page
                .sort_by
                .as_deref()
                .filter(|f| allowed_fields.contains(f))
                .unwrap_or("created_at");
            let sort_order = match query
                .page
                .sort_order
                .unwrap_or(context_core::SortOrder::Asc)
            {
                context_core::SortOrder::Asc => "ASC",
                context_core::SortOrder::Desc => "DESC",
            };

            // Handle last_activity_at sort field
            if sort_field == "last_activity_at" {
                format!("ORDER BY last_activity_at {}", sort_order)
            } else {
                format!(
                    "ORDER BY {}{} {}",
                    order_field_prefix, sort_field, sort_order
                )
            }
        };

        let limit_clause = build_limit_offset_clause(&query.page);

        let (sql, count_sql) = if needs_json_each || needs_project_join {
            let select_cols = if needs_activity_column {
                "DISTINCT n.id, n.title, n.tags, n.parent_id, n.idx, n.created_at, n.updated_at, n.status, n.archived_at, \
                 (SELECT COUNT(*) FROM note WHERE parent_id = n.id AND deleted_at IS NULL) AS subnote_count, \
                 COALESCE((SELECT MAX(updated_at) FROM note WHERE parent_id = n.id AND deleted_at IS NULL), n.updated_at) AS last_activity_at"
            } else {
                "DISTINCT n.id, n.title, n.tags, n.parent_id, n.idx, n.created_at, n.updated_at, n.status, n.archived_at"
            };

            (
                format!(
                    "SELECT {} {} {} {} {}",
                    select_cols, from_clause, where_clause, order_clause, limit_clause
                ),
                format!(
                    "SELECT COUNT(DISTINCT n.id) {} {}",
                    from_clause, where_clause
                ),
            )
        } else if needs_activity_column {
            (
                format!(
                    "SELECT note.id, note.title, note.tags, note.parent_id, note.idx, note.created_at, note.updated_at, note.status, note.archived_at, \
                     (SELECT COUNT(*) FROM note AS child WHERE child.parent_id = note.id AND child.deleted_at IS NULL) AS subnote_count, \
                     COALESCE((SELECT MAX(updated_at) FROM note AS child WHERE child.parent_id = note.id AND child.deleted_at IS NULL), note.updated_at) AS last_activity_at
                     FROM note {} {} {}",
                    where_clause, order_clause, limit_clause
                ),
                format!("SELECT COUNT(*) FROM note {}", where_clause),
            )
        } else {
            (
                format!(
                    "SELECT id, title, tags, parent_id, idx, created_at, updated_at, status, archived_at
                     FROM note {} {} {}",
                    where_clause, order_clause, limit_clause
                ),
                format!("SELECT COUNT(*) FROM note {}", where_clause),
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

        let note_ids: Vec<String> = rows.iter().map(|row| row.get("id")).collect();

        // Batch-load project_ids and repo_ids for all fetched notes
        let (mut project_map, mut repo_map) = if note_ids.is_empty() {
            (HashMap::new(), HashMap::new())
        } else {
            let placeholders = note_ids.iter().map(|_| "?").collect::<Vec<_>>().join(", ");

            // Batch-load project_ids
            let project_sql = format!(
                "SELECT note_id, project_id FROM project_note WHERE note_id IN ({})",
                placeholders
            );
            let mut project_query =
                sqlx::query_as::<_, (String, String)>(sqlx::AssertSqlSafe(project_sql.as_str()));
            for id in &note_ids {
                project_query = project_query.bind(id);
            }
            let project_rows: Vec<(String, String)> = project_query
                .fetch_all(self.pool)
                .await
                .map_err(|e| DbError::Database {
                    message: e.to_string(),
                })?;

            let mut project_map: HashMap<String, Vec<String>> = HashMap::new();
            for (note_id, project_id) in project_rows {
                project_map.entry(note_id).or_default().push(project_id);
            }

            // Batch-load repo_ids
            let repo_sql = format!(
                "SELECT note_id, repo_id FROM note_repo WHERE note_id IN ({})",
                placeholders
            );
            let mut repo_query =
                sqlx::query_as::<_, (String, String)>(sqlx::AssertSqlSafe(repo_sql.as_str()));
            for id in &note_ids {
                repo_query = repo_query.bind(id);
            }
            let repo_rows: Vec<(String, String)> =
                repo_query
                    .fetch_all(self.pool)
                    .await
                    .map_err(|e| DbError::Database {
                        message: e.to_string(),
                    })?;

            let mut repo_map: HashMap<String, Vec<String>> = HashMap::new();
            for (note_id, repo_id) in repo_rows {
                repo_map.entry(note_id).or_default().push(repo_id);
            }

            (project_map, repo_map)
        };

        let items: Vec<Note> = rows
            .into_iter()
            .map(|row| {
                let id: String = row.get("id");
                let tags_json: String = row.get("tags");
                let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();

                // Try to get subnote_count if it exists in the result set
                let subnote_count = row.try_get::<i32, _>("subnote_count").ok();

                let status_str: String = row.get("status");
                let status = NoteStatus::from_str(&status_str).unwrap_or_default();

                Note {
                    id: id.clone(),
                    title: row.get("title"),
                    content: String::new(), // metadata_only doesn't include content
                    tags,
                    parent_id: row.get("parent_id"),
                    idx: row.get("idx"),
                    repo_ids: repo_map.remove(&id).unwrap_or_default(),
                    project_ids: project_map.remove(&id).unwrap_or_default(),
                    subnote_count,
                    status,
                    created_at: row.get("created_at"),
                    updated_at: row.get("updated_at"),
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

    async fn count(&self) -> DbResult<usize> {
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM note WHERE deleted_at IS NULL")
            .fetch_one(self.pool)
            .await
            .map_err(|e| DbError::Database {
                message: e.to_string(),
            })?;
        Ok(count as usize)
    }

    async fn count_deleted(&self) -> DbResult<usize> {
        let count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM note WHERE deleted_at IS NOT NULL")
                .fetch_one(self.pool)
                .await
                .map_err(|e| DbError::Database {
                    message: e.to_string(),
                })?;
        Ok(count as usize)
    }

    async fn update(&self, note: &Note) -> DbResult<()> {
        // Validate content size
        validate_note_size(&note.content)?;

        // Validate title is not empty
        if note.title.trim().is_empty() {
            return Err(DbError::Validation {
                message: "Note title must not be empty".to_string(),
            });
        }

        // Fetch current to detect status transitions
        let current = self.get(&note.id).await?;

        let mut note = note.clone();

        // Auto-manage archived_at based on status transitions. An explicit
        // archived_at from the caller wins; an omitted one keeps the stored
        // value, so repeating an archive is idempotent.
        if current.status == NoteStatus::Active
            && note.status == NoteStatus::Archived
            && note.archived_at.is_none()
        {
            note.archived_at = Some(current_timestamp());
        } else if current.status == NoteStatus::Archived && note.status == NoteStatus::Active {
            note.archived_at = None;
        } else if note.status == NoteStatus::Archived && note.archived_at.is_none() {
            note.archived_at = current.archived_at.clone();
        }

        // Use transaction for atomicity
        let mut tx = self.pool.begin().await.map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        let tags_json = serde_json::to_string(&note.tags).map_err(|e| DbError::Database {
            message: format!("Failed to serialize tags: {}", e),
        })?;

        // Use provided timestamp or generate if None/empty
        let updated_at = note.updated_at.clone().unwrap_or_else(current_timestamp);

        let result = sqlx::query(
            r#"
            UPDATE note
            SET title = ?, content = ?, tags = ?, parent_id = ?, idx = ?, updated_at = ?, status = ?, archived_at = ?
            WHERE id = ?
            "#,
        )
        .bind(&note.title)
        .bind(&note.content)
        .bind(tags_json)
        .bind(&note.parent_id)
        .bind(note.idx)
        .bind(&updated_at)
        .bind(note.status.to_string())
        .bind(&note.archived_at)
        .bind(&note.id)
        .execute(&mut *tx)
        .await
        .map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        if result.rows_affected() == 0 {
            return Err(DbError::NotFound {
                entity_type: "Note".to_string(),
                id: note.id.clone(),
            });
        }

        // Sync repo relationships (delete old, insert new)
        sqlx::query("DELETE FROM note_repo WHERE note_id = ?")
            .bind(&note.id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DbError::Database {
                message: e.to_string(),
            })?;

        for repo_id in &note.repo_ids {
            sqlx::query("INSERT INTO note_repo (note_id, repo_id) VALUES (?, ?)")
                .bind(&note.id)
                .bind(repo_id)
                .execute(&mut *tx)
                .await
                .map_err(|e| DbError::Database {
                    message: e.to_string(),
                })?;
        }

        // Sync project relationships (delete old, insert new)
        sqlx::query("DELETE FROM project_note WHERE note_id = ?")
            .bind(&note.id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DbError::Database {
                message: e.to_string(),
            })?;

        for project_id in &note.project_ids {
            sqlx::query("INSERT INTO project_note (project_id, note_id) VALUES (?, ?)")
                .bind(project_id)
                .bind(&note.id)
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

        let deleted = soft_delete_row(&mut tx, "note", "Note", id, true).await?;

        if !deleted {
            tx.commit().await.map_err(|e| DbError::Database {
                message: e.to_string(),
            })?;
            return Ok(());
        }

        // Hard-delete M:N relationship rows for the note.
        sqlx::query("DELETE FROM project_note WHERE note_id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DbError::Database {
                message: e.to_string(),
            })?;

        sqlx::query("DELETE FROM note_repo WHERE note_id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DbError::Database {
                message: e.to_string(),
            })?;

        // Orphan child notes so they survive the parent tombstone.
        sqlx::query("UPDATE note SET parent_id = NULL WHERE parent_id = ?")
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

        restore_row(&mut tx, "note", "Note", id, true).await?;

        tx.commit().await.map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        Ok(())
    }

    async fn purge_deleted(&self, before: &str) -> DbResult<()> {
        let mut tx = self.pool.begin().await.map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        // Project links for the purged notes.
        sqlx::query(
            "DELETE FROM project_note
             WHERE note_id IN (
                 SELECT id FROM note WHERE deleted_at IS NOT NULL AND deleted_at < ?
             )",
        )
        .bind(before)
        .execute(&mut *tx)
        .await
        .map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        // Repo links for the purged notes.
        sqlx::query(
            "DELETE FROM note_repo
             WHERE note_id IN (
                 SELECT id FROM note WHERE deleted_at IS NOT NULL AND deleted_at < ?
             )",
        )
        .bind(before)
        .execute(&mut *tx)
        .await
        .map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

        sqlx::query("DELETE FROM note WHERE deleted_at IS NOT NULL AND deleted_at < ?")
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

    async fn search(
        &self,
        search_term: &str,
        query: Option<&NoteQuery>,
    ) -> DbResult<ListResult<Note>> {
        let default_query = NoteQuery::default();
        let query = query.unwrap_or(&default_query);
        let allowed_fields = [
            "title",
            "created_at",
            "updated_at",
            "last_activity_at",
            "archived_at",
        ];

        // Determine which JOINs are needed
        let needs_json_each = query.tags.as_ref().is_some_and(|t| !t.is_empty());
        let needs_project_join = query.project_id.is_some();

        // Check if we need last_activity_at computed column for parent notes
        let needs_activity_column = query.note_type.as_deref() == Some("note");

        // Sanitize FTS5 search query to prevent syntax errors
        // FTS5 has strict bareword requirements - only allows: A-Z, a-z, 0-9, _, non-ASCII
        // Strategy: Strip dangerous chars, balance quotes, preserve Boolean ops, add prefix matching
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
        let mut where_conditions: Vec<String> = Vec::new();

        // Use FTS5 for search - join note_fts to note table
        let (select_cols, from_clause, order_field_prefix) = if needs_json_each
            || needs_project_join
        {
            // Need aliases when doing JOINs
            let mut from =
                "FROM note n INNER JOIN note_fts ON n.rowid = note_fts.rowid".to_string();

            if needs_project_join {
                from.push_str("\nINNER JOIN project_note pn ON n.id = pn.note_id");
                where_conditions.push("pn.project_id = ?".to_string());
                bind_values.push(query.project_id.as_ref().unwrap().clone());
            }

            if needs_json_each {
                from.push_str(", json_each(n.tags)");
                let tags = query.tags.as_ref().unwrap();
                let placeholders: Vec<&str> = tags.iter().map(|_| "?").collect();
                where_conditions.push(format!("json_each.value IN ({})", placeholders.join(", ")));
                bind_values.extend(tags.clone());
            }

            let select = if needs_activity_column {
                "DISTINCT n.id, n.title, n.content, n.tags, n.parent_id, n.idx, n.created_at, n.updated_at, n.status, n.archived_at, \
                 COALESCE((SELECT MAX(updated_at) FROM note WHERE parent_id = n.id AND deleted_at IS NULL), n.updated_at) AS last_activity_at"
            } else {
                "DISTINCT n.id, n.title, n.content, n.tags, n.parent_id, n.idx, n.created_at, n.updated_at, n.status, n.archived_at"
            };

            (select, from, "n.")
        } else {
            // No filters, simple FTS5 join - use explicit table prefix
            let select = if needs_activity_column {
                "note.id, note.title, note.content, note.tags, note.parent_id, note.idx, note.created_at, note.updated_at, note.status, note.archived_at, \
                 COALESCE((SELECT MAX(updated_at) FROM note AS child WHERE child.parent_id = note.id AND child.deleted_at IS NULL), note.updated_at) AS last_activity_at"
            } else {
                "note.id, note.title, note.content, note.tags, note.parent_id, note.idx, note.created_at, note.updated_at, note.status, note.archived_at"
            };

            (
                select,
                "FROM note INNER JOIN note_fts ON note.rowid = note_fts.rowid".to_string(),
                "note.",
            )
        };

        // Soft-deleted rows are tombstones and must never appear in results.
        where_conditions.push(format!("{}deleted_at IS NULL", order_field_prefix));

        // Filter by status (active / archived) when requested.
        if let Some(status) = &query.status {
            where_conditions.push(format!("{}status = ?", order_field_prefix));
            bind_values.push(status.clone());
        }

        // Add parent_id filter if specified (after we know the table prefix)
        if let Some(parent_id) = &query.parent_id {
            where_conditions.push(format!("{}parent_id = ?", order_field_prefix));
            bind_values.push(parent_id.clone());
        }

        // Filter by note type: "note" (parent_id IS NULL) or "subnote" (parent_id IS NOT NULL)
        if let Some(note_type) = &query.note_type {
            match note_type.as_str() {
                "note" => where_conditions.push(format!("{}parent_id IS NULL", order_field_prefix)),
                "subnote" => {
                    where_conditions.push(format!("{}parent_id IS NOT NULL", order_field_prefix))
                }
                _ => {} // Ignore invalid values
            }
        }

        // FTS5 MATCH condition - searches across title, content, and tags
        where_conditions.insert(0, "note_fts MATCH ?".to_string());
        let where_clause = format!("WHERE {}", where_conditions.join(" AND "));

        // Build ORDER BY with proper prefixes
        let order_clause = if needs_activity_column && query.page.sort_by.is_none() {
            // Default order for parent notes: most recently active first
            "ORDER BY last_activity_at DESC".to_string()
        } else {
            let sort_field = query
                .page
                .sort_by
                .as_deref()
                .filter(|f| allowed_fields.contains(f))
                .unwrap_or("created_at");
            let sort_order = match query
                .page
                .sort_order
                .unwrap_or(context_core::SortOrder::Asc)
            {
                context_core::SortOrder::Asc => "ASC",
                context_core::SortOrder::Desc => "DESC",
            };

            // Handle last_activity_at sort field
            if sort_field == "last_activity_at" {
                format!("ORDER BY last_activity_at {}", sort_order)
            } else {
                format!(
                    "ORDER BY {}{} {}",
                    order_field_prefix, sort_field, sort_order
                )
            }
        };

        let limit_clause = build_limit_offset_clause(&query.page);

        // Build final SQL
        let sql = format!(
            "SELECT {} {} {} {} {}",
            select_cols, from_clause, where_clause, order_clause, limit_clause
        );

        let count_sql = if needs_json_each || needs_project_join {
            format!(
                "SELECT COUNT(DISTINCT n.id) {} {}",
                from_clause, where_clause
            )
        } else {
            format!("SELECT COUNT(*) {} {}", from_clause, where_clause)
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

        let note_ids: Vec<String> = rows.iter().map(|row| row.get("id")).collect();

        // Batch-load project_ids and repo_ids for all fetched notes
        let (mut project_map, mut repo_map) = if note_ids.is_empty() {
            (HashMap::new(), HashMap::new())
        } else {
            let placeholders = note_ids.iter().map(|_| "?").collect::<Vec<_>>().join(", ");

            // Batch-load project_ids
            let project_sql = format!(
                "SELECT note_id, project_id FROM project_note WHERE note_id IN ({})",
                placeholders
            );
            let mut project_query =
                sqlx::query_as::<_, (String, String)>(sqlx::AssertSqlSafe(project_sql.as_str()));
            for id in &note_ids {
                project_query = project_query.bind(id);
            }
            let project_rows: Vec<(String, String)> = project_query
                .fetch_all(self.pool)
                .await
                .map_err(|e| DbError::Database {
                    message: e.to_string(),
                })?;

            let mut project_map: HashMap<String, Vec<String>> = HashMap::new();
            for (note_id, project_id) in project_rows {
                project_map.entry(note_id).or_default().push(project_id);
            }

            // Batch-load repo_ids
            let repo_sql = format!(
                "SELECT note_id, repo_id FROM note_repo WHERE note_id IN ({})",
                placeholders
            );
            let mut repo_query =
                sqlx::query_as::<_, (String, String)>(sqlx::AssertSqlSafe(repo_sql.as_str()));
            for id in &note_ids {
                repo_query = repo_query.bind(id);
            }
            let repo_rows: Vec<(String, String)> =
                repo_query
                    .fetch_all(self.pool)
                    .await
                    .map_err(|e| DbError::Database {
                        message: e.to_string(),
                    })?;

            let mut repo_map: HashMap<String, Vec<String>> = HashMap::new();
            for (note_id, repo_id) in repo_rows {
                repo_map.entry(note_id).or_default().push(repo_id);
            }

            (project_map, repo_map)
        };

        let items: Vec<Note> = rows
            .into_iter()
            .map(|row| {
                let id: String = row.get("id");
                let tags_json: String = row.get("tags");
                let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();

                // Try to get subnote_count if it exists in the result set
                let subnote_count = row.try_get::<i32, _>("subnote_count").ok();

                let status_str: String = row.get("status");
                let status = NoteStatus::from_str(&status_str).unwrap_or_default();

                Note {
                    id: id.clone(),
                    title: row.get("title"),
                    content: row.get("content"),
                    tags,
                    parent_id: row.get("parent_id"),
                    idx: row.get("idx"),
                    repo_ids: repo_map.remove(&id).unwrap_or_default(),
                    project_ids: project_map.remove(&id).unwrap_or_default(),
                    subnote_count,
                    status,
                    created_at: row.get("created_at"),
                    updated_at: row.get("updated_at"),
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

    async fn get_line_ranges(&self, id: &str, ranges: &[(usize, usize)]) -> DbResult<Vec<String>> {
        // Validate and sort ranges
        let sorted_ranges = validate_and_sort_ranges(ranges)?;

        // Get the note content
        let note = self.get(id).await?;
        let lines: Vec<&str> = note.content.lines().collect();

        // Extract each range
        let mut result = Vec::new();
        for (start, end) in sorted_ranges {
            // Validate range bounds (1-indexed)
            if start < 1 {
                return Err(DbError::Validation {
                    message: format!("Line numbers must be >= 1, got start={}", start),
                });
            }
            if end < start {
                return Err(DbError::Validation {
                    message: format!("End line ({}) must be >= start line ({})", end, start),
                });
            }
            if end > lines.len() {
                return Err(DbError::Validation {
                    message: format!(
                        "Line range ({}, {}) exceeds note length ({})",
                        start,
                        end,
                        lines.len()
                    ),
                });
            }

            // Extract lines (convert from 1-indexed to 0-indexed)
            let range_lines = &lines[(start - 1)..end];
            result.push(range_lines.join("\n"));
        }

        Ok(result)
    }

    async fn apply_line_patches(
        &self,
        id: &str,
        patches: &[((usize, usize), String)],
    ) -> DbResult<()> {
        // Extract ranges for validation (defensive programming)
        let ranges: Vec<(usize, usize)> = patches.iter().map(|(range, _)| *range).collect();

        // Validate and sort ranges ascending (will check for overlaps)
        let sorted_ranges = validate_and_sort_ranges(&ranges)?;

        // Get the note content
        let note = self.get(id).await?;
        let mut lines: Vec<String> = note.content.lines().map(|s| s.to_string()).collect();

        // Create sorted patches vector matching the sorted ranges
        // This ensures patches match their validated ranges
        let mut sorted_patches: Vec<((usize, usize), String)> = Vec::new();
        for sorted_range in &sorted_ranges {
            // Find the corresponding patch for this range
            if let Some(patch) = patches.iter().find(|(r, _)| r == sorted_range) {
                sorted_patches.push(patch.clone());
            }
        }

        // CRITICAL: Apply patches in REVERSE order (bottom to top)
        // This maintains accurate line numbers throughout the process
        // Example: Patching lines 2-3 and 7-8:
        //   1. Apply 7-8 first (doesn't affect lines 1-6)
        //   2. Then apply 2-3 (line 2 is still at position 2)
        for ((start, end), replacement) in sorted_patches.iter().rev() {
            let start = *start;
            let end = *end;

            // Validate range bounds
            if start < 1 {
                return Err(DbError::Validation {
                    message: format!("Line numbers must be >= 1, got start={}", start),
                });
            }
            if end < start {
                return Err(DbError::Validation {
                    message: format!("End line ({}) must be >= start line ({})", end, start),
                });
            }
            if end > lines.len() {
                return Err(DbError::Validation {
                    message: format!(
                        "Line range ({}, {}) exceeds note length ({})",
                        start,
                        end,
                        lines.len()
                    ),
                });
            }

            // Replace the line range (convert from 1-indexed to 0-indexed)
            lines.splice((start - 1)..end, vec![replacement.clone()]);
        }

        // Update the note with the new content
        let mut updated_note = note;
        updated_note.content = lines.join("\n");
        self.update(&updated_note).await?;

        Ok(())
    }
}
