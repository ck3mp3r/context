//! The records, pages, and routes the stubbed API serves.

use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Deserialize;

use crate::fixture::{
    API_PREFIX, COLUMN_PAGE_SIZE, DETAIL_PARAGRAPHS, DETAIL_REF, INLINE_COLUMN_ROWS,
    INLINE_FIRST_ID, INLINE_PARENT_ID, INLINE_SECOND_ID, LINKED_REPO_ID, LINKED_REPO_REMOTE,
    NOTE_ID, NOTE_PARENT_PROJECT_ID, NOTE_PARENT_PROJECT_TITLE, NOTE_TITLE, ORPHAN_A_FIRST_ID,
    ORPHAN_A_LAST_ID, ORPHAN_B_ID, ORPHAN_PARENT_A_ID, ORPHAN_PARENT_B_ID, PAGED_COLUMN_PRIORITY,
    PAGED_COLUMN_ROWS, PAGED_COLUMN_STATS, PARENTLESS_NOTE_ID, PARENTLESS_NOTE_TITLE, PROJECT_ID,
    PROJECT_TITLE, REPO_ID, REPO_REMOTE, REVIEW_PARENT_ID, SECOND_PROJECT_ID, SECOND_PROJECT_TITLE,
    SECOND_TASK_LIST_ID, SECOND_TASK_LIST_TITLE, SKILL_ID, SUBNOTE_ID, SUBNOTE_TITLE, TASK_ID,
    TASK_LIST_ID, TASK_LIST_TITLE, WINDOW_COLUMN_ROWS,
};
use crate::static_server::{Response, Stubs, static_response};

/// Routes one request target: its API path, or an asset of `dist/`.
///
/// The query string is read, not dropped: a task-list panel asks for one project's lists, so the
/// stub answers the list that project owns.
pub(crate) fn route(target: &str, dist: &Path, stubs: Stubs<'_>) -> Response {
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if let Some(api_path) = path.strip_prefix(API_PREFIX) {
        return api_response(api_path, query, stubs);
    }

    static_response(dist, path)
}

pub(crate) fn api_response(path: &str, query: &str, stubs: Stubs<'_>) -> Response {
    let update = stubs.update;
    match path {
        "projects" => Response::json(200, &project_page()),
        "task-lists" => Response::json(200, &task_list_page(project_filter(query))),
        "notes" => Response::json(200, &note_page()),
        "repos" => Response::json(200, &repo_page()),
        "skills" => Response::json(200, &skill_page()),
        "update/status" => Response::json(200, &update.status_body()),
        "update/check" => Response::json(200, "{}"),
        "update/restart" => {
            let status = update.restart_status();
            if (200..300).contains(&status) {
                Response::json(status, "{}")
            } else {
                Response::json(
                    status,
                    "{\"error\":\"e2e stub: the restart was refused\",\"details\":null}",
                )
            }
        }
        _ => match record_by_path(path, query) {
            Some(body) => Response::json(200, &body),
            None => Response::json(
                404,
                "{\"error\":\"e2e stub: endpoint not served\",\"details\":null}",
            ),
        },
    }
}

/// One record the stub serves by id, when the path names one it knows.
///
/// The query string is read too: a kanban column asks for one status, so the task page answers the
/// column that asked.
pub(crate) fn record_by_path(path: &str, query: &str) -> Option<String> {
    if let Some(body) = project_by_path(path) {
        return Some(body);
    }
    if path == format!("task-lists/{TASK_LIST_ID}/stats") {
        return Some(task_stats_record(TASK_LIST_ID));
    }
    if path == format!("task-lists/{TASK_LIST_ID}") {
        return Some(task_list_record(TASK_LIST_ID, PROJECT_ID, TASK_LIST_TITLE));
    }
    if path == format!("task-lists/{TASK_LIST_ID}/tasks") {
        return Some(task_page(
            status_filter(query),
            parent_filter(query),
            offset_filter(query),
            limit_filter(query),
            cursor_filter(query, "before_cursor"),
            cursor_filter(query, "after_cursor"),
        ));
    }
    if path == format!("task-lists/{SECOND_TASK_LIST_ID}/stats") {
        return Some(empty_task_stats_record(SECOND_TASK_LIST_ID));
    }
    if path == format!("task-lists/{SECOND_TASK_LIST_ID}") {
        return Some(task_list_record(
            SECOND_TASK_LIST_ID,
            SECOND_PROJECT_ID,
            SECOND_TASK_LIST_TITLE,
        ));
    }
    if path == format!("task-lists/{SECOND_TASK_LIST_ID}/tasks") {
        return Some(empty_page());
    }
    if path == format!("tasks/{TASK_ID}") {
        return Some(task_detail_record());
    }
    // The inline column's parent opens its task detail surface from the card it renders, so the
    // dialog's own fetch of that task answers with the row the column carries.
    if path == format!("tasks/{INLINE_PARENT_ID}") {
        return Some(inline_task_record(
            INLINE_PARENT_ID,
            None,
            "E2E Inline Parent",
            "2026-01-01 00:08:00",
        ));
    }
    if let Some(body) = column_row_by_path(path) {
        return Some(body);
    }
    if let Some(body) = orphan_parent_by_path(path) {
        return Some(body);
    }
    if path == format!("skills/{SKILL_ID}") {
        return Some(skill_record());
    }
    if path == format!("notes/{NOTE_ID}") {
        return Some(note_record());
    }
    if path == format!("notes/{PARENTLESS_NOTE_ID}") {
        return Some(parentless_note_record());
    }
    if path == format!("notes/{SUBNOTE_ID}") {
        return Some(subnote_record());
    }
    if path == format!("repos/{REPO_ID}") {
        return Some(repo_record());
    }
    if path == format!("repos/{LINKED_REPO_ID}") {
        return Some(linked_repo_record());
    }
    None
}

/// The project detail response for `projects/<id>`, when the stub serves that project.
pub(crate) fn project_by_path(path: &str) -> Option<String> {
    let id = path.strip_prefix("projects/")?;
    match id {
        PROJECT_ID => Some(project_record(PROJECT_ID, PROJECT_TITLE)),
        SECOND_PROJECT_ID => Some(project_record(SECOND_PROJECT_ID, SECOND_PROJECT_TITLE)),
        NOTE_PARENT_PROJECT_ID => Some(project_record(
            NOTE_PARENT_PROJECT_ID,
            NOTE_PARENT_PROJECT_TITLE,
        )),
        _ => None,
    }
}

pub(crate) fn project_record(id: &str, title: &str) -> String {
    format!(
        "{{\"id\":\"{id}\",\"title\":\"{title}\",\"description\":\"Fixture served by the e2e harness.\",\"tags\":[\"e2e\"],\"external_refs\":[],\"created_at\":\"2026-01-01 00:00:00\",\"updated_at\":\"2026-01-01 00:00:00\"}}"
    )
}

pub(crate) fn project_page() -> String {
    format!(
        "{{\"items\":[{},{}],\"total\":2,\"limit\":12,\"offset\":0}}",
        project_record(PROJECT_ID, PROJECT_TITLE),
        project_record(SECOND_PROJECT_ID, SECOND_PROJECT_TITLE)
    )
}

pub(crate) fn empty_page() -> String {
    "{\"items\":[],\"total\":0,\"limit\":12,\"offset\":0}".to_string()
}

pub(crate) fn task_list_record(task_list_id: &str, project_id: &str, title: &str) -> String {
    format!(
        "{{\"id\":\"{task_list_id}\",\"project_id\":\"{project_id}\",\"title\":\"{title}\",\"description\":\"Fixture served by the e2e harness.\",\"status\":\"active\",\"external_refs\":[],\"notes\":null,\"tags\":[\"e2e\"],\"repo_ids\":[],\"created_at\":\"2026-01-01 00:00:00\",\"updated_at\":\"2026-01-01 00:00:00\"}}"
    )
}

/// The `project_id` a query string names, when it names one.
pub(crate) fn project_filter(query: &str) -> Option<&str> {
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix("project_id="))
        .filter(|project| !project.is_empty())
}

/// The task-list page of one project, in the shape `task_list_record` deserializes.
///
/// A dashboard asks for its own project's lists, so each project answers with the one list it owns
/// and a task-list tab of the second project can open. A request that names no project keeps the
/// fixture list, which is what the notes view and every unfiltered caller read.
pub(crate) fn task_list_page(project_id: Option<&str>) -> String {
    let record = match project_id {
        Some(SECOND_PROJECT_ID) => task_list_record(
            SECOND_TASK_LIST_ID,
            SECOND_PROJECT_ID,
            SECOND_TASK_LIST_TITLE,
        ),
        _ => task_list_record(TASK_LIST_ID, PROJECT_ID, TASK_LIST_TITLE),
    };
    format!("{{\"items\":[{record}],\"total\":1,\"limit\":12,\"offset\":0}}")
}

pub(crate) fn task_stats_record(task_list_id: &str) -> String {
    let todo = 1;
    let in_progress = INLINE_COLUMN_ROWS;
    let review = 4;
    let total = todo + in_progress + review + PAGED_COLUMN_STATS + WINDOW_COLUMN_ROWS;
    format!(
        "{{\"list_id\":\"{task_list_id}\",\"total\":{total},\"backlog\":{PAGED_COLUMN_STATS},\"todo\":{todo},\"in_progress\":{in_progress},\"review\":{review},\"done\":0,\"cancelled\":{WINDOW_COLUMN_ROWS}}}"
    )
}

/// The stats of a task list that holds no task.
pub(crate) fn empty_task_stats_record(task_list_id: &str) -> String {
    format!(
        "{{\"list_id\":\"{task_list_id}\",\"total\":0,\"backlog\":0,\"todo\":0,\"in_progress\":0,\"review\":0,\"done\":0,\"cancelled\":0}}"
    )
}

/// The task inside the fixture task list, so a column holds a card to open the detail surface.
pub(crate) fn task_record() -> String {
    format!(
        "{{\"id\":\"{TASK_ID}\",\"list_id\":\"{TASK_LIST_ID}\",\"parent_id\":null,\"title\":\"E2E Fixture Task\",\"description\":\"Fixture task served by the e2e harness.\",\"status\":\"todo\",\"priority\":3,\"tags\":[\"e2e\"],\"external_refs\":[],\"created_at\":\"2026-01-01 00:00:00\",\"updated_at\":\"2026-01-01 00:00:00\"}}"
    )
}

/// The `tasks/<id>` answer for the fixture task: every metadata field it can carry, and a
/// description long enough to overflow the detail pane's scroll area.
///
/// The list page keeps the short `task_record`, so a card above the detail surface keeps the height
/// it had; only the pane reads this record.
pub(crate) fn task_detail_record() -> String {
    let description = (1..=DETAIL_PARAGRAPHS)
        .map(|index| format!("Paragraph {index} of the fixture task's description."))
        .collect::<Vec<_>>()
        .join("\\n\\n");
    format!(
        "{{\"id\":\"{TASK_ID}\",\"list_id\":\"{TASK_LIST_ID}\",\"parent_id\":null,\"title\":\"E2E Fixture Task\",\"description\":\"{description}\",\"status\":\"todo\",\"priority\":3,\"tags\":[\"e2e\"],\"external_refs\":[\"{DETAIL_REF}\"],\"created_at\":\"2026-01-01 00:00:00\",\"updated_at\":\"2026-01-01 00:00:00\"}}"
    )
}

/// The page of the fixture task list, in the shape `Paginated<Task>` deserializes.
///
/// The review column holds one parent beside the orphaned subtasks of two other parents, so one
/// column render pass carries rows of both kinds. The inline column holds one parent beside its own
/// subtasks, so that parent's card holds rows the column also serves. The backlog column answers two
/// pages, so its load-more has a second page to stop at. The cancelled column answers a long run of
/// rows, so a first page of it is narrower than its list total. A request that names a parent asks
/// for that task's subtasks, which only the inline column's parent holds.
pub(crate) fn task_page(
    status: Option<&str>,
    parent_id: Option<&str>,
    offset: usize,
    limit: usize,
    before_cursor: Option<&str>,
    after_cursor: Option<&str>,
) -> String {
    if let Some(parent_id) = parent_id {
        return subtask_page(parent_id, status);
    }
    match status {
        Some("review") => review_column_page(),
        Some("in_progress") => inline_column_page(),
        Some("backlog") => served_page(
            &paged_column_rows(),
            offset,
            limit,
            before_cursor,
            after_cursor,
        ),
        Some("cancelled") => served_page(
            &window_column_rows(),
            offset,
            limit,
            before_cursor,
            after_cursor,
        ),
        _ => format!(
            "{{\"items\":[{}],\"total\":1,\"limit\":25,\"offset\":0}}",
            task_record()
        ),
    }
}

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

/// One task record the stub serves by id, for a row a column's list query already carried.
pub(crate) fn column_row_by_path(path: &str) -> Option<String> {
    let id = path.strip_prefix("tasks/")?;
    if let Some(index) = (0..PAGED_COLUMN_ROWS).find(|index| paged_task_id(*index) == id) {
        return Some(paged_task_record(index));
    }
    if let Some(index) = (0..WINDOW_COLUMN_ROWS).find(|index| window_task_id(*index) == id) {
        return Some(window_task_record(index));
    }
    None
}

/// The review column's page: one parent with the orphaned subtasks of two other parents.
///
/// The rows arrive in the `updated_at` order the column asks for, which places the two subtasks
/// of `ORPHAN_PARENT_A_ID` either side of `ORPHAN_PARENT_B_ID`'s one.
pub(crate) fn review_column_page() -> String {
    let items = [
        review_task_record(
            REVIEW_PARENT_ID,
            None,
            "E2E Review Parent",
            "2026-01-01 00:05:00",
        ),
        review_task_record(
            ORPHAN_A_FIRST_ID,
            Some(ORPHAN_PARENT_A_ID),
            "E2E Orphan A First",
            "2026-01-01 00:04:00",
        ),
        review_task_record(
            ORPHAN_B_ID,
            Some(ORPHAN_PARENT_B_ID),
            "E2E Orphan B",
            "2026-01-01 00:03:00",
        ),
        review_task_record(
            ORPHAN_A_LAST_ID,
            Some(ORPHAN_PARENT_A_ID),
            "E2E Orphan A Last",
            "2026-01-01 00:02:00",
        ),
    ];
    format!(
        "{{\"items\":[{}],\"total\":4,\"limit\":25,\"offset\":0}}",
        items.join(",")
    )
}

/// One task record of the review column's page, in the shape `Task` deserializes.
pub(crate) fn review_task_record(
    id: &str,
    parent_id: Option<&str>,
    title: &str,
    updated_at: &str,
) -> String {
    let parent = match parent_id {
        Some(parent_id) => format!("\"{parent_id}\""),
        None => "null".to_string(),
    };
    format!(
        "{{\"id\":\"{id}\",\"list_id\":\"{TASK_LIST_ID}\",\"parent_id\":{parent},\"title\":\"{title}\",\"description\":null,\"status\":\"review\",\"priority\":3,\"tags\":[\"e2e\"],\"external_refs\":[],\"created_at\":\"2026-01-01 00:00:00\",\"updated_at\":\"{updated_at}\"}}"
    )
}

/// The inline column's page: one parent beside the subtasks that render inside its card.
pub(crate) fn inline_column_page() -> String {
    let items = [
        inline_task_record(
            INLINE_PARENT_ID,
            None,
            "E2E Inline Parent",
            "2026-01-01 00:08:00",
        ),
        inline_task_record(
            INLINE_FIRST_ID,
            Some(INLINE_PARENT_ID),
            "E2E Inline First",
            "2026-01-01 00:07:00",
        ),
        inline_task_record(
            INLINE_SECOND_ID,
            Some(INLINE_PARENT_ID),
            "E2E Inline Second",
            "2026-01-01 00:06:00",
        ),
    ];
    format!(
        "{{\"items\":[{}],\"total\":{INLINE_COLUMN_ROWS},\"limit\":25,\"offset\":0}}",
        items.join(",")
    )
}

/// The page one parent's own query answers: the subtasks of the inline column's parent, and no row
/// for any other parent.
///
/// The column's own cards ask for the status they hold, and get the two subtasks the page carries in
/// it. The task detail dialog asks for every status, and gets the same two rows as the API serves
/// them: one `in_progress`, one `todo`. The board hides the `todo` row behind the status its parent
/// card passes, so the two views read one fixture, and a badge that copies its parent's status is
/// told apart from one that reads its own card's.
pub(crate) fn subtask_page(parent_id: &str, status: Option<&str>) -> String {
    if parent_id != INLINE_PARENT_ID {
        return empty_page();
    }
    let statuses = match status {
        None => ["in_progress", "todo"],
        Some("in_progress") => ["in_progress", "in_progress"],
        Some(_) => return empty_page(),
    };
    let items = [
        inline_subtask_record(
            INLINE_FIRST_ID,
            "E2E Inline First",
            statuses[0],
            "2026-01-01 00:07:00",
        ),
        inline_subtask_record(
            INLINE_SECOND_ID,
            "E2E Inline Second",
            statuses[1],
            "2026-01-01 00:06:00",
        ),
    ];
    format!(
        "{{\"items\":[{}],\"total\":{},\"limit\":25,\"offset\":0}}",
        items.join(","),
        items.len()
    )
}

/// One task record of the inline column, in the shape `Task` deserializes.
pub(crate) fn inline_task_record(
    id: &str,
    parent_id: Option<&str>,
    title: &str,
    updated_at: &str,
) -> String {
    inline_record(id, parent_id, title, "in_progress", updated_at)
}

/// One subtask of the inline column's parent, in the status the query serves it in.
fn inline_subtask_record(id: &str, title: &str, status: &str, updated_at: &str) -> String {
    inline_record(id, Some(INLINE_PARENT_ID), title, status, updated_at)
}

/// One record of the inline column, in the status the query serves it in.
fn inline_record(
    id: &str,
    parent_id: Option<&str>,
    title: &str,
    status: &str,
    updated_at: &str,
) -> String {
    let parent = match parent_id {
        Some(parent_id) => format!("\"{parent_id}\""),
        None => "null".to_string(),
    };
    format!(
        "{{\"id\":\"{id}\",\"list_id\":\"{TASK_LIST_ID}\",\"parent_id\":{parent},\"title\":\"{title}\",\"description\":null,\"status\":\"{status}\",\"priority\":3,\"tags\":[\"e2e\"],\"external_refs\":[],\"created_at\":\"2026-01-01 00:00:00\",\"updated_at\":\"{updated_at}\"}}"
    )
}

/// A parent the review column's orphaned subtasks name, when the path asks for that parent.
///
/// Neither parent renders in the column's own page, so the subtasks that name them are orphaned.
pub(crate) fn orphan_parent_by_path(path: &str) -> Option<String> {
    let id = path.strip_prefix("tasks/")?;
    match id {
        ORPHAN_PARENT_A_ID => Some(review_task_record(
            ORPHAN_PARENT_A_ID,
            None,
            "E2E Orphan Parent A",
            "2026-01-01 00:00:00",
        )),
        ORPHAN_PARENT_B_ID => Some(review_task_record(
            ORPHAN_PARENT_B_ID,
            None,
            "E2E Orphan Parent B",
            "2026-01-01 00:00:00",
        )),
        _ => None,
    }
}

/// The `status` a query string names, when it names one.
pub(crate) fn status_filter(query: &str) -> Option<&str> {
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix("status="))
        .filter(|status| !status.is_empty())
}

/// The `parent_id` a query string names, when it names one.
pub(crate) fn parent_filter(query: &str) -> Option<&str> {
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix("parent_id="))
        .filter(|parent| !parent.is_empty())
}

/// The `offset` a query string names, when it names one.
pub(crate) fn offset_filter(query: &str) -> usize {
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix("offset="))
        .and_then(|offset| offset.parse().ok())
        .unwrap_or_default()
}

/// The `limit` a query string names, or the one page the column loads when it names none.
pub(crate) fn limit_filter(query: &str) -> usize {
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix("limit="))
        .and_then(|limit| limit.parse().ok())
        .unwrap_or(COLUMN_PAGE_SIZE)
}

/// The cursor `name` a query string carries, when it carries one.
pub(crate) fn cursor_filter<'a>(query: &'a str, name: &str) -> Option<&'a str> {
    let prefix = format!("{name}=");
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix(prefix.as_str()))
        .filter(|cursor| !cursor.is_empty())
}

/// The fixture skill, so the project dashboard lists a card to open the skill detail surface.
pub(crate) fn skill_record() -> String {
    format!(
        "{{\"id\":\"{SKILL_ID}\",\"name\":\"E2E Fixture Skill\",\"description\":\"Fixture skill served by the e2e harness.\",\"content\":\"Fixture skill body.\",\"tags\":[\"e2e\"],\"project_ids\":[\"{PROJECT_ID}\"],\"created_at\":\"2026-01-01 00:00:00\",\"updated_at\":\"2026-01-01 00:00:00\"}}"
    )
}

pub(crate) fn skill_page() -> String {
    format!(
        "{{\"items\":[{}],\"total\":1,\"limit\":12,\"offset\":0}}",
        skill_record()
    )
}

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

/// The fixture repo names no project, so its tab is free like the parentless note's and sits in the
/// repos bar, and its header title is the name the remote yields.
pub(crate) fn repo_record() -> String {
    format!(
        "{{\"id\":\"{REPO_ID}\",\"remote\":\"{REPO_REMOTE}\",\"path\":\"/tmp/e2e-fixture-repo\",\"tags\":[\"e2e\"],\"project_ids\":[],\"created_at\":\"2026-01-01 00:00:00\"}}"
    )
}

/// The fixture repo that links a project: a repos-list click must ignore the link and open the repo
/// into the repos bar, with no project tab and no project chip.
pub(crate) fn linked_repo_record() -> String {
    format!(
        "{{\"id\":\"{LINKED_REPO_ID}\",\"remote\":\"{LINKED_REPO_REMOTE}\",\"path\":\"/tmp/e2e-linked-repo\",\"tags\":[\"e2e\"],\"project_ids\":[\"{NOTE_PARENT_PROJECT_ID}\"],\"created_at\":\"2026-01-01 00:00:00\"}}"
    )
}

pub(crate) fn repo_page() -> String {
    format!(
        "{{\"items\":[{},{}],\"total\":2,\"limit\":12,\"offset\":0}}",
        repo_record(),
        linked_repo_record()
    )
}

/// One `/ws` frame announcing a task event, in the shape the frontend `UpdateMessage` deserializes.
///
/// `task` is the record a created or updated event carries, and `None` for a delete, which names the
/// row alone.
pub(crate) fn task_event_frame(
    kind: &str,
    task_id: &str,
    list_id: &str,
    status: &str,
    parent_id: Option<&str>,
    task: Option<&str>,
) -> String {
    let parent = match parent_id {
        Some(parent) => format!("\"{parent}\""),
        None => "null".to_string(),
    };
    let task = match task {
        Some(record) => format!(",\"task\":{record}"),
        None => String::new(),
    };
    format!(
        "{{\"type\":\"{kind}\",\"data\":{{\"task_id\":\"{task_id}\",\"list_id\":\"{list_id}\",\"status\":\"{status}\",\"parent_id\":{parent}{task}}}}}"
    )
}
