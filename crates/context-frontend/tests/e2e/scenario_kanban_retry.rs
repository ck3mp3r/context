//! The kanban load-more race: what a column does when a page response is overtaken.

use crate::fixture::{KANBAN_COLUMN_COUNT, PAGED_COLUMN_LABEL, PAGED_COLUMN_ROWS, TASK_LIST_ID};
use crate::harness::{Harness, run_scenario};
use crate::interaction::{
    open_fixture_board, scroll_kanban_column_to_bottom, settle_frame,
    wait_for_api_calls_containing, wait_for_kanban_column,
};
use crate::probes::sorted;
use crate::scenario_kanban_refresh::{column_fetches, wait_for_board_loaded};
use crate::stub_data::paged_task_id;

#[test]
fn kanban_load_more_race() {
    run_scenario("kanban load-more race", scenario_kanban_load_more_race);
}

async fn scenario_kanban_load_more_race(harness: Harness) {
    let Harness {
        page,
        server,
        origin,
        ..
    } = harness;
    open_fixture_board(&page, &origin).await;
    wait_for_board_loaded(&page).await;

    // === A load-more a later read overtakes retries one anchored range read ===
    //
    // The column's first load-more response parks in the server, so the column still has room for a
    // second load-more while the first is in flight: the in-flight gate admits two. The second read
    // is issued after the first, so it carries the later epoch, and the parked response arrives
    // after that epoch moved. The column drops the parked rows, keeps the cursor they read, and asks
    // for the range read that serves them again.
    //
    // The two page reads name the same cursor, so they are the same request, and the browser serves
    // one at a time: the second leaves once the parked one has waited out its collapse stall
    // (measured at 20 s here). The park is what keeps that order deterministic, so the waits below
    // read the state the race must reach instead of racing the browser.
    let tasks_path = format!("task-lists/{TASK_LIST_ID}/tasks");
    let load_more = ["status=backlog", "after_cursor="];
    let fetches = column_fetches(&server, &tasks_path);
    assert_eq!(
        fetches, KANBAN_COLUMN_COUNT,
        "each column reads its own first page once, and nothing else fetches the board"
    );

    server.park_next(&load_more);
    scroll_kanban_column_to_bottom(&page, PAGED_COLUMN_LABEL).await;
    server.wait_for_parked();
    assert_eq!(
        server.api_calls_containing(&tasks_path, "after_cursor"),
        1,
        "the parked request is the column's first load-more, so the read that overtakes it is the \
         second one"
    );

    scroll_kanban_column_to_bottom(&page, PAGED_COLUMN_LABEL).await;
    let overtaking = wait_for_kanban_column(&page, PAGED_COLUMN_LABEL, |probe| {
        probe.present && probe.cards.len() == PAGED_COLUMN_ROWS
    })
    .await;
    assert_eq!(
        overtaking.cards.len(),
        PAGED_COLUMN_ROWS,
        "the second load-more appends the page it read: {overtaking:?}"
    );
    assert_eq!(
        server.api_calls_containing(&tasks_path, "after_cursor"),
        2,
        "the scroll gate admits the second load-more beside the pending one, and no third read"
    );

    server.release_parked();
    wait_for_api_calls_containing(&server, &tasks_path, "before_cursor", 1);
    settle_frame();

    // === The range read leaves every loaded row on screen, and asks for no second read ===
    //
    // The dropped response recorded the cursor of the page it read, so the retried read is anchored
    // at that row and serves every row from the top of the column through it. The column merges the
    // served rows with the ones it holds, so no row it loaded disappears, and the response applies,
    // which empties the retry budget.
    let raced = wait_for_kanban_column(&page, PAGED_COLUMN_LABEL, |probe| {
        probe.present && probe.cards.len() == PAGED_COLUMN_ROWS
    })
    .await;
    let expected: Vec<String> = (0..PAGED_COLUMN_ROWS).map(paged_task_id).collect();
    assert_eq!(
        sorted(&raced.cards),
        sorted(expected),
        "the retried range read re-serves every row the column loaded: {raced:?}"
    );
    assert_eq!(
        server.api_calls_containing(&tasks_path, "before_cursor"),
        1,
        "one overtaken load-more asks for one range read, and the read that applies asks for no \
         second one"
    );
    assert_eq!(
        column_fetches(&server, &tasks_path),
        fetches + 3,
        "the race costs two page reads and one range read, and no further fetch"
    );
}
