//! The fixture note rows and their list page.

use crate::fixture::{
    NOTE_ID, NOTE_PARENT_PROJECT_ID, NOTE_TITLE, PARENTLESS_NOTE_ID, PARENTLESS_NOTE_TITLE,
    SUBNOTE_ID, SUBNOTE_TITLE,
};
use crate::stub_data::{limit_filter, offset_filter};

/// How many notes the list endpoint holds in total: enough pages that a page size below the
/// fallback still leaves a following page to reach.
const NOTE_TOTAL: usize = 40;

/// The fixture note names a project, so a row click outside a project panel must still open it into
/// the notes bar.
pub(crate) fn note_record() -> String {
    format!(
        "{{\"id\":\"{NOTE_ID}\",\"title\":\"{NOTE_TITLE}\",\"content\":\"Fixture note served by the e2e harness.\",\"tags\":[\"e2e\"],\"project_ids\":[\"{NOTE_PARENT_PROJECT_ID}\"],\"repo_ids\":[],\"created_at\":\"2026-01-01 00:00:00\",\"updated_at\":\"2026-01-01 00:00:00\"}}"
    )
}

/// The notes list page the query names: a `limit` and an `offset` cut the total the stub holds.
///
/// The two fixture notes come first, so the scenarios that click them find them on page 0.
pub(crate) fn note_page(query: &str) -> String {
    let offset = offset_filter(query);
    let limit = limit_filter(query);
    let end = offset.saturating_add(limit).min(NOTE_TOTAL);
    let items: Vec<String> = (offset..end).map(note_at).collect();
    format!(
        "{{\"items\":[{}],\"total\":{NOTE_TOTAL},\"limit\":{limit},\"offset\":{offset}}}",
        items.join(",")
    )
}

/// The note at one index of the stub's total, or nothing when the index is past the last one.
fn note_at(index: usize) -> String {
    match index {
        0 => note_record(),
        1 => parentless_note_record(),
        other => filler_note_record(other),
    }
}

/// A note that fills the page behind the two fixture notes.
fn filler_note_record(index: usize) -> String {
    format!(
        "{{\"id\":\"e2e1{index:04}\",\"title\":\"E2E Fill Note {index}\",\"content\":\"Filler note served by the e2e harness.\",\"tags\":[],\"project_ids\":[],\"repo_ids\":[],\"created_at\":\"2026-01-01 00:00:00\",\"updated_at\":\"2026-01-01 00:00:00\"}}"
    )
}

/// The fixture note that names no project, so its tab is parentless and its close is the last
/// close. Its parent is null, so a `/notes/{id}` deep link to it still opens a tab.
pub(crate) fn parentless_note_record() -> String {
    format!(
        "{{\"id\":\"{PARENTLESS_NOTE_ID}\",\"title\":\"{PARENTLESS_NOTE_TITLE}\",\"content\":\"Parentless note served by the e2e harness.\",\"tags\":[],\"parent_id\":null,\"project_ids\":[],\"repo_ids\":[],\"created_at\":\"2026-01-01 00:00:00\",\"updated_at\":\"2026-01-01 00:00:00\"}}"
    )
}

/// The fixture subnote names a parent note, so a `/notes/{id}` deep link to it opens no tab. It is
/// served by id only: the notes list serves top-level notes, so it never lists.
pub(crate) fn subnote_record() -> String {
    format!(
        "{{\"id\":\"{SUBNOTE_ID}\",\"title\":\"{SUBNOTE_TITLE}\",\"content\":\"Subnote served by the e2e harness.\",\"tags\":[],\"parent_id\":\"{NOTE_ID}\",\"project_ids\":[],\"repo_ids\":[],\"created_at\":\"2026-01-01 00:00:00\",\"updated_at\":\"2026-01-01 00:00:00\"}}"
    )
}
