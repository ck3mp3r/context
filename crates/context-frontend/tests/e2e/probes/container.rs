//! The tab shell: the container, its wrappers, the routed area, and the address bar.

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

/// Reads the container state in one round trip.
pub(crate) async fn container_probe(page: &Page) -> ContainerProbe {
    page.evaluate(CONTAINER_PROBE, None::<&()>)
        .await
        .expect("the page should report the container state")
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
