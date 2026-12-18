use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api::tasks;
use crate::models::{Task, UpdateMessage};

use super::card::SubtaskExpand;
use super::column_order::{ColumnOrder, upsert_sorted};
use super::helpers::{KANBAN_PAGE_SIZE, MAX_COLUMN_FETCHES};
use super::kanban_rows::{KanbanRow, KanbanTaskCard, OrphanSubtaskGroup, kanban_rows};

/// The rows one kanban column has loaded, and the writer that records the next page.
///
/// The board owns this value and not the column: a column is built by the board, so keeping the
/// loaded cursor above a column's own build lets a fresh column re-read the range the user had
/// loaded instead of collapsing back to its first page.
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
    total_count: Signal<usize>,
    expanded: Signal<bool>,
    on_toggle: Callback<()>,
    pages: KanbanLoadedRows,
    on_open_task: Callback<Task>,
    on_open_subtask: Callback<Task>,
) -> impl IntoView {
    let (tasks, set_tasks) = signal(Vec::<Task>::new());
    // How many of this column's page reads are in flight. The scroll gate lets one more read start
    // beside a pending one and blocks a third, so a load-more never stacks without bound.
    let (inflight, set_inflight) = signal(0usize);
    // The total the column's own list query reports: the count its loaded pages can reach. It is
    // narrower than the stats-derived `total_count`, which also counts rows no page of this
    // column can carry.
    let (list_total, set_list_total) = signal(0);

    // Store list_id in a signal so it can be shared across closures
    let list_id_signal = StoredValue::new(list_id.clone());

    // How many times a parent card's subtask list went stale: keyed by the parent the event named, so
    // a subtask event refetches one card's list and no column's rows.
    let (subtask_refresh, set_subtask_refresh) =
        signal(std::collections::HashMap::<String, u32>::new());
    // Which cards show their inline subtasks, keyed by the card's own task id. The map sits here and
    // not inside a card: a card built again for its own fields, or for the row an event names, keeps
    // the state the user set.
    let (expanded_cards, set_expanded_cards) =
        signal(std::collections::HashMap::<String, bool>::new());
    // The refetch trigger: a load-more a later fetch overtook asks for the range read that carries
    // the rows it could not append.
    let (refetch_trigger, set_refetch_trigger) = signal(0u32);
    // How many more retried reads one overtaken load-more may ask for. A response that applies resets
    // it, so a stale chain holds at most two retried reads and no fetch loops.
    let (stale_budget, set_stale_budget) = signal(0u32);
    let (loaded, set_loaded) = signal(false);
    // The fetch epoch: every fetch of this column takes a new value, and a response applies only
    // while its value is still current. Two reads take two server snapshots, and a row order that
    // moved between them makes the later response stale: appending it would render a row twice, or
    // replace the list with a window it no longer covers.
    let fetch_epoch = RwSignal::new(0u32);
    let ws_updates = crate::websocket::use_websocket_updates();

    // Takes the next fetch epoch, so the response of the fetch that takes it applies only while no
    // other fetch of this column started after it did.
    let next_fetch_epoch = move || {
        let epoch = fetch_epoch.get_untracked().wrapping_add(1);
        fetch_epoch.set(epoch);
        epoch
    };

    // One event handler routes a task event into this column's rows. The message names the list the
    // task sits in, so a row of another list is none of this column's business, and the loaded flag
    // is the other half of the gate: a column that has not loaded yet holds no row to change
    // (decision 15).
    Effect::new(move |_| {
        let Some(update) = ws_updates.get() else {
            return;
        };
        if !loaded.get_untracked() {
            return;
        }
        let order = ColumnOrder::of(status);
        match update {
            UpdateMessage::TaskCreated {
                list_id: event_list,
                status: event_status,
                task,
                ..
            }
            | UpdateMessage::TaskUpdated {
                list_id: event_list,
                status: event_status,
                task,
                ..
            } => {
                if event_list != list_id_signal.get_value() {
                    return;
                }
                if event_status == status {
                    set_tasks.update(move |rows| upsert_sorted(order, rows, task));
                } else {
                    set_tasks.update(|rows| rows.retain(|row| row.id != task.id));
                }
            }
            UpdateMessage::TaskDeleted {
                task_id,
                list_id: event_list,
                parent_id,
                ..
            } => {
                if event_list != list_id_signal.get_value() {
                    return;
                }
                set_tasks.update(|rows| rows.retain(|row| row.id != task_id));
                if let Some(parent_id) = parent_id
                    && holds_parent(&tasks, &parent_id)
                {
                    set_subtask_refresh.update(|counters| {
                        *counters.entry(parent_id).or_insert(0) += 1;
                    });
                }
            }
            _ => {}
        }
    });

    // Determine sort order based on status
    let (sort_field, sort_order) = match status {
        "backlog" | "todo" => ("priority", "asc"), // Priority 1-5, a row that carries none first
        "in_progress" | "review" => ("updated_at", "desc"), // Most recently updated first
        "done" => ("updated_at", "desc"),          // Most recently updated first
        "cancelled" => ("updated_at", "desc"),     // Most recently updated first
        _ => ("updated_at", "desc"),               // Fallback
    };

    // The column's own fetch: its first page on mount, and the range read the load-more retry asks
    // for. A range read re-reads the rows the user already loaded, so a response that had to be
    // dropped leaves the rows on screen where they are instead of collapsing the column back to its
    // first page.
    Effect::new(move |_| {
        let _ = refetch_trigger.get(); // Track the load-more retry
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
                    set_stale_budget.set(0);
                    set_list_total.set(total);
                    set_tasks.set(items);
                    // The anchor the next page continues from: the last row this read served, which
                    // is the row the column loaded last unless that row receded below it.
                    pages.record(next_anchor);
                } else if stale_budget.get_untracked() > 0 {
                    // A range read is the last resort of an overtaken page: it re-reads what the
                    // column holds, so asking again after a later read overtook it is the one way
                    // the rows of that page come back. The budget holds that chain at two reads.
                    set_stale_budget.set(stale_budget.get_untracked() - 1);
                    set_refetch_trigger.update(|n| *n = n.wrapping_add(1));
                }
            }
            set_loaded.set(true);
        });
    });

    let load_more = move |_| {
        set_inflight.update(|count| *count += 1);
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
                    // The rows this page carried are the ones the column could not append, so it
                    // asks for the range read that serves them again.
                    set_stale_budget.set(1);
                    set_refetch_trigger.update(|n| *n = n.wrapping_add(1));
                }
            }
            set_inflight.update(|count| *count = count.saturating_sub(1));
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
        if inflight.get() >= MAX_COLUMN_FETCHES {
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

    view! {
        <div class=column_class>
            <h3 class="font-semibold text-ctp-text mb-4 flex justify-between items-center gap-2 flex-shrink-0">
                <span class="truncate min-w-0">{label}</span>
                <span class="flex items-center gap-1 flex-shrink-0">
                    <span class="text-xs bg-ctp-surface1 px-2 py-1 rounded">
                        {move || total_count.get()}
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
                                KanbanRow::Parent(task) => {
                                    let parent_id = task.id.clone();
                                    let refresh = Signal::derive(move || {
                                        subtask_refresh
                                            .with(|counters| counters.get(&parent_id).copied().unwrap_or(0))
                                    });
                                    let expand =
                                        card_expand(task.id.clone(), expanded_cards, set_expanded_cards);
                                    view! {
                                        <KanbanTaskCard
                                            task=*task
                                            subtask_refresh=refresh
                                            expand=expand
                                            on_click=on_open_task
                                            on_subtask_click=on_open_subtask
                                        />
                                    }
                                    .into_any()
                                }
                                KanbanRow::OrphanGroup {
                                    parent_id,
                                    subtasks,
                                } => view! {
                                    <OrphanSubtaskGroup
                                        parent_id=parent_id
                                        subtasks=subtasks
                                        on_click=on_open_task
                                        on_subtask_click=on_open_subtask
                                    />
                                }
                                    .into_any(),
                            }
                        />
                    }
                }}

                {move || {
                    (inflight.get() > 0).then(|| {
                        view! {
                            <div class="py-4 text-center">
                                <span class="text-ctp-subtext0 text-sm">"Loading more..."</span>
                            </div>
                        }
                    })
                }}
            </div>
        </div>
    }
}

/// Whether this column holds `parent_id` as a card of its own, which is the card whose subtask list
/// a subtask event refreshes.
fn holds_parent(tasks: &ReadSignal<Vec<Task>>, parent_id: &str) -> bool {
    tasks.with_untracked(|rows| {
        rows.iter()
            .any(|row| row.parent_id.is_none() && row.id == parent_id)
    })
}

/// One card's expand state: whether the column's map holds the card open, and the control that
/// flips it.
///
/// A card the map does not name is collapsed, so a board the column builds for the first time shows
/// every parent with its subtasks behind the count.
fn card_expand(
    task_id: String,
    cards: ReadSignal<std::collections::HashMap<String, bool>>,
    set_cards: WriteSignal<std::collections::HashMap<String, bool>>,
) -> SubtaskExpand {
    let key = task_id.clone();
    let expanded =
        Signal::derive(move || cards.with(|cards| cards.get(&key).copied().unwrap_or(false)));
    let toggle = Callback::new(move |_: ()| {
        set_cards.update(|cards| {
            let open = cards.entry(task_id.clone()).or_insert(false);
            *open = !*open;
        });
    });
    SubtaskExpand::toggled(expanded, toggle)
}
