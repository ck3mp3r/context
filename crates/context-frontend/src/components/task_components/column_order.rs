//! The order a kanban column serves its rows in, and the in-place upsert that keeps it.

use std::cmp::Reverse;

use crate::models::Task;

/// The order one kanban column serves its rows in: the sort its own list query asks for.
///
/// A card an event carries lands where that query would put it, so the column reads the same whether
/// the row arrived from a page or from a message. The key is the row's own field; the server also
/// folds a parent's newest subtask into the `updated_at` sorts, which one card cannot see.
#[derive(Clone, Copy)]
pub(super) enum ColumnOrder {
    /// `priority` ascending, then the id.
    PriorityAsc,
    /// `updated_at` descending, then the id.
    UpdatedAtDesc,
}

impl ColumnOrder {
    /// The order the column of one status serves.
    pub(super) fn of(status: &str) -> Self {
        match status {
            "backlog" | "todo" => Self::PriorityAsc,
            _ => Self::UpdatedAtDesc,
        }
    }

    /// Whether `task` sorts before `other` in this order.
    fn sorts_before(self, task: &Task, other: &Task) -> bool {
        match self {
            Self::PriorityAsc => priority_key(task) < priority_key(other),
            Self::UpdatedAtDesc => updated_key(task) < updated_key(other),
        }
    }
}

/// `priority` ascending with the id breaking a tie, and a row that carries no priority ahead of the
/// rows that carry one: SQLite sorts a NULL value first in an ascending order.
fn priority_key(task: &Task) -> (u8, i32, &str) {
    match task.priority {
        Some(priority) => (1, priority, task.id.as_str()),
        None => (0, 0, task.id.as_str()),
    }
}

/// `updated_at` descending with the id breaking a tie, and a row that carries no timestamp last.
fn updated_key(task: &Task) -> (Reverse<&str>, &str) {
    (
        Reverse(task.updated_at.as_deref().unwrap_or_default()),
        task.id.as_str(),
    )
}

/// Puts `task` where the column's order holds it, in place of the row it replaces.
pub(super) fn upsert_sorted(order: ColumnOrder, rows: &mut Vec<Task>, task: Task) {
    rows.retain(|row| row.id != task.id);
    let at = rows
        .iter()
        .position(|row| order.sorts_before(&task, row))
        .unwrap_or(rows.len());
    rows.insert(at, task);
}
