//! The fixture note rows and their list page.

use crate::fixture::{
    NOTE_ID, NOTE_PARENT_PROJECT_ID, NOTE_TITLE, PARENTLESS_NOTE_ID, PARENTLESS_NOTE_TITLE,
    SUBNOTE_ID, SUBNOTE_TITLE,
};

/// The fixture note names a project, so a row click outside a project panel must still open it into
/// the notes bar.
pub(crate) fn note_record() -> String {
    format!(
        "{{\"id\":\"{NOTE_ID}\",\"title\":\"{NOTE_TITLE}\",\"content\":\"Fixture note served by the e2e harness.\",\"tags\":[\"e2e\"],\"project_ids\":[\"{NOTE_PARENT_PROJECT_ID}\"],\"repo_ids\":[],\"created_at\":\"2026-01-01 00:00:00\",\"updated_at\":\"2026-01-01 00:00:00\"}}"
    )
}

pub(crate) fn note_page() -> String {
    format!(
        "{{\"items\":[{},{}],\"total\":2,\"limit\":12,\"offset\":0}}",
        note_record(),
        parentless_note_record()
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
