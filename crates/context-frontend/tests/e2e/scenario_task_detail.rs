//! The task detail pane's metadata band: it pins under the title banner, above the description's
//! scroll area, and carries the fields the task holds.

use playwright_rs::{Page, Viewport, expect};

use crate::fixture::{ORPHAN_PARENT_A_ID, TASK_ID, UI_TIMEOUT};
use crate::harness::{Harness, run_scenario};
use crate::interaction::{open_fixture_board, wait_for_task_dialog};
use crate::probes::{SCROLL_TASK_DESCRIPTION, task_dialog_probe};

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
