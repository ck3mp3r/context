//! The overlay surface probe: where a surface renders, and whether it holds the page.

use playwright_rs::Page;
use serde::Deserialize;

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

/// Reads the surface state in one round trip.
pub(crate) async fn surface_probe(page: &Page) -> SurfaceProbe {
    page.evaluate(SURFACE_PROBE, None::<&()>)
        .await
        .expect("the page should report the surface state")
}
