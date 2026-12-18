//! The fixture repo rows and their list page.

use crate::fixture::{
    LINKED_REPO_ID, LINKED_REPO_REMOTE, NOTE_PARENT_PROJECT_ID, REPO_ID, REPO_REMOTE,
};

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
