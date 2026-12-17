//! The fixture data the stubbed API serves, and the budgets the harness waits on.

use std::time::Duration;

/// Project the stubbed API serves, so a real card exists to click.
pub(crate) const PROJECT_ID: &str = "e2e00001";
pub(crate) const PROJECT_TITLE: &str = "E2E Fixture Project";

/// A second project, so a second card can open a second tab.
pub(crate) const SECOND_PROJECT_ID: &str = "e2e00002";
pub(crate) const SECOND_PROJECT_TITLE: &str = "E2E Second Project";

/// The task list the stubbed API serves inside the fixture project, so a child card exists to
/// click.
pub(crate) const TASK_LIST_ID: &str = "e2e00003";
pub(crate) const TASK_LIST_TITLE: &str = "E2E Fixture Task List";

/// The task list the stubbed API serves inside the second project, so that project has a child row
/// of its own and the breadcrumb marker can move between two projects.
pub(crate) const SECOND_TASK_LIST_ID: &str = "e2e0000a";
pub(crate) const SECOND_TASK_LIST_TITLE: &str = "E2E Second Task List";

/// The note the stubbed API serves. It names a project, so a row click outside a project panel must
/// still open it into the notes bar with no project attachment.
pub(crate) const NOTE_ID: &str = "e2e00004";
pub(crate) const NOTE_TITLE: &str = "E2E Fixture Note";
pub(crate) const NOTE_PARENT_PROJECT_ID: &str = "e2e00009";
pub(crate) const NOTE_PARENT_PROJECT_TITLE: &str = "E2E Note Parent Project";

/// The note that names no project, so its tab is parentless and its close is the last close.
pub(crate) const PARENTLESS_NOTE_ID: &str = "e2e00007";
pub(crate) const PARENTLESS_NOTE_TITLE: &str = "E2E Parentless Note";

/// The note that names a parent note, so a `/notes/{id}` deep link to it opens no tab: only a
/// top-level note has a tab, and a subnote shows inside its parent's tab.
pub(crate) const SUBNOTE_ID: &str = "e2e0000b";
pub(crate) const SUBNOTE_TITLE: &str = "E2E Subnote";

/// The repo the stubbed API serves, so a repo card exists to open the repo detail surface. Its
/// remote yields the header title, because a repo carries no title field.
pub(crate) const REPO_ID: &str = "e2e00008";
pub(crate) const REPO_REMOTE: &str = "https://github.com/e2e/fixture-repo.git";
pub(crate) const REPO_DISPLAY_NAME: &str = "e2e/fixture-repo";

/// The repo the stubbed API links to a project, so a repos-list click on it must still open it into
/// the repos bar with no project attachment. A repo chip's label is its remote.
pub(crate) const LINKED_REPO_ID: &str = "e2e0000c";
pub(crate) const LINKED_REPO_REMOTE: &str = "https://github.com/e2e/linked-repo.git";

/// The path the debug bundle dials for updates (`WS_PATH` in `src/websocket.rs`). The bundle derives
/// host and port from the page's own location, so the static server answers this path on the same
/// ephemeral port it serves the app from.
pub(crate) const WS_PATH: &str = "/dev/ws";

/// The task the stubbed API serves inside the fixture task list, so a task card exists to open the
/// task detail surface.
pub(crate) const TASK_ID: &str = "e2e00006";

/// The one external reference the fixture task's detail record carries, so the metadata band has a
/// reference link to show.
pub(crate) const DETAIL_REF: &str = "ck3mp3r/context#42";

/// How many paragraphs the fixture task's detail description carries, so it overflows the pane's
/// scroll area and a scroll pin has somewhere to scroll to.
pub(crate) const DETAIL_PARAGRAPHS: usize = 40;

/// The skill the stubbed API serves, so a skill card exists to open the skill detail surface.
pub(crate) const SKILL_ID: &str = "e2e00005";

/// The label of the kanban column whose page mixes a parent with orphaned subtasks.
pub(crate) const REVIEW_COLUMN_LABEL: &str = "Review";

/// The one parent the review column's own page carries, so a column render pass holds a parent
/// card beside the orphaned subtask groups.
pub(crate) const REVIEW_PARENT_ID: &str = "e2e00101";

/// The parent of two orphaned subtasks that the page places apart, so a render pass that follows
/// the page order would show this parent as two groups.
pub(crate) const ORPHAN_PARENT_A_ID: &str = "e2e00102";

/// The parent of the orphaned subtask the page places between the other parent's two.
pub(crate) const ORPHAN_PARENT_B_ID: &str = "e2e00103";

/// The two orphaned subtasks of `ORPHAN_PARENT_A_ID`, with `ORPHAN_PARENT_B_ID`'s between them.
pub(crate) const ORPHAN_A_FIRST_ID: &str = "e2e00104";
pub(crate) const ORPHAN_A_LAST_ID: &str = "e2e00105";

/// The orphaned subtask of `ORPHAN_PARENT_B_ID`, the only one its parent holds.
pub(crate) const ORPHAN_B_ID: &str = "e2e00106";

/// The label of the kanban column whose page holds one parent beside its own subtasks.
pub(crate) const INLINE_COLUMN_LABEL: &str = "In Progress";

/// The one parent the inline column's page carries: the card that holds the page's subtasks.
pub(crate) const INLINE_PARENT_ID: &str = "e2e00201";

/// The two subtasks of `INLINE_PARENT_ID`, which the inline column's page carries beside it.
pub(crate) const INLINE_FIRST_ID: &str = "e2e00202";
pub(crate) const INLINE_SECOND_ID: &str = "e2e00203";

/// The rows the inline column's page carries: the parent, then the two subtasks that render inside
/// its card. Its stats record counts the same rows.
pub(crate) const INLINE_COLUMN_ROWS: usize = 3;

/// The cards the inline column paints while its parent card is collapsed: the parent alone. The two
/// subtasks wait behind the card's count badge.
pub(crate) const INLINE_COLLAPSED_ROWS: usize = 1;

/// The label of the kanban column whose list endpoint answers two pages.
pub(crate) const PAGED_COLUMN_LABEL: &str = "Backlog";

/// The rows one page of a column's own list request carries.
pub(crate) const COLUMN_PAGE_SIZE: usize = 25;

/// The rows the paged column's two pages carry between them: one full page, then one row more.
pub(crate) const PAGED_COLUMN_ROWS: usize = COLUMN_PAGE_SIZE + 1;

/// The stats count for the paged column's status: its rows, plus the subtasks that render inside a
/// parent card. The two totals differ, so a guard that reads the stats count never reaches one.
pub(crate) const PAGED_COLUMN_STATS: usize = PAGED_COLUMN_ROWS + 2;

/// The columns a kanban board renders: one per task status.
pub(crate) const KANBAN_COLUMN_COUNT: usize = 6;

/// The label of the kanban column that holds the one fixture task, so a status move has a source.
pub(crate) const TODO_COLUMN_LABEL: &str = "Todo";

/// The label of the kanban column the fixture serves no row of its own status to.
pub(crate) const DONE_COLUMN_LABEL: &str = "Done";

/// The row of the paged column a task event promotes to the top priority, so the column's own order
/// puts it first and a pin reads the move without a fetch.
pub(crate) const PROMOTED_ROW: usize = 10;

/// The label of the kanban column whose list endpoint answers a long run of rows.
pub(crate) const WINDOW_COLUMN_LABEL: &str = "Cancelled";

/// The rows the window column's list query reports, and the count its stats record carries.
pub(crate) const WINDOW_COLUMN_ROWS: usize = 72;

/// The priority every row of the paged column carries, so its `priority asc` order falls to the id
/// tiebreaker.
pub(crate) const PAGED_COLUMN_PRIORITY: u8 = 3;

/// How long the harness waits for the served origin before failing.
pub(crate) const READY_TIMEOUT: Duration = Duration::from_secs(20);

/// A debug wasm bundle is tens of megabytes; first paint is not fast.
pub(crate) const BOOT_TIMEOUT: Duration = Duration::from_secs(90);

/// Budget for an interaction that follows a rendered page.
pub(crate) const UI_TIMEOUT: Duration = Duration::from_secs(30);

/// How long one update announcement waits for the app's status fetch before the harness resends
/// it, so a frame the stub lost costs one retry instead of the whole `UI_TIMEOUT`.
pub(crate) const ANNOUNCE_RETRY: Duration = Duration::from_millis(250);

/// The SPA runs a debug build, so its API base is the trunk `/dev` prefix.
pub(crate) const API_PREFIX: &str = "/dev/api/v1/";

/// The session key a debug bundle stores under (decision 14): namespaced per environment.
pub(crate) const SESSION_KEY: &str = "c5t.tabs.session.dev.v1";

/// A project id no stub route serves, so a restored tab for it answers 404 (decision 14).
pub(crate) const BOGUS_ID: &str = "e2e00fff";

/// A task list no tab shows, so its update message names another entity (decision 15).
pub(crate) const OTHER_TASK_LIST_ID: &str = "e2e00f01";

/// A note no tab shows, so its update message names another entity (decision 15).
pub(crate) const OTHER_NOTE_ID: &str = "e2e00f02";

/// The candidate the stubbed updater announces, and the newer one that must bring a dismissed
/// pill back.
pub(crate) const UPDATE_VERSION: &str = "0.9.0";
pub(crate) const UPDATE_NEWER_VERSION: &str = "0.9.1";

/// A candidate offered after a dismissed failure: the empty key must not shadow it.
pub(crate) const UPDATE_LIVE_VERSION: &str = "0.9.2";
