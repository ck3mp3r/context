//! The task detail surface probe: its sidebar badges, and the pane that scrolls under a pinned band.

use playwright_rs::Page;
use serde::Deserialize;

/// Reads the open task detail surface: how many paint, the task its left pane marks selected, the
/// sidebar's cards with the status badge each prints, and the pane's three sections with the
/// geometry that tells pins from scrolling.
///
/// A closed surface is `display: none`, and its panes keep the last selection they rendered, so the
/// selected id is read only while a surface paints.
pub(crate) const TASK_DIALOG_PROBE: &str = r#"() => {
    const surfaces = Array.from(document.querySelectorAll('[data-surface="task-detail"]'));
    const open = surfaces.filter((surface) => getComputedStyle(surface).display !== 'none');
    const shown = open[0];
    const selection = shown ? shown.querySelector('[data-task-id][data-selected="true"]') : null;
    const section = (name) => (shown ? shown.querySelector(`[data-task-detail-section="${name}"]`) : null);
    const pane = shown ? shown.querySelector('[data-task-detail-pane]') : null;
    const banner = section('banner');
    const band = section('band');
    const scroller = shown ? shown.querySelector('[data-task-detail-scroller]') : null;
    const tokens = (root, attribute) => root
        ? Array.from(root.querySelectorAll(`[${attribute}]`)).map((node) => node.getAttribute(attribute) || '')
        : [];
    const rect = (node, edge) => (node ? node.getBoundingClientRect()[edge] : 0);
    const sidebar = shown
        ? Array.from(shown.querySelectorAll('[data-task-id]')).map((card) => {
            const badge = card.querySelector('[data-status-badge]');
            return {
                id: card.getAttribute('data-task-id') || '',
                badge: badge ? (badge.textContent || '').trim() : '',
            };
        })
        : [];
    return {
        surfaces: surfaces.length,
        open: open.length,
        selected: selection ? selection.getAttribute('data-task-id') || '' : '',
        sidebar: sidebar,
        pane: pane !== null,
        band: band !== null,
        sections: tokens(shown, 'data-task-detail-section'),
        band_fields: tokens(band, 'data-task-detail-field'),
        banner_status: banner ? banner.querySelectorAll('[data-task-detail-status]').length : 0,
        banner_priority: banner ? banner.querySelectorAll('[data-task-detail-field="priority"]').length : 0,
        band_priority: band ? band.querySelectorAll('[data-task-detail-field="priority"]').length : 0,
        pane_top: rect(pane, 'top'),
        pane_bottom: rect(pane, 'bottom'),
        band_top: rect(band, 'top'),
        band_bottom: rect(band, 'bottom'),
        scrolled: scroller ? scroller.scrollTop : 0,
        scroll_range: scroller ? scroller.scrollHeight - scroller.clientHeight : 0,
    };
}"#;

/// Pulls the description of the open task detail pane to the bottom of its scroll area, and reports
/// how far it scrolled.
pub(crate) const SCROLL_TASK_DESCRIPTION: &str = r#"() => {
    const surfaces = Array.from(document.querySelectorAll('[data-surface="task-detail"]'));
    const shown = surfaces.find((surface) => getComputedStyle(surface).display !== 'none');
    const scroller = shown ? shown.querySelector('[data-task-detail-scroller]') : null;
    if (!scroller) return 0;
    scroller.scrollTop = scroller.scrollHeight;
    return scroller.scrollTop;
}"#;

/// Counts the status badges the board's own cards paint, so a scenario can pin that the detail
/// sidebar carries them and the board behind it does not.
pub(crate) const BOARD_STATUS_BADGE_PROBE: &str = r#"() => {
    const board = document.querySelector('[data-tab-active="true"] .kanban-board-grid');
    return board ? board.querySelectorAll('[data-status-badge]').length : 0;
}"#;

/// The task detail surface state [`TASK_DIALOG_PROBE`] returns.
#[derive(Debug, Deserialize)]
pub(crate) struct TaskDialogProbe {
    pub(crate) surfaces: usize,
    pub(crate) open: usize,
    pub(crate) selected: String,
    pub(crate) sidebar: Vec<TaskDialogCardProbe>,
    pub(crate) pane: bool,
    pub(crate) band: bool,
    pub(crate) sections: Vec<String>,
    pub(crate) band_fields: Vec<String>,
    pub(crate) banner_status: usize,
    pub(crate) banner_priority: usize,
    pub(crate) band_priority: usize,
    pub(crate) pane_top: f64,
    pub(crate) pane_bottom: f64,
    pub(crate) band_top: f64,
    pub(crate) band_bottom: f64,
    pub(crate) scrolled: f64,
    pub(crate) scroll_range: f64,
}

/// One card of the task detail sidebar: the task it names and the status badge it prints, which is
/// empty when the card carries none.
#[derive(Debug, Deserialize)]
pub(crate) struct TaskDialogCardProbe {
    pub(crate) id: String,
    pub(crate) badge: String,
}

/// Reads the task detail surface in one round trip.
pub(crate) async fn task_dialog_probe(page: &Page) -> TaskDialogProbe {
    page.evaluate(TASK_DIALOG_PROBE, None::<&()>)
        .await
        .expect("the page should report the task detail surface")
}

/// Counts the status badges the board's own cards paint.
pub(crate) async fn board_status_badges(page: &Page) -> usize {
    page.evaluate(BOARD_STATUS_BADGE_PROBE, None::<&()>)
        .await
        .expect("the page should report the board's status badges")
}
