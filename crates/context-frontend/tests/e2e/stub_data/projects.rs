//! The project and task-list rows: their detail records, their stats, and their list pages.

use crate::fixture::{
    INLINE_COLUMN_ROWS, PAGED_COLUMN_STATS, PROJECT_ID, PROJECT_TITLE, SECOND_PROJECT_ID,
    SECOND_PROJECT_TITLE, SECOND_TASK_LIST_ID, SECOND_TASK_LIST_TITLE, TASK_LIST_ID,
    TASK_LIST_TITLE, WINDOW_COLUMN_ROWS,
};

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
