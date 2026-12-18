//! The keyset a list page is addressed by: the row keys, the cursor wire, and the column builders.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Deserialize;

use crate::fixture::{PAGED_COLUMN_PRIORITY, PAGED_COLUMN_ROWS, TASK_LIST_ID, WINDOW_COLUMN_ROWS};

/// One row a list query serves, with the keyset a cursor names it by.
pub(crate) struct ServedRow {
    id: String,
    key: CursorKey,
    record: String,
}

/// The sort key a cursor carries: the request's own sort decides which mode names it.
pub(crate) enum CursorKey {
    /// `updated_at` descending, where the key is the row's timestamp.
    UpdatedAt(String),
    /// `priority` ascending, where the key is the row's priority.
    Priority(u8),
}

impl ServedRow {
    /// The cursor naming this row: base64url, no padding, of the wire object context-db encodes.
    pub(crate) fn cursor(&self) -> String {
        let (mode, key) = match &self.key {
            CursorKey::UpdatedAt(stamp) => ("u", format!("\"{stamp}\"")),
            CursorKey::Priority(priority) => ("p", priority.to_string()),
        };
        let wire = format!("{{\"m\":\"{mode}\",\"k\":{key},\"id\":\"{}\"}}", self.id);
        URL_SAFE_NO_PAD.encode(wire)
    }
}

/// The part of a cursor's wire object the stub reads back: the row the request anchors at.
#[derive(Deserialize)]
pub(crate) struct CursorWire {
    id: String,
}

/// The id a cursor names, when the stub reads one it can decode.
pub(crate) fn cursor_id(cursor: &str) -> Option<String> {
    let bytes = URL_SAFE_NO_PAD.decode(cursor).ok()?;
    let wire: CursorWire = serde_json::from_slice(&bytes).ok()?;
    Some(wire.id)
}

/// The page one list request answers, in the shape `Paginated<Task>` deserializes.
///
/// A request that carries no cursor reads the rows its `offset` and `limit` name, which is the shape
/// every non-kanban caller reads. A `before_cursor` request reads from the top of the order through
/// the row it anchors at, and an `after_cursor` request reads the rows after that one, up to its
/// `limit`. A page names the cursor of its last row, so the next page continues where this one
/// stopped, and a page that carries no row names none.
pub(crate) fn served_page(
    rows: &[ServedRow],
    offset: usize,
    limit: usize,
    before_cursor: Option<&str>,
    after_cursor: Option<&str>,
) -> String {
    let anchor = |cursor: &str| {
        let id = cursor_id(cursor)?;
        rows.iter().position(|row| row.id == id)
    };
    let (start, end) = match (before_cursor, after_cursor) {
        (Some(cursor), _) => (0, anchor(cursor).map_or(0, |index| index + 1)),
        (None, Some(cursor)) => {
            let start = anchor(cursor).map_or(rows.len(), |index| index + 1);
            (start, (start + limit).min(rows.len()))
        }
        (None, None) => {
            let start = offset.min(rows.len());
            (start, (start + limit).min(rows.len()))
        }
    };
    let served = &rows[start..end];
    let items: Vec<&str> = served.iter().map(|row| row.record.as_str()).collect();
    let cursor = match served.last() {
        Some(row) => format!("\"{}\"", row.cursor()),
        None => "null".to_string(),
    };
    format!(
        "{{\"items\":[{}],\"total\":{},\"limit\":{limit},\"offset\":{offset},\"cursor\":{cursor}}}",
        items.join(","),
        rows.len()
    )
}

/// The rows the paged column's list query reports, in the order it serves them.
///
/// The page total is the count the column's loaded pages can reach. The stats record counts two
/// rows more, which is how the two totals come apart for a status whose subtasks render inside a
/// parent card.
pub(crate) fn paged_column_rows() -> Vec<ServedRow> {
    (0..PAGED_COLUMN_ROWS)
        .map(|index| ServedRow {
            id: paged_task_id(index),
            key: CursorKey::Priority(PAGED_COLUMN_PRIORITY),
            record: paged_task_record(index),
        })
        .collect()
}

/// The id of one row of the paged column, so a pin names the rows it expects without the order.
pub(crate) fn paged_task_id(index: usize) -> String {
    format!("e2e010{index:02}")
}

/// One row of the paged column's page, in the shape `Task` deserializes.
pub(crate) fn paged_task_record(index: usize) -> String {
    paged_task_record_in(index, "backlog")
}

/// One row of the paged column, in the shape `Task` deserializes, in the status it carries now.
pub(crate) fn paged_task_record_in(index: usize, status: &str) -> String {
    paged_task_record_with(index, status, PAGED_COLUMN_PRIORITY)
}

/// One row of the paged column as a task event carries it, promoted to the top priority.
///
/// The column sorts `priority` ascending, so the row the event names lands first without a fetch.
pub(crate) fn paged_task_promoted_record(index: usize) -> String {
    paged_task_record_with(index, "backlog", 1)
}

/// One row of the paged column, in the shape `Task` deserializes, with the keys it carries now.
fn paged_task_record_with(index: usize, status: &str, priority: u8) -> String {
    let id = paged_task_id(index);
    format!(
        "{{\"id\":\"{id}\",\"list_id\":\"{TASK_LIST_ID}\",\"parent_id\":null,\"title\":\"E2E Paged Task {index}\",\"description\":null,\"status\":\"{status}\",\"priority\":{priority},\"tags\":[\"e2e\"],\"external_refs\":[],\"created_at\":\"2026-01-01 00:00:00\",\"updated_at\":\"2026-01-01 00:00:00\"}}"
    )
}

/// The rows the window column's list query reports, in the order it serves them.
pub(crate) fn window_column_rows() -> Vec<ServedRow> {
    (0..WINDOW_COLUMN_ROWS)
        .map(|index| ServedRow {
            id: window_task_id(index),
            key: CursorKey::UpdatedAt(window_task_stamp(index)),
            record: window_task_record(index),
        })
        .collect()
}

/// The id of one own row of the window column, so a pin names the rows it expects without the order.
pub(crate) fn window_task_id(index: usize) -> String {
    format!("e2e011{index:02}")
}

/// The `updated_at` of one own row of the window column.
///
/// The column sorts by `updated_at` descending, so each row is one minute older than the row above
/// it.
pub(crate) fn window_task_stamp(index: usize) -> String {
    let minutes = WINDOW_COLUMN_ROWS - index;
    format!("2026-01-01 {:02}:{:02}:00", minutes / 60, minutes % 60)
}

/// One own row of the window column, in the shape `Task` deserializes.
pub(crate) fn window_task_record(index: usize) -> String {
    window_column_record(
        &window_task_id(index),
        &format!("E2E Window Task {index}"),
        &window_task_stamp(index),
    )
}

/// One task of the window column's page, in the shape `Task` deserializes.
pub(crate) fn window_column_record(id: &str, title: &str, updated_at: &str) -> String {
    format!(
        "{{\"id\":\"{id}\",\"list_id\":\"{TASK_LIST_ID}\",\"parent_id\":null,\"title\":\"{title}\",\"description\":null,\"status\":\"cancelled\",\"priority\":3,\"tags\":[\"e2e\"],\"external_refs\":[],\"created_at\":\"2026-01-01 00:00:00\",\"updated_at\":\"{updated_at}\"}}"
    )
}
