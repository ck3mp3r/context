//! The kanban expand scenarios: a parent card starts collapsed, its count badge opens it, and a
//! task event leaves the state the user set alone.

use crate::fixture::{
    INLINE_COLLAPSED_ROWS, INLINE_COLUMN_LABEL, INLINE_COLUMN_ROWS, INLINE_FIRST_ID,
    INLINE_PARENT_ID, INLINE_SECOND_ID, REVIEW_COLUMN_LABEL, TASK_LIST_ID,
};
use crate::harness::{Harness, run_scenario};
use crate::interaction::{
    announce_task_event, open_fixture_board, settle_frame, wait_for_kanban_column,
};
use crate::probes::{card_marked, mark_card, toggle_card_subtasks};
use crate::stub_data::{inline_task_record, task_event_frame};

#[test]
fn kanban_parents_collapsed_by_default() {
    run_scenario(
        "kanban parents collapsed by default",
        scenario_kanban_parents_collapsed_by_default,
    );
}

async fn scenario_kanban_parents_collapsed_by_default(harness: Harness) {
    let Harness { page, origin, .. } = harness;
    open_fixture_board(&page, &origin).await;

    // === A parent card starts collapsed, its subtasks behind a count badge ===
    //
    // The inline column's page holds one parent beside its two subtasks. The card paints the parent
    // alone and puts the count on a control, so the subtasks stay off the board until the user asks
    // for them. The wait is on the control: it paints once the card's own count of its subtasks
    // lands.
    let column = wait_for_kanban_column(&page, INLINE_COLUMN_LABEL, |probe| {
        probe.present && probe.toggles.len() == INLINE_COLLAPSED_ROWS
    })
    .await;

    assert_eq!(
        column.cards,
        vec![INLINE_PARENT_ID.to_string()],
        "the collapsed card paints the parent alone: {column:?}"
    );
    assert_eq!(
        column.toggles.len(),
        INLINE_COLLAPSED_ROWS,
        "the parent's count badge is the one control the column carries: {column:?}"
    );
    let toggle = &column.toggles[0];
    assert_eq!(
        toggle.card, INLINE_PARENT_ID,
        "the control names the card it opens: {column:?}"
    );
    assert!(!toggle.expanded, "the card starts collapsed: {column:?}");
    assert!(
        toggle.label.contains("2 subtasks"),
        "the badge counts the subtasks the card holds: {column:?}"
    );

    // === A card with no subtasks carries no control ===
    //
    // The review column holds a parent of its own whose page carries no subtask, so its badge line
    // carries no count and its card no control. The column's orphan groups keep rendering their
    // subtasks, under a mini parent card that carries no control of its own.
    let review = wait_for_kanban_column(&page, REVIEW_COLUMN_LABEL, |probe| {
        probe.present
            && probe.groups.len() == 2
            && probe.groups.iter().all(|group| !group.mini.is_empty())
    })
    .await;
    assert!(
        review.toggles.is_empty(),
        "no card of the review column carries a subtask control: {review:?}"
    );
    let slivers: usize = review.groups.iter().map(|group| group.cards.len()).sum();
    assert_eq!(
        slivers, 3,
        "an orphan group renders every subtask that names its parent, with no control to hide \
         them: {review:?}"
    );
}

#[test]
fn kanban_parent_toggle_expand() {
    run_scenario(
        "kanban parent toggle expand",
        scenario_kanban_parent_toggle_expand,
    );
}

async fn scenario_kanban_parent_toggle_expand(harness: Harness) {
    let Harness { page, origin, .. } = harness;
    open_fixture_board(&page, &origin).await;

    // === The count badge opens the card, and closes it again ===
    //
    // The control the badge carries is the card's one toggle: a click renders the card's subtasks,
    // and a second click takes them away.
    wait_for_kanban_column(&page, INLINE_COLUMN_LABEL, |probe| {
        probe.present && probe.toggles.len() == INLINE_COLLAPSED_ROWS
    })
    .await;

    assert!(
        toggle_card_subtasks(&page, INLINE_PARENT_ID).await,
        "the collapsed card carries the control that opens it"
    );
    let opened = wait_for_kanban_column(&page, INLINE_COLUMN_LABEL, |probe| {
        probe.cards.len() == INLINE_COLUMN_ROWS
    })
    .await;
    assert_eq!(
        opened.cards,
        vec![
            INLINE_PARENT_ID.to_string(),
            INLINE_FIRST_ID.to_string(),
            INLINE_SECOND_ID.to_string(),
        ],
        "the card renders its subtasks below itself, in the order its list serves them: {opened:?}"
    );
    assert!(
        opened.toggles.iter().all(|toggle| toggle.expanded),
        "the control reports the card open: {opened:?}"
    );

    assert!(
        toggle_card_subtasks(&page, INLINE_PARENT_ID).await,
        "the open card carries the control that closes it"
    );
    let closed = wait_for_kanban_column(&page, INLINE_COLUMN_LABEL, |probe| {
        probe.present && probe.cards.len() == INLINE_COLLAPSED_ROWS
    })
    .await;
    assert_eq!(
        closed.cards,
        vec![INLINE_PARENT_ID.to_string()],
        "a second click takes the subtasks away: {closed:?}"
    );
    assert!(
        closed.toggles.iter().all(|toggle| !toggle.expanded),
        "the control reports the card collapsed: {closed:?}"
    );
}

#[test]
fn kanban_expand_survives_socket_event() {
    run_scenario(
        "kanban expand survives a socket event",
        scenario_kanban_expand_survives_socket_event,
    );
}

async fn scenario_kanban_expand_survives_socket_event(harness: Harness) {
    let Harness {
        page,
        server,
        socket,
        origin,
        ..
    } = harness;
    open_fixture_board(&page, &origin).await;

    // === A task event leaves the open card open ===
    //
    // The expand state sits above the cards, so a card built again for the row an event names still
    // renders the subtasks the user asked for. The event renames the parent and carries a newer
    // stamp, so the row's key changes and the column builds the card again.
    wait_for_kanban_column(&page, INLINE_COLUMN_LABEL, |probe| {
        probe.present && probe.toggles.len() == INLINE_COLLAPSED_ROWS
    })
    .await;
    assert!(
        toggle_card_subtasks(&page, INLINE_PARENT_ID).await,
        "the collapsed card carries the control that opens it"
    );
    wait_for_kanban_column(&page, INLINE_COLUMN_LABEL, |probe| {
        probe.cards.len() == INLINE_COLUMN_ROWS
    })
    .await;
    assert!(
        mark_card(&page, INLINE_PARENT_ID).await,
        "the column holds the card the event is about to replace"
    );

    let stats_path = format!("task-lists/{TASK_LIST_ID}/stats");
    let renamed = inline_task_record(
        INLINE_PARENT_ID,
        None,
        "E2E Inline Parent Renamed",
        "2026-01-01 00:09:00",
    );
    let frame = task_event_frame(
        "TaskUpdated",
        INLINE_PARENT_ID,
        TASK_LIST_ID,
        "in_progress",
        None,
        Some(&renamed),
    );
    announce_task_event(&server, &socket, &stats_path, &frame);

    let after = wait_for_kanban_column(&page, INLINE_COLUMN_LABEL, |probe| {
        probe.cards.len() == INLINE_COLUMN_ROWS
            && probe
                .toggles
                .iter()
                .any(|toggle| toggle.card == INLINE_PARENT_ID && toggle.expanded)
    })
    .await;
    settle_frame();

    assert_eq!(
        after.cards,
        vec![
            INLINE_PARENT_ID.to_string(),
            INLINE_FIRST_ID.to_string(),
            INLINE_SECOND_ID.to_string(),
        ],
        "the event leaves the card open, with its subtasks where they were: {after:?}"
    );
    assert!(
        !card_marked(&page, INLINE_PARENT_ID).await,
        "the renamed row builds its card again, so the state that keeps it open sits above the \
         card"
    );
}
