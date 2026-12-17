//! The kanban in-place refresh scenarios: what one task event changes, and what it must leave alone.

use crate::fixture::{
    COLUMN_PAGE_SIZE, DONE_COLUMN_LABEL, INLINE_COLLAPSED_ROWS, INLINE_COLUMN_LABEL,
    INLINE_FIRST_ID, INLINE_PARENT_ID, KANBAN_COLUMN_COUNT, ORPHAN_A_FIRST_ID, ORPHAN_PARENT_A_ID,
    PAGED_COLUMN_LABEL, PROMOTED_ROW, REVIEW_COLUMN_LABEL, TASK_ID, TASK_LIST_ID,
    TODO_COLUMN_LABEL, WINDOW_COLUMN_LABEL,
};
use crate::harness::{Harness, run_scenario};
use crate::interaction::{
    announce_task_event, open_fixture_board, settle_frame, wait_for_api_calls_containing,
    wait_for_kanban_column,
};
use crate::static_server::StaticServer;
use crate::stub_data::{
    paged_task_id, paged_task_promoted_record, review_task_record, task_event_frame,
};
use playwright_rs::Page;

/// The task-row fetches a board's columns issue: a first page or a load-more, which carry the page
/// size, and a range read, which carries the anchor. A subtask count fetch carries `limit=1` and a
/// parent's subtask list carries no limit, so neither counts as a column fetch.
pub(crate) fn column_fetches(server: &StaticServer, tasks_path: &str) -> usize {
    server.api_calls_containing(tasks_path, "limit=25")
        + server.api_calls_containing(tasks_path, "before_cursor")
}

/// Waits until every column holds the rows the fixture serves it, so no column fetch is in flight
/// when a pin reads the request log: a fetch that lands after the reading would read as a refetch the
/// event did not cause.
pub(crate) async fn wait_for_board_loaded(page: &Page) {
    wait_for_kanban_column(page, PAGED_COLUMN_LABEL, |probe| {
        probe.cards.len() == COLUMN_PAGE_SIZE
    })
    .await;
    wait_for_kanban_column(page, TODO_COLUMN_LABEL, |probe| probe.cards.len() == 1).await;
    wait_for_kanban_column(page, INLINE_COLUMN_LABEL, |probe| {
        probe.cards.len() == INLINE_COLLAPSED_ROWS
    })
    .await;
    wait_for_kanban_column(page, REVIEW_COLUMN_LABEL, |probe| probe.groups.len() == 2).await;
    wait_for_kanban_column(page, DONE_COLUMN_LABEL, |probe| probe.cards.len() == 1).await;
    wait_for_kanban_column(page, WINDOW_COLUMN_LABEL, |probe| {
        probe.cards.len() == COLUMN_PAGE_SIZE
    })
    .await;
    settle_frame();
}

#[test]
fn kanban_in_place_update() {
    run_scenario("kanban in place update", scenario_kanban_in_place_update);
}

async fn scenario_kanban_in_place_update(harness: Harness) {
    let Harness {
        page,
        server,
        socket,
        origin,
        ..
    } = harness;
    open_fixture_board(&page, &origin).await;

    // === An updated card moves to its sorted place, and no column refetches its rows ===
    //
    // The paged column sorts `priority` ascending, so promoting one loaded row to the top priority
    // puts it first. The event carries the row itself, so the column places it from the payload.
    let tasks_path = format!("task-lists/{TASK_LIST_ID}/tasks");
    let stats_path = format!("task-lists/{TASK_LIST_ID}/stats");
    let promoted = paged_task_id(PROMOTED_ROW);
    wait_for_board_loaded(&page).await;
    let loaded = wait_for_kanban_column(&page, PAGED_COLUMN_LABEL, |probe| {
        probe.present && probe.cards.len() == COLUMN_PAGE_SIZE
    })
    .await;
    assert!(
        loaded.cards.contains(&promoted) && loaded.cards.first() != Some(&promoted),
        "the pin needs the promoted row loaded, and not already first: {loaded:?}"
    );

    let fetches = column_fetches(&server, &tasks_path);
    assert_eq!(
        fetches, KANBAN_COLUMN_COUNT,
        "each column reads its own rows once, and nothing else fetches the board"
    );
    let frame = task_event_frame(
        "TaskUpdated",
        &promoted,
        TASK_LIST_ID,
        "backlog",
        None,
        Some(&paged_task_promoted_record(PROMOTED_ROW)),
    );
    announce_task_event(&server, &socket, &stats_path, &frame);
    let after = wait_for_kanban_column(&page, PAGED_COLUMN_LABEL, |probe| {
        probe.present && probe.cards.first().is_some_and(|card| *card == promoted)
    })
    .await;
    settle_frame();

    let expected: Vec<String> = std::iter::once(promoted.clone())
        .chain(
            loaded
                .cards
                .iter()
                .filter(|card| **card != promoted)
                .cloned(),
        )
        .collect();
    assert_eq!(
        after.cards, expected,
        "the promoted card moves to the front and no other card moves: {after:?}"
    );
    assert_eq!(
        column_fetches(&server, &tasks_path),
        fetches,
        "the event names a column and a row, so no column refetches its task rows"
    );

    // === A deleted row leaves its column without a refetch ===
    //
    // The review column holds the orphaned subtask as a card of its own, so the delete takes that
    // one card away. Its parent is no card of this column, so no parent's subtask list refreshes.
    let review = wait_for_kanban_column(&page, REVIEW_COLUMN_LABEL, |probe| {
        probe.present && probe.cards.iter().any(|card| card == ORPHAN_A_FIRST_ID)
    })
    .await;
    let fetches = column_fetches(&server, &tasks_path);
    let frame = task_event_frame(
        "TaskDeleted",
        ORPHAN_A_FIRST_ID,
        TASK_LIST_ID,
        "review",
        Some(ORPHAN_PARENT_A_ID),
        None,
    );
    announce_task_event(&server, &socket, &stats_path, &frame);
    let after = wait_for_kanban_column(&page, REVIEW_COLUMN_LABEL, |probe| {
        probe.present && !probe.cards.iter().any(|card| card == ORPHAN_A_FIRST_ID)
    })
    .await;
    settle_frame();

    assert!(
        after.cards.len() == review.cards.len() - 1,
        "the delete removes the one card it names: {after:?}"
    );
    assert_eq!(
        column_fetches(&server, &tasks_path),
        fetches,
        "a delete removes a held row in place, so no column refetches its task rows"
    );

    // === A deleted subtask refreshes its parent's card alone ===
    //
    // The inline column holds the subtask's parent as a card, so the event's parent names a card
    // the column shows: that card re-reads its subtasks, and nothing else fetches.
    wait_for_kanban_column(&page, INLINE_COLUMN_LABEL, |probe| {
        probe.present && probe.cards.iter().any(|card| card == INLINE_PARENT_ID)
    })
    .await;
    let parent_fetch = format!("parent_id={INLINE_PARENT_ID}");
    let subtasks = server.api_calls_containing(&tasks_path, &parent_fetch);
    let fetches = column_fetches(&server, &tasks_path);
    let frame = task_event_frame(
        "TaskDeleted",
        INLINE_FIRST_ID,
        TASK_LIST_ID,
        "in_progress",
        Some(INLINE_PARENT_ID),
        None,
    );
    announce_task_event(&server, &socket, &stats_path, &frame);
    wait_for_api_calls_containing(&server, &tasks_path, &parent_fetch, subtasks + 1);
    settle_frame();

    assert_eq!(
        column_fetches(&server, &tasks_path),
        fetches,
        "the parent card refreshes its subtasks, and no column refetches its task rows"
    );
}

#[test]
fn kanban_cross_column_move_socket() {
    run_scenario(
        "kanban cross column move socket",
        scenario_kanban_cross_column_move_socket,
    );
}

async fn scenario_kanban_cross_column_move_socket(harness: Harness) {
    let Harness {
        page,
        server,
        socket,
        origin,
        ..
    } = harness;
    open_fixture_board(&page, &origin).await;

    // === A status move leaves the source column and lands sorted in the destination column ===
    //
    // The fixture task sits in the todo column, and the review column sorts `updated_at`
    // descending. The event's row is newer than every row that column holds, so it lands first, and
    // the four columns the move does not touch fetch nothing at all.
    let tasks_path = format!("task-lists/{TASK_LIST_ID}/tasks");
    let stats_path = format!("task-lists/{TASK_LIST_ID}/stats");
    wait_for_board_loaded(&page).await;
    let source = wait_for_kanban_column(&page, TODO_COLUMN_LABEL, |probe| {
        probe.present && probe.cards.iter().any(|card| card == TASK_ID)
    })
    .await;
    assert_eq!(
        source.cards.len(),
        1,
        "the todo column holds the one fixture task: {source:?}"
    );
    let destination = wait_for_kanban_column(&page, REVIEW_COLUMN_LABEL, |probe| {
        probe.present && probe.groups.len() == 2
    })
    .await;
    assert!(
        !destination.cards.iter().any(|card| card == TASK_ID),
        "the pin needs the review column to hold no card for the task: {destination:?}"
    );

    let fetches = column_fetches(&server, &tasks_path);
    assert_eq!(
        fetches, KANBAN_COLUMN_COUNT,
        "each column reads its own rows once, and nothing else fetches the board"
    );
    let moved = review_task_record(TASK_ID, None, "E2E Fixture Task", "2026-01-01 00:06:00");
    let frame = task_event_frame(
        "TaskUpdated",
        TASK_ID,
        TASK_LIST_ID,
        "review",
        None,
        Some(&moved),
    );
    announce_task_event(&server, &socket, &stats_path, &frame);

    let source_after = wait_for_kanban_column(&page, TODO_COLUMN_LABEL, |probe| {
        probe.present && probe.cards.is_empty()
    })
    .await;
    let destination_after = wait_for_kanban_column(&page, REVIEW_COLUMN_LABEL, |probe| {
        probe.cards.first().is_some_and(|card| card == TASK_ID)
    })
    .await;
    settle_frame();

    assert!(
        !source_after.cards.iter().any(|card| card == TASK_ID),
        "the card leaves the source column: {source_after:?}"
    );
    let mut expected = vec![TASK_ID.to_string()];
    expected.extend(destination.cards.iter().cloned());
    assert_eq!(
        destination_after.cards, expected,
        "the card lands where the destination's own sort holds it, and no other card moves: \
         {destination_after:?}"
    );
    assert_eq!(
        column_fetches(&server, &tasks_path),
        fetches,
        "a cross-column move touches two columns in place, so no column refetches its task rows"
    );
}
