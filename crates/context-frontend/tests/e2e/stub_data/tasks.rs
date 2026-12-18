//! The task rows: the fixture task, the column pages, the subtask pages, the query filters, and the
//! task event frame.

use crate::fixture::{
    COLUMN_PAGE_SIZE, DETAIL_PARAGRAPHS, DETAIL_REF, INLINE_COLUMN_ROWS, INLINE_FIRST_ID,
    INLINE_PARENT_ID, INLINE_SECOND_ID, ORPHAN_A_FIRST_ID, ORPHAN_A_LAST_ID, ORPHAN_B_ID,
    ORPHAN_PARENT_A_ID, ORPHAN_PARENT_B_ID, PAGED_COLUMN_ROWS, REVIEW_PARENT_ID, TASK_ID,
    TASK_LIST_ID, WINDOW_COLUMN_ROWS,
};
use crate::stub_data::cursors::{
    paged_column_rows, paged_task_id, paged_task_record, served_page, window_column_rows,
    window_task_id, window_task_record,
};
use crate::stub_data::empty_page;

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
