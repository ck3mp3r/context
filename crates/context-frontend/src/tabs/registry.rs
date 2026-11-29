//! The reactive tab registry: the pure model behind one `RwSignal`.

use leptos::prelude::{Get, RwSignal, Set, Update, WithUntracked};

use super::pure::{CloseOutcome, StripRows, Tab, TabId, TabKey, Tabs};

/// The tab registry the shell reads.
///
/// One signal holds the whole model, so every open, activate, and close is a single update and no
/// reader can observe a half-closed state. The registry is `Copy`: pass it down as a handle, not as
/// a borrow.
#[derive(Clone, Copy, Debug)]
pub struct TabRegistry {
    state: RwSignal<Tabs>,
    focus_lost: RwSignal<bool>,
}

impl TabRegistry {
    /// Start with no open tab: chrome home.
    pub fn new() -> Self {
        Self {
            state: RwSignal::new(Tabs::default()),
            focus_lost: RwSignal::new(false),
        }
    }

    /// Every open tab, in strip order.
    pub fn tabs(&self) -> Vec<Tab> {
        self.state
            .try_get()
            .map(|tabs| tabs.tabs().to_vec())
            .unwrap_or_default()
    }

    /// Number of open tabs.
    pub fn len(&self) -> usize {
        self.state.try_get().map_or(0, |tabs| tabs.len())
    }

    /// Whether no tab is open, which is chrome home.
    pub fn is_empty(&self) -> bool {
        self.state
            .try_get()
            .map(|tabs| tabs.is_empty())
            .unwrap_or(true)
    }

    /// The focused tab id, or `None` on chrome home.
    pub fn active(&self) -> Option<TabId> {
        self.state.try_get().and_then(|tabs| tabs.active())
    }

    /// The identity of the active tab.
    pub fn active_key(&self) -> Option<TabKey> {
        self.state
            .try_get()
            .and_then(|tabs| tabs.active_key().cloned())
    }

    /// The project the active tab belongs to (decision 19). Derived, never stored.
    pub fn active_project(&self) -> Option<String> {
        self.state
            .try_get()
            .and_then(|tabs| tabs.active_project().map(str::to_string))
    }

    /// Whether the last focus loss came from a close, so no tab is focused while tabs stay open.
    ///
    /// Chrome navigation clears focus too, and it must write no URL, so the writer cannot treat
    /// every `None` as a closed section. A close that leaves no focus sets this flag; every call
    /// that takes focus clears it.
    pub fn focus_lost(&self) -> bool {
        self.focus_lost
            .try_with_untracked(|lost| *lost)
            .unwrap_or(false)
    }

    /// Open a surface and focus it, or focus it when it is already open (decision 6).
    ///
    /// A disposed signal yields the detached id, which names no tab anywhere.
    pub fn open(&self, key: TabKey) -> TabId {
        let mut opened = TabId::default();
        self.state.update(|tabs| opened = tabs.open(key));
        self.set_focus_lost(false);
        opened
    }

    /// Open a surface inside `project_id` and focus it, or focus it when it is already open.
    ///
    /// The tab becomes a child of that project: row 2 lists it while the project is active and a
    /// close of the project removes it (ruling L, decision 9).
    pub fn open_in(&self, key: TabKey, project_id: &str) -> TabId {
        let mut opened = TabId::default();
        self.state
            .update(|tabs| opened = tabs.open_in(key, project_id));
        self.set_focus_lost(false);
        opened
    }

    /// Focus an open tab. An id that names no open tab changes nothing.
    pub fn activate(&self, id: TabId) -> bool {
        let mut activated = false;
        self.state.update(|tabs| activated = tabs.activate(id));
        if activated {
            self.set_focus_lost(false);
        }
        activated
    }

    /// Focus the surface a project chip names: the last selected surface of that project — its own
    /// tab or the task list it last showed.
    ///
    /// The whole rule runs inside one update, so no reader sees the remembered surface and the focus
    /// move apart. The returned id is the tab the update focused, or `None` when the project has no
    /// open tab and no remembered surface.
    pub fn activate_project(&self, project_id: &str) -> Option<TabId> {
        let mut activated = None;
        self.state
            .update(|tabs| activated = tabs.activate_project(project_id));
        if activated.is_some() {
            self.set_focus_lost(false);
        }
        activated
    }

    /// Clear focus and keep every tab open, which is what chrome navigation does.
    ///
    /// A strip that is already deactivated is left untouched, so a repeated chrome navigation
    /// notifies no reader. The signal update is the one place the registry learns "no active tab"
    /// without closing a tab.
    pub fn deactivate(&self) -> bool {
        if self.state.with_untracked(|tabs| tabs.active().is_none()) {
            return false;
        }
        self.state.update(|tabs| {
            tabs.deactivate();
        });
        self.set_focus_lost(false);
        true
    }

    /// Open a stored surface without focusing or mounting it (decision 14).
    ///
    /// The tab lands in strip order and mounts on its first activation, so a restore mounts only the
    /// active tab. The caller focuses the restored active tab afterwards.
    pub fn restore(&self, key: TabKey, parent: Option<String>) -> TabId {
        let mut restored = TabId::default();
        self.state
            .update(|tabs| restored = tabs.restore(key, parent));
        restored
    }

    /// Whether this tab's surface is mounted.
    pub fn mounted(&self, id: TabId) -> bool {
        self.state.try_get().is_some_and(|tabs| tabs.is_mounted(id))
    }

    /// Close a tab, cascade a project's children, and move `active` in one update.
    ///
    /// A close that leaves no focused tab records the focus loss, so the writer can tell it apart
    /// from chrome navigation: the closed section's home is written, and a chrome view is not.
    pub fn close(&self, id: TabId) -> CloseOutcome {
        let mut outcome = CloseOutcome::NotOpen;
        self.state.update(|tabs| outcome = tabs.close(id));
        self.set_focus_lost(matches!(outcome, CloseOutcome::Closed { active: None, .. }));
        outcome
    }

    /// Focus the next tab of the cycle ring.
    pub fn cycle_next(&self) -> Option<TabId> {
        let mut next = None;
        self.state.update(|tabs| next = tabs.cycle_next());
        next
    }

    /// Focus the previous tab of the cycle ring.
    pub fn cycle_previous(&self) -> Option<TabId> {
        let mut previous = None;
        self.state.update(|tabs| previous = tabs.cycle_previous());
        previous
    }

    /// The two strip rows for the current state.
    pub fn strip_rows(&self) -> StripRows {
        self.state
            .try_get()
            .map(|tabs| tabs.strip_rows())
            .unwrap_or_default()
    }

    /// The identity of every open tab, for the "already open" lookup.
    pub fn descriptors(&self) -> Vec<(TabId, TabKey)> {
        self.state
            .try_get()
            .map(|tabs| tabs.descriptors())
            .unwrap_or_default()
    }

    /// Record whether the last focus loss came from a close.
    ///
    /// Only a change notifies, so a call that takes focus on a strip that never lost focus costs no
    /// update.
    fn set_focus_lost(&self, lost: bool) {
        if self.focus_lost.with_untracked(|current| *current) != lost {
            self.focus_lost.set(lost);
        }
    }
}

impl Default for TabRegistry {
    fn default() -> Self {
        Self::new()
    }
}
