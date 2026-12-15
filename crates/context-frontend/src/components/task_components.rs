use leptos::prelude::*;
use leptos::task::spawn_local;
use thaw::*;

use crate::api::{ApiClientError, task_lists, tasks};
use crate::components::{CopyableId, EntityHeader, InlineSurface, SurfaceLayout};
use crate::models::{Task, TaskList, TaskStats};
use crate::tabs::{TabKey, TabRegistry, TabTitles, open_from_card, should_refetch, surface_url};

// Helper functions for badge colors and labels (DRY)
fn priority_border_color(priority: Option<i32>) -> &'static str {
    match priority {
        Some(1) => "border-ctp-red",
        Some(2) => "border-ctp-peach",
        Some(3) => "border-ctp-yellow",
        Some(4) => "border-ctp-blue",
        Some(5) => "border-ctp-overlay0",
        _ => "border-ctp-surface1",
    }
}

fn priority_badge_color(priority: i32) -> &'static str {
    match priority {
        1 => "bg-ctp-red text-ctp-base",
        2 => "bg-ctp-peach text-ctp-base",
        3 => "bg-ctp-yellow text-ctp-base",
        4 => "bg-ctp-blue text-ctp-base",
        5 => "bg-ctp-overlay0 text-ctp-base",
        _ => "bg-ctp-surface1 text-ctp-text",
    }
}

fn status_badge_color(status: &str) -> &'static str {
    match status {
        "backlog" => "bg-ctp-overlay0/20 text-ctp-overlay0",
        "todo" => "bg-ctp-blue/20 text-ctp-blue",
        "in_progress" => "bg-ctp-yellow/20 text-ctp-yellow",
        "review" => "bg-ctp-mauve/20 text-ctp-mauve",
        "done" => "bg-ctp-green/20 text-ctp-green",
        "cancelled" => "bg-ctp-red/20 text-ctp-red",
        _ => "bg-ctp-surface1 text-ctp-text",
    }
}

fn status_badge_label(status: &str) -> String {
    match status {
        "in_progress" => "In Progress".to_string(),
        s => {
            let mut result = s.to_string();
            if let Some(first_char) = result.get_mut(0..1) {
                first_char.make_ascii_uppercase();
            }
            result
        }
    }
}

fn status_bg_color(status: &str) -> &'static str {
    match status {
        "backlog" => "bg-ctp-surface0",
        "todo" => "bg-ctp-blue/10",
        "in_progress" => "bg-ctp-yellow/10",
        "review" => "bg-ctp-mauve/10",
        "done" => "bg-ctp-green/10",
        "cancelled" => "bg-ctp-red/10",
        _ => "bg-ctp-surface0",
    }
}

/// Kanban column order and labels - drives both the rendered columns and the expanded grid template.
const KANBAN_STATUSES: [(&str, &str); 6] = [
    ("backlog", "Backlog"),
    ("todo", "Todo"),
    ("in_progress", "In Progress"),
    ("review", "Review"),
    ("done", "Done"),
    ("cancelled", "Cancelled"),
];

/// The rows one page of a kanban column's list request carries, and the step its load-more takes.
const KANBAN_PAGE_SIZE: usize = 25;

/// Build the `grid-template-columns` value for one expanded column.
fn kanban_grid_template(expanded: &str) -> String {
    KANBAN_STATUSES
        .iter()
        .map(|(status, _)| if *status == expanded { "4fr" } else { "1fr" })
        .collect::<Vec<_>>()
        .join(" ")
}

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
/// A parent keeps its place in the page. A subtask whose parent the page holds renders inside that
/// card, so it adds no row of its own. Every other subtask is orphaned, and the orphaned subtasks
/// of one parent collapse into one row per parent, placed where the parent's first subtask sits.
/// The grouping is derived from the page alone, so a reordered page derives new groups.
fn kanban_rows(tasks: Vec<Task>) -> Vec<KanbanRow> {
    let parent_ids: std::collections::HashSet<String> = tasks
        .iter()
        .filter(|task| task.parent_id.is_none())
        .map(|task| task.id.clone())
        .collect();

    let mut rows: Vec<KanbanRow> = Vec::new();
    let mut group_rows: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for task in tasks {
        let orphaned_parent = task
            .parent_id
            .clone()
            .filter(|parent_id| !parent_ids.contains(parent_id));
        let Some(parent_id) = orphaned_parent else {
            rows.push(KanbanRow::Parent(Box::new(task)));
            continue;
        };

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

#[component]
pub fn TaskCard(
    task: Task,
    #[prop(optional, default = false)] show_subtasks_inline: bool,
    #[prop(optional)] on_click: Option<Callback<Task>>,
    #[prop(optional)] on_subtask_click: Option<Callback<Task>>,
    #[prop(optional, default = false)] show_status_badge: bool,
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

                        // Show status badge for inline subtasks
                        {show_status_badge.then(|| {
                            view! {
                                <span class=format!("text-xs px-1.5 py-0.5 rounded font-medium {}", status_badge_color(&task.status))>
                                    {status_badge_label(&task.status)}
                                </span>
                            }
                        })}

                        {move || {
                            (subtask_count.get() > 0).then(|| {
                                view! {
                                    <span class="text-xs text-ctp-overlay1 bg-ctp-surface1 px-2 py-0.5 rounded">
                                        "📁 " {move || subtask_count.get()} " subtask" {move || if subtask_count.get() > 1 { "s" } else { "" }}
                                    </span>
                                }
                            })
                        }}
                    </div>
                </div>
            </div>

            {move || {
                (show_subtasks_inline && subtask_count.get() > 0).then(|| {
                    match on_subtask_click {
                        Some(callback) => view! {
                            <SubtaskList
                                task_id=task_id_for_list.clone()
                                list_id=list_id_for_list.clone()
                                parent_status=task_status_for_list.clone()
                                on_subtask_click=callback
                            />
                        }.into_any(),
                        None => view! {
                            <SubtaskList
                                task_id=task_id_for_list.clone()
                                list_id=list_id_for_list.clone()
                                parent_status=task_status_for_list.clone()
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
) -> impl IntoView {
    let (subtasks, set_subtasks) = signal(Vec::<Task>::new());
    let (loading, set_loading) = signal(true);
    let (error, set_error) = signal(None::<String>);

    let task_id_for_fetch = task_id.clone();
    let list_id_for_fetch = list_id.clone();
    let parent_status_for_fetch = parent_status.clone();

    // Fetch subtasks on mount - only those matching parent's status
    Effect::new(move || {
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

/// TaskDetailContent component - renders one task's detail pane; it does not own subtask navigation
#[component]
pub fn TaskDetailContent(task: Task) -> impl IntoView {
    view! {
        <div class="flex flex-col">
            // Sticky header - pinned while the body scrolls
            <div class="sticky top-0 z-10 border-b border-ctp-surface1 bg-ctp-surface1/80 px-4 py-3">
                <div class="flex items-center gap-3">
                    <div class="flex-shrink-0">
                        <CopyableId id=task.id.clone()/>
                    </div>
                    <h2 class="flex-1 min-w-0 break-words text-xl font-semibold text-ctp-text">
                        {task.title.clone()}
                    </h2>
                    <div class="flex items-center gap-2 flex-shrink-0">
                        // Priority badge (if exists)
                        {task.priority.map(|p| {
                            view! {
                                <span class=format!("text-xs px-1.5 py-0.5 rounded font-medium {}", priority_badge_color(p))>
                                    "P"{p}
                                </span>
                            }
                        })}

                        // Status badge
                        <span class=format!("text-xs px-1.5 py-0.5 rounded font-medium {}", status_badge_color(&task.status))>
                            {status_badge_label(&task.status)}
                        </span>
                    </div>
                </div>
            </div>

            // Full-width body: description, tags, timestamps, refs
            <div class="flex flex-col gap-6 px-4 py-3">
                // Markdown description
                    {task.description.as_ref().map(|desc| {
                        view! {
                            <div class="mb-6 prose prose-invert prose-sm max-w-none">
                                <crate::components::note_components::MarkdownContent content=desc.clone()/>
                            </div>
                        }
                    })}

                    {(!task.tags.is_empty()).then(|| {
                        view! {
                            <div class="flex flex-wrap gap-1">
                                {task.tags.iter().map(|tag| {
                                    view! {
                                        <span class="text-xs bg-ctp-surface1 text-ctp-subtext1 px-2 py-0.5 rounded">
                                            {tag.clone()}
                                        </span>
                                    }
                                }).collect::<Vec<_>>()}
                            </div>
                        }
                    })}

                // Timestamps and external refs
                    <div class="flex flex-col gap-1 text-xs text-ctp-overlay0 mb-4">
                        {task.created_at.clone().map(|created| {
                            view! {
                                <div>
                                    <span class="text-ctp-overlay1">"Created: "</span>
                                    <span>{created}</span>
                                </div>
                            }
                        })}

                        {task.updated_at.clone().map(|updated| {
                            view! {
                                <div>
                                    <span class="text-ctp-overlay1">"Updated: "</span>
                                    <span>{updated}</span>
                                </div>
                            }
                        })}
                    </div>

                    // External reference links (if present)
                    {(!task.external_refs.is_empty()).then(|| {
                        view! {
                            <div class="mb-4 flex flex-wrap gap-1">
                                {task.external_refs.iter().map(|ext_ref| {
                                    view! {
                                        <ExternalRefLink external_ref=ext_ref.clone()/>
                                    }
                                }).collect::<Vec<_>>()}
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

    // The anchor each kanban column's loaded range ends at, keyed by status. A WebSocket task event
    // refetches the stats below, which rebuilds this board; the anchor sits here, above the rebuild,
    // so a rebuilt column re-reads the rows the user loaded instead of its first page alone.
    let loaded_cursors =
        RwSignal::new(std::collections::HashMap::<&'static str, Option<String>>::new());

    // Inline custom property that drives the expanded grid template
    let board_style = move || match expanded_status.get() {
        Some(status) => format!("--kanban-grid-cols: {}", kanban_grid_template(status)),
        None => String::new(),
    };

    // WebSocket updates - refetch trigger for stats
    let (stats_refetch_trigger, set_stats_refetch_trigger) = signal(0u32);
    let ws_updates = crate::websocket::use_websocket_updates();

    // Watch for WebSocket task updates and trigger stats refetch. The stats cover one task list, and
    // a task message names no list, so the message matches by kind; loaded data is the other half of
    // the gate (decision 15).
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
        if should_refetch(stats_data.get_untracked().is_some(), false, matches) {
            web_sys::console::log_1(&"Task updated via WebSocket, refetching stats...".into());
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
            set_stats_data.set(Some(result));
        });
    });

    view! {
        <Suspense fallback=move || {
            view! { <p class="text-ctp-subtext0">"Loading task list..."</p> }
        }>
            {move || {
                let tl = task_list.get();
                let stats_result = stats_data.get();

                match stats_result {
                    Some(Ok(stats)) => {
                        view! {
                            <div class="flex flex-col h-full">
                                // Header: the id copy button beside the task list title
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

                                <div
                                    class="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 xl:grid-cols-6 gap-4 flex-1 min-h-0 kanban-board-grid"
                                    style=board_style
                                >
                                    {KANBAN_STATUSES
                                        .into_iter()
                                        .map(|(status, label)| {
                                            // Get total count for this status from stats
                                            let total = match status {
                                                "backlog" => stats.backlog,
                                                "todo" => stats.todo,
                                                "in_progress" => stats.in_progress,
                                                "review" => stats.review,
                                                "done" => stats.done,
                                                "cancelled" => stats.cancelled,
                                                _ => 0,
                                            };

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

                                            view! {
                                                <KanbanColumn
                                                    status=status
                                                    label=label
                                                    list_id=tl.id.clone()
                                                    total_count=total
                                                    expanded=is_expanded
                                                    on_toggle=on_toggle
                                                    pages=pages
                                                />
                                            }
                                        })
                                        .collect::<Vec<_>>()}
                                </div>
                            </div>
                        }
                            .into_any()
                    }
                    Some(Err(err)) => {
                        view! {
                            <div class="bg-ctp-red/10 border border-ctp-red rounded p-4">
                                <p class="text-ctp-red font-semibold">"Error loading stats"</p>
                                <p class="text-ctp-subtext0 text-sm mt-2">{err.to_string()}</p>
                            </div>
                        }
                            .into_any()
                    }
                    _ => {
                        view! { <p class="text-ctp-subtext0">"Loading..."</p> }
                            .into_any()
                    }
                }
            }}

        </Suspense>
    }
}

/// ExternalRefLink component - renders external references as clickable links
/// Intelligently parses different formats:
/// - Full URLs: https://jira.company.com/browse/PROJ-123 → displays "PROJ-123", links to full URL
/// - GitHub issues: owner/repo#123 → displays "owner/repo#123", links to GitHub
/// - Short references: PROJ-123 → displays as non-clickable badge
#[component]
pub fn ExternalRefLink(external_ref: String) -> impl IntoView {
    // Parse the external_ref intelligently
    let (url, display_text, icon, label_class, is_link) =
        if external_ref.starts_with("http://") || external_ref.starts_with("https://") {
            // Full URL - extract ticket ID from last path segment
            let display = external_ref
                .split('/')
                .next_back()
                .unwrap_or(&external_ref)
                .to_string();
            (
                external_ref.clone(),
                display,
                "🔗",
                "bg-ctp-blue/10 text-ctp-blue border border-ctp-blue/30",
                true,
            )
        } else if external_ref.contains('/') && external_ref.contains('#') {
            // GitHub issue format: owner/repo#123
            let url = format!(
                "https://github.com/{}",
                external_ref.replace('#', "/issues/")
            );
            (
                url,
                external_ref.clone(),
                "🔗",
                "bg-ctp-blue/10 text-ctp-blue border border-ctp-blue/30",
                true,
            )
        } else {
            // Short reference: PROJ-123, etc. - not a clickable link
            (
                String::new(),
                external_ref.clone(),
                "📋",
                "bg-ctp-mauve/10 text-ctp-mauve border border-ctp-mauve/30",
                false,
            )
        };

    if is_link {
        view! {
            <a
                href=url
                target="_blank"
                rel="noopener noreferrer"
                on:click=|ev| {
                    ev.stop_propagation(); // Prevent parent link from triggering
                }
                class=format!("inline-flex items-center gap-1.5 text-xs px-2 py-1 rounded hover:opacity-80 transition-opacity {}", label_class)
            >
                <span>{icon}</span>
                <span class="font-medium">{display_text}</span>
                <span class="opacity-60">"↗"</span>
            </a>
        }.into_any()
    } else {
        // Non-clickable badge for short references
        view! {
            <span
                on:click=|ev| {
                    ev.stop_propagation(); // Prevent parent link from triggering
                }
                class=format!("inline-flex items-center gap-1.5 text-xs px-2 py-1 rounded {}", label_class)
                title="External reference"
            >
                <span>{icon}</span>
                <span class="font-medium">{display_text}</span>
            </span>
        }.into_any()
    }
}
