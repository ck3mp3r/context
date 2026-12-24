use leptos::prelude::*;
use leptos_router::hooks::{use_location, use_navigate, use_query_map};

use super::build_url_with_params;

/// Return type for use_pagination hook
pub struct UsePaginationReturn {
    pub page: ReadSignal<usize>,
    /// Sets the page signal directly. The URL variant syncs the signal back from the URL on the
    /// next navigation; the in-memory variant is the only reader and writer.
    pub set_page: WriteSignal<usize>,
    pub on_prev: Callback<()>,
    pub on_next: Callback<()>,
}

/// Hook for managing pagination state with URL persistence
///
/// Reads initial page from URL query parameter (?page=X) and updates
/// the URL when pagination changes, ensuring state persists across
/// navigation and browser back/forward actions.
///
/// # Example
/// ```rust
/// let pagination = use_pagination();
///
/// view! {
///     <Pagination
///         current_page=pagination.page
///         total_pages=total_pages
///         on_prev=pagination.on_prev
///         on_next=pagination.on_next
///         ...
///     />
/// }
/// ```
pub fn use_pagination() -> UsePaginationReturn {
    let query = use_query_map();
    let navigate = use_navigate();
    let location = use_location();

    // Create signal, will be synced with URL via Effect
    let (page, set_page) = signal(0usize);

    // Sync page signal with URL changes
    Effect::new(move |_| {
        let current_page = query
            .get()
            .get("page")
            .and_then(|p| p.parse::<usize>().ok())
            .unwrap_or(0);
        set_page.set(current_page);
    });

    // Clone navigate and location for use in closures
    let navigate_prev = navigate.clone();
    let location_prev = location.clone();
    let query_prev = query;

    let on_prev = Callback::new(move |_| {
        let current = page.get();
        if current > 0 {
            let new_page = current - 1;
            let pathname = location_prev.pathname.get();
            let url = if new_page == 0 {
                // Remove page param for page 0 (cleaner URLs)
                build_url_with_params(
                    pathname,
                    query_prev.read().clone(),
                    [("page".to_string(), None)].into(),
                )
            } else {
                build_url_with_params(
                    pathname,
                    query_prev.read().clone(),
                    [("page".to_string(), Some(new_page.to_string()))].into(),
                )
            };
            navigate_prev(&url, Default::default());
        }
    });

    let on_next = Callback::new(move |_| {
        let new_page = page.get() + 1;
        let pathname = location.pathname.get();
        let url = build_url_with_params(
            pathname,
            query.read().clone(),
            [("page".to_string(), Some(new_page.to_string()))].into(),
        );
        navigate(&url, Default::default());
    });

    UsePaginationReturn {
        page,
        set_page,
        on_prev,
        on_next,
    }
}

/// Hook for pagination state held in per-tab memory only.
///
/// A tab's list state never enters the URL (decision 20), so this variant reads and writes no
/// query parameters.
pub fn use_pagination_in_memory() -> UsePaginationReturn {
    let (page, set_page) = signal(0usize);

    let on_prev = Callback::new(move |_| {
        if page.get() > 0 {
            set_page.update(|page| *page -= 1);
        }
    });

    let on_next = Callback::new(move |_| set_page.update(|page| *page += 1));

    UsePaginationReturn {
        page,
        set_page,
        on_prev,
        on_next,
    }
}
