use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api::tasks;
use crate::components::CopyableId;
use crate::models::Task;

use super::helpers::{
    priority_border_color, status_badge_color, status_badge_label, status_bg_color,
};

/// Whether one card's inline subtasks are expanded, and the control that toggles them.
///
/// The state sits with the board and not inside the card, so a card built again for its own fields
/// keeps the state the user set. A card that carries no control renders its subtasks inline, the
/// way an orphan group's slivers do, which is what `Default` names.
#[derive(Clone, Copy)]
pub struct SubtaskExpand {
    expanded: Signal<bool>,
    control: Option<Callback<()>>,
}

impl SubtaskExpand {
    /// A card whose subtasks render behind a control that opens and closes them.
    pub fn toggled(expanded: Signal<bool>, control: Callback<()>) -> Self {
        Self {
            expanded,
            control: Some(control),
        }
    }

    /// Whether the card's subtasks render now.
    fn is_expanded(&self) -> bool {
        self.expanded.get()
    }

    /// The control that opens and closes the card, or `None` for a card that always renders its
    /// subtasks inline.
    fn control(&self) -> Option<Callback<()>> {
        self.control
    }
}

impl Default for SubtaskExpand {
    /// A card with no control: it renders its subtasks inline, as it always did.
    fn default() -> Self {
        Self {
            expanded: Signal::derive(|| true),
            control: None,
        }
    }
}

#[component]
pub fn TaskCard(
    task: Task,
    #[prop(optional, default = false)] show_subtasks_inline: bool,
    #[prop(optional)] on_click: Option<Callback<Task>>,
    #[prop(optional)] on_subtask_click: Option<Callback<Task>>,
    #[prop(optional, default = false)] show_status_badge: bool,
    /// Bumped when this card's subtasks changed, so its count and its list read them again.
    #[prop(optional, default = Signal::derive(|| 0u32))]
    subtask_refresh: Signal<u32>,
    /// Whether this card's subtasks are expanded, and the control that toggles them.
    #[prop(optional)]
    expand: SubtaskExpand,
) -> impl IntoView {
    let priority_color = match task.priority {
        Some(1) => "border-l-ctp-red",
        Some(2) => "border-l-ctp-peach",
        Some(3) => "border-l-ctp-yellow",
        Some(4) => "border-l-ctp-blue",
        Some(5) => "border-l-ctp-overlay0",
        _ => "border-l-ctp-surface1",
    };

    // Fetch subtask count
    let (subtask_count, set_subtask_count) = signal(0usize);
    let task_id = task.id.clone();
    let list_id = task.list_id.clone();

    Effect::new(move || {
        // A bump means the subtasks under this card changed, so the count reads them again.
        let _ = subtask_refresh.get();
        let task_id = task_id.clone();
        let list_id = list_id.clone();
        spawn_local(async move {
            // Fetch tasks where parent_id == this task's id
            match tasks::list_for_task_list(
                &list_id,
                Some(1),        // limit 1 - we only need the count
                None,           // offset
                None,           // status
                None,           // sort
                None,           // order
                Some(&task_id), // parent_id filter
                None,           // task_type - we want subtasks here
                None,           // before_cursor
                None,           // after_cursor
            )
            .await
            {
                Ok(paginated) => {
                    set_subtask_count.set(paginated.total);
                }
                Err(_) => {
                    // Silently fail - subtask count is non-critical
                    set_subtask_count.set(0);
                }
            }
        });
    });

    let task_id_for_list = task.id.clone();
    let task_id_for_toggle = task.id.clone();
    let list_id_for_list = task.list_id.clone();
    let task_status_for_list = task.status.to_string();

    let task_for_click = task.clone();
    let task_for_subtask_click = task.clone();
    let handle_card_click = move |_| {
        // If this is an orphaned subtask (has parent_id AND show_subtasks_inline is true),
        // use subtask callback behavior to fetch and open parent
        if task_for_click.parent_id.is_some() && show_subtasks_inline {
            if let Some(callback) = on_subtask_click {
                callback.run(task_for_subtask_click.clone());
            }
        } else {
            // Regular parent task OR inline subtask (where on_click IS the subtask callback)
            if let Some(callback) = on_click {
                callback.run(task_for_click.clone());
            }
        }
    };

    view! {
        <div>
            <div
                class=move || {
                    format!(
                        "bg-ctp-base border-l-4 {} rounded p-3 hover:shadow-lg transition-shadow cursor-pointer {}",
                        priority_color,
                        if subtask_count.get() > 0 { "task-card-parent" } else { "" },
                    )
                }
                on:click=handle_card_click
                data-task-card=task_id_for_list.clone()
            >


                <div class="text-sm text-ctp-text mb-2">
                    <div class="font-medium break-words">
                        <span class="inline-block align-top mr-1">
                            <CopyableId id=task.id.clone()/>
                        </span>
                        {task.title.clone()}
                    </div>
                    {task.description.as_ref().map(|desc| {
                        // Truncate markdown before rendering to HTML
                        let preview_content = if desc.chars().count() > 100 {
                            let truncated: String = desc.chars().take(100).collect();
                            format!("{}...", truncated)
                        } else {
                            desc.clone()
                        };

                        // Parse markdown to HTML for preview
                        use pulldown_cmark::{Options, Parser, html};
                        let mut options = Options::empty();
                        options.insert(Options::ENABLE_STRIKETHROUGH);
                        options.insert(Options::ENABLE_TABLES);

                        let parser = Parser::new_ext(&preview_content, options);
                        let mut html_output = String::new();
                        html::push_html(&mut html_output, parser);

                        view! { <div class="text-ctp-subtext0 text-xs mt-1" inner_html=html_output></div> }
                    })}
                </div>

                {(!task.tags.is_empty())
                    .then(|| {
                        view! {
                            <div class="flex flex-wrap gap-1 mt-2">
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

                <div class="flex items-center justify-between mt-2">
                    <div class="flex items-center gap-2">
                        {task
                            .priority
                            .map(|p| {
                                view! {
                                    <div class="text-xs text-ctp-overlay0">"P" {p}</div>
                                }
                            })}

                        // Show the card's own status, for the callers that ask for it
                        {show_status_badge.then(|| {
                            view! {
                                <span
                                    class=format!("text-xs px-1.5 py-0.5 rounded font-medium {}", status_badge_color(&task.status))
                                    data-status-badge=""
                                >
                                    {status_badge_label(&task.status)}
                                </span>
                            }
                        })}

                        {move || {
                            (subtask_count.get() > 0).then(|| {
                                let count = subtask_count.get();
                                match expand.control() {
                                    Some(control) => view! {
                                        <button
                                            class="flex items-center gap-1 text-xs text-ctp-overlay1 bg-ctp-surface1 hover:bg-ctp-surface2 px-2 py-0.5 rounded transition-colors"
                                            data-subtask-toggle=task_id_for_toggle.clone()
                                            aria-expanded=move || if expand.is_expanded() { "true" } else { "false" }
                                            title=move || {
                                                if expand.is_expanded() { "Collapse subtasks" } else { "Expand subtasks" }
                                            }
                                            on:click=move |event| {
                                                event.stop_propagation();
                                                control.run(());
                                            }
                                        >
                                            "📁 " {count} " subtask" {if count > 1 { "s" } else { "" }}
                                            <span aria-hidden="true">
                                                {move || if expand.is_expanded() { "▾" } else { "▸" }}
                                            </span>
                                        </button>
                                    }
                                        .into_any(),
                                    None => view! {
                                        <span class="text-xs text-ctp-overlay1 bg-ctp-surface1 px-2 py-0.5 rounded">
                                            "📁 " {count} " subtask" {if count > 1 { "s" } else { "" }}
                                        </span>
                                    }
                                        .into_any(),
                                }
                            })
                        }}
                    </div>
                </div>
            </div>

            {move || {
                // A card that carries no control renders its subtasks inline, the way the dialog and
                // the orphan slivers do; a card of the board starts collapsed.
                (show_subtasks_inline && subtask_count.get() > 0 && expand.is_expanded()).then(|| {
                    match on_subtask_click {
                        Some(callback) => view! {
                            <SubtaskList
                                task_id=task_id_for_list.clone()
                                list_id=list_id_for_list.clone()
                                parent_status=task_status_for_list.clone()
                                refresh=subtask_refresh
                                on_subtask_click=callback
                            />
                        }.into_any(),
                        None => view! {
                            <SubtaskList
                                task_id=task_id_for_list.clone()
                                list_id=list_id_for_list.clone()
                                parent_status=task_status_for_list.clone()
                                refresh=subtask_refresh
                            />
                        }.into_any(),
                    }
                })
            }}
        </div>
    }
}

/// SubtaskList component - displays subtasks for a parent task
/// Constraint: 1 level deep only (does not recursively show sub-subtasks)
#[component]
pub fn SubtaskList(
    #[prop(into)] task_id: String,
    #[prop(into)] list_id: String,
    #[prop(into)] parent_status: String,
    #[prop(optional)] on_subtask_click: Option<Callback<Task>>,
    /// Bumped when the subtasks under this parent changed, so the list reads them again.
    #[prop(optional, default = Signal::derive(|| 0u32))]
    refresh: Signal<u32>,
) -> impl IntoView {
    let (subtasks, set_subtasks) = signal(Vec::<Task>::new());
    let (loading, set_loading) = signal(true);
    let (error, set_error) = signal(None::<String>);

    let task_id_for_fetch = task_id.clone();
    let list_id_for_fetch = list_id.clone();
    let parent_status_for_fetch = parent_status.clone();

    // Fetch subtasks on mount, and again on a bump - only those matching parent's status
    Effect::new(move || {
        let _ = refresh.get();
        let task_id = task_id_for_fetch.clone();
        let list_id = list_id_for_fetch.clone();
        let parent_status = parent_status_for_fetch.clone();
        spawn_local(async move {
            match tasks::list_for_task_list(
                &list_id,
                None,                 // limit - get all matching subtasks
                None,                 // offset
                Some(&parent_status), // status - filter by parent's status
                Some("priority"),     // sort by priority
                Some("asc"),          // ascending
                Some(&task_id),       // parent_id filter
                None,                 // task_type - we want subtasks here
                None,                 // before_cursor
                None,                 // after_cursor
            )
            .await
            {
                Ok(paginated) => {
                    set_subtasks.set(paginated.items);
                    set_loading.set(false);
                }
                Err(e) => {
                    set_error.set(Some(format!("Failed to load subtasks: {}", e)));
                    set_loading.set(false);
                }
            }
        });
    });

    view! {
        <div class="ml-3 border-l-2 border-ctp-surface1 pl-2 mt-3">
            {move || {
                if loading.get() {
                    view! { <p class="text-xs text-ctp-overlay0">"Loading subtasks..."</p> }.into_any()
                } else if let Some(err) = error.get() {
                    view! { <p class="text-xs text-ctp-red">{err}</p> }.into_any()
                } else if subtasks.get().is_empty() {
                    view! { <div></div> }.into_any()
                } else {
                    match on_subtask_click {
                        Some(callback) => view! {
                            <For
                                each=move || subtasks.get()
                                key=|task| task.id.clone()
                                let:subtask
                            >
                                <div class="my-2">
                                    <TaskCard task=subtask.clone() on_click=callback />
                                </div>
                            </For>
                        }.into_any(),
                        None => view! {
                            <For
                                each=move || subtasks.get()
                                key=|task| task.id.clone()
                                let:subtask
                            >
                                <div class="my-2">
                                    <TaskCard task=subtask.clone() />
                                </div>
                            </For>
                        }.into_any(),
                    }
                }
            }}
        </div>
    }
}

/// MiniParentCard - compact one-liner parent task display for orphaned subtasks
#[component]
pub fn MiniParentCard(
    parent_task: Task,
    #[prop(optional)] on_click: Option<Callback<Task>>,
) -> impl IntoView {
    let parent_for_click = parent_task.clone();

    let handle_click = move |_| {
        if let Some(callback) = on_click {
            callback.run(parent_for_click.clone());
        }
    };

    let truncated_title = if parent_task.title.len() > 50 {
        format!("{}...", &parent_task.title[..50])
    } else {
        parent_task.title.clone()
    };

    let bg_color = status_bg_color(&parent_task.status.to_string());
    let priority_color = priority_border_color(parent_task.priority);

    view! {
        <div
            class=format!(
                "{} rounded px-2 py-1 mb-1 text-xs border-l-2 {} hover:bg-ctp-surface1 transition-colors cursor-pointer",
                bg_color,
                priority_color
            )
            on:click=handle_click
        >
            <div class="flex items-center gap-1">
                <CopyableId id=parent_task.id.clone() />
                <span class="text-ctp-text font-medium truncate">{truncated_title}</span>
            </div>
        </div>
    }
}
