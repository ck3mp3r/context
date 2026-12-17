//! JavaScript probes: the scripts, the shapes they return, and the readers that run them.

use std::thread;
use std::time::{Duration, Instant};

use playwright_rs::Page;
use serde::Deserialize;

use crate::fixture::UI_TIMEOUT;

/// Reads the container's observable state in one round trip.
///
/// `hidden_probe` is the keep-alive witness: the property is set on a live DOM node before the
/// switch, so it can only read back `true` if that same node survived. A remount yields a fresh
/// node without the expando.
pub(crate) const CONTAINER_PROBE: &str = r#"() => {
    const wrappers = Array.from(document.querySelectorAll('[data-tab-id]'));
    const active = wrappers.filter((wrapper) => wrapper.getAttribute('data-tab-active') === 'true');
    const hidden = wrappers.filter((wrapper) => wrapper.getAttribute('data-tab-active') === 'false');
    const shown = active[0];
    const gone = hidden[0];
    return {
        wrappers: wrappers.length,
        active: active.length,
        active_id: shown ? shown.getAttribute('data-tab-id') : '',
        active_display: shown ? getComputedStyle(shown).display : 'missing',
        hidden_id: gone ? gone.getAttribute('data-tab-id') : '',
        hidden_display: gone ? getComputedStyle(gone).display : 'missing',
        hidden_children: gone ? gone.querySelectorAll('[data-tab-view]').length : 0,
        hidden_probe: gone ? gone.__c5t_probe === true : false,
        body_children: document.body.childElementCount,
        history: history.length,
        active_view: shown ? (shown.querySelector('[data-tab-view]')?.getAttribute('data-tab-view') || '') : '',
        active_entity: shown ? (shown.querySelector('[data-tab-entity-id]')?.getAttribute('data-tab-entity-id') || '') : '',
        in_container: wrappers.every((wrapper) =>
            wrapper.parentElement !== null && wrapper.parentElement.hasAttribute('data-tab-container')),
    };
}"#;

/// Reads the routed area: a tab URL has no detail route, so nothing may render there.
pub(crate) const ROUTES_PROBE: &str = r#"() => {
    const area = document.querySelector('[data-routes-area]');
    return {
        present: area !== null,
        children: area ? area.childElementCount : -1,
        text: area ? (area.textContent || '').trim() : '',
    };
}"#;

/// Reads one kanban column: the order of its cards, and the group each orphaned subtask sits in.
///
/// The column is found by the label its heading prints, so the probe works on a board whose
/// columns carry no marker of their own. `cards` walks the column in document order, which is the
/// order the reader sees; each group reports the parent it names and the subtasks it holds.
/// `top_level` names the cards a column row leads with, so a subtask rendered inside its parent's
/// card is absent from it: such a row leads with the parent, and an orphan group's row leads with
/// no card of its own.
pub(crate) const KANBAN_COLUMN_PROBE: &str = r#"(label) => {
    const board = document.querySelector('[data-tab-active="true"] .kanban-board-grid');
    if (!board) return { present: false, cards: [], top_level: [], groups: [], toggles: [] };
    const column = Array.from(board.children).find((child) => {
        const heading = child.querySelector('h3 span');
        return heading !== null && (heading.textContent || '').trim() === label;
    });
    if (!column) return { present: false, cards: [], top_level: [], groups: [], toggles: [] };
    const area = column.querySelector('.overflow-y-auto');
    const nodes = Array.from(column.querySelectorAll('[data-task-card]'));
    const id_of = (card) => card.getAttribute('data-task-card') || '';
    const cards = nodes.map(id_of);
    const top_level = nodes.filter((card) => {
        let row = card;
        while (row.parentElement && row.parentElement !== area) row = row.parentElement;
        return !row.hasAttribute('data-orphan-group') && row.querySelector('[data-task-card]') === card;
    }).map(id_of);
    const groups = Array.from(column.querySelectorAll('[data-orphan-group]')).map((group) => {
        const mini = group.querySelector('[data-mini-parent]');
        const subtaskCards = Array.from(group.querySelectorAll('[data-task-card]'));
        return {
            parent: group.getAttribute('data-orphan-group') || '',
            mini: mini ? mini.getAttribute('data-mini-parent') || '' : '',
            above: mini !== null && subtaskCards.length > 0
                && (mini.compareDocumentPosition(subtaskCards[0]) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0,
            cards: subtaskCards.map(id_of),
        };
    });
    const toggles = Array.from(column.querySelectorAll('[data-subtask-toggle]')).map((control) => ({
        card: control.getAttribute('data-subtask-toggle') || '',
        expanded: control.getAttribute('aria-expanded') === 'true',
        label: (control.textContent || '').trim(),
    }));
    return { present: true, cards: cards, top_level: top_level, groups: groups, toggles: toggles };
}"#;

/// Opens or closes one card's subtasks through the control its count badge carries.
///
/// The control runs the board's own toggle handler, which also keeps the click off the card: a
/// pointer on the badge must not open the task detail surface the card opens.
pub(crate) const TOGGLE_CARD_SUBTASKS: &str = r#"(task_id) => {
    const control = document.querySelector(
        '[data-tab-active="true"] [data-subtask-toggle="' + task_id + '"]',
    );
    if (!control) return false;
    control.click();
    return true;
}"#;

/// Marks the card of one task, so a later reading tells a surviving node from a fresh one.
pub(crate) const MARK_CARD: &str = r#"(task_id) => {
    const card = document.querySelector(
        '[data-tab-active="true"] [data-task-card="' + task_id + '"]',
    );
    if (!card) return false;
    card.__c5t_card_probe = true;
    return true;
}"#;

/// Whether the card of one task still carries the marker [`MARK_CARD`] set.
pub(crate) const CARD_MARKED: &str = r#"(task_id) => {
    const card = document.querySelector(
        '[data-tab-active="true"] [data-task-card="' + task_id + '"]',
    );
    return card !== null && card.__c5t_card_probe === true;
}"#;

/// Pulls one kanban column to the bottom of its scroll area and fires the load-more event.
///
/// The column is found by the label its heading prints, the way [`KANBAN_COLUMN_PROBE`] finds it.
/// One call fires one event: a box that overflows moves, and the browser fires the event for that
/// move, while a box that fits its content does not move, so the event is dispatched instead. A
/// dispatch after a move would fire the guard twice, and the gate reads two events as two loads.
pub(crate) const KANBAN_COLUMN_SCROLL: &str = r#"(label) => {
    const board = document.querySelector('[data-tab-active="true"] .kanban-board-grid');
    if (!board) return false;
    const column = Array.from(board.children).find((child) => {
        const heading = child.querySelector('h3 span');
        return heading !== null && (heading.textContent || '').trim() === label;
    });
    if (!column) return false;
    const area = column.querySelector('.overflow-y-auto');
    if (!area) return false;
    const previous = area.scrollTop;
    area.scrollTop = area.scrollHeight;
    if (area.scrollTop === previous) area.dispatchEvent(new Event('scroll'));
    return true;
}"#;

/// Toggles one kanban column through the handler its own control carries.
///
/// The control is hidden below the widest breakpoint, so the click is dispatched on it directly: the
/// handler is the same one a pointer reaches on a wide window.
pub(crate) const TOGGLE_KANBAN_COLUMN: &str = r#"(label) => {
    const board = document.querySelector('[data-tab-active="true"] .kanban-board-grid');
    if (!board) return false;
    const column = Array.from(board.children).find((child) => {
        const heading = child.querySelector('h3 span');
        return heading !== null && (heading.textContent || '').trim() === label;
    });
    if (!column) return false;
    const toggle = column.querySelector('h3 button');
    if (!toggle) return false;
    toggle.click();
    return true;
}"#;

/// Marks every kanban column node, so a later reading tells a surviving node from a fresh one.
///
/// The marker is an expando on the node itself: a rebuilt board drops the node, and the fresh node
/// carries no marker. The count returned is the number of columns the board held when it was marked.
pub(crate) const MARK_KANBAN_COLUMNS: &str = r#"() => {
    const board = document.querySelector('[data-tab-active="true"] .kanban-board-grid');
    if (!board) return 0;
    const columns = Array.from(board.children);
    columns.forEach((column) => { column.__c5t_probe = true; });
    return columns.length;
}"#;

/// Reads the board: the grid template it carries, and one entry per column node with the label its
/// heading prints, the count its badge shows, whether that column is the expanded one, and whether
/// the node survived [`MARK_KANBAN_COLUMNS`].
pub(crate) const KANBAN_BOARD_PROBE: &str = r#"() => {
    const board = document.querySelector('[data-tab-active="true"] .kanban-board-grid');
    if (!board) return { present: false, grid: '', columns: [] };
    const columns = Array.from(board.children).map((column) => {
        const heading = column.querySelector('h3 span');
        const badge = column.querySelector('h3 span span');
        const toggle = column.querySelector('h3 button');
        return {
            label: heading ? (heading.textContent || '').trim() : '',
            badge: badge ? (badge.textContent || '').trim() : '',
            expanded: toggle !== null && toggle.getAttribute('aria-label') === 'Collapse column',
            survived: column.__c5t_probe === true,
        };
    });
    return { present: true, grid: board.style.getPropertyValue('--kanban-grid-cols').trim(), columns: columns };
}"#;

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

/// The kanban column state [`KANBAN_COLUMN_PROBE`] returns.
#[derive(Debug, Deserialize)]
pub(crate) struct KanbanColumnProbe {
    pub(crate) present: bool,
    pub(crate) cards: Vec<String>,
    pub(crate) top_level: Vec<String>,
    pub(crate) groups: Vec<OrphanGroupProbe>,
    pub(crate) toggles: Vec<SubtaskToggleProbe>,
}

/// One card's subtask control: the card it names, whether it holds the card open, and the count the
/// badge prints.
#[derive(Debug, Deserialize)]
pub(crate) struct SubtaskToggleProbe {
    pub(crate) card: String,
    pub(crate) expanded: bool,
    pub(crate) label: String,
}

/// One orphaned subtask group and the parent it names.
#[derive(Debug, Deserialize)]
pub(crate) struct OrphanGroupProbe {
    pub(crate) parent: String,
    pub(crate) mini: String,
    pub(crate) above: bool,
    pub(crate) cards: Vec<String>,
}

/// The board state [`KANBAN_BOARD_PROBE`] returns.
#[derive(Debug, Deserialize)]
pub(crate) struct KanbanBoardProbe {
    pub(crate) present: bool,
    pub(crate) grid: String,
    pub(crate) columns: Vec<KanbanColumnNodeProbe>,
}

/// One column node of the board, as [`KANBAN_BOARD_PROBE`] reads it.
#[derive(Debug, Deserialize)]
pub(crate) struct KanbanColumnNodeProbe {
    pub(crate) label: String,
    pub(crate) badge: String,
    pub(crate) expanded: bool,
    pub(crate) survived: bool,
}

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

/// The routed-area state [`ROUTES_PROBE`] returns.
#[derive(Debug, Deserialize)]
pub(crate) struct RoutesProbe {
    pub(crate) present: bool,
    pub(crate) children: usize,
    pub(crate) text: String,
}

/// The container state [`CONTAINER_PROBE`] returns.
#[derive(Debug, Deserialize)]
pub(crate) struct ContainerProbe {
    pub(crate) wrappers: usize,
    pub(crate) active: usize,
    pub(crate) active_id: String,
    pub(crate) active_display: String,
    pub(crate) hidden_id: String,
    pub(crate) hidden_display: String,
    pub(crate) hidden_children: usize,
    pub(crate) hidden_probe: bool,
    pub(crate) body_children: usize,
    pub(crate) history: usize,
    pub(crate) active_view: String,
    pub(crate) active_entity: String,
    pub(crate) in_container: bool,
}

/// Reads every overlay surface: where it renders, whether it paints, and whether it holds the page.
///
/// `body_overlays` counts the nodes a surface would add under `document.body` if it teleported
/// there; decision 12 keeps every surface inside its tab wrapper, so the count stays zero.
pub(crate) const SURFACE_PROBE: &str = r#"() => {
    const surfaces = Array.from(document.querySelectorAll('[data-surface]'));
    const activeTab = document.querySelector('[data-tab-active="true"]');
    const open = surfaces.filter((surface) => getComputedStyle(surface).display !== 'none');
    const shown = open[0];
    const panel = shown ? shown.querySelector('[data-surface-panel]') : null;
    const rect = panel ? panel.getBoundingClientRect() : null;
    const wrapper = shown ? shown.closest('[data-tab-id]') : null;
    const hit = document.elementFromPoint(
        Math.floor(window.innerWidth / 2),
        Math.floor(window.innerHeight / 2),
    );
    return {
        surfaces: surfaces.length,
        open: open.length,
        open_names: open.map((surface) => surface.getAttribute('data-surface')).join(','),
        open_in_active_tab: open.filter((surface) => activeTab && activeTab.contains(surface)).length,
        inside_tab: wrapper ? wrapper.getAttribute('data-tab-id') : '',
        wrapper_display: wrapper ? getComputedStyle(wrapper).display : 'missing',
        panel_width: rect ? Math.round(rect.width) : 0,
        panel_height: rect ? Math.round(rect.height) : 0,
        hit_in_surface: surfaces.some((surface) => surface.contains(hit)),
        focus_in_surface: surfaces.some((surface) => surface.contains(document.activeElement)),
        active_element: document.activeElement
            ? document.activeElement.tagName + '.' + (document.activeElement.className || '')
            : 'none',
        body_overlays: document.querySelectorAll(
            'body > [data-surface], body > [data-surface-backdrop], body > .thaw-dialog, body > .thaw-overlay-drawer-container, body > .thaw-overlay-drawer',
        ).length,
        body_children: document.body.childElementCount,
        scroll_locks: document.querySelectorAll('style[data-c5t-scroll-lock]').length,
    };
}"#;

/// The surface state [`SURFACE_PROBE`] returns.
#[derive(Debug, Deserialize)]
pub(crate) struct SurfaceProbe {
    pub(crate) surfaces: usize,
    pub(crate) open: usize,
    pub(crate) open_names: String,
    pub(crate) open_in_active_tab: usize,
    pub(crate) inside_tab: String,
    pub(crate) wrapper_display: String,
    pub(crate) panel_width: f64,
    pub(crate) panel_height: f64,
    pub(crate) hit_in_surface: bool,
    pub(crate) focus_in_surface: bool,
    pub(crate) active_element: String,
    pub(crate) body_overlays: usize,
    pub(crate) body_children: usize,
    pub(crate) scroll_locks: usize,
}

/// Writes one storage key from an argument pair, so a boot restores the session it holds.
pub(crate) const WRITE_SESSION_PROBE: &str = r#"([key, value]) => {
    localStorage.setItem(key, value);
    return true;
}"#;

/// Removes one storage key, so the next boot has no session to restore.
pub(crate) const CLEAR_SESSION_PROBE: &str = r#"(key) => {
    localStorage.removeItem(key);
    return true;
}"#;

/// Runs a control's own click handler, without the pointer reaching it.
///
/// An open surface owns the pointer: its backdrop covers the viewport. A tab trigger behind that
/// backdrop is therefore reached through the handler the app itself installed.
pub(crate) const CLICK_THROUGH_PROBE: &str = r#"(selector) => {
    const element = document.querySelector(selector);
    if (!element) return false;
    element.click();
    return true;
}"#;

/// Reads the strip: whether it shows, which row each chip sits in, and how each chip is built.
///
/// `separated` is the structural pin: it is true only when the `×` control and the activate control
/// both exist and the `×` control is not a descendant of the activate control.
pub(crate) const STRIP_PROBE: &str = r#"() => {
    const root = document.querySelector('[data-strip]');
    const rows = Array.from(document.querySelectorAll('[data-strip-row]')).map((row) => ({
        name: row.getAttribute('data-strip-row') || '',
        chips: Array.from(row.querySelectorAll('[data-strip-tab]')).map((chip) => {
            const activate = chip.querySelector('[data-tab-activate]');
            const close = chip.querySelector('[data-tab-close]');
            return {
                id: chip.getAttribute('data-strip-tab') || '',
                kind: chip.getAttribute('data-strip-kind') || '',
                active: chip.getAttribute('data-strip-active') === 'true',
                ancestor: chip.getAttribute('data-tab-ancestor') === 'true',
                background: getComputedStyle(chip).backgroundColor,
                label: activate ? (activate.textContent || '').trim() : '',
                separated: activate !== null && close !== null
                    && close.closest('[data-tab-activate]') === null,
            };
        }),
    }));
    return {
        present: root !== null,
        visible: root ? getComputedStyle(root).display !== 'none' : false,
        rows: rows,
    };
}"#;

/// The strip state [`STRIP_PROBE`] returns.
#[derive(Debug, Deserialize)]
pub(crate) struct StripProbe {
    pub(crate) present: bool,
    pub(crate) visible: bool,
    pub(crate) rows: Vec<StripRowProbe>,
}

/// One strip row and the chips it holds.
#[derive(Debug, Deserialize)]
pub(crate) struct StripRowProbe {
    pub(crate) name: String,
    pub(crate) chips: Vec<StripChipProbe>,
}

/// One tab chip: its id, its surface kind, whether it is the active chip, whether it is the
/// ancestor of the active child, its computed background, its label, and whether its close control
/// is structurally separate from its activate control.
#[derive(Debug, Deserialize)]
pub(crate) struct StripChipProbe {
    pub(crate) id: String,
    pub(crate) kind: String,
    pub(crate) active: bool,
    pub(crate) ancestor: bool,
    pub(crate) background: String,
    pub(crate) label: String,
    pub(crate) separated: bool,
}

/// Reads every tab wrapper: its id, visibility, and the surface mounted inside it.
pub(crate) const TABS_PROBE: &str = r#"() => Array.from(document.querySelectorAll('[data-tab-id]')).map((wrapper) => ({
    id: wrapper.getAttribute('data-tab-id') || '',
    active: wrapper.getAttribute('data-tab-active') === 'true',
    display: getComputedStyle(wrapper).display,
    view: wrapper.querySelector('[data-tab-view]')
        ? wrapper.querySelector('[data-tab-view]').getAttribute('data-tab-view')
        : '',
    entity: wrapper.querySelector('[data-tab-entity-id]')
        ? wrapper.querySelector('[data-tab-entity-id]').getAttribute('data-tab-entity-id')
        : '',
}))"#;

/// The wrapper state [`TABS_PROBE`] returns.
#[derive(Debug, Deserialize)]
pub(crate) struct TabEntry {
    pub(crate) id: String,
    pub(crate) active: bool,
    pub(crate) display: String,
    pub(crate) view: String,
    pub(crate) entity: String,
}

/// Reads the path the address bar holds, without touching history.
pub(crate) const PATH_PROBE: &str = r#"() => location.pathname"#;

/// Dispatches one `keydown` on the window, exactly as the webview delivers it.
///
/// The return value is `defaultPrevented`: it is true only when the app's own handler ran and claimed
/// the chord. A plain Chromium claims Cmd+W and Ctrl+Tab before the page sees them, so this probe is
/// the Tier-1 witness that the handler is wired (decision 17).
pub(crate) const KEYDOWN_PROBE: &str = r#"([key, meta, ctrl, shift, repeat]) => {
    const event = new KeyboardEvent('keydown', {
        key: key,
        bubbles: true,
        cancelable: true,
        metaKey: meta,
        ctrlKey: ctrl,
        shiftKey: shift,
        repeat: repeat,
    });
    window.dispatchEvent(event);
    return event.defaultPrevented;
}"#;

/// The update pill, its controls, and its place in the stacking order.
///
/// `pill_z`, `nav_z`, and `surface_z` are the computed z-index values of the pill, the app nav, and
/// the open inline surface. The hit test reads the pointer at the pill's own centre, which is how a
/// surface covering the pill proves the stacking order the CSS declares.
pub(crate) const PILL_PROBE: &str = r#"() => {
    const pill = document.querySelector('[data-update-pill]');
    const nav = document.querySelector('nav');
    const surface = Array.from(document.querySelectorAll('[data-surface]'))
        .find((candidate) => getComputedStyle(candidate).display !== 'none');
    const depth = (element) => {
        if (!element) return null;
        const value = getComputedStyle(element).zIndex;
        return value === 'auto' ? 0 : parseInt(value, 10);
    };
    const rect = pill ? pill.getBoundingClientRect() : null;
    const hit = rect
        ? document.elementFromPoint(
            Math.floor(rect.left + rect.width / 2),
            Math.floor(rect.top + rect.height / 2),
        )
        : null;
    const sentence = pill ? pill.querySelector('[data-update-text]') : null;
    const text = sentence ? (sentence.textContent || '').trim() : '';
    return {
        present: pill !== null,
        phase: pill ? (pill.getAttribute('data-update-phase') || '') : '',
        text: text,
        percent: text.includes('%'),
        spinners: pill ? pill.querySelectorAll('[data-update-spinner]').length : 0,
        thaw_spinners: pill ? pill.querySelectorAll('.thaw-spinner').length : 0,
        progress_bars: pill
            ? Array.from(pill.querySelectorAll('progress, [role="progressbar"]'))
                .filter((node) => !node.classList.contains('thaw-spinner'))
                .length
            : 0,
        update_cta: pill ? pill.querySelectorAll('[data-update-install]').length : 0,
        restart_cta: pill ? pill.querySelectorAll('[data-update-restart]').length : 0,
        check_cta: pill ? pill.querySelectorAll('[data-update-check]').length : 0,
        dismiss_cta: pill ? pill.querySelectorAll('[data-update-dismiss]').length : 0,
        position: pill ? getComputedStyle(pill).position : '',
        pill_z: depth(pill),
        nav_z: depth(nav),
        surface_z: depth(surface),
        right_gap: rect ? Math.round(window.innerWidth - rect.right) : -1,
        bottom_gap: rect ? Math.round(window.innerHeight - rect.bottom) : -1,
        in_right_half: rect ? rect.left > window.innerWidth / 2 : false,
        in_bottom_half: rect ? rect.top > window.innerHeight / 2 : false,
        hit_in_pill: pill && hit ? pill.contains(hit) : false,
        hit_in_surface: surface && hit ? surface.contains(hit) : false,
    };
}"#;

/// The pill state [`PILL_PROBE`] returns.
#[derive(Debug, Deserialize)]
pub(crate) struct PillProbe {
    pub(crate) present: bool,
    pub(crate) phase: String,
    pub(crate) text: String,
    pub(crate) percent: bool,
    pub(crate) spinners: usize,
    pub(crate) thaw_spinners: usize,
    pub(crate) progress_bars: usize,
    pub(crate) update_cta: usize,
    pub(crate) restart_cta: usize,
    pub(crate) check_cta: usize,
    pub(crate) dismiss_cta: usize,
    pub(crate) position: String,
    pub(crate) pill_z: Option<i32>,
    pub(crate) nav_z: Option<i32>,
    pub(crate) surface_z: Option<i32>,
    pub(crate) right_gap: i32,
    pub(crate) bottom_gap: i32,
    pub(crate) in_right_half: bool,
    pub(crate) in_bottom_half: bool,
    pub(crate) hit_in_pill: bool,
    pub(crate) hit_in_surface: bool,
}

/// Reads the surface state in one round trip.
pub(crate) async fn surface_probe(page: &Page) -> SurfaceProbe {
    page.evaluate(SURFACE_PROBE, None::<&()>)
        .await
        .expect("the page should report the surface state")
}

/// Reads one kanban column in one round trip.
pub(crate) async fn kanban_column_probe(page: &Page, label: &str) -> KanbanColumnProbe {
    page.evaluate(KANBAN_COLUMN_PROBE, Some(&label))
        .await
        .expect("the page should report the kanban column")
}

/// Marks every kanban column node, and reports how many the board held.
pub(crate) async fn mark_kanban_columns(page: &Page) -> usize {
    page.evaluate(MARK_KANBAN_COLUMNS, None::<&()>)
        .await
        .expect("the page should mark the kanban columns")
}

/// Reads the kanban board in one round trip.
pub(crate) async fn board_probe(page: &Page) -> KanbanBoardProbe {
    page.evaluate(KANBAN_BOARD_PROBE, None::<&()>)
        .await
        .expect("the page should report the kanban board")
}

/// Toggles one kanban column, and reports whether the column carried a control to toggle.
pub(crate) async fn toggle_kanban_column(page: &Page, label: &str) -> bool {
    page.evaluate(TOGGLE_KANBAN_COLUMN, Some(&label))
        .await
        .expect("the page should toggle the kanban column")
}

/// Opens or closes one card's subtasks, and reports whether the card carried a control.
pub(crate) async fn toggle_card_subtasks(page: &Page, task_id: &str) -> bool {
    page.evaluate(TOGGLE_CARD_SUBTASKS, Some(&task_id))
        .await
        .expect("the page should toggle the card's subtasks")
}

/// Marks the card of one task, and reports whether the column held it.
pub(crate) async fn mark_card(page: &Page, task_id: &str) -> bool {
    page.evaluate(MARK_CARD, Some(&task_id))
        .await
        .expect("the page should mark the card")
}

/// Whether the card of one task still carries the marker [`mark_card`] set.
pub(crate) async fn card_marked(page: &Page, task_id: &str) -> bool {
    page.evaluate(CARD_MARKED, Some(&task_id))
        .await
        .expect("the page should report the card's marker")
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

/// The ids of one assertion, ordered, so a pin compares membership and not the page order.
pub(crate) fn sorted<S: AsRef<str>>(ids: impl IntoIterator<Item = S>) -> Vec<String> {
    let mut ids: Vec<String> = ids.into_iter().map(|id| id.as_ref().to_string()).collect();
    ids.sort();
    ids
}

/// Reads the container state in one round trip.
pub(crate) async fn container_probe(page: &Page) -> ContainerProbe {
    page.evaluate(CONTAINER_PROBE, None::<&()>)
        .await
        .expect("the page should report the container state")
}

/// Reads the strip in one round trip.
pub(crate) async fn strip_probe(page: &Page) -> StripProbe {
    page.evaluate(STRIP_PROBE, None::<&()>)
        .await
        .expect("the page should report the strip state")
}

/// The chips of one row, or an empty slice when the row is not rendered.
pub(crate) fn strip_row<'a>(probe: &'a StripProbe, name: &str) -> &'a [StripChipProbe] {
    probe
        .rows
        .iter()
        .find(|row| row.name == name)
        .map(|row| row.chips.as_slice())
        .unwrap_or_default()
}

/// Whether the strip renders this row at all.
pub(crate) fn has_strip_row(probe: &StripProbe, name: &str) -> bool {
    probe.rows.iter().any(|row| row.name == name)
}

/// Every chip of the strip, whatever row renders it.
pub(crate) fn strip_chips(probe: &StripProbe) -> Vec<&StripChipProbe> {
    probe.rows.iter().flat_map(|row| &row.chips).collect()
}

/// The chips the strip marks as the current location.
pub(crate) fn active_chips(probe: &StripProbe) -> Vec<&StripChipProbe> {
    strip_chips(probe)
        .into_iter()
        .filter(|chip| chip.active)
        .collect()
}

/// The chips the strip marks as the parent project of the current location.
pub(crate) fn ancestor_chips(probe: &StripProbe) -> Vec<&StripChipProbe> {
    strip_chips(probe)
        .into_iter()
        .filter(|chip| chip.ancestor)
        .collect()
}

/// Reads every tab wrapper in one round trip.
pub(crate) async fn tabs_probe(page: &Page) -> Vec<TabEntry> {
    page.evaluate(TABS_PROBE, None::<&()>)
        .await
        .expect("the page should report the tab wrappers")
}

/// The wrapper of the surface with this view and entity id.
pub(crate) async fn tab_entry(page: &Page, view: &str, entity: &str) -> TabEntry {
    let deadline = Instant::now() + UI_TIMEOUT;
    loop {
        if let Some(entry) = tabs_probe(page)
            .await
            .into_iter()
            .find(|entry| entry.view == view && entry.entity == entity)
        {
            return entry;
        }
        assert!(
            Instant::now() < deadline,
            "no wrapper renders the {view} surface {entity}"
        );
        thread::sleep(Duration::from_millis(25));
    }
}

/// The path the address bar holds.
pub(crate) async fn page_path(page: &Page) -> String {
    page.evaluate(PATH_PROBE, None::<&()>)
        .await
        .expect("the page should report its path")
}

/// Reads the update pill in one round trip.
pub(crate) async fn pill_probe(page: &Page) -> PillProbe {
    page.evaluate(PILL_PROBE, None::<&()>)
        .await
        .expect("the page should report the update pill")
}
