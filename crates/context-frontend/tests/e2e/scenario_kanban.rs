//! The kanban scenarios: orphan groups, inline subtasks, the column's own total, and the refetch
//! pins.

use playwright_rs::expect;

use crate::fixture::{
    BOOT_TIMEOUT, COLUMN_PAGE_SIZE, INLINE_COLUMN_LABEL, INLINE_FIRST_ID, INLINE_PARENT_ID,
    INLINE_SECOND_ID, KANBAN_COLUMN_COUNT, ORPHAN_A_FIRST_ID, ORPHAN_A_LAST_ID, ORPHAN_B_ID,
    ORPHAN_PARENT_A_ID, ORPHAN_PARENT_B_ID, PAGED_COLUMN_DRIFT_ROWS, PAGED_COLUMN_LABEL,
    PAGED_COLUMN_ROWS, PAGED_COLUMN_STATS, PROJECT_ID, REVIEW_COLUMN_LABEL, REVIEW_PARENT_ID,
    TASK_ID, TASK_LIST_ID, UI_TIMEOUT, WINDOW_COLUMN_BUMPED_ROWS, WINDOW_COLUMN_FLOODED_ROWS,
    WINDOW_COLUMN_LABEL, WINDOW_COLUMN_LOADED_ROWS, WINDOW_COLUMN_ROWS,
};
use crate::harness::{Harness, run_scenario};
use crate::interaction::{
    announce_task_update, clear_session, scroll_kanban_column_to_bottom, settle_frame,
    wait_for_api_calls, wait_for_api_calls_containing, wait_for_container, wait_for_kanban_column,
    wait_for_task_dialog,
};
use crate::probes::{
    KanbanColumnProbe, board_probe, mark_kanban_columns, sorted, task_dialog_probe,
    toggle_kanban_column,
};
use crate::stub_data::{paged_task_id, window_bumped_id, window_flood_id, window_task_id};

#[test]
fn kanban_orphan_groups() {
    run_scenario("kanban orphan groups", scenario_kanban_orphan_groups);
}

async fn scenario_kanban_orphan_groups(harness: Harness) {
    let Harness { page, origin, .. } = harness;

    // Setup: a fresh boot, then the fixture project tab and its task list child.
    clear_session(&page).await;
    page.goto(&origin, None)
        .await
        .expect("the SPA origin should load for the orphan group pins");
    expect(page.locator("[data-page=\"projects\"]"))
        .with_timeout(BOOT_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the Projects page should render before the orphan group pins");
    page.locator(format!("[data-project-card=\"{PROJECT_ID}\"]"))
        .first()
        .click(None)
        .await
        .expect("the project card should open its tab");
    wait_for_container(&page, "the project tab open", |probe| {
        probe.wrappers == 1 && probe.active_view == "project"
    })
    .await;
    page.locator("[data-tab-active=\"true\"] [data-panel=\"task-lists\"]")
        .click(None)
        .await
        .expect("the Task Lists pill should be clickable");
    let task_list_card = page.locator(format!(
        "[data-tab-active=\"true\"] [data-task-list-card=\"{TASK_LIST_ID}\"]",
    ));
    expect(task_list_card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the task lists panel should list the fixture task list");
    task_list_card
        .click(None)
        .await
        .expect("the task list card should open its child tab");
    wait_for_container(&page, "the task list tab open", |probe| {
        probe.wrappers == 2 && probe.active_view == "task-list"
    })
    .await;

    // === Orphaned subtask groups (one mini parent card per parent) ===
    //
    // The review column's page holds one parent beside three orphaned subtasks: two of them name
    // one parent and the third names another, and the page places the same parent's two subtasks
    // apart. A render pass must gather each parent's subtasks into one run under that parent's
    // mini card, so a parent never appears as two groups and no subtask renders bare.
    let column = wait_for_kanban_column(&page, REVIEW_COLUMN_LABEL, |probe| {
        probe.present
            && probe.cards.len() == 4
            && probe.groups.len() == 2
            && probe.groups.iter().all(|group| !group.mini.is_empty())
    })
    .await;

    assert!(
        column.cards.iter().any(|card| card == REVIEW_PARENT_ID),
        "the review column renders the parent its own page carries: {column:?}"
    );
    assert!(
        column
            .groups
            .iter()
            .all(|group| group.parent != REVIEW_PARENT_ID),
        "a parent in the column renders as a card of its own, with no group and no mini card: \
         {column:?}"
    );

    let first_run = column
        .groups
        .iter()
        .filter(|group| group.parent == ORPHAN_PARENT_A_ID)
        .collect::<Vec<_>>();
    assert_eq!(
        first_run.len(),
        1,
        "one parent renders as one group, whatever the page order: {column:?}"
    );
    assert_eq!(
        first_run[0].mini, ORPHAN_PARENT_A_ID,
        "the group carries its parent's mini card: {column:?}"
    );
    assert_eq!(
        sorted(&first_run[0].cards),
        sorted([ORPHAN_A_FIRST_ID, ORPHAN_A_LAST_ID]),
        "the group holds every subtask that names the parent, and no other: {column:?}"
    );

    let second_run = column
        .groups
        .iter()
        .filter(|group| group.parent == ORPHAN_PARENT_B_ID)
        .collect::<Vec<_>>();
    assert_eq!(
        second_run.len(),
        1,
        "the other parent renders as one group too: {column:?}"
    );
    assert_eq!(
        second_run[0].mini, ORPHAN_PARENT_B_ID,
        "the group carries its parent's mini card: {column:?}"
    );
    assert_eq!(
        second_run[0].cards,
        vec![ORPHAN_B_ID],
        "the group holds the subtask that names the parent: {column:?}"
    );

    assert!(
        column.groups.iter().all(|group| group.above),
        "each parent's mini card sits above the group's subtasks: {column:?}"
    );

    assert_eq!(
        column.groups.len(),
        2,
        "one group per orphaned parent, and no stray group: {column:?}"
    );

    let position = |id: &str| {
        column
            .cards
            .iter()
            .position(|card| card == id)
            .unwrap_or_else(|| panic!("the review column renders {id}: {column:?}"))
    };
    assert_eq!(
        position(ORPHAN_A_FIRST_ID).abs_diff(position(ORPHAN_A_LAST_ID)),
        1,
        "a parent's orphaned subtasks render contiguously, whatever the page order: {column:?}"
    );
}

#[test]
fn kanban_column_stops_at_its_list_total() {
    run_scenario(
        "kanban column list total",
        scenario_kanban_column_stops_at_its_list_total,
    );
}

async fn scenario_kanban_column_stops_at_its_list_total(harness: Harness) {
    let Harness {
        page,
        server,
        origin,
        ..
    } = harness;

    // Setup: a fresh boot, then the fixture project tab and its task list child.
    clear_session(&page).await;
    page.goto(&origin, None)
        .await
        .expect("the SPA origin should load for the column total pins");
    expect(page.locator("[data-page=\"projects\"]"))
        .with_timeout(BOOT_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the Projects page should render before the column total pins");
    page.locator(format!("[data-project-card=\"{PROJECT_ID}\"]"))
        .first()
        .click(None)
        .await
        .expect("the project card should open its tab");
    wait_for_container(&page, "the project tab open", |probe| {
        probe.wrappers == 1 && probe.active_view == "project"
    })
    .await;
    page.locator("[data-tab-active=\"true\"] [data-panel=\"task-lists\"]")
        .click(None)
        .await
        .expect("the Task Lists pill should be clickable");
    let task_list_card = page.locator(format!(
        "[data-tab-active=\"true\"] [data-task-list-card=\"{TASK_LIST_ID}\"]",
    ));
    expect(task_list_card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the task lists panel should list the fixture task list");
    task_list_card
        .click(None)
        .await
        .expect("the task list card should open its child tab");
    wait_for_container(&page, "the task list tab open", |probe| {
        probe.wrappers == 2 && probe.active_view == "task-list"
    })
    .await;

    // === The load-more guard stops at the column's own list total ===
    //
    // The paged column's list query reports 26 rows across two pages while the stats endpoint
    // counts 28 for that status, so a guard that reads the stats count never reaches it: after
    // both pages the column keeps asking for a page its own total says does not exist.
    let tasks_path = format!("task-lists/{TASK_LIST_ID}/tasks");
    wait_for_kanban_column(&page, PAGED_COLUMN_LABEL, |probe| {
        probe.present && probe.cards.len() == COLUMN_PAGE_SIZE
    })
    .await;

    scroll_kanban_column_to_bottom(&page, PAGED_COLUMN_LABEL).await;
    let loaded = wait_for_kanban_column(&page, PAGED_COLUMN_LABEL, |probe| {
        probe.present && probe.cards.len() == PAGED_COLUMN_ROWS
    })
    .await;
    assert_eq!(
        loaded.cards.len(),
        PAGED_COLUMN_ROWS,
        "the second page completes the column's own total: {loaded:?}"
    );
    let pages = server.api_calls_containing(&tasks_path, "status=backlog");
    assert_eq!(
        pages, 2,
        "the column asks for one page per load-more, and the fixture serves two"
    );

    scroll_kanban_column_to_bottom(&page, PAGED_COLUMN_LABEL).await;
    settle_frame();
    assert_eq!(
        server.api_calls_containing(&tasks_path, "status=backlog"),
        pages,
        "both pages hold every row the column's list query reports, so no further page is asked \
         for"
    );
}

#[test]
fn kanban_refetch_keeps_loaded_pages() {
    run_scenario(
        "kanban refetch keeps loaded pages",
        scenario_kanban_refetch_keeps_loaded_pages,
    );
}

async fn scenario_kanban_refetch_keeps_loaded_pages(harness: Harness) {
    let Harness {
        page,
        server,
        socket,
        origin,
        ..
    } = harness;

    // Setup: a fresh boot, then the fixture project tab and its task list child.
    clear_session(&page).await;
    page.goto(&origin, None)
        .await
        .expect("the SPA origin should load for the refetch pins");
    expect(page.locator("[data-page=\"projects\"]"))
        .with_timeout(BOOT_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the Projects page should render before the refetch pins");
    page.locator(format!("[data-project-card=\"{PROJECT_ID}\"]"))
        .first()
        .click(None)
        .await
        .expect("the project card should open its tab");
    wait_for_container(&page, "the project tab open", |probe| {
        probe.wrappers == 1 && probe.active_view == "project"
    })
    .await;
    page.locator("[data-tab-active=\"true\"] [data-panel=\"task-lists\"]")
        .click(None)
        .await
        .expect("the Task Lists pill should be clickable");
    let task_list_card = page.locator(format!(
        "[data-tab-active=\"true\"] [data-task-list-card=\"{TASK_LIST_ID}\"]",
    ));
    expect(task_list_card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the task lists panel should list the fixture task list");
    task_list_card
        .click(None)
        .await
        .expect("the task list card should open its child tab");
    wait_for_container(&page, "the task list tab open", |probe| {
        probe.wrappers == 2 && probe.active_view == "task-list"
    })
    .await;

    // === A task event keeps the pages the user loaded ===
    //
    // The paged column serves two pages, and the user scrolls to load both. A task announcement
    // names no task list, so a task event refetches every column of the open board: one that
    // reads only page 1 would drop the second page and re-derive the review column's grouping.
    let tasks_path = format!("task-lists/{TASK_LIST_ID}/tasks");
    let review_grouping = |probe: &KanbanColumnProbe| {
        let mut groups: Vec<(String, String, Vec<String>)> = probe
            .groups
            .iter()
            .map(|group| {
                (
                    group.parent.clone(),
                    group.mini.clone(),
                    sorted(&group.cards),
                )
            })
            .collect();
        groups.sort();
        groups
    };

    let first_page = wait_for_kanban_column(&page, PAGED_COLUMN_LABEL, |probe| {
        probe.present && probe.cards.len() == COLUMN_PAGE_SIZE
    })
    .await;
    scroll_kanban_column_to_bottom(&page, PAGED_COLUMN_LABEL).await;
    let loaded = wait_for_kanban_column(&page, PAGED_COLUMN_LABEL, |probe| {
        probe.present && probe.cards.len() == PAGED_COLUMN_ROWS
    })
    .await;
    assert_ne!(
        loaded.cards, first_page.cards,
        "the pin needs two pages loaded before the event: {loaded:?}"
    );
    let review_loaded = wait_for_kanban_column(&page, REVIEW_COLUMN_LABEL, |probe| {
        probe.present && probe.groups.len() == 2
    })
    .await;
    assert_eq!(
        server.api_calls_containing(&tasks_path, "status=backlog"),
        2,
        "the column asks for one page per load-more, and the fixture serves two"
    );
    let review_calls = server.api_calls_containing(&tasks_path, "status=review");

    // One task event refetches both columns: the paged one re-reads the rows both pages hold, and
    // the review column re-reads its single page.
    announce_task_update(&server, &socket, &tasks_path, "status=backlog", TASK_ID);
    wait_for_api_calls_containing(&server, &tasks_path, "status=review", review_calls + 1);
    settle_frame();

    let after_event = wait_for_kanban_column(&page, PAGED_COLUMN_LABEL, |probe| {
        probe.present && probe.cards.len() == PAGED_COLUMN_ROWS
    })
    .await;
    assert_eq!(
        after_event.cards, loaded.cards,
        "the refetch re-reads the loaded range, so the column keeps the rows both pages showed: \
         {after_event:?}"
    );

    let review_after = wait_for_kanban_column(&page, REVIEW_COLUMN_LABEL, |probe| {
        probe.present && probe.groups.len() == 2
    })
    .await;
    assert_eq!(
        sorted(&review_after.cards),
        sorted(&review_loaded.cards),
        "the review column keeps every card it showed: {review_after:?}"
    );
    assert_eq!(
        review_grouping(&review_after),
        review_grouping(&review_loaded),
        "each orphaned parent keeps its mini card and its subtasks across the refetch: \
         {review_after:?}"
    );
}

#[test]
fn kanban_refetch_drops_an_overtaken_page() {
    run_scenario(
        "kanban refetch drops an overtaken page",
        scenario_kanban_refetch_drops_an_overtaken_page,
    );
}

async fn scenario_kanban_refetch_drops_an_overtaken_page(harness: Harness) {
    let Harness {
        page,
        server,
        socket,
        origin,
        ..
    } = harness;

    // Setup: a fresh boot, then the fixture project tab and its task list child.
    clear_session(&page).await;
    page.goto(&origin, None)
        .await
        .expect("the SPA origin should load for the overtaken page pins");
    expect(page.locator("[data-page=\"projects\"]"))
        .with_timeout(BOOT_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the Projects page should render before the overtaken page pins");
    page.locator(format!("[data-project-card=\"{PROJECT_ID}\"]"))
        .first()
        .click(None)
        .await
        .expect("the project card should open its tab");
    wait_for_container(&page, "the project tab open", |probe| {
        probe.wrappers == 1 && probe.active_view == "project"
    })
    .await;
    page.locator("[data-tab-active=\"true\"] [data-panel=\"task-lists\"]")
        .click(None)
        .await
        .expect("the Task Lists pill should be clickable");
    let task_list_card = page.locator(format!(
        "[data-tab-active=\"true\"] [data-task-list-card=\"{TASK_LIST_ID}\"]",
    ));
    expect(task_list_card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the task lists panel should list the fixture task list");
    task_list_card
        .click(None)
        .await
        .expect("the task list card should open its child tab");
    wait_for_container(&page, "the task list tab open", |probe| {
        probe.wrappers == 2 && probe.active_view == "task-list"
    })
    .await;

    // === A response a later fetch overtook never reaches the list ===
    //
    // The paged column serves two pages. The user scrolls for page two, and the stub parks that
    // response, so its body carries the row order the column served before the task event that
    // follows. The event moves the two top rows out of the column: every row below them moves up by
    // two, and the row the parked page carries lands inside the range the refetch reads. The page
    // resolves after the refetch, so an append would render that row twice.
    let tasks_path = format!("task-lists/{TASK_LIST_ID}/tasks");
    wait_for_kanban_column(&page, PAGED_COLUMN_LABEL, |probe| {
        probe.present && probe.cards.len() == COLUMN_PAGE_SIZE
    })
    .await;

    let page_two = "after_cursor=";
    server.hold_responses(page_two);
    scroll_kanban_column_to_bottom(&page, PAGED_COLUMN_LABEL).await;
    server.wait_for_held_response(page_two);

    // The same message refetches the board's stats, and a stats answer rebuilds every column with a
    // fetch of its own, which would discard the column that took the race. Holding that answer shows
    // the list the reader keeps while the board waits, which is where a stale page lands.
    let stats_path = format!("{TASK_LIST_ID}/stats");
    server.hold_responses(&stats_path);
    server.set_paged_row_drift(true);

    // Only a backlog range read carries the sorted query together with a before-cursor bound, so
    // the needle counts the refetch and nothing the column's other fetches send.
    let range_refetch = "backlog&sort=priority&order=asc&before_cursor";
    let refetches = server.api_calls_containing(&tasks_path, range_refetch);
    announce_task_update(&server, &socket, &tasks_path, range_refetch, TASK_ID);
    server.wait_for_held_response(&stats_path);
    wait_for_api_calls_containing(&server, &tasks_path, range_refetch, refetches + 1);
    server.release_held_responses(page_two);

    let expected: Vec<String> = (PAGED_COLUMN_DRIFT_ROWS..PAGED_COLUMN_ROWS)
        .map(paged_task_id)
        .collect();
    let after_release = wait_for_kanban_column(&page, PAGED_COLUMN_LABEL, |probe| {
        let mut distinct = sorted(&probe.cards);
        distinct.dedup();
        probe.present && distinct.len() == probe.cards.len() && probe.cards == expected
    })
    .await;
    let mut distinct = sorted(&after_release.cards);
    distinct.dedup();
    assert_eq!(
        distinct.len(),
        after_release.cards.len(),
        "the refetch replaced the rows the parked page repeats, so no card renders twice: \
         {after_release:?}"
    );
    assert_eq!(
        after_release.cards, expected,
        "the column keeps the refetched rows, including the row the parked page asked for: \
         {after_release:?}"
    );

    // The dropped page still counts as a page the user asked for: its cursor is recorded, and the
    // refetch it triggers re-reads the range that cursor ends at.
    wait_for_api_calls_containing(&server, &tasks_path, range_refetch, refetches + 2);
    let settled = wait_for_kanban_column(&page, PAGED_COLUMN_LABEL, |probe| {
        probe.present && probe.cards == expected
    })
    .await;
    assert_eq!(
        settled.cards, expected,
        "the refetch the drop triggers re-derives the column from the first row: {settled:?}"
    );

    // The stats answer stays parked to the end of the scenario: releasing it rebuilds every column
    // from a fetch of its own, which replaces the list this pin reads.
}

#[test]
fn kanban_refetch_keeps_a_shifted_row() {
    run_scenario(
        "kanban refetch keeps a shifted row",
        scenario_kanban_refetch_keeps_a_shifted_row,
    );
}

async fn scenario_kanban_refetch_keeps_a_shifted_row(harness: Harness) {
    let Harness {
        page,
        server,
        socket,
        origin,
        ..
    } = harness;

    // Setup: a fresh boot, then the fixture project tab and its task list child.
    clear_session(&page).await;
    page.goto(&origin, None)
        .await
        .expect("the SPA origin should load for the shifted row pins");
    expect(page.locator("[data-page=\"projects\"]"))
        .with_timeout(BOOT_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the Projects page should render before the shifted row pins");
    page.locator(format!("[data-project-card=\"{PROJECT_ID}\"]"))
        .first()
        .click(None)
        .await
        .expect("the project card should open its tab");
    wait_for_container(&page, "the project tab open", |probe| {
        probe.wrappers == 1 && probe.active_view == "project"
    })
    .await;
    page.locator("[data-tab-active=\"true\"] [data-panel=\"task-lists\"]")
        .click(None)
        .await
        .expect("the Task Lists pill should be clickable");
    let task_list_card = page.locator(format!(
        "[data-tab-active=\"true\"] [data-task-list-card=\"{TASK_LIST_ID}\"]",
    ));
    expect(task_list_card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the task lists panel should list the fixture task list");
    task_list_card
        .click(None)
        .await
        .expect("the task list card should open its child tab");
    wait_for_container(&page, "the task list tab open", |probe| {
        probe.wrappers == 2 && probe.active_view == "task-list"
    })
    .await;

    // === A refetch that follows a shift keeps every row the user loaded ===
    //
    // The window column serves 72 rows, and the user scrolls for page two, so the column holds rows
    // 0..50. The drift switch then puts two bumped rows at the top of that column: every row below
    // them moves down by two, so the last two held rows sit past the edge of a window as wide as
    // the rows the column holds. The refetch reads a page of room beyond the loaded rows, so those
    // rows stay on screen without a further scroll.
    let tasks_path = format!("task-lists/{TASK_LIST_ID}/tasks");
    wait_for_kanban_column(&page, WINDOW_COLUMN_LABEL, |probe| {
        probe.present && probe.cards.len() == COLUMN_PAGE_SIZE
    })
    .await;
    scroll_kanban_column_to_bottom(&page, WINDOW_COLUMN_LABEL).await;
    let loaded = wait_for_kanban_column(&page, WINDOW_COLUMN_LABEL, |probe| {
        probe.present && probe.cards.len() == WINDOW_COLUMN_LOADED_ROWS
    })
    .await;
    let loaded_rows: Vec<String> = (0..WINDOW_COLUMN_LOADED_ROWS).map(window_task_id).collect();
    assert_eq!(
        loaded.cards, loaded_rows,
        "the column holds both pages it loaded, in the order the stub serves them: {loaded:?}"
    );

    server.set_window_row_drift(true);
    announce_task_update(&server, &socket, &tasks_path, "status=cancelled", TASK_ID);

    // The bumped row at the top is the refetched page, so the pin below reads a settled column.
    let after_event = wait_for_kanban_column(&page, WINDOW_COLUMN_LABEL, |probe| {
        probe.present
            && probe
                .cards
                .first()
                .is_some_and(|id| *id == window_bumped_id(0))
    })
    .await;
    for id in &loaded_rows {
        assert!(
            after_event.cards.contains(id),
            "the refetch keeps {id}, which the shift moved below the loaded row count: \
             {after_event:?}"
        );
    }
    let mut expected: Vec<String> = (0..WINDOW_COLUMN_BUMPED_ROWS)
        .map(window_bumped_id)
        .collect();
    expected.extend((0..WINDOW_COLUMN_LOADED_ROWS).map(window_task_id));
    assert_eq!(
        after_event.cards, expected,
        "the column renders the response the refetch read, which ends at the row its cursor anchors \
         at: {after_event:?}"
    );
}

#[test]
fn kanban_refetch_keeps_rows_after_a_page_flood() {
    run_scenario(
        "kanban refetch keeps rows after a page flood",
        scenario_kanban_refetch_keeps_rows_after_a_page_flood,
    );
}

async fn scenario_kanban_refetch_keeps_rows_after_a_page_flood(harness: Harness) {
    let Harness {
        page,
        server,
        socket,
        origin,
        ..
    } = harness;

    // Setup: a fresh boot, then the fixture project tab and its task list child.
    clear_session(&page).await;
    page.goto(&origin, None)
        .await
        .expect("the SPA origin should load for the page flood pins");
    expect(page.locator("[data-page=\"projects\"]"))
        .with_timeout(BOOT_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the Projects page should render before the page flood pins");
    page.locator(format!("[data-project-card=\"{PROJECT_ID}\"]"))
        .first()
        .click(None)
        .await
        .expect("the project card should open its tab");
    wait_for_container(&page, "the project tab open", |probe| {
        probe.wrappers == 1 && probe.active_view == "project"
    })
    .await;
    page.locator("[data-tab-active=\"true\"] [data-panel=\"task-lists\"]")
        .click(None)
        .await
        .expect("the Task Lists pill should be clickable");
    let task_list_card = page.locator(format!(
        "[data-tab-active=\"true\"] [data-task-list-card=\"{TASK_LIST_ID}\"]",
    ));
    expect(task_list_card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the task lists panel should list the fixture task list");
    task_list_card
        .click(None)
        .await
        .expect("the task list card should open its child tab");
    wait_for_container(&page, "the task list tab open", |probe| {
        probe.wrappers == 2 && probe.active_view == "task-list"
    })
    .await;

    // === A flood of rows above the anchored range loses none of the rows a reader loaded ===
    //
    // The window column serves 72 rows, and the user scrolls for page two, so the column holds rows
    // 0..50. The flood switch then puts 80 rows at the top of that column: more rows than a read
    // that counts from the top of the order can carry, so such a read cannot reach the last of the
    // loaded rows. A range read anchored at the row the column loaded last does, whatever the
    // number of rows above it.
    let tasks_path = format!("task-lists/{TASK_LIST_ID}/tasks");
    wait_for_kanban_column(&page, WINDOW_COLUMN_LABEL, |probe| {
        probe.present && probe.cards.len() == COLUMN_PAGE_SIZE
    })
    .await;
    scroll_kanban_column_to_bottom(&page, WINDOW_COLUMN_LABEL).await;
    let loaded = wait_for_kanban_column(&page, WINDOW_COLUMN_LABEL, |probe| {
        probe.present && probe.cards.len() == WINDOW_COLUMN_LOADED_ROWS
    })
    .await;
    let held: Vec<String> = (0..WINDOW_COLUMN_LOADED_ROWS).map(window_task_id).collect();
    assert_eq!(
        loaded.cards, held,
        "the column holds both pages it loaded, in the order the stub serves them: {loaded:?}"
    );

    server.set_window_flood(true);
    announce_task_update(&server, &socket, &tasks_path, "status=cancelled", TASK_ID);

    // The flood row at the top of a page wider than the first one is the refetched page: a first
    // page carries the flood rows alone, and the pages the column held before the flood start with
    // an own row.
    let after_flood = wait_for_kanban_column(&page, WINDOW_COLUMN_LABEL, |probe| {
        probe.present
            && probe.cards.len() > COLUMN_PAGE_SIZE
            && probe
                .cards
                .first()
                .is_some_and(|id| *id == window_flood_id(0))
    })
    .await;
    let lost: Vec<&String> = held
        .iter()
        .filter(|id| !after_flood.cards.contains(id))
        .collect();
    assert!(
        lost.is_empty(),
        "the refetch keeps every row the user loaded, so a flood above the anchored range loses \
         none of them; these fell out: {lost:?}: {after_flood:?}"
    );
    let mut expected: Vec<String> = (0..WINDOW_COLUMN_FLOODED_ROWS)
        .map(window_flood_id)
        .collect();
    expected.extend((0..WINDOW_COLUMN_LOADED_ROWS).map(window_task_id));
    assert_eq!(
        after_flood.cards, expected,
        "the refetch reads from the top of the order through the row its cursor anchors at: \
         {after_flood:?}"
    );
}

#[test]
fn kanban_inline_subtasks() {
    run_scenario("kanban inline subtasks", scenario_kanban_inline_subtasks);
}

async fn scenario_kanban_inline_subtasks(harness: Harness) {
    let Harness { page, origin, .. } = harness;

    // Setup: a fresh boot, then the fixture project tab and its task list child.
    clear_session(&page).await;
    page.goto(&origin, None)
        .await
        .expect("the SPA origin should load for the inline subtask pins");
    expect(page.locator("[data-page=\"projects\"]"))
        .with_timeout(BOOT_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the Projects page should render before the inline subtask pins");
    page.locator(format!("[data-project-card=\"{PROJECT_ID}\"]"))
        .first()
        .click(None)
        .await
        .expect("the project card should open its tab");
    wait_for_container(&page, "the project tab open", |probe| {
        probe.wrappers == 1 && probe.active_view == "project"
    })
    .await;
    page.locator("[data-tab-active=\"true\"] [data-panel=\"task-lists\"]")
        .click(None)
        .await
        .expect("the Task Lists pill should be clickable");
    let task_list_card = page.locator(format!(
        "[data-tab-active=\"true\"] [data-task-list-card=\"{TASK_LIST_ID}\"]",
    ));
    expect(task_list_card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the task lists panel should list the fixture task list");
    task_list_card
        .click(None)
        .await
        .expect("the task list card should open its child tab");
    wait_for_container(&page, "the task list tab open", |probe| {
        probe.wrappers == 2 && probe.active_view == "task-list"
    })
    .await;

    // === A subtask the column holds renders inline only ===
    //
    // The inline column's page holds one parent beside its two subtasks. The parent's card shows
    // them through its own subtask list, so the column must not add a row for either of them: such
    // a row renders the subtask a second time, outside the card that holds it.
    let column = wait_for_kanban_column(&page, INLINE_COLUMN_LABEL, |probe| {
        probe.present
            && [INLINE_PARENT_ID, INLINE_FIRST_ID, INLINE_SECOND_ID]
                .iter()
                .all(|id| probe.cards.iter().any(|card| card == id))
    })
    .await;

    assert_eq!(
        column.top_level,
        vec![INLINE_PARENT_ID.to_string()],
        "the column renders one top-level card, for the parent its page holds: {column:?}"
    );
    assert_eq!(
        sorted(&column.cards),
        sorted([INLINE_PARENT_ID, INLINE_FIRST_ID, INLINE_SECOND_ID]),
        "each subtask renders once, inside its parent's card: {column:?}"
    );
    assert!(
        column.groups.is_empty(),
        "a subtask whose parent the column holds is no orphan, so no group renders: {column:?}"
    );

    let position = |id: &str| {
        column
            .cards
            .iter()
            .position(|card| card == id)
            .unwrap_or_else(|| panic!("the inline column renders {id}: {column:?}"))
    };
    assert!(
        position(INLINE_PARENT_ID) < position(INLINE_FIRST_ID)
            && position(INLINE_FIRST_ID) < position(INLINE_SECOND_ID),
        "the subtasks render below their parent's card, in the order its list serves them: \
         {column:?}"
    );
}

#[test]
fn kanban_dialog_survives_socket_event() {
    run_scenario(
        "kanban dialog survives a socket event",
        scenario_kanban_dialog_survives_socket_event,
    );
}

async fn scenario_kanban_dialog_survives_socket_event(harness: Harness) {
    let Harness {
        page,
        server,
        socket,
        origin,
        ..
    } = harness;

    // Setup: a fresh boot, then the fixture project tab and its task list child.
    clear_session(&page).await;
    page.goto(&origin, None)
        .await
        .expect("the SPA origin should load for the dialog pins");
    expect(page.locator("[data-page=\"projects\"]"))
        .with_timeout(BOOT_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the Projects page should render before the dialog pins");
    page.locator(format!("[data-project-card=\"{PROJECT_ID}\"]"))
        .first()
        .click(None)
        .await
        .expect("the project card should open its tab");
    wait_for_container(&page, "the project tab open", |probe| {
        probe.wrappers == 1 && probe.active_view == "project"
    })
    .await;
    page.locator("[data-tab-active=\"true\"] [data-panel=\"task-lists\"]")
        .click(None)
        .await
        .expect("the Task Lists pill should be clickable");
    let task_list_card = page.locator(format!(
        "[data-tab-active=\"true\"] [data-task-list-card=\"{TASK_LIST_ID}\"]",
    ));
    expect(task_list_card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the task lists panel should list the fixture task list");
    task_list_card
        .click(None)
        .await
        .expect("the task list card should open its child tab");
    wait_for_container(&page, "the task list tab open", |probe| {
        probe.wrappers == 2 && probe.active_view == "task-list"
    })
    .await;

    // === The column toggle still expands exactly one column ===
    //
    // The toggle's state sits above the board, so a board that no longer rebuilds keeps it: one
    // click widens one column and sets the board's template, a second click puts it back.
    wait_for_kanban_column(&page, PAGED_COLUMN_LABEL, |probe| probe.present).await;
    let collapsed = board_probe(&page).await;
    assert!(
        collapsed.present && collapsed.grid.is_empty(),
        "the board renders with no column expanded before the toggle: {collapsed:?}"
    );
    assert!(
        toggle_kanban_column(&page, PAGED_COLUMN_LABEL).await,
        "each column carries a control that toggles it"
    );
    let expanded = board_probe(&page).await;
    let widened: Vec<&str> = expanded
        .columns
        .iter()
        .filter(|column| column.expanded)
        .map(|column| column.label.as_str())
        .collect();
    assert_eq!(
        widened,
        vec![PAGED_COLUMN_LABEL],
        "one toggle expands one column: {expanded:?}"
    );
    assert!(
        !expanded.grid.is_empty(),
        "an expanded column widens the board template: {expanded:?}"
    );
    assert!(
        toggle_kanban_column(&page, PAGED_COLUMN_LABEL).await,
        "the expanded column carries the control that collapses it"
    );
    let collapsed = board_probe(&page).await;
    assert!(
        collapsed.grid.is_empty(),
        "a second toggle collapses the column again: {collapsed:?}"
    );

    // === A task event leaves the open dialog and the column nodes where they are ===
    //
    // The dialog holds the task a card opened, and the board holds the six column nodes it built. A
    // task event refetches the board's stats, and an answer that rebuilds the board drops both. The
    // pins below read the DOM the event had to leave alone, and the badges the board now derives
    // from the stats record rather than reading once at build time.
    let tasks_path = format!("task-lists/{TASK_LIST_ID}/tasks");
    let stats_path = format!("task-lists/{TASK_LIST_ID}/stats");

    let card = page
        .locator(format!(
            "[data-tab-active=\"true\"] [data-task-card=\"{TASK_ID}\"]",
        ))
        .first();
    expect(card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("a kanban column should render the fixture task's card");
    card.click(None)
        .await
        .expect("the task card should open its detail surface");

    let opened = wait_for_task_dialog(&page, "the card's task selected", |probe| {
        probe.open == 1 && probe.selected == TASK_ID
    })
    .await;
    assert_eq!(
        opened.selected, TASK_ID,
        "the open dialog shows the task the card names: {opened:?}"
    );

    let marked = mark_kanban_columns(&page).await;
    assert_eq!(
        marked, KANBAN_COLUMN_COUNT,
        "the board renders one column node per status before the event"
    );

    let stats_calls = server.api_calls(&stats_path);
    announce_task_update(&server, &socket, &tasks_path, "status=review", TASK_ID);
    wait_for_api_calls(&server, &stats_path, stats_calls + 1);
    settle_frame();

    let after = task_dialog_probe(&page).await;
    assert_eq!(
        after.open, 1,
        "a task event leaves the open detail dialog open: {after:?}"
    );
    assert_eq!(
        after.selected, TASK_ID,
        "the dialog keeps the same task selected across the event: {after:?}"
    );
    assert_eq!(
        after.surfaces, 1,
        "the task list tab holds one detail surface, not one per column: {after:?}"
    );

    let board = board_probe(&page).await;
    assert!(board.present, "the board survives the event: {board:?}");
    assert_eq!(
        board.columns.len(),
        KANBAN_COLUMN_COUNT,
        "the board keeps one column node per status: {board:?}"
    );
    let rebuilt: Vec<&str> = board
        .columns
        .iter()
        .filter(|column| !column.survived)
        .map(|column| column.label.as_str())
        .collect();
    assert!(
        rebuilt.is_empty(),
        "a task event must not remove a column node and build it again; these are fresh: \
         {rebuilt:?}: {board:?}"
    );

    let badge = |label: &str| {
        board
            .columns
            .iter()
            .find(|column| column.label == label)
            .map(|column| column.badge.clone())
            .unwrap_or_default()
    };
    assert_eq!(
        badge(PAGED_COLUMN_LABEL),
        PAGED_COLUMN_STATS.to_string(),
        "the badge reads the stats count, not the column's own list total: {board:?}"
    );
    assert_eq!(
        badge(WINDOW_COLUMN_LABEL),
        WINDOW_COLUMN_ROWS.to_string(),
        "every column badge keeps the stats count its status carries: {board:?}"
    );
}
