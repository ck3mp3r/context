//! Pins the re-anchor rule: which page keeps the first visible item in place when the page size
//! changes.
//!
//! The wasm crate cannot host-link its own test harness, so the hook module is included by path and
//! compiled into this binary: no wasm, no browser, and no DOM.

// The hook module is included whole, so the parts this binary does not pin are dead here.
#![allow(dead_code)]

#[path = "../src/hooks/url_utils.rs"]
mod url_utils;
#[path = "../src/hooks/use_grid_page_size.rs"]
mod use_grid_page_size;
#[path = "../src/hooks/use_pagination.rs"]
mod use_pagination;

use url_utils::*;

use use_grid_page_size::reanchor_page;

#[test]
fn the_same_page_size_keeps_the_page() {
    for page in [0, 1, 3, 8] {
        assert_eq!(
            reanchor_page(page, 12, 12, 100),
            page,
            "a size that did not change moves no page"
        );
    }
}

#[test]
fn an_unknown_total_keeps_the_page() {
    assert_eq!(
        reanchor_page(4, 12, 24, 0),
        4,
        "with no total yet, the page stays where the user left it"
    );
}

#[test]
fn the_first_visible_item_keeps_its_index() {
    assert_eq!(
        reanchor_page(2, 12, 20, 200),
        1,
        "item 24 sits on page 1 of 20, so the view starts at the item the user was looking at"
    );
    assert_eq!(
        reanchor_page(3, 12, 18, 200),
        2,
        "item 36 sits on page 2 of 18"
    );
    assert_eq!(
        reanchor_page(2, 12, 8, 200),
        3,
        "item 24 sits on page 3 of 8, so a smaller page moves the page index up"
    );
}

#[test]
fn a_growing_page_size_pulls_the_last_page_into_range() {
    assert_eq!(
        reanchor_page(2, 12, 24, 30),
        1,
        "the old last page is 30 items over 24, so it re-anchors to the last page instead of past it"
    );
}

#[test]
fn a_page_past_the_end_anchors_to_the_last_item() {
    assert_eq!(
        reanchor_page(5, 12, 12, 25),
        2,
        "a page index the total no longer reaches anchors to the last item, not to nothing"
    );
    assert_eq!(
        reanchor_page(5, 12, 20, 25),
        1,
        "and a size change after that still starts at the last item"
    );
}

#[test]
fn a_count_below_the_new_size_lands_on_page_zero() {
    assert_eq!(
        reanchor_page(1, 12, 24, 5),
        0,
        "five items fit one page of 24, so the view goes to page 0"
    );
    assert_eq!(reanchor_page(0, 12, 24, 5), 0, "and page 0 stays page 0");
}
