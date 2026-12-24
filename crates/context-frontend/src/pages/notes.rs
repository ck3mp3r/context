use leptos::prelude::*;
use leptos::task::spawn_local;
use thaw::*;

use crate::api::{ApiClientError, QueryBuilder};
use crate::components::{NoteCard, Pagination, SearchInput, SortControls};
use crate::hooks::{GridPageAnchor, use_grid_page_size, use_search, use_sort};
use crate::models::{Note, Paginated, UpdateMessage};
use crate::websocket::use_websocket_updates;

#[component]
pub fn Notes() -> impl IntoView {
    view! {
        <NotesList/>
    }
}

#[component]
fn NotesList() -> impl IntoView {
    // Hooks for search, sort, and pagination
    let pagination = use_grid_page_size(GridPageAnchor::Url);
    let search = use_search();
    let sort = use_sort("last_activity_at", "desc");

    // Show archived is list state, not URL state (decision 20), as on the project dashboard.
    let show_archived_notes = RwSignal::new(false);

    let (notes_data, set_notes_data) = signal(None::<Result<Paginated<Note>, ApiClientError>>);

    // WebSocket updates
    let ws_updates = use_websocket_updates();
    let (refetch_trigger, set_refetch_trigger) = signal(0u32);

    // Watch for WebSocket updates and trigger refetch when notes change
    Effect::new(move || {
        if let Some(
            UpdateMessage::NoteCreated { .. }
            | UpdateMessage::NoteUpdated { .. }
            | UpdateMessage::NoteDeleted { .. },
        ) = ws_updates.get()
        {
            web_sys::console::log_1(&"Note updated via WebSocket, refetching...".into());
            set_refetch_trigger.update(|n| *n = n.wrapping_add(1));
        }
    });

    // Use Effect to fetch when dependencies change (including WebSocket updates)
    Effect::new(move || {
        let current_page = pagination.page.get();
        let current_page_size = pagination.page_size.get();
        let current_query = search.search_query.get();
        let current_sort = sort.sort_field.get();
        let current_order = sort.sort_order.get();
        let current_show_archived = show_archived_notes.get();
        let trigger = refetch_trigger.get();

        // Log for debugging with all dependency values
        web_sys::console::log_1(
            &format!(
                "FETCH TRIGGERED: page={}, query='{}', sort={}, order={}, show_archived={}, trigger={}",
                current_page, current_query, current_sort, current_order, current_show_archived, trigger
            )
            .into(),
        );

        // Reset to loading state immediately
        set_notes_data.set(None);

        spawn_local(async move {
            let offset = current_page * current_page_size;

            web_sys::console::log_1(
                &format!("API call: offset={}, limit={}", offset, current_page_size).into(),
            );

            let mut builder = QueryBuilder::<Note>::new()
                .limit(current_page_size)
                .offset(offset)
                .sort(current_sort)
                .order(current_order)
                .param("type", "note")
                .param("include_content", "true");

            if !current_show_archived {
                builder = builder.param("status", "active");
            }

            if !current_query.trim().is_empty() {
                builder = builder.search(current_query);
            }

            let result = builder.fetch().await;

            match &result {
                Ok(data) => web_sys::console::log_1(
                    &format!("Got {} notes, total {}", data.items.len(), data.total).into(),
                ),
                Err(e) => web_sys::console::log_1(&format!("Error: {}", e).into()),
            }

            if let Ok(paginated) = &result {
                pagination.total.set(paginated.total);
            }

            set_notes_data.set(Some(result));
        });
    });

    view! {
        <div class="flex flex-col min-h-[calc(100vh-8rem)]" data-page="notes">
            <div class="container mx-auto p-6 flex-1">
                // Search bar and sort controls
                <div class="mb-6 flex gap-4 items-center">
                <div class="flex-1">
                    <SearchInput
                        value=search.search_input
                        on_change=search.on_debounced_change
                        on_immediate_change=search.on_immediate_change
                        placeholder="Search notes..."
                    >
                        <div class="flex items-center gap-2 whitespace-nowrap">
                            <Switch checked=show_archived_notes/>
                            <span class="text-sm text-ctp-text">"Show archived"</span>
                        </div>
                    </SearchInput>
                </div>
                <SortControls
                    sort_field=sort.sort_field
                    sort_order=sort.sort_order
                    on_sort_change=sort.on_sort_change
                    on_order_change=sort.on_order_change
                    fields=vec![
                        ("title".to_string(), "Title".to_string()),
                        ("created_at".to_string(), "Created".to_string()),
                        ("last_activity_at".to_string(), "Updated".to_string()),
                    ]
                />
            </div>

            {move || {
                match notes_data.get() {
                    None => view! { <p class="text-ctp-subtext0">"Loading notes..."</p> }.into_any(),
                    Some(result) => {
                                        match result {
                            Ok(paginated) => {
                                let page_size = pagination.page_size.get();
                                let total_pages = paginated.total.div_ceil(page_size);

                                if paginated.items.is_empty() {
                                    view! {
                                        <p class="text-ctp-subtext0">
                                            {if search.search_query.get().trim().is_empty() {
                                                "No notes found. Create one to get started!"
                                            } else {
                                                "No notes found matching your search."
                                            }}
                                        </p>
                                    }
                                        .into_any()
                                } else {
                                    view! {
                                        <div>
                                            // Notes grid
                                            <div class="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4 2xl:grid-cols-5 gap-4 mb-6" node_ref=pagination.grid_ref>
                                                {paginated
                                                    .items
                                                    .iter()
                                                    .map(|note| {
                                                        view! {
                                                            <NoteCard note=note.clone()/>
                                                        }
                                                    })
                                                    .collect::<Vec<_>>()}
                                            </div>

                                            // Pagination
                                            <Pagination
                                                current_page=pagination.page
                                                total_pages=total_pages
                                                on_prev=pagination.on_prev
                                                on_next=pagination.on_next
                                                show_summary=true
                                                total_items=paginated.total
                                                page_size=page_size
                                                item_name="notes".to_string()
                                            />
                                        </div>
                                    }
                                        .into_any()
                                }
                            }
                            Err(err) => {
                                view! {
                                    <div class="bg-ctp-red/10 border border-ctp-red rounded p-4">
                                        <p class="text-ctp-red font-semibold">"Error loading notes"</p>
                                        <p class="text-ctp-subtext0 text-sm mt-2">{err.to_string()}</p>
                                    </div>
                                }
                                    .into_any()
                            }
                        }
                    }
                }
            }}

            </div>
        </div>
    }
}
