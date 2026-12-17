use std::str::FromStr;

use sqlx::{Row, SqlitePool};

use context_core::{DbError, DbResult, TASK_DESCRIPTION_MAX, Task, TaskStatus};

pub(super) fn validate_task(task: &Task) -> DbResult<()> {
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
pub(super) async fn check_parent_depth(pool: &SqlitePool, parent_id: &str) -> DbResult<()> {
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

/// Convert a database row to a Task model.
pub(super) fn row_to_task(row: &sqlx::sqlite::SqliteRow) -> Task {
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
