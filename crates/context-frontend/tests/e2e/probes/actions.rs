//! The probes that write the session and drive a control: storage, click-through, and keydown.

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
