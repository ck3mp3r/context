//! Pins the order a kanban column keeps when an event hands it one card.
//!
//! The wasm crate cannot host-link its own test harness, so the modules are included by path and
//! compiled into this binary: no wasm, no browser, and no rendering.

#![allow(dead_code)]

#[path = "../src/components/task_components/column_order.rs"]
mod column_order;
#[path = "../src/models/mod.rs"]
mod models;

use column_order::{ColumnOrder, upsert_sorted};
use models::Task;

fn task(id: &str, priority: Option<i32>, updated_at: &str) -> Task {
    Task {
        id: id.to_string(),
        list_id: "list0001".to_string(),
        parent_id: None,
        title: format!("Task {id}"),
        description: None,
        status: "backlog".to_string(),
        priority,
        tags: Vec::new(),
        external_refs: Vec::new(),
        created_at: None,
        updated_at: Some(updated_at.to_string()),
    }
}

fn ids(rows: &[Task]) -> Vec<&str> {
    rows.iter().map(|row| row.id.as_str()).collect()
}

#[test]
fn priority_order_places_a_promoted_row_first() {
    let mut rows = vec![
        task("aaa00001", Some(3), "2026-01-01 00:00:00"),
        task("aaa00002", Some(3), "2026-01-01 00:00:00"),
        task("aaa00003", Some(3), "2026-01-01 00:00:00"),
    ];

    upsert_sorted(
        ColumnOrder::PriorityAsc,
        &mut rows,
        task("aaa00002", Some(1), "2026-01-01 00:00:00"),
    );

    assert_eq!(
        ids(&rows),
        vec!["aaa00002", "aaa00001", "aaa00003"],
        "the promoted row replaces the row it names, and lands at its sorted place"
    );
}

#[test]
fn priority_order_breaks_a_tie_by_id_and_puts_a_missing_priority_first() {
    let mut rows = vec![
        task("aaa00001", Some(2), "2026-01-01 00:00:00"),
        task("aaa00003", Some(2), "2026-01-01 00:00:00"),
    ];

    upsert_sorted(
        ColumnOrder::PriorityAsc,
        &mut rows,
        task("aaa00002", Some(2), "2026-01-01 00:00:00"),
    );
    upsert_sorted(
        ColumnOrder::PriorityAsc,
        &mut rows,
        task("aaa00004", None, "2026-01-01 00:00:00"),
    );

    assert_eq!(
        ids(&rows),
        vec!["aaa00004", "aaa00001", "aaa00002", "aaa00003"],
        "a row that carries no priority sorts first, as SQLite orders a NULL column, and the id \
         breaks the tie between equals"
    );
}

#[test]
fn activity_order_places_a_newer_row_first_and_removes_a_row_of_another_column() {
    let mut rows = vec![
        task("aaa00001", Some(3), "2026-01-01 00:05:00"),
        task("aaa00002", Some(3), "2026-01-01 00:03:00"),
    ];

    upsert_sorted(
        ColumnOrder::UpdatedAtDesc,
        &mut rows,
        task("aaa00003", Some(3), "2026-01-01 00:09:00"),
    );

    assert_eq!(
        ids(&rows),
        vec!["aaa00003", "aaa00001", "aaa00002"],
        "the newest row leads the `updated_at` descending order"
    );

    upsert_sorted(
        ColumnOrder::UpdatedAtDesc,
        &mut rows,
        task("aaa00001", Some(3), "2026-01-01 00:01:00"),
    );

    assert_eq!(
        ids(&rows),
        vec!["aaa00003", "aaa00002", "aaa00001"],
        "an edited row moves to the place its new key holds, and no row is added"
    );
}
