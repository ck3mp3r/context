//! The measured page size: the notes grid fetches the card count its viewport fits, keeps the first
//! visible item in place when a resize changes that count, and fetches nothing when a layout event
//! measures the count it already holds.

use playwright_rs::{Page, Viewport, expect};

use crate::fixture::{BOOT_TIMEOUT, UI_TIMEOUT};
use crate::harness::{Harness, run_scenario};
use crate::interaction::{
    clear_session, settle_frame, wait_for_api_calls, wait_for_api_calls_containing,
};

/// The notes list endpoint, relative to the stub's API prefix.
const NOTES_PATH: &str = "notes";

/// The width whose Tailwind `xl` breakpoint lays the notes grid out in four columns.
const WIDE_WIDTH: u32 = 1300;

/// The width whose Tailwind `md` breakpoint lays the notes grid out in two columns.
const NARROW_WIDTH: u32 = 900;

/// A width in the same Tailwind band as `NARROW_WIDTH`: the container keeps its width there, so the
/// grid keeps the width and the column count the narrower viewport gave it.
const SAME_BAND_WIDTH: u32 = 950;

/// The height every viewport of this scenario holds. One row of cards fits below the grid's top
/// edge at this height, so the measured card count is the column count alone.
const VIEWPORT_HEIGHT: u32 = 720;

/// The page size the first fetch carries, before the grid exists to measure anything.
const FALLBACK_PAGE_SIZE: usize = 12;

/// The card count a `WIDE_WIDTH` viewport fits: four columns of one row.
const WIDE_PAGE_SIZE: usize = 4;

/// The card count a `NARROW_WIDTH` viewport fits: two columns of one row.
const NARROW_PAGE_SIZE: usize = 2;

#[test]
fn page_size_measured_from_viewport() {
    run_scenario(
        "page size measured from viewport",
        scenario_page_size_measured_from_viewport,
    );
}

async fn scenario_page_size_measured_from_viewport(harness: Harness) {
    let Harness {
        page,
        server,
        origin,
        ..
    } = harness;

    // === The first fetch carries the fallback page size ===
    //
    // The grid measures nothing before it has rendered a card, so the notes list asks for the
    // fallback count first. The viewport is set before the list opens, so the measurement that
    // follows is the scenario's and not the browser default.
    clear_session(&page).await;
    page.goto(&origin, None)
        .await
        .expect("the SPA origin should load for the page size pins");
    expect(page.locator("[data-page=\"projects\"]"))
        .with_timeout(BOOT_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the Projects page should render before the notes list opens");
    page.set_viewport_size(Viewport {
        width: WIDE_WIDTH,
        height: VIEWPORT_HEIGHT,
    })
    .await
    .expect("the page should take the wide viewport");

    open_notes_home(&page).await;
    wait_for_api_calls(&server, NOTES_PATH, 1);
    assert_eq!(
        server.api_calls_containing(NOTES_PATH, &page_needle(FALLBACK_PAGE_SIZE, 0)),
        1,
        "the first notes fetch asks for the fallback page size of {FALLBACK_PAGE_SIZE} at offset 0"
    );

    // === The mounted grid measures the viewport and refetches with the measured size ===
    //
    // A `WIDE_WIDTH` viewport is in the Tailwind `xl` band, so the grid lays out four columns, and
    // one row of cards fits below the grid's top edge in the `VIEWPORT_HEIGHT` height: the grid
    // measures 4 cards. The stub holds more notes than that, so the fallback page renders the full
    // first row.
    wait_for_api_calls(&server, NOTES_PATH, 2);
    assert_eq!(
        server.api_calls_containing(NOTES_PATH, &page_needle(WIDE_PAGE_SIZE, 0)),
        1,
        "the measured size replaces the fallback: the second notes fetch asks for the \
         {WIDE_PAGE_SIZE} cards a {WIDE_WIDTH}x{VIEWPORT_HEIGHT} viewport fits"
    );

    // === A page the user turned to keeps its first item when the size changes ===
    //
    // At four cards a page, the second page starts at item 4. The narrower viewport is in the `md`
    // band, so the grid measures two columns, and re-anchoring keeps item 4 as the first item: the
    // page becomes page 2 of two cards, which is an offset of 4 again.
    let next = page.locator("button:has-text(\"Next\")").first();
    expect(next.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the notes list should offer a following page");
    next.click(None)
        .await
        .expect("the next page should be reachable");
    wait_for_api_calls_containing(
        &server,
        NOTES_PATH,
        &page_needle(WIDE_PAGE_SIZE, WIDE_PAGE_SIZE),
        1,
    );

    page.set_viewport_size(Viewport {
        width: NARROW_WIDTH,
        height: VIEWPORT_HEIGHT,
    })
    .await
    .expect("the page should take the narrow viewport");
    let reanchored = page_needle(NARROW_PAGE_SIZE, WIDE_PAGE_SIZE);
    wait_for_api_calls_containing(&server, NOTES_PATH, &reanchored, 1);
    assert_eq!(
        server.api_calls_containing(NOTES_PATH, &reanchored),
        1,
        "the resize refetches the re-anchored page: {NARROW_PAGE_SIZE} cards at offset \
         {WIDE_PAGE_SIZE}, which is the item the old page started at"
    );
    assert!(
        page.url().ends_with("/notes?page=2"),
        "the re-anchor writes the page it lands on, got {}",
        page.url()
    );

    // === A layout event that measures the size the grid holds fetches nothing ===
    //
    // `SAME_BAND_WIDTH` sits in the `md` band beside `NARROW_WIDTH`, so the container keeps its
    // width and the grid keeps two columns. The resize fires the window listener, the measurement
    // runs, and the count it reads equals the one the grid already holds.
    let before = server.api_calls(NOTES_PATH);
    page.set_viewport_size(Viewport {
        width: SAME_BAND_WIDTH,
        height: VIEWPORT_HEIGHT,
    })
    .await
    .expect("the page should take the same-band viewport");
    settle_frame();
    assert_eq!(
        server.api_calls(NOTES_PATH),
        before,
        "a resize that measures the size the grid already holds must fetch nothing"
    );
}

/// Opens the notes home from the chrome nav, where the notes list mounts.
async fn open_notes_home(page: &Page) {
    page.locator("nav a[href=\"/notes\"]")
        .first()
        .click(None)
        .await
        .expect("the Notes nav link should reach the notes home");
    expect(page.locator("[data-page=\"notes\"]"))
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the notes home should render its list");
}

/// The query fragment one notes fetch carries for a page size and an item offset.
///
/// The fragment ends with the `&` that separates it from the sort parameters, so
/// `limit=4&offset=4&` matches no `limit=40` and no `offset=40`.
fn page_needle(limit: usize, offset: usize) -> String {
    format!("limit={limit}&offset={offset}&")
}
