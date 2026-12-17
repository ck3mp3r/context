//! The mutable update stub: the status body the pill re-reads, and the frames it sends.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU16, Ordering};

/// The mutable part of the update stub.
///
/// The pill re-reads `/update/status` after every announcement, so a test re-stubs this state and
/// sends an `UpdateStateChanged` frame to drive one phase.
pub(crate) struct UpdateStub {
    status: Mutex<String>,
    restart: AtomicU16,
}

impl UpdateStub {
    pub(crate) fn new() -> Self {
        Self {
            status: Mutex::new(update_status_body("idle", None, None)),
            restart: AtomicU16::new(202),
        }
    }

    pub(crate) fn set_status(&self, status: &str, candidate: Option<&str>, message: Option<&str>) {
        if let Ok(mut body) = self.status.lock() {
            *body = update_status_body(status, candidate, message);
        }
    }

    pub(crate) fn status_body(&self) -> String {
        self.status
            .lock()
            .map(|body| body.clone())
            .unwrap_or_default()
    }

    pub(crate) fn set_restart_status(&self, status: u16) {
        self.restart.store(status, Ordering::Relaxed);
    }

    pub(crate) fn restart_status(&self) -> u16 {
        self.restart.load(Ordering::Relaxed)
    }
}

/// The `/update/status` body for one phase, in the shape `UpdateStatusPayload` deserializes.
pub(crate) fn update_status_body(
    status: &str,
    candidate: Option<&str>,
    message: Option<&str>,
) -> String {
    let candidate = candidate
        .map(|version| format!(",\"candidate_version\":\"{version}\""))
        .unwrap_or_default();
    let message = message
        .map(|message| format!(",\"message\":\"{message}\""))
        .unwrap_or_default();

    format!(
        "{{\"current_version\":\"{}\",\"status\":\"{status}\"{candidate}{message}}}",
        env!("CARGO_PKG_VERSION")
    )
}

/// One `/ws` announcement of an update state change, in the shape `UpdateMessage` deserializes.
pub(crate) fn update_state_frame(status: &str, version: &str) -> String {
    format!(
        "{{\"type\":\"UpdateStateChanged\",\"data\":{{\"status\":\"{status}\",\"version\":\"{version}\"}}}}"
    )
}

/// One announcement for a phase that names no candidate version, which is how an install's
/// `downloading` and `installing` frames arrive.
pub(crate) fn update_phase_frame(status: &str) -> String {
    format!(
        "{{\"type\":\"UpdateStateChanged\",\"data\":{{\"status\":\"{status}\",\"version\":null}}}}"
    )
}
