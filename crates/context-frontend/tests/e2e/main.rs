//! Browser end-to-end harness for the SPA.
//!
//! The harness is a standalone cargo test binary: it never links
//! `context_frontend` (that crate is a wasm lib whose cdylib target does not
//! host-link). It builds the app with `trunk build`, serves `dist/` plus a
//! stubbed API from a loopback port, and drives a real Chromium through
//! Playwright.
//!
//! Prerequisite, once per machine:
//!
//! ```text
//! cargo run --manifest-path crates/context-frontend/Cargo.toml \
//!   --features e2e --example install-browsers
//! ```
//!
//! The harness itself:
//!
//! ```text
//! cargo test --manifest-path crates/context-frontend/Cargo.toml \
//!   --features e2e --test e2e
//! ```

mod fixture;
mod harness;
mod interaction;
mod probes;
mod scenario_bars;
mod scenario_boot;
mod scenario_chrome;
mod scenario_kanban;
mod scenario_kanban_expand;
mod scenario_kanban_refresh;
mod scenario_kanban_retry;
mod scenario_page_size;
mod scenario_session;
mod scenario_strip;
mod scenario_surfaces;
mod scenario_task_detail;
mod scenario_update;
mod static_server;
mod stub_data;
mod update_stub;
mod websocket;
