//! The strip probe: each chip, the row it sits in, and how its controls are built.

use playwright_rs::Page;
use serde::Deserialize;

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
