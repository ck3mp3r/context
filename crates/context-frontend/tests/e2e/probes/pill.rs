//! The update pill probe: its controls, and its place in the stacking order.

use playwright_rs::Page;
use serde::Deserialize;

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

/// Reads the update pill in one round trip.
pub(crate) async fn pill_probe(page: &Page) -> PillProbe {
    page.evaluate(PILL_PROBE, None::<&()>)
        .await
        .expect("the page should report the update pill")
}
