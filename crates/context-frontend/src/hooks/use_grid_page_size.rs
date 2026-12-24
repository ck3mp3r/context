use std::collections::HashMap;
use std::time::Duration;

use leptos::prelude::*;
use leptos_router::hooks::{use_location, use_navigate, use_query_map};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;

use super::build_url_with_params;
use super::use_pagination::{use_pagination, use_pagination_in_memory};

// region: --- Types

/// The page size every grid fetches with before the viewport is measured.
pub const DEFAULT_GRID_PAGE_SIZE: usize = 12;

/// Where a grid keeps its page index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridPageAnchor {
    /// The page index lives in the URL query (`?page=N`).
    Url,
    /// The page index lives in per-tab memory and never enters the URL.
    Memory,
}

/// Return type for use_grid_page_size hook.
pub struct UseGridPageSize {
    pub page: ReadSignal<usize>,
    pub on_prev: Callback<()>,
    pub on_next: Callback<()>,
    /// The measured card count per page, starting at [`DEFAULT_GRID_PAGE_SIZE`].
    pub page_size: RwSignal<usize>,
    /// The total the grid's last fetch reported; the page writes `paginated.total` here.
    pub total: RwSignal<usize>,
    /// Attach to the grid element. The hook measures it and re-measures it on resize.
    pub grid_ref: NodeRef<leptos::html::Div>,
}

// endregion: --- Types

/// Pagination whose page size follows the viewport, keeping the first visible item in place.
///
/// The page size starts at [`DEFAULT_GRID_PAGE_SIZE`] and follows the measured card count once the
/// grid mounts. A size change re-anchors the page: the item the user was looking at stays the
/// first item of the page.
pub fn use_grid_page_size(anchor: GridPageAnchor) -> UseGridPageSize {
    let pagination = match anchor {
        GridPageAnchor::Url => use_pagination(),
        GridPageAnchor::Memory => use_pagination_in_memory(),
    };
    let page = pagination.page;
    let set_page = pagination.set_page;
    let on_prev = pagination.on_prev;
    let on_next = pagination.on_next;

    let page_size = RwSignal::new(DEFAULT_GRID_PAGE_SIZE);
    let total = RwSignal::new(0usize);
    let grid_ref = NodeRef::<leptos::html::Div>::new();

    let anchor_page: Callback<usize> = match anchor {
        GridPageAnchor::Url => {
            let navigate = use_navigate();
            let location = use_location();
            let query = use_query_map();
            Callback::new(move |new_page: usize| {
                if new_page == page.get_untracked() {
                    // The URL already names this page, so navigating would only add a history entry.
                    return;
                }
                let updates: HashMap<String, Option<String>> = if new_page == 0 {
                    // The clean-URL rule: page 0 carries no page param.
                    [("page".to_string(), None)].into()
                } else {
                    [("page".to_string(), Some(new_page.to_string()))].into()
                };
                let url =
                    build_url_with_params(location.pathname.get(), query.read().clone(), updates);
                navigate(&url, Default::default());
            })
        }
        GridPageAnchor::Memory => Callback::new(move |new_page: usize| set_page.set(new_page)),
    };

    // Re-anchor only when the size changed and the total is known. The first run records the
    // starting size, so a grid that mounts at the default size refetches only if the measurement
    // differs.
    Effect::new(move |previous_size: Option<usize>| -> usize {
        let size = page_size.get();
        if let Some(old_size) = previous_size
            && old_size != size
        {
            let total = total.get_untracked();
            if total > 0 {
                let new_page = reanchor_page(page.get_untracked(), old_size, size, total);
                anchor_page.run(new_page);
            }
        }
        size
    });

    // The observer and the listener outlive one grid mount: the grid unmounts on every fetch.
    let observer_slot = StoredValue::new_local(None::<web_sys::ResizeObserver>);
    let schedule_slot = StoredValue::new_local(None::<Closure<dyn FnMut()>>);
    let timer_slot = StoredValue::new_local(None::<TimeoutHandle>);

    Effect::new(move |_| {
        let Some(grid) = grid_ref.get() else { return };
        let Some(window) = web_sys::window() else {
            return;
        };

        measure_and_set(&grid, &window, page_size);

        // Resize events arrive in bursts; one measurement after the burst is enough.
        let schedule_grid = grid.clone();
        let schedule = Closure::<dyn FnMut()>::new(move || {
            clear_pending_timer(timer_slot);
            let grid = schedule_grid.clone();
            let handle = set_timeout_with_handle(
                move || {
                    timer_slot.set_value(None);
                    let Some(window) = web_sys::window() else {
                        return;
                    };
                    measure_and_set(&grid, &window, page_size);
                },
                RESIZE_DEBOUNCE,
            );
            if let Ok(handle) = handle {
                timer_slot.set_value(Some(handle));
            }
        });

        if let Ok(observer) = web_sys::ResizeObserver::new(schedule.as_ref().unchecked_ref()) {
            observer.observe(&grid);
            observer_slot.set_value(Some(observer));
        }

        let resize_callback: &js_sys::Function = schedule.as_ref().unchecked_ref();
        let _ = window.add_event_listener_with_callback("resize", resize_callback);
        schedule_slot.set_value(Some(schedule));

        on_cleanup(move || detach(observer_slot, schedule_slot, timer_slot));
    });

    UseGridPageSize {
        page,
        on_prev,
        on_next,
        page_size,
        total,
        grid_ref,
    }
}

/// The page that keeps the first visible item of `page` in view when the size changes.
///
/// The first item of the old view has index `page * old_size`. The new page is the page that
/// holds that item, anchored to the last item when the page index runs past the end.
pub fn reanchor_page(page: usize, old_size: usize, new_size: usize, total: usize) -> usize {
    if total == 0 || old_size == 0 || new_size == 0 {
        return page;
    }
    let first_item = (page * old_size).min(total - 1);
    let last_page = (total - 1) / new_size;
    (first_item / new_size).min(last_page)
}

// region: --- Support

/// How long the grid waits for a resize burst to settle before it measures again.
const RESIZE_DEBOUNCE: Duration = Duration::from_millis(150);

/// A child whose offset differs from the first row's by at most this is in the same row.
const ROW_ALIGNMENT_PX: i32 = 1;

/// Measure the grid and publish the result only when it differs, so a remount at the same size
/// triggers no refetch.
fn measure_and_set(
    grid: &web_sys::HtmlElement,
    window: &web_sys::Window,
    page_size: RwSignal<usize>,
) {
    let inner_height = window
        .inner_height()
        .ok()
        .and_then(|height| height.as_f64())
        .unwrap_or(0.0);
    let Some(measured) = measure_grid(grid, inner_height) else {
        return;
    };
    if measured != page_size.get_untracked() {
        page_size.set(measured);
    }
}

/// How many cards the viewport fits: the columns of the first row times the rows that fit in the
/// height left below the grid.
///
/// A grid that is detached, or laid out as `display: none` in a hidden tab, has no box to measure,
/// so it reports nothing and the current size stays.
fn measure_grid(grid: &web_sys::HtmlElement, window_inner_height: f64) -> Option<usize> {
    if !grid.is_connected() {
        return None;
    }
    let (columns, card_height) = first_row(grid)?;
    if card_height <= 0 {
        return None;
    }
    let row_height = f64::from(card_height) + row_gap(grid);
    if row_height <= 0.0 {
        return None;
    }
    let available = window_inner_height - grid.get_bounding_client_rect().top();
    let rows = (available / row_height).floor().max(1.0);
    Some(columns * rows as usize)
}

/// The column count and the tallest card of the first rendered row.
///
/// All children share one offset parent, so equal `offset_top` values name the same row even when
/// the grid is not itself positioned.
fn first_row(grid: &web_sys::HtmlElement) -> Option<(usize, i32)> {
    let mut row_top: Option<i32> = None;
    let mut columns = 0usize;
    let mut tallest = 0i32;

    let mut child = grid.first_element_child();
    while let Some(element) = child {
        if let Some(card) = element.dyn_ref::<web_sys::HtmlElement>() {
            let top = card.offset_top();
            match row_top {
                None => {
                    row_top = Some(top);
                    columns = 1;
                    tallest = card.offset_height();
                }
                Some(first_top) if (top - first_top).abs() <= ROW_ALIGNMENT_PX => {
                    columns += 1;
                    tallest = tallest.max(card.offset_height());
                }
                Some(_) => {}
            }
        }
        child = element.next_element_sibling();
    }

    row_top.map(|_| (columns, tallest))
}

/// The grid's `row-gap` in pixels. web-sys has no typed accessor, so read the computed value.
fn row_gap(grid: &web_sys::HtmlElement) -> f64 {
    let Some(window) = web_sys::window() else {
        return 0.0;
    };
    let element: &web_sys::Element = grid;
    let Ok(Some(style)) = window.get_computed_style(element) else {
        return 0.0;
    };
    parse_px(&style.get_property_value("row-gap").unwrap_or_default())
}

fn parse_px(value: &str) -> f64 {
    value
        .trim()
        .strip_suffix("px")
        .and_then(|number| number.trim().parse::<f64>().ok())
        .unwrap_or(0.0)
}

fn clear_pending_timer(timer_slot: StoredValue<Option<TimeoutHandle>, LocalStorage>) {
    timer_slot.update_value(|held| {
        if let Some(pending) = held.take() {
            pending.clear();
        }
    });
}

/// Release everything one grid mount attached: the observer, the window listener, the pending
/// timer, and the closure the two hold.
fn detach(
    observer_slot: StoredValue<Option<web_sys::ResizeObserver>, LocalStorage>,
    schedule_slot: StoredValue<Option<Closure<dyn FnMut()>>, LocalStorage>,
    timer_slot: StoredValue<Option<TimeoutHandle>, LocalStorage>,
) {
    observer_slot.update_value(|held| {
        if let Some(observer) = held.take() {
            observer.disconnect();
        }
    });
    clear_pending_timer(timer_slot);
    schedule_slot.update_value(|held| {
        if let Some(schedule) = held.take()
            && let Some(window) = web_sys::window()
        {
            let callback: &js_sys::Function = schedule.as_ref().unchecked_ref();
            let _ = window.remove_event_listener_with_callback("resize", callback);
        }
    });
}

// endregion: --- Support
