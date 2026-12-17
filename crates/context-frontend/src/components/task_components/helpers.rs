// Helper functions for badge colors and labels (DRY)
use crate::models::TaskStats;

pub(super) fn priority_border_color(priority: Option<i32>) -> &'static str {
    match priority {
        Some(1) => "border-ctp-red",
        Some(2) => "border-ctp-peach",
        Some(3) => "border-ctp-yellow",
        Some(4) => "border-ctp-blue",
        Some(5) => "border-ctp-overlay0",
        _ => "border-ctp-surface1",
    }
}

pub(super) fn priority_badge_color(priority: i32) -> &'static str {
    match priority {
        1 => "bg-ctp-red text-ctp-base",
        2 => "bg-ctp-peach text-ctp-base",
        3 => "bg-ctp-yellow text-ctp-base",
        4 => "bg-ctp-blue text-ctp-base",
        5 => "bg-ctp-overlay0 text-ctp-base",
        _ => "bg-ctp-surface1 text-ctp-text",
    }
}

pub(super) fn status_badge_color(status: &str) -> &'static str {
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

pub(super) fn status_badge_label(status: &str) -> String {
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

pub(super) fn status_bg_color(status: &str) -> &'static str {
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
pub(super) const KANBAN_STATUSES: [(&str, &str); 6] = [
    ("backlog", "Backlog"),
    ("todo", "Todo"),
    ("in_progress", "In Progress"),
    ("review", "Review"),
    ("done", "Done"),
    ("cancelled", "Cancelled"),
];

/// The rows one page of a kanban column's list request carries, and the step its load-more takes.
pub(super) const KANBAN_PAGE_SIZE: usize = 25;

/// The page reads one column may have in flight at once.
///
/// A second load-more starts beside a pending one, so a response a later read overtakes stays
/// reachable: the overtaken read is the one that asks for the range read which re-serves its page.
/// With two in flight the scroll gate blocks a third, so a column never stacks reads without bound.
pub(super) const MAX_COLUMN_FETCHES: usize = 2;

/// The count one status carries in a task list's stats record.
pub(super) fn stats_total_for(stats: &TaskStats, status: &str) -> usize {
    match status {
        "backlog" => stats.backlog,
        "todo" => stats.todo,
        "in_progress" => stats.in_progress,
        "review" => stats.review,
        "done" => stats.done,
        "cancelled" => stats.cancelled,
        _ => 0,
    }
}

/// Build the `grid-template-columns` value for one expanded column.
pub(super) fn kanban_grid_template(expanded: &str) -> String {
    KANBAN_STATUSES
        .iter()
        .map(|(status, _)| if *status == expanded { "4fr" } else { "1fr" })
        .collect::<Vec<_>>()
        .join(" ")
}
