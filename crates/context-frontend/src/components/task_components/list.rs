use leptos::prelude::*;
use leptos::task::spawn_local;
use thaw::*;

use crate::api::{ApiClientError, task_lists};
use crate::components::{CopyableId, EntityHeader};
use crate::models::{Task, TaskList, TaskStats};
use crate::tabs::{TabKey, TabRegistry, TabTitles, open_from_card, should_refetch, surface_url};

use super::detail::TaskDetailDialog;
use super::helpers::{KANBAN_STATUSES, kanban_grid_template, stats_total_for};
use super::kanban::{KanbanColumn, KanbanLoadedRows};
use super::ref_link::ExternalRefLink;

#[component]
pub fn TaskListCard(
    task_list: TaskList,
    #[prop(optional)] on_click: Option<Callback<String>>,
    #[prop(optional)] project_id: Option<String>,
) -> impl IntoView {
    let list_id = task_list.id.clone();
    let list_id_for_stats = task_list.id.clone();
    let tabs = use_context::<TabRegistry>();
    let titles = use_context::<TabTitles>();
    // The project that holds this task list, so the parent project tab opens first (decision 7).
    let owner = project_id
        .clone()
        .or_else(|| Some(task_list.project_id.clone()).filter(|id| !id.is_empty()));
    let key = TabKey::task_list(task_list.id.clone());
    let href = surface_url(&key, owner.as_deref());
    let key_for_click = key.clone();
    let owner_for_click = owner.clone();

    // Fetch stats for this task list
    let (stats, set_stats) = signal(None::<Result<TaskStats, ApiClientError>>);

    Effect::new(move || {
        let id = list_id_for_stats.clone();
        spawn_local(async move {
            let result = task_lists::get_stats(&id).await;
            set_stats.set(Some(result));
        });
    });

    view! {
        <div class="bg-ctp-surface0 border border-ctp-surface1 rounded-lg p-4 hover:border-ctp-blue transition-colors flex flex-col h-full min-h-[280px]">
            <a
                href=href
                data-task-list-card=task_list.id.clone()
                on:click=move |ev| {
                    ev.prevent_default();
                    if let Some(callback) = on_click {
                        callback.run(list_id.clone());
                        return;
                    }
                    if let (Some(registry), Some(titles)) = (tabs, titles) {
                        open_from_card(
                            registry,
                            titles,
                            key_for_click.clone(),
                            owner_for_click.as_deref(),
                        );
                    }
                }

                class="flex flex-col h-full"
            >
                <div class="flex items-start gap-2 mb-2">
                    <div class="flex-shrink-0">
                        <CopyableId id=task_list.id.clone()/>
                    </div>
                    <h3 class="flex-1 min-w-0 break-words text-xl font-semibold text-ctp-text">{task_list.title.clone()}</h3>
                </div>

            {task_list
                .description
                .as_ref()
                .map(|desc| {
                    view! { <p class="text-ctp-subtext0 text-sm mb-3">{desc.clone()}</p> }
                })}

            <div class="flex-grow"></div>

            <div class="mt-auto">
            {(!task_list.tags.is_empty())
                .then(|| {
                    view! {
                        <div class="flex flex-wrap gap-2 mb-3">
                            {task_list
                                .tags
                                .iter()
                                .map(|tag| {
                                    view! {
                                        <span class="bg-ctp-surface1 text-ctp-subtext1 text-xs px-2 py-1 rounded">
                                            {tag.clone()}
                                        </span>
                                    }
                                })
                                .collect::<Vec<_>>()}
                        </div>
                    }
                })}

            // External reference links (if present)
            {(!task_list.external_refs.is_empty()).then(|| {
                view! {
                    <div class="mb-3 flex flex-wrap gap-1">
                        {task_list.external_refs.iter().map(|ext_ref| {
                            view! {
                                <ExternalRefLink external_ref=ext_ref.clone() />
                            }
                        }).collect::<Vec<_>>()}
                    </div>
                }
            })}

            // Task stats badges - compact with icons, always show all statuses
            {move || {
                stats.get().and_then(|result| {
                    match result {
                        Ok(s) => {
                            Some(view! {
                                <div class="flex gap-1.5 flex-wrap text-xs mb-3">
                                    // Backlog
                                    <Tooltip content="Backlog">
                                        <span class="bg-ctp-overlay0/20 text-ctp-overlay0 px-2 py-0.5 rounded">
                                            "📦 " {s.backlog}
                                        </span>
                                    </Tooltip>

                                    // Todo
                                    <Tooltip content="Todo">
                                        <span class="bg-ctp-blue/20 text-ctp-blue px-2 py-0.5 rounded">
                                            "📋 " {s.todo}
                                        </span>
                                    </Tooltip>

                                    // In Progress
                                    <Tooltip content="In Progress">
                                        <span class="bg-ctp-yellow/20 text-ctp-yellow px-2 py-0.5 rounded">
                                            "⚙️ " {s.in_progress}
                                        </span>
                                    </Tooltip>

                                    // Review
                                    <Tooltip content="Review">
                                        <span class="bg-ctp-mauve/20 text-ctp-mauve px-2 py-0.5 rounded">
                                            "👀 " {s.review}
                                        </span>
                                    </Tooltip>

                                    // Done
                                    <Tooltip content="Done">
                                        <span class="bg-ctp-green/20 text-ctp-green px-2 py-0.5 rounded">
                                            "✓ " {s.done}
                                        </span>
                                    </Tooltip>

                                    // Cancelled
                                    <Tooltip content="Cancelled">
                                        <span class="bg-ctp-red/20 text-ctp-red px-2 py-0.5 rounded">
                                            "✗ " {s.cancelled}
                                        </span>
                                    </Tooltip>
                                </div>
                            })
                        },
                        Err(_) => None,
                    }
                })
            }}

            <div class="flex justify-between text-xs text-ctp-overlay0">
                <span>"Created: " {task_list.created_at}</span>
                <span>"Updated: " {task_list.updated_at}</span>
            </div>
            </div>
            </a>
        </div>
    }
}

/// TaskListContent component - displays task list details and kanban board
/// Can be used both in modal/drawer and as a standalone page
#[component]
pub fn TaskListContent(task_list: Signal<TaskList>) -> impl IntoView {
    let (stats_data, set_stats_data) = signal(None::<Result<TaskStats, ApiClientError>>);

    // At most one kanban column is expanded at a time
    let expanded_status = RwSignal::new(None::<&'static str>);

    // The anchor each kanban column's loaded range ends at, keyed by status. The column reads it
    // untracked, so recording a new anchor does not re-run the fetch that produced it; the anchor
    // sits here, above the columns, so a column built again re-reads the rows the user loaded
    // instead of its first page alone.
    let loaded_cursors =
        RwSignal::new(std::collections::HashMap::<&'static str, Option<String>>::new());

    // Inline custom property that drives the expanded grid template
    let board_style = move || match expanded_status.get() {
        Some(status) => format!("--kanban-grid-cols: {}", kanban_grid_template(status)),
        None => String::new(),
    };

    // The task detail dialog's state. It sits above the board, not inside a column: one card of one
    // column opens the board's one dialog, and a stats answer cannot take the selection away.
    let (selected_task_id, set_selected_task_id) = signal(String::new());
    let dialog_open = RwSignal::new(false);
    let (initial_open_subtask, set_initial_open_subtask) = signal(None::<String>);

    // Reset initial_open_subtask when dialog closes
    Effect::new(move || {
        if !dialog_open.get() {
            set_initial_open_subtask.set(None);
        }
    });

    // A card opens the task it names; an orphaned subtask opens its parent with the subtask
    // expanded, because the parent is the task the surface can show in full.
    let open_task = Callback::new(move |task: Task| {
        set_selected_task_id.set(task.id.clone());
        set_initial_open_subtask.set(None);
        dialog_open.set(true);
    });
    let open_subtask = Callback::new(move |clicked: Task| {
        match clicked.parent_id.clone() {
            Some(parent_id) => {
                set_selected_task_id.set(parent_id);
                set_initial_open_subtask.set(Some(clicked.id.clone()));
            }
            None => {
                set_selected_task_id.set(clicked.id.clone());
                set_initial_open_subtask.set(None);
            }
        }
        dialog_open.set(true);
    });

    // Whether the board has ever had a stats answer. The board mounts on the first one and stays
    // mounted, so a later answer changes only the badges, which read the stats themselves.
    let board_mounted = RwSignal::new(false);

    // WebSocket updates - refetch trigger for stats
    let (stats_refetch_trigger, set_stats_refetch_trigger) = signal(0u32);
    let ws_updates = crate::websocket::use_websocket_updates();

    // Watch for WebSocket task updates and trigger stats refetch. The stats cover one task list, and
    // the message names the list it changed, so an event of another list leaves these badges alone;
    // loaded data is the other half of the gate (decision 15).
    Effect::new(move || {
        use crate::models::UpdateMessage;
        let Some(update) = ws_updates.get() else {
            return;
        };
        let list_id = task_list.get_untracked().id;
        let event_list = match &update {
            UpdateMessage::TaskCreated { list_id, .. }
            | UpdateMessage::TaskUpdated { list_id, .. }
            | UpdateMessage::TaskDeleted { list_id, .. } => Some(list_id),
            _ => None,
        };
        let names_this_list = event_list.is_some_and(|event_list| *event_list == list_id);
        if should_refetch(stats_data.get_untracked().is_some(), false, names_this_list) {
            set_stats_refetch_trigger.update(|n| *n = n.wrapping_add(1));
        }
    });

    // Fetch stats when task list changes or WebSocket updates
    Effect::new(move || {
        let tl = task_list.get();
        let _ = stats_refetch_trigger.get(); // Track WebSocket refetch trigger

        let id = tl.id.clone();

        // Fetch stats only - columns will fetch their own tasks
        spawn_local(async move {
            let result = task_lists::get_stats(&id).await;
            let loaded = result.is_ok();
            set_stats_data.set(Some(result));
            // The board mounts on the first answer it can use and stays mounted. Writing the flag it
            // already holds would run the board's block again, and a column built again reads its
            // rows again: one answer per task event would refetch the whole board.
            if loaded && !board_mounted.get_untracked() {
                board_mounted.set(true);
            }
        });
    });

    // The list the board reads, fixed for this component's life: a stats answer must not rebuild the
    // columns, so nothing below reads it as a tracked signal.
    let list_id = task_list.get_untracked().id;

    view! {
        <Suspense fallback=move || {
            view! { <p class="text-ctp-subtext0">"Loading task list..."</p> }
        }>
            <div class="flex flex-col h-full">
                // Header: the id copy button beside the task list title. It reads the task list alone,
                // so a stats answer leaves it in place.
                {move || {
                    let tl = task_list.get();

                    view! {
                        <div class="mb-4 flex-shrink-0">
                            <EntityHeader id=tl.id.clone() title=tl.title.clone()/>
                        </div>

                        // Description, tags, and external refs (if present)
                        {(tl.description.is_some() || !tl.tags.is_empty() || !tl.external_refs.is_empty()).then(|| {
                            view! {
                                <div class="mb-4 flex-shrink-0">
                                    {tl.description.as_ref().map(|desc| {
                                        view! { <p class="text-ctp-subtext0 text-sm mb-2">{desc.clone()}</p> }
                                    })}

                                    {(!tl.tags.is_empty()).then(|| {
                                        view! {
                                            <div class="flex flex-wrap gap-2 mb-2">
                                                {tl.tags.iter().map(|tag| {
                                                    view! {
                                                        <span class="bg-ctp-surface1 text-ctp-subtext1 text-xs px-2 py-1 rounded">
                                                            {tag.clone()}
                                                        </span>
                                                    }
                                                }).collect::<Vec<_>>()}
                                            </div>
                                        }
                                    })}

                                    {(!tl.external_refs.is_empty()).then(|| {
                                        view! {
                                            <div class="flex flex-wrap gap-1">
                                                {tl.external_refs.iter().map(|ext_ref| {
                                                    view! {
                                                        <ExternalRefLink external_ref=ext_ref.clone() />
                                                    }
                                                }).collect::<Vec<_>>()}
                                            </div>
                                        }
                                    })}
                                </div>
                            }
                        })}
                    }
                }}

                // The board: it mounts once, on the first stats answer, and no later answer rebuilds
                // it. Each badge reads the stats through a derived signal of its own, so a count
                // changes in place while its column stays mounted.
                {move || {
                    board_mounted.get().then(|| {
                        view! {
                            <div
                                class="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 xl:grid-cols-6 gap-4 flex-1 min-h-0 kanban-board-grid"
                                style=board_style
                            >
                                {KANBAN_STATUSES
                                    .into_iter()
                                    .map(|(status, label)| {
                                        let total = Signal::derive(move || match stats_data.get() {
                                            Some(Ok(stats)) => stats_total_for(&stats, status),
                                            _ => 0,
                                        });
                                        let is_expanded =
                                            Signal::derive(move || expanded_status.get() == Some(status));
                                        let on_toggle = Callback::new(move |_: ()| {
                                            expanded_status.update(|current| {
                                                *current = if *current == Some(status) {
                                                    None
                                                } else {
                                                    Some(status)
                                                };
                                            });
                                        });

                                        let pages = KanbanLoadedRows::new(
                                            Signal::derive(move || {
                                                loaded_cursors.with(|cursors| {
                                                    cursors.get(status).cloned().unwrap_or_default()
                                                })
                                            }),
                                            Callback::new(move |cursor: Option<String>| {
                                                loaded_cursors.update(|cursors| {
                                                    cursors.insert(status, cursor);
                                                });
                                            }),
                                        );

                                        let list_id = list_id.clone();

                                        view! {
                                            <KanbanColumn
                                                status=status
                                                label=label
                                                list_id=list_id
                                                total_count=total
                                                expanded=is_expanded
                                                on_toggle=on_toggle
                                                pages=pages
                                                on_open_task=open_task
                                                on_open_subtask=open_subtask
                                            />
                                        }
                                    })
                                    .collect::<Vec<_>>()}
                            </div>
                        }
                    })
                }}

                // The board's one task detail surface, outside every column, so no column build can
                // close an open dialog.
                <TaskDetailDialog
                    task_id=selected_task_id
                    open=dialog_open
                    initial_open_subtask_id=initial_open_subtask.into()
                />

                // What the board waits on, or why it never mounted.
                {move || match stats_data.get() {
                    Some(Err(err)) => {
                        view! {
                            <div class="bg-ctp-red/10 border border-ctp-red rounded p-4">
                                <p class="text-ctp-red font-semibold">"Error loading stats"</p>
                                <p class="text-ctp-subtext0 text-sm mt-2">{err.to_string()}</p>
                            </div>
                        }
                            .into_any()
                    }
                    Some(Ok(_)) => ().into_any(),
                    None => {
                        view! { <p class="text-ctp-subtext0">"Loading..."</p> }
                            .into_any()
                    }
                }}
            </div>

        </Suspense>
    }
}
