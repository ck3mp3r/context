//! The display rows of one kanban column, and the cards that render them.

use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api::tasks;
use crate::models::Task;

use super::card::{MiniParentCard, SubtaskExpand, TaskCard};

/// One row of a kanban column's display list: a parent the column holds, or the subtasks of one
/// parent it does not.
///
/// A subtask whose parent the column holds is neither: it renders inside that parent's card.
#[derive(Clone)]
pub(super) enum KanbanRow {
    Parent(Box<Task>),
    OrphanGroup {
        parent_id: String,
        subtasks: Vec<Task>,
    },
}

impl KanbanRow {
    /// The `For` key: the row and the card fields it renders, so an edited card is built again and
    /// its neighbours keep the views they have.
    pub(super) fn key(&self) -> String {
        match self {
            Self::Parent(task) => format!("task:{}", card_key(task)),
            Self::OrphanGroup {
                parent_id,
                subtasks,
            } => {
                let cards: Vec<String> = subtasks.iter().map(card_key).collect();
                format!("group:{parent_id}:{}", cards.join(","))
            }
        }
    }
}

/// The fields one card renders from the task it holds.
fn card_key(task: &Task) -> String {
    format!(
        "{}|{}|{}|{}|{}|{}",
        task.id,
        task.status,
        task.priority.unwrap_or_default(),
        task.title,
        task.description.as_deref().unwrap_or_default(),
        task.tags.join(","),
    )
}

/// Groups a column's fetched tasks into display rows.
///
/// A task that names no parent is a parent row of its own, and keeps its place in the page. A task
/// that names a parent renders inside that parent's card whenever the page holds the parent, so it
/// adds no row of its own. Every other task is orphaned: the orphaned tasks of one parent collapse
/// into one row per parent, placed where the parent's first subtask sits. The grouping is derived
/// from the page alone, so a reordered page derives new groups.
pub(super) fn kanban_rows(tasks: Vec<Task>) -> Vec<KanbanRow> {
    let parent_ids: std::collections::HashSet<String> = tasks
        .iter()
        .filter(|task| task.parent_id.is_none())
        .map(|task| task.id.clone())
        .collect();

    let mut rows: Vec<KanbanRow> = Vec::new();
    let mut group_rows: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for task in tasks {
        let Some(parent_id) = task.parent_id.clone() else {
            rows.push(KanbanRow::Parent(Box::new(task)));
            continue;
        };
        if parent_ids.contains(&parent_id) {
            continue;
        }

        match group_rows.entry(parent_id.clone()) {
            std::collections::hash_map::Entry::Occupied(entry) => {
                if let Some(KanbanRow::OrphanGroup { subtasks, .. }) = rows.get_mut(*entry.get()) {
                    subtasks.push(task);
                }
            }
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(rows.len());
                rows.push(KanbanRow::OrphanGroup {
                    parent_id,
                    subtasks: vec![task],
                });
            }
        }
    }
    rows
}

/// One card of a kanban column, inset when the card is an orphaned subtask.
#[component]
pub(super) fn KanbanTaskCard(
    task: Task,
    #[prop(optional, default = false)] orphaned: bool,
    #[prop(optional, default = Signal::derive(|| 0u32))] subtask_refresh: Signal<u32>,
    /// Whether the card's subtasks are expanded, and the control that toggles them. A card that
    /// carries no control renders them inline, which is what an orphan sliver does.
    #[prop(optional)]
    expand: SubtaskExpand,
    on_click: Callback<Task>,
    on_subtask_click: Callback<Task>,
) -> impl IntoView {
    let class = if orphaned {
        "ml-3 border-l-2 border-ctp-surface1 pl-2"
    } else {
        ""
    };

    view! {
        <div class=class>
            <TaskCard
                task=task
                show_subtasks_inline=true
                subtask_refresh=subtask_refresh
                expand=expand
                on_click=on_click
                on_subtask_click=on_subtask_click
            />
        </div>
    }
}

/// One orphaned subtask group: the parent's mini card above every subtask that names it.
///
/// The group reads its parent from its own request, so a failed request leaves the subtasks
/// rendered and shows no mini card rather than an error.
#[component]
pub(super) fn OrphanSubtaskGroup(
    parent_id: String,
    subtasks: Vec<Task>,
    on_click: Callback<Task>,
    on_subtask_click: Callback<Task>,
) -> impl IntoView {
    let (parent_task, set_parent_task) = signal(None::<Task>);

    let fetch_id = parent_id.clone();
    Effect::new(move |_| {
        let fetch_id = fetch_id.clone();
        spawn_local(async move {
            if let Ok(parent) = tasks::get(&fetch_id).await {
                set_parent_task.set(Some(parent));
            }
        });
    });

    view! {
        <div data-orphan-group=parent_id>
            {move || {
                parent_task.get().map(|parent| {
                    let mini_parent_id = parent.id.clone();
                    view! {
                        <div data-mini-parent=mini_parent_id>
                            <MiniParentCard parent_task=parent on_click=on_click />
                        </div>
                    }
                })
            }}
            {subtasks
                .into_iter()
                .map(|task| {
                    view! {
                        <KanbanTaskCard
                            task=task
                            orphaned=true
                            on_click=on_click
                            on_subtask_click=on_subtask_click
                        />
                    }
                })
                .collect::<Vec<_>>()}
        </div>
    }
}
