use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api::tasks;
use crate::models::Task;
use crate::tabs::should_refetch;

use super::card::{MiniParentCard, TaskCard};
use super::detail::TaskDetailDialog;
use super::helpers::KANBAN_PAGE_SIZE;

/// The rows one kanban column has loaded, and the writer that records the next page.
///
/// The board owns this value and not the column: a WebSocket task event refetches the board's
/// stats, which rebuilds the board and with it every column. Keeping the loaded cursor above the
/// rebuild lets a fresh column re-read the rows the user had loaded instead of collapsing back to
/// its first page.
///
/// The cursor names the last row the column loaded. A read anchored at it covers every row above
/// that one, whatever number of task events inserted rows there between two reads.
#[derive(Clone, Copy)]
pub struct KanbanLoadedRows {
    cursor: Signal<Option<String>>,
    record_cursor: Callback<Option<String>>,
}

impl KanbanLoadedRows {
    /// Bundle a column's loaded cursor with the writer that records the next one.
    pub fn new(cursor: Signal<Option<String>>, record_cursor: Callback<Option<String>>) -> Self {
        Self {
            cursor,
            record_cursor,
        }
    }

    /// The cursor of the last row this column loaded, or `None` while it holds no anchored range.
    ///
    /// The read is untracked: a page load records a new cursor, and a tracked read would re-run the
    /// column's fetch effect for a page it already holds.
    fn cursor(&self) -> Option<String> {
        self.cursor.get_untracked()
    }

    /// Records the cursor of the last row a page load appended, or `None` for no anchored range.
    fn record(&self, cursor: Option<String>) {
        self.record_cursor.run(cursor);
    }
}

/// The rows a cursor refetch leaves the column holding: the rows the range read served, then the
/// rows the column already held that the read did not serve.
///
/// A range read is anchored at the row the column loaded last, so a row whose key moved below that
/// anchor, or whose row left the column, is not in it. Such a row stays only while the task itself
/// still carries the column's status, which a read of that task alone answers.
async fn reconcile_column(status: &str, held: &[Task], served: Vec<Task>) -> Vec<Task> {
    let mut kept: Vec<Task> = Vec::new();
    for row in held {
        if served.iter().any(|task| task.id == row.id) {
            continue;
        }
        if let Ok(task) = tasks::get(&row.id).await
            && task.status == status
        {
            kept.push(task);
        }
    }
    let mut merged = served;
    merged.extend(kept);
    merged
}

#[component]
pub fn KanbanColumn(
    status: &'static str,
    label: &'static str,
    list_id: String,
    total_count: usize,
    expanded: Signal<bool>,
    on_toggle: Callback<()>,
    pages: KanbanLoadedRows,
) -> impl IntoView {
    let (tasks, set_tasks) = signal(Vec::<Task>::new());
    let (loading, set_loading) = signal(false);
    // The total the column's own list query reports: the count its loaded pages can reach. It is
    // narrower than the stats-derived `total_count`, which also counts rows no page of this
    // column can carry.
    let (list_total, set_list_total) = signal(0);

    // Task detail dialog state - store task ID only, not the whole object
    let (selected_task_id, set_selected_task_id) = signal(String::new());
    let dialog_open = RwSignal::new(false);
    let (initial_open_subtask, set_initial_open_subtask) = signal(None::<String>);

    // Reset initial_open_subtask when dialog closes
    Effect::new(move || {
        if !dialog_open.get() {
            set_initial_open_subtask.set(None);
        }
    });

    // Store list_id in a signal so it can be shared across closures
    let list_id_signal = StoredValue::new(list_id.clone());

    // WebSocket updates - refetch trigger
    let (refetch_trigger, set_refetch_trigger) = signal(0u32);
    let (loaded, set_loaded) = signal(false);
    // The fetch epoch: every fetch of this column takes a new value, and a response applies only
    // while its value is still current. A refetch and a load-more read two server snapshots, and a
    // row order that moved between them makes the later response stale: appending it would render a
    // row twice, or replace the list with a window it no longer covers.
    let fetch_epoch = RwSignal::new(0u32);
    let ws_updates = crate::websocket::use_websocket_updates();

    // Takes the next fetch epoch, so the response of the fetch that takes it applies only while no
    // other fetch of this column started after it did.
    let next_fetch_epoch = move || {
        let epoch = fetch_epoch.get_untracked().wrapping_add(1);
        fetch_epoch.set(epoch);
        epoch
    };

    // Watch for WebSocket task updates and trigger refetch. A task message names a task id, not its
    // list, so the message matches this column by the kind of data it carries; the loaded flag is
    // the other half of the gate (decision 15).
    Effect::new(move || {
        use crate::models::UpdateMessage;
        let Some(update) = ws_updates.get() else {
            return;
        };
        let matches = matches!(
            update,
            UpdateMessage::TaskCreated { .. }
                | UpdateMessage::TaskUpdated { .. }
                | UpdateMessage::TaskDeleted { .. }
        );
        if should_refetch(loaded.get_untracked(), false, matches) {
            web_sys::console::log_1(
                &format!(
                    "Task updated via WebSocket for status {}, refetching...",
                    status
                )
                .into(),
            );
            set_refetch_trigger.update(|n| *n = n.wrapping_add(1));
        }
    });

    // Determine sort order based on status
    let (sort_field, sort_order) = match status {
        "backlog" | "todo" => ("priority", "asc"), // Priority 1-5, nulls last
        "in_progress" | "review" => ("updated_at", "desc"), // Most recently updated first
        "done" => ("updated_at", "desc"),          // Most recently updated first
        "cancelled" => ("updated_at", "desc"),     // Most recently updated first
        _ => ("updated_at", "desc"),               // Fallback
    };

    // Initial fetch + refetch on WebSocket updates. A refetch re-reads the range the user already
    // loaded, so a task event anywhere in the database leaves the rows on screen where they are
    // instead of collapsing the column back to its first page.
    Effect::new(move |_| {
        let _ = refetch_trigger.get(); // Track WebSocket refetch trigger
        let epoch = next_fetch_epoch();
        let list_id = list_id_signal.get_value();
        // A column that holds a page beyond its first reads the range its cursor ends at: every row
        // from the top of the list through the anchored row, whatever number of task events inserted
        // rows above it in between. A column that holds only its first page reads that page.
        let cursor = pages.cursor();
        let held = tasks.get_untracked();
        spawn_local(async move {
            let result = match &cursor {
                Some(anchor) => {
                    tasks::list_for_task_list(
                        &list_id,
                        None,
                        None,
                        Some(status),
                        Some(sort_field),
                        Some(sort_order),
                        None,
                        None,
                        Some(anchor),
                        None,
                    )
                    .await
                }
                None => {
                    tasks::list_for_task_list(
                        &list_id,
                        Some(KANBAN_PAGE_SIZE),
                        Some(0),
                        Some(status),
                        Some(sort_field),
                        Some(sort_order),
                        None,
                        None, // Fetch all tasks - filter orphaned subtasks in UI (lines 136-160)
                        None,
                        None,
                    )
                    .await
                }
            };
            if let Ok(paginated) = result {
                let total = paginated.total;
                let next_anchor = paginated.cursor;
                let items = match cursor {
                    Some(_) => reconcile_column(status, &held, paginated.items).await,
                    None => paginated.items,
                };
                // A load-more that started after this fetch carries a later snapshot of the same
                // column, and its page is the one the list should hold.
                if fetch_epoch.get_untracked() == epoch {
                    set_list_total.set(total);
                    set_tasks.set(items);
                    // The anchor the next page continues from: the last row this read served, which
                    // is the row the column loaded last unless that row receded below it.
                    pages.record(next_anchor);
                }
            }
            set_loaded.set(true);
        });
    });

    let load_more = move |_| {
        set_loading.set(true);
        let epoch = next_fetch_epoch();
        let list_id = list_id_signal.get_value();
        let cursor = pages.cursor();

        spawn_local(async move {
            let result = tasks::list_for_task_list(
                &list_id,
                Some(KANBAN_PAGE_SIZE),
                None,
                Some(status),
                Some(sort_field),
                Some(sort_order),
                None,
                None, // Fetch all tasks - filter orphaned subtasks in UI (lines 136-160)
                None,
                cursor.as_deref(),
            )
            .await;
            if let Ok(paginated) = result {
                let applied = fetch_epoch.get_untracked() == epoch;
                let total = paginated.total;
                let items = paginated.items;
                let cursor = paginated.cursor;
                if applied {
                    set_list_total.set(total);
                    // A page read on an anchor can serve a row the column already holds: a task event
                    // moved that row's key below the anchor, and the next page carries it again.
                    set_tasks.update(|held| {
                        for task in items {
                            if !held.iter().any(|row| row.id == task.id) {
                                held.push(task);
                            }
                        }
                    });
                }
                // A page a later fetch overtook still counts as a page the user asked for: the cursor
                // it read is the one the next page continues from.
                pages.record(cursor);
                if !applied {
                    set_refetch_trigger.update(|n| *n = n.wrapping_add(1));
                }
            }
            set_loading.set(false);
        });
    };

    let bg_color = match status {
        "backlog" => "bg-ctp-surface0",
        "todo" => "bg-ctp-blue/10",
        "in_progress" => "bg-ctp-yellow/10",
        "review" => "bg-ctp-mauve/10",
        "done" => "bg-ctp-green/10",
        "cancelled" => "bg-ctp-red/10",
        _ => "bg-ctp-surface0",
    };

    let scroll_ref = NodeRef::<leptos::html::Div>::new();

    // Infinite scroll: load more when scrolling near bottom
    let on_scroll = move |_| {
        if loading.get() {
            return;
        }

        if let Some(el) = scroll_ref.get() {
            let scroll_height = el.scroll_height() as f64;
            let scroll_top = el.scroll_top() as f64;
            let client_height = el.client_height() as f64;

            // Load more when within 200px of bottom, and only while the column's own list query
            // still reports rows the loaded pages do not hold.
            let displayed = tasks.get().len();
            if scroll_top + client_height >= scroll_height - 200.0 && displayed < list_total.get() {
                load_more(());
            }
        }
    };

    let column_class = move || {
        if expanded.get() {
            format!(
                "{bg_color} rounded-lg p-4 flex flex-col h-full overflow-hidden ring-1 ring-ctp-blue"
            )
        } else {
            format!("{bg_color} rounded-lg p-4 flex flex-col h-full overflow-hidden")
        }
    };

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

    view! {
        <div class=column_class>
            <h3 class="font-semibold text-ctp-text mb-4 flex justify-between items-center gap-2 flex-shrink-0">
                <span class="truncate min-w-0">{label}</span>
                <span class="flex items-center gap-1 flex-shrink-0">
                    <span class="text-xs bg-ctp-surface1 px-2 py-1 rounded">
                        {total_count}
                    </span>
                    <button
                        class="hidden xl:inline-flex items-center justify-center w-5 h-5 rounded text-ctp-subtext0 hover:bg-ctp-surface1 hover:text-ctp-text transition-colors"
                        title=move || if expanded.get() { "Collapse column" } else { "Expand column" }
                        aria-label=move || if expanded.get() { "Collapse column" } else { "Expand column" }
                        on:click=move |_| on_toggle.run(())
                    >
                        {move || if expanded.get() { "«" } else { "»" }}
                    </button>
                </span>
            </h3>
            <div
                node_ref=scroll_ref
                on:scroll=on_scroll
                class="space-y-2 overflow-y-auto flex-1 min-h-0"
            >
                {move || {
                    let rows = kanban_rows(tasks.get());

                    view! {
                        <For
                            each=move || rows.clone()
                            key=|row| row.key()
                            children=move |row| match row {
                                KanbanRow::Parent(task) => view! {
                                    <KanbanTaskCard
                                        task=*task
                                        on_click=open_task
                                        on_subtask_click=open_subtask
                                    />
                                }
                                    .into_any(),
                                KanbanRow::OrphanGroup {
                                    parent_id,
                                    subtasks,
                                } => view! {
                                    <OrphanSubtaskGroup
                                        parent_id=parent_id
                                        subtasks=subtasks
                                        on_click=open_task
                                        on_subtask_click=open_subtask
                                    />
                                }
                                    .into_any(),
                            }
                        />
                    }
                }}

                {move || {
                    loading.get().then(|| {
                        view! {
                            <div class="py-4 text-center">
                                <span class="text-ctp-subtext0 text-sm">"Loading more..."</span>
                            </div>
                        }
                    })
                }}
            </div>

            // Task detail dialog
            <TaskDetailDialog
                task_id=selected_task_id
                open=dialog_open
                initial_open_subtask_id=initial_open_subtask.into()
            />
        </div>
    }
}

/// One row of a kanban column's display list: a parent the column holds, or the subtasks of one
/// parent it does not.
///
/// A subtask whose parent the column holds is neither: it renders inside that parent's card.
#[derive(Clone)]
enum KanbanRow {
    Parent(Box<Task>),
    OrphanGroup {
        parent_id: String,
        subtasks: Vec<Task>,
    },
}

impl KanbanRow {
    /// The `For` key: a group keeps one view only while its parent and its subtasks stay the same.
    fn key(&self) -> String {
        match self {
            Self::Parent(task) => format!("task:{}", task.id),
            Self::OrphanGroup {
                parent_id,
                subtasks,
            } => {
                let ids: Vec<&str> = subtasks.iter().map(|task| task.id.as_str()).collect();
                format!("group:{parent_id}:{}", ids.join(","))
            }
        }
    }
}

/// Groups a column's fetched tasks into display rows.
///
/// A task that names no parent is a parent row of its own, and keeps its place in the page. A task
/// that names a parent renders inside that parent's card whenever the page holds the parent, so it
/// adds no row of its own. Every other task is orphaned: the orphaned tasks of one parent collapse
/// into one row per parent, placed where the parent's first subtask sits. The grouping is derived
/// from the page alone, so a reordered page derives new groups.
fn kanban_rows(tasks: Vec<Task>) -> Vec<KanbanRow> {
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
fn KanbanTaskCard(
    task: Task,
    #[prop(optional, default = false)] orphaned: bool,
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
fn OrphanSubtaskGroup(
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
