use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api::{ApiClientError, QueryBuilder};
use crate::components::{CopyableId, ExternalRefLink, Pagination, SearchInput, SortControls};
use crate::hooks::{GridPageAnchor, use_grid_page_size, use_search, use_sort};
use crate::models::{Paginated, Project, UpdateMessage};
use crate::tabs::{TabKey, TabRegistry, TabTitles, open_from_card};
use crate::websocket::use_websocket_updates;

#[component]
pub fn Projects() -> impl IntoView {
    // Hooks for search, sort, and pagination
    let pagination = use_grid_page_size(GridPageAnchor::Url);
    let search = use_search();
    let sort = use_sort("updated_at", "desc");

    // A card click opens the project's tab; the shell writes the URL once from the active tab.
    let tab_registry = use_context::<TabRegistry>();
    let tab_titles = use_context::<TabTitles>();

    let (projects_data, set_projects_data) =
        signal(None::<Result<Paginated<Project>, ApiClientError>>);

    // WebSocket updates
    let ws_updates = use_websocket_updates();
    let (refetch_trigger, set_refetch_trigger) = signal(0u32);

    // Watch for WebSocket updates
    Effect::new(move || {
        if let Some(
            UpdateMessage::ProjectCreated { .. }
            | UpdateMessage::ProjectUpdated { .. }
            | UpdateMessage::ProjectDeleted { .. },
        ) = ws_updates.get()
        {
            web_sys::console::log_1(
                &"Project updated via WebSocket, refetching projects list...".into(),
            );
            set_refetch_trigger.update(|n| *n = n.wrapping_add(1));
        }
    });

    // Fetch projects when dependencies change
    Effect::new(move || {
        let current_page = pagination.page.get();
        let current_page_size = pagination.page_size.get();
        let current_query = search.search_query.get();
        let current_sort = sort.sort_field.get();
        let current_order = sort.sort_order.get();
        let _ = refetch_trigger.get();

        set_projects_data.set(None);

        spawn_local(async move {
            let offset = current_page * current_page_size;

            let mut builder = QueryBuilder::<Project>::new()
                .limit(current_page_size)
                .offset(offset)
                .sort(current_sort)
                .order(current_order);

            if !current_query.trim().is_empty() {
                builder = builder.search(current_query);
            }

            let result = builder.fetch().await;
            if let Ok(paginated) = &result {
                pagination.total.set(paginated.total);
            }
            set_projects_data.set(Some(result));
        });
    });

    view! {
        <div class="flex flex-col min-h-[calc(100vh-8rem)]" data-page="projects">
            <div class="container mx-auto p-6 flex-1">
                // Search bar and sort controls
                <div class="mb-6 flex gap-4 items-center">
                <div class="flex-1">
                    <SearchInput
                        value=search.search_input
                        on_change=search.on_debounced_change
                        on_immediate_change=search.on_immediate_change
                        placeholder="Search projects..."
                    />
                </div>
                <SortControls
                    sort_field=sort.sort_field
                    sort_order=sort.sort_order
                    on_sort_change=sort.on_sort_change
                    on_order_change=sort.on_order_change
                    fields=vec![
                        ("title".to_string(), "Title".to_string()),
                        ("created_at".to_string(), "Created".to_string()),
                        ("updated_at".to_string(), "Updated".to_string()),
                    ]
                />
            </div>

            {move || match projects_data.get() {
                None => {
                    view! {
                        <div class="text-center py-12">
                            <p class="text-ctp-subtext0">"Loading projects..."</p>
                        </div>
                    }
                        .into_any()
                }
                Some(Ok(paginated)) => {
                    let page_size = pagination.page_size.get();
                    let total_pages = paginated.total.div_ceil(page_size);

                    if paginated.items.is_empty() {
                        view! {
                            <p class="text-ctp-subtext0">
                                {if search.search_query.get().trim().is_empty() {
                                    "No projects found. Create one to get started!"
                                } else {
                                    "No projects found matching your search."
                                }}
                            </p>
                        }
                            .into_any()
                    } else {
                        view! {
                            <div>
                            <div class="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-6 auto-rows-fr mb-6" node_ref=pagination.grid_ref>
                                {paginated
                                    .items
                                    .iter()
                                    .map(|project| {
                                        let project_id = project.id.clone();
                                        let card_id = project_id.clone();
                                        let project_title = project.title.clone();
                                        let project_description = project.description.clone();
                                        let project_tags = project.tags.clone();
                                        let project_external_refs = project.external_refs.clone();

                                        view! {
                                            <div class="bg-ctp-surface0 rounded-lg p-6 border border-ctp-surface1 hover:border-ctp-blue transition-colors flex flex-col h-full min-h-[280px]">
                                                <a
                                                    href=format!("/projects/{}", project_id)
                                                    class="flex flex-col h-full"
                                                    data-project-card=project_id.clone()
                                                    on:click=move |ev| {
                                                        ev.prevent_default();
                                                        if let (Some(registry), Some(titles)) =
                                                            (tab_registry, tab_titles)
                                                        {
                                                            open_from_card(
                                                                registry,
                                                                titles,
                                                                TabKey::project(card_id.clone()),
                                                                None,
                                                            );
                                                        }
                                                    }
                                                >
                                                    <div class="flex items-start gap-2 mb-2">
                                                        <div class="flex-shrink-0">
                                                            <CopyableId id=project_id.clone()/>
                                                        </div>
                                                        <h3 class="flex-1 min-w-0 break-words text-xl font-semibold text-ctp-text">
                                                            {project_title}
                                                        </h3>
                                                    </div>
                                                {project_description
                                                    .as_ref()
                                                    .map(|desc| {
                                                        view! {
                                                            <p class="text-sm text-ctp-subtext0 mb-4">
                                                                {desc.clone()}
                                                            </p>
                                                        }
                                                    })}

                                                <div class="flex-grow"></div>

                                                {(!project_tags.is_empty())
                                                    .then(|| {
                                                        view! {
                                                            <div class="flex flex-wrap gap-2 mt-auto">
                                                                {project_tags
                                                                    .iter()
                                                                    .map(|tag| {
                                                                        view! {
                                                                            <span class="text-xs bg-ctp-surface1 text-ctp-subtext1 px-2 py-1 rounded">
                                                                                {tag.clone()}
                                                                            </span>
                                                                        }
                                                                    })
                                                                    .collect::<Vec<_>>()}
                                                            </div>
                                                        }
                                                    })}

                                                {(!project_external_refs.is_empty())
                                                    .then(|| {
                                                        view! {
                                                            <div class="mt-2 flex flex-wrap gap-1">
                                                                {project_external_refs
                                                                    .iter()
                                                                    .map(|ext_ref| {
                                                                        view! {
                                                                            <ExternalRefLink external_ref=ext_ref.clone()/>
                                                                        }
                                                                    })
                                                                    .collect::<Vec<_>>()}
                                                            </div>
                                                        }
                                                    })}
                                                </a>
                                            </div>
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
                                item_name="projects".to_string()
                            />
                            </div>
                        }
                            .into_any()
                    }
                }
                Some(Err(err)) => {
                    view! {
                        <div class="bg-ctp-red/10 border border-ctp-red rounded p-4">
                            <p class="text-ctp-red font-semibold">"Error loading projects"</p>
                            <p class="text-ctp-subtext0 text-sm mt-2">{err.to_string()}</p>
                        </div>
                    }
                        .into_any()
                }
            }}

            </div>
        </div>
    }
}
