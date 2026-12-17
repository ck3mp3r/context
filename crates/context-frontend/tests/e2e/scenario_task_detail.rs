//! The task detail pane: its metadata band pins under the title banner, above the description's
//! scroll area and carries the fields the task holds, and every card of its sidebar shows the
//! status the card's task holds.

use playwright_rs::{Page, Viewport, expect};

use crate::fixture::{
    INLINE_FIRST_ID, INLINE_PARENT_ID, INLINE_SECOND_ID, ORPHAN_PARENT_A_ID, TASK_ID, UI_TIMEOUT,
};
use crate::harness::{Harness, run_scenario};
use crate::interaction::{open_fixture_board, wait_for_task_dialog};
use crate::probes::{
    SCROLL_TASK_DESCRIPTION, TaskDialogCardProbe, board_status_badges, task_dialog_probe,
};

#[test]
fn task_detail_metadata_band() {
    run_scenario(
        "task detail metadata band",
        scenario_task_detail_metadata_band,
    );
}

async fn scenario_task_detail_metadata_band(harness: Harness) {
    let Harness { page, origin, .. } = harness;
    open_fixture_board(&page, &origin).await;
    click_card(&page, &format!("[data-task-card=\"{TASK_ID}\"]")).await;

    // === The band pins under the banner, and the description scrolls beneath it ===
    let opened = wait_for_task_dialog(&page, "the metadata band under the banner", |probe| {
        probe.open == 1
            && probe.selected == TASK_ID
            && probe.pane
            && probe.band
            && probe.sections.len() == 3
    })
    .await;

    assert_eq!(
        opened.sections,
        vec!["banner", "band", "description"],
        "the pane must paint the banner, then the metadata band, then the description: {opened:?}"
    );

    // The banner keeps the status badge and loses the priority badge, which the band carries.
    assert_eq!(
        opened.banner_status, 1,
        "the banner carries the status badge: {opened:?}"
    );
    assert_eq!(
        opened.banner_priority, 0,
        "the banner carries no priority badge: {opened:?}"
    );
    assert_eq!(
        opened.band_priority, 1,
        "the band carries the priority badge: {opened:?}"
    );

    // The band carries every field the fixture task holds.
    for field in ["refs", "tags", "priority", "timestamps"] {
        assert!(
            opened.band_fields.iter().any(|carried| carried == field),
            "the band must carry the {field} group, got {:?}",
            opened.band_fields
        );
    }

    // The band's bottom edge paints above the pane's fold, so it reads without scrolling.
    assert!(
        opened.band_top >= opened.pane_top,
        "the band starts inside the pane, got band {}-{} inside pane {}-{}",
        opened.band_top,
        opened.band_bottom,
        opened.pane_top,
        opened.pane_bottom
    );
    assert!(
        opened.band_bottom <= opened.pane_bottom,
        "the band's bottom edge must paint above the pane's fold, got band bottom {} against pane \
         bottom {}",
        opened.band_bottom,
        opened.pane_bottom
    );

    // The description scrolls in its own area, and the band stays where it was.
    assert!(
        opened.scroll_range > 0.0,
        "the fixture description must overflow the pane's scroll area: {opened:?}"
    );
    let scrolled_by: f64 = page
        .evaluate(SCROLL_TASK_DESCRIPTION, None::<&()>)
        .await
        .expect("the page should scroll the description to its end");
    assert!(
        scrolled_by > 0.0,
        "the description scroll area must move, got {scrolled_by}px"
    );

    let scrolled = task_dialog_probe(&page).await;
    assert!(
        scrolled.scrolled > 0.0,
        "the description keeps the offset it scrolled to: {scrolled:?}"
    );
    assert_eq!(
        (scrolled.band_top, scrolled.band_bottom),
        (opened.band_top, opened.band_bottom),
        "the band must not move while the description scrolls: {scrolled:?}"
    );
    assert_eq!(
        scrolled.sections, opened.sections,
        "scrolling the description must not move a section: {scrolled:?}"
    );
    assert!(
        scrolled.band_bottom <= scrolled.pane_bottom,
        "the scrolled band still paints above the pane's fold: {scrolled:?}"
    );

    // A short viewport keeps the band above the fold: the pane scales with the viewport, and the
    // banner plus the band still fit inside it.
    page.set_viewport_size(Viewport {
        width: 1280,
        height: 600,
    })
    .await
    .expect("the page should take a short viewport");
    let short = task_dialog_probe(&page).await;
    assert!(
        short.band_bottom <= short.pane_bottom,
        "the band's bottom edge must stay above the fold on a short viewport, got band bottom {} \
         against pane bottom {}",
        short.band_bottom,
        short.pane_bottom
    );
}

#[test]
fn task_detail_band_omits_absent_fields() {
    run_scenario(
        "task detail band omits absent fields",
        scenario_task_detail_band_omits_absent_fields,
    );
}

async fn scenario_task_detail_band_omits_absent_fields(harness: Harness) {
    let Harness { page, origin, .. } = harness;
    open_fixture_board(&page, &origin).await;

    // The review column's orphan group names a parent the stub serves without an external ref, so
    // its band carries one field fewer than the fixture task's.
    click_card(
        &page,
        &format!("[data-mini-parent=\"{ORPHAN_PARENT_A_ID}\"]"),
    )
    .await;

    let opened = wait_for_task_dialog(&page, "the band of a task that carries no ref", |probe| {
        probe.open == 1 && probe.selected == ORPHAN_PARENT_A_ID && probe.pane && probe.band
    })
    .await;

    assert!(
        !opened.band_fields.iter().any(|carried| carried == "refs"),
        "a task with no external ref shows no ref group, got {:?}",
        opened.band_fields
    );
    assert!(
        !opened.band_fields.iter().any(|carried| carried.is_empty()),
        "the band must render no empty group, got {:?}",
        opened.band_fields
    );
    for field in ["tags", "priority", "timestamps"] {
        assert!(
            opened.band_fields.iter().any(|carried| carried == field),
            "the band must carry the {field} group, got {:?}",
            opened.band_fields
        );
    }
    assert!(
        opened.band_bottom <= opened.pane_bottom,
        "the band's bottom edge must paint above the pane's fold: {opened:?}"
    );
}

#[test]
fn task_detail_sidebar_status_badge() {
    run_scenario(
        "task detail sidebar status badge",
        scenario_task_detail_sidebar_status_badge,
    );
}

async fn scenario_task_detail_sidebar_status_badge(harness: Harness) {
    let Harness { page, origin, .. } = harness;
    open_fixture_board(&page, &origin).await;

    // === The board's own cards carry no status badge ===
    //
    // The badge is the dialog sidebar's alone: the columns paint the status they are named for, so
    // their cards keep the rendering they had.
    assert_eq!(
        board_status_badges(&page).await,
        0,
        "the board's cards carry no status badge"
    );

    // === The entry card of the sidebar prints its task's status ===
    //
    // The fixture task is the only card the dialog holds: it names no parent, so the sidebar lists
    // it alone.
    click_card(&page, &format!("[data-task-card=\"{TASK_ID}\"]")).await;
    let opened = wait_for_task_dialog(&page, "the entry card of the sidebar", |probe| {
        probe.open == 1 && probe.selected == TASK_ID && probe.sidebar.len() == 1
    })
    .await;

    assert_eq!(
        badge_of(&opened.sidebar, TASK_ID).as_deref(),
        Some("Todo"),
        "the entry card prints the status its task holds, which the fixture serves as todo: {opened:?}"
    );
}

#[test]
fn task_detail_child_cards_status_badges() {
    run_scenario(
        "task detail child cards status badges",
        scenario_task_detail_child_cards_status_badges,
    );
}

async fn scenario_task_detail_child_cards_status_badges(harness: Harness) {
    let Harness { page, origin, .. } = harness;
    open_fixture_board(&page, &origin).await;

    // === Every child card of the sidebar prints its own status ===
    //
    // The inline column holds one parent beside its two subtasks, and the stub serves those
    // subtasks in two different statuses, so a badge that copies the parent's status is told apart
    // from one that reads the card's own.
    click_card(
        &page,
        &format!("[data-tab-active=\"true\"] [data-task-card=\"{INLINE_PARENT_ID}\"]"),
    )
    .await;
    let opened = wait_for_task_dialog(&page, "the parent card and its two child cards", |probe| {
        probe.open == 1 && probe.selected == INLINE_PARENT_ID && probe.sidebar.len() == 3
    })
    .await;

    assert_eq!(
        opened
            .sidebar
            .iter()
            .map(|card| card.id.as_str())
            .collect::<Vec<_>>(),
        vec![INLINE_PARENT_ID, INLINE_FIRST_ID, INLINE_SECOND_ID],
        "the sidebar pins the entry task above its children: {opened:?}"
    );
    assert_eq!(
        badge_of(&opened.sidebar, INLINE_PARENT_ID).as_deref(),
        Some("In Progress"),
        "the entry card prints the parent's status: {opened:?}"
    );
    assert_eq!(
        badge_of(&opened.sidebar, INLINE_FIRST_ID).as_deref(),
        Some("In Progress"),
        "the first child card prints the status its own task holds: {opened:?}"
    );
    assert_eq!(
        badge_of(&opened.sidebar, INLINE_SECOND_ID).as_deref(),
        Some("Todo"),
        "the second child card prints the status its own task holds, which is not the parent's: \
         {opened:?}"
    );
}

/// The status badge one sidebar card prints, or `None` when the sidebar holds no card of that task.
fn badge_of(cards: &[TaskDialogCardProbe], id: &str) -> Option<String> {
    cards
        .iter()
        .find(|card| card.id == id)
        .map(|card| card.badge.clone())
}

/// Clicks one card of the fixture board, once that card paints.
async fn click_card(page: &Page, selector: &str) {
    let card = page.locator(selector).first();
    expect(card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the board should render the card the scenario opens");
    card.click(None)
        .await
        .expect("the card should open its detail surface");
}
