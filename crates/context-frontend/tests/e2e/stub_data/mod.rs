//! The records, pages, and routes the stubbed API serves.

mod cursors;
mod notes;
mod projects;
mod repos;
mod skills;
mod tasks;

use std::path::Path;

use crate::fixture::{
    API_PREFIX, INLINE_PARENT_ID, LINKED_REPO_ID, NOTE_ID, NOTE_PARENT_PROJECT_ID,
    NOTE_PARENT_PROJECT_TITLE, PARENTLESS_NOTE_ID, PROJECT_ID, PROJECT_TITLE, REPO_ID,
    SECOND_PROJECT_ID, SECOND_PROJECT_TITLE, SECOND_TASK_LIST_ID, SECOND_TASK_LIST_TITLE, SKILL_ID,
    SUBNOTE_ID, TASK_ID, TASK_LIST_ID, TASK_LIST_TITLE,
};
use crate::static_server::{Response, Stubs, static_response};

pub(crate) use cursors::{paged_task_id, paged_task_promoted_record};
pub(crate) use notes::{note_page, note_record, parentless_note_record, subnote_record};
pub(crate) use projects::{
    empty_task_stats_record, project_filter, project_page, project_record, task_list_page,
    task_list_record, task_stats_record,
};
pub(crate) use repos::{linked_repo_record, repo_page, repo_record};
pub(crate) use skills::{skill_page, skill_record};
pub(crate) use tasks::{
    column_row_by_path, cursor_filter, inline_task_record, limit_filter, offset_filter,
    orphan_parent_by_path, parent_filter, review_task_record, status_filter, task_detail_record,
    task_event_frame, task_page,
};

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
        "notes" => Response::json(200, &note_page(query)),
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

pub(crate) fn empty_page() -> String {
    "{\"items\":[],\"total\":0,\"limit\":12,\"offset\":0}".to_string()
}
