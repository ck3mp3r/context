use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api::{ApiClientError, tasks};
use crate::components::{CopyableId, InlineSurface, SurfaceLayout};
use crate::models::Task;

use super::card::TaskCard;
use super::helpers::{priority_badge_color, status_badge_color, status_badge_label};
use super::ref_link::ExternalRefLink;

/// TaskDetailContent component - renders one task's detail pane; it does not own subtask navigation
///
/// The pane owns the layout: a pinned banner, a pinned metadata band, and a description that
/// scrolls in the area the two leave over.
#[component]
pub fn TaskDetailContent(task: Task) -> impl IntoView {
    view! {
        <div class="flex flex-col flex-1 min-h-0" data-task-detail-pane="">
            // Banner - pinned above the metadata band, which never scrolls
            <div
                class="flex-shrink-0 border-b border-ctp-surface1 bg-ctp-surface1/80 px-4 py-3"
                data-task-detail-section="banner"
            >
                <div class="flex items-center gap-3">
                    <div class="flex-shrink-0">
                        <CopyableId id=task.id.clone()/>
                    </div>
                    <h2 class="flex-1 min-w-0 break-words text-xl font-semibold text-ctp-text">
                        {task.title.clone()}
                    </h2>
                    <div class="flex items-center gap-2 flex-shrink-0">
                        // Status badge
                        <span
                            class=format!("text-xs px-1.5 py-0.5 rounded font-medium {}", status_badge_color(&task.status))
                            data-task-detail-status=""
                        >
                            {status_badge_label(&task.status)}
                        </span>
                    </div>
                </div>
            </div>

            // Metadata band - pinned under the banner, above the description's scroll area
            <div
                class="flex-shrink-0 flex justify-between items-start gap-3 border-b border-ctp-surface1 px-4 py-3"
                data-task-detail-section="band"
            >
                <div class="flex flex-wrap items-center gap-2 min-w-0">
                    // External reference links (if present)
                    {(!task.external_refs.is_empty())
                        .then(|| {
                            view! {
                                <div class="flex flex-wrap gap-1" data-task-detail-field="refs">
                                    {task
                                        .external_refs
                                        .iter()
                                        .map(|ext_ref| {
                                            view! { <ExternalRefLink external_ref=ext_ref.clone()/> }
                                        })
                                        .collect::<Vec<_>>()}
                                </div>
                            }
                        })}

                    // Tags (if present)
                    {(!task.tags.is_empty())
                        .then(|| {
                            view! {
                                <div class="flex flex-wrap gap-1" data-task-detail-field="tags">
                                    {task
                                        .tags
                                        .iter()
                                        .map(|tag| {
                                            view! {
                                                <span class="text-xs bg-ctp-surface1 text-ctp-subtext1 px-2 py-0.5 rounded">
                                                    {tag.clone()}
                                                </span>
                                            }
                                        })
                                        .collect::<Vec<_>>()}
                                </div>
                            }
                        })}

                    // Priority badge (if present)
                    {task
                        .priority
                        .map(|p| {
                            view! {
                                <span
                                    class=format!("text-xs px-1.5 py-0.5 rounded font-medium {}", priority_badge_color(p))
                                    data-task-detail-field="priority"
                                >
                                    "P"{p}
                                </span>
                            }
                        })}
                </div>

                // Timestamps (if present)
                {(task.created_at.is_some() || task.updated_at.is_some())
                    .then(|| {
                        let created = task.created_at.clone();
                        let updated = task.updated_at.clone();
                        view! {
                            <div
                                class="flex flex-col gap-1 text-xs text-ctp-overlay0 text-right flex-shrink-0"
                                data-task-detail-field="timestamps"
                            >
                                {created
                                    .map(|created| {
                                        view! {
                                            <div>
                                                <span class="text-ctp-overlay1">"Created: "</span>
                                                <span>{created}</span>
                                            </div>
                                        }
                                    })}

                                {updated
                                    .map(|updated| {
                                        view! {
                                            <div>
                                                <span class="text-ctp-overlay1">"Updated: "</span>
                                                <span>{updated}</span>
                                            </div>
                                        }
                                    })}
                            </div>
                        }
                    })}
            </div>

            // Markdown description - the pane's only scrolling area
            <div
                class="flex-1 overflow-y-auto min-h-0 px-4 py-3"
                data-task-detail-section="description"
                data-task-detail-scroller=""
            >
                {task
                    .description
                    .as_ref()
                    .map(|desc| {
                        view! {
                            <div class="prose prose-invert prose-sm max-w-none">
                                <crate::components::note_components::MarkdownContent content=desc.clone()/>
                            </div>
                        }
                    })}
            </div>
        </div>
    }
}

/// TaskDetailDialog component - two-pane task viewer modeled on the note stack view
/// The left pane pins the entry task above its direct children; activating a card moves the selection.
#[component]
pub fn TaskDetailDialog(
    task_id: ReadSignal<String>,
    open: RwSignal<bool>,
    #[prop(optional, default = Signal::derive(|| None))] initial_open_subtask_id: Signal<
        Option<String>,
    >,
) -> impl IntoView {
    // Active selection rendered in the right pane; the left pane always anchors on the entry task.
    let selected_task_id = RwSignal::new(String::new());
    let (entry_task, set_entry_task) = signal(None::<Result<Task, ApiClientError>>);
    let (children, set_children) = signal(Vec::<Task>::new());
    let (entry_loading, set_entry_loading) = signal(true);
    let (selected_task, set_selected_task) = signal(None::<Result<Task, ApiClientError>>);

    // Re-initialize the selection whenever the dialog opens or the entry task changes.
    Effect::new(move || {
        let is_open = open.get();
        let entry_id = task_id.get();
        let initial_subtask_id = initial_open_subtask_id.get();

        if !is_open {
            selected_task_id.set(String::new());
            return;
        }

        let start_id = initial_subtask_id
            .filter(|id| !id.is_empty())
            .unwrap_or(entry_id);
        selected_task_id.set(start_id);
    });

    // Anchor the left pane on the entry task and load its direct children.
    Effect::new(move || {
        let is_open = open.get();
        let entry_id = task_id.get();

        if !is_open {
            set_entry_task.set(None);
            set_children.set(Vec::new());
            return;
        }

        if entry_id.is_empty() {
            set_entry_task.set(None);
            set_children.set(Vec::new());
            set_entry_loading.set(false);
            return;
        }

        set_entry_loading.set(true);
        set_entry_task.set(None);
        set_children.set(Vec::new());

        spawn_local(async move {
            match tasks::get(&entry_id).await {
                Ok(entry) => {
                    let list_id = entry.list_id.clone();
                    let parent_id = entry.id.clone();
                    let items = tasks::list_for_task_list(
                        &list_id,
                        None,
                        None,
                        None,
                        Some("priority"),
                        Some("asc"),
                        Some(&parent_id),
                        None,
                        None,
                        None,
                    )
                    .await
                    .map(|paginated| paginated.items)
                    .unwrap_or_default();
                    set_entry_task.set(Some(Ok(entry)));
                    set_children.set(items);
                }
                Err(err) => {
                    set_entry_task.set(Some(Err(err)));
                    set_children.set(Vec::new());
                }
            }
            set_entry_loading.set(false);
        });
    });

    // Fetch the selected task for the right pane.
    Effect::new(move || {
        let id = selected_task_id.get();

        if id.is_empty() {
            set_selected_task.set(None);
            return;
        }

        set_selected_task.set(None);

        spawn_local(async move {
            set_selected_task.set(Some(tasks::get(&id).await));
        });
    });

    view! {
        <InlineSurface
            name="task-detail"
            label="Task detail"
            layout=SurfaceLayout::Modal
            open=open
        >
            <div class="task-detail-split">
                <div class="task-detail-split-side p-3">
                    {move || {
                        if entry_loading.get() {
                            return view! {
                                <p class="text-ctp-subtext0">"Loading task..."</p>
                            }
                                .into_any();
                        }

                        let Some(result) = entry_task.get() else {
                            return view! {
                                <p class="text-ctp-subtext0">"No task selected"</p>
                            }
                                .into_any();
                        };

                        let entry = match result {
                            Ok(entry) => entry,
                            Err(err) => {
                                return view! {
                                    <div class="bg-ctp-red/10 border border-ctp-red rounded p-4">
                                        <p class="text-ctp-red font-semibold">
                                            "Error loading task"
                                        </p>
                                        <p class="text-ctp-subtext0 text-sm mt-2">
                                            {err.to_string()}
                                        </p>
                                    </div>
                                }
                                    .into_any();
                            }
                        };

                        let entry_id = entry.id.clone();
                        let entry_id_for_selected = entry_id.clone();

                        view! {
                            <div
                                class="task-stack-card mb-2 rounded-lg p-1 cursor-pointer"
                                data-task-id=entry_id.clone()
                                data-selected=move || {
                                    (selected_task_id.get() == entry_id_for_selected).to_string()
                                }
                            >
                                <TaskCard
                                    task=entry
                                    show_subtasks_inline=false
                                    show_status_badge=true
                                    on_click=Callback::new(
                                        move |clicked: Task| selected_task_id.set(clicked.id),
                                    )
                                />
                            </div>

                            {move || {
                                if children.get().is_empty() {
                                    view! {
                                        <p class="text-xs text-ctp-overlay0">"No subtasks"</p>
                                    }
                                        .into_any()
                                } else {
                                    view! {
                                        <For
                                            each=move || children.get()
                                            key=|child| child.id.clone()
                                            children=move |child| {
                                                let child_id = child.id.clone();
                                                let child_id_for_selected = child_id.clone();
                                                view! {
                                                    <div
                                                        class="task-stack-card ml-2 mb-2 rounded-lg p-1 cursor-pointer"
                                                        data-task-id=child_id.clone()
                                                        data-selected=move || {
                                                            (selected_task_id.get() == child_id_for_selected).to_string()
                                                        }
                                                    >
                                                        <TaskCard
                                                            task=child
                                                            show_subtasks_inline=false
                                                            show_status_badge=true
                                                            on_click=Callback::new(
                                                                move |clicked: Task| {
                                                                    selected_task_id.set(clicked.id)
                                                                },
                                                            )
                                                        />
                                                    </div>
                                                }
                                            }
                                        />
                                    }
                                        .into_any()
                                }
                            }}
                        }
                            .into_any()
                    }}
                </div>

                <div class="task-detail-split-main">
                    {move || {
                        match selected_task.get() {
                            None => {
                                view! { <p class="p-3 text-ctp-subtext0">"Loading..."</p> }
                                    .into_any()
                            }
                            Some(Err(err)) => {
                                view! {
                                    <div class="bg-ctp-red/10 border border-ctp-red rounded p-4 m-3">
                                        <p class="text-ctp-red font-semibold">
                                            "Error loading task"
                                        </p>
                                        <p class="text-ctp-subtext0 text-sm mt-2">
                                            {err.to_string()}
                                        </p>
                                    </div>
                                }
                                    .into_any()
                            }
                            Some(Ok(task)) => {
                                view! { <TaskDetailContent task=task /> }.into_any()
                            }
                        }
                    }}
                </div>
            </div>
        </InlineSurface>
    }
}
