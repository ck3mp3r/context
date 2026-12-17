//! Page interaction: the waiters, announcers, and drivers the scenarios share.

use std::thread;
use std::time::{Duration, Instant};

use playwright_rs::Page;
use playwright_rs::expect;

use crate::fixture::{
    ANNOUNCE_RETRY, BOGUS_ID, BOOT_TIMEOUT, PROJECT_ID, PROJECT_TITLE, SECOND_PROJECT_ID,
    SECOND_PROJECT_TITLE, SESSION_KEY, TASK_LIST_ID, UI_TIMEOUT,
};
use crate::probes::{
    CLEAR_SESSION_PROBE, CLICK_THROUGH_PROBE, ContainerProbe, KANBAN_COLUMN_SCROLL, KEYDOWN_PROBE,
    KanbanColumnProbe, PillProbe, StripProbe, SurfaceProbe, TaskDialogProbe, WRITE_SESSION_PROBE,
    container_probe, kanban_column_probe, pill_probe, strip_probe, surface_probe,
    task_dialog_probe,
};
use crate::static_server::StaticServer;
use crate::websocket::WebSocketStub;

/// Waits for a surface to be open and painted in the active tab.
pub(crate) async fn wait_for_open_surface(page: &Page, name: &str) -> SurfaceProbe {
    let deadline = Instant::now() + UI_TIMEOUT;
    loop {
        let probe = surface_probe(page).await;
        if probe.open == 1 && probe.open_names == name && probe.open_in_active_tab == 1 {
            return probe;
        }
        assert!(
            Instant::now() < deadline,
            "the {name} surface never opened in the active tab: {probe:?}"
        );
        thread::sleep(Duration::from_millis(25));
    }
}

/// Opens the fixture board: the project card, its task lists panel, and the fixture task list's tab.
pub(crate) async fn open_fixture_board(page: &Page, origin: &str) {
    clear_session(page).await;
    page.goto(origin, None)
        .await
        .expect("the SPA origin should load");
    expect(page.locator("[data-page=\"projects\"]"))
        .with_timeout(BOOT_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the Projects page should render");
    page.locator(format!("[data-project-card=\"{PROJECT_ID}\"]"))
        .first()
        .click(None)
        .await
        .expect("the project card should open its tab");
    wait_for_container(page, "the project tab open", |probe| {
        probe.wrappers == 1 && probe.active_view == "project"
    })
    .await;
    page.locator("[data-tab-active=\"true\"] [data-panel=\"task-lists\"]")
        .click(None)
        .await
        .expect("the Task Lists pill should be clickable");
    let task_list_card = page.locator(format!(
        "[data-tab-active=\"true\"] [data-task-list-card=\"{TASK_LIST_ID}\"]",
    ));
    expect(task_list_card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the task lists panel should list the fixture task list");
    task_list_card
        .click(None)
        .await
        .expect("the task list card should open its child tab");
    wait_for_container(page, "the task list tab open", |probe| {
        probe.wrappers == 2 && probe.active_view == "task-list"
    })
    .await;
}

/// Waits until no surface paints.
pub(crate) async fn wait_for_closed_surface(page: &Page) -> SurfaceProbe {
    let deadline = Instant::now() + UI_TIMEOUT;
    loop {
        let probe = surface_probe(page).await;
        if probe.open == 0 {
            return probe;
        }
        assert!(
            Instant::now() < deadline,
            "a surface stayed open: {probe:?}"
        );
        thread::sleep(Duration::from_millis(25));
    }
}

/// Polls one kanban column until `predicate` holds, so its fetches have time to land.
pub(crate) async fn wait_for_kanban_column(
    page: &Page,
    label: &str,
    predicate: impl Fn(&KanbanColumnProbe) -> bool,
) -> KanbanColumnProbe {
    let deadline = Instant::now() + UI_TIMEOUT;
    loop {
        let probe = kanban_column_probe(page, label).await;
        if predicate(&probe) {
            return probe;
        }
        assert!(
            Instant::now() < deadline,
            "the {label} column never reached the expected state: {probe:?}"
        );
        thread::sleep(Duration::from_millis(25));
    }
}

/// Polls the open task detail surface until `predicate` holds, so its panes have time to render.
pub(crate) async fn wait_for_task_dialog(
    page: &Page,
    what: &str,
    predicate: impl Fn(&TaskDialogProbe) -> bool,
) -> TaskDialogProbe {
    let deadline = Instant::now() + UI_TIMEOUT;
    loop {
        let probe = task_dialog_probe(page).await;
        if predicate(&probe) {
            return probe;
        }
        assert!(
            Instant::now() < deadline,
            "the task detail surface never showed {what}: {probe:?}"
        );
        thread::sleep(Duration::from_millis(25));
    }
}

/// Pulls one kanban column to the bottom of its scroll area, which is where the load-more guard
/// reads the column's position.
pub(crate) async fn scroll_kanban_column_to_bottom(page: &Page, label: &str) {
    let scrolled: bool = page
        .evaluate(KANBAN_COLUMN_SCROLL, Some(&label))
        .await
        .expect("the page should report the kanban column's scroll area");
    assert!(
        scrolled,
        "the {label} column should carry a scroll area to pull to the bottom"
    );
}

/// Polls the container until `predicate` holds, so a websocket frame has time to reach the app.
pub(crate) async fn wait_for_container(
    page: &Page,
    what: &str,
    predicate: impl Fn(&ContainerProbe) -> bool,
) -> ContainerProbe {
    let deadline = Instant::now() + UI_TIMEOUT;
    loop {
        let probe = container_probe(page).await;
        if predicate(&probe) {
            return probe;
        }
        assert!(
            Instant::now() < deadline,
            "the container never showed {what}: {probe:?}"
        );
        thread::sleep(Duration::from_millis(25));
    }
}

/// Gives one frame on the loopback socket time to reach the app, so a "nothing changed" pin means
/// what it says. A frame on loopback lands in microseconds; this margin is two orders wider.
pub(crate) fn settle_frame() {
    thread::sleep(Duration::from_millis(500));
}

/// Waits until the server has answered `count` requests for one API path.
///
/// A "no fetch" pin must not race the app: the label resolve is asynchronous, so the count is polled
/// before the exact value is asserted.
pub(crate) fn wait_for_api_calls(server: &StaticServer, path: &str, count: usize) {
    let deadline = Instant::now() + UI_TIMEOUT;
    while server.api_calls(path) < count {
        assert!(
            Instant::now() < deadline,
            "the API never answered {count} request(s) for {path}"
        );
        thread::sleep(Duration::from_millis(25));
    }
}

/// Waits until the server has answered `count` requests for one API path carrying `needle`.
pub(crate) fn wait_for_api_calls_containing(
    server: &StaticServer,
    path: &str,
    needle: &str,
    count: usize,
) {
    let deadline = Instant::now() + UI_TIMEOUT;
    while server.api_calls_containing(path, needle) < count {
        assert!(
            Instant::now() < deadline,
            "the API never answered {count} request(s) for {path} carrying {needle}"
        );
        thread::sleep(Duration::from_millis(25));
    }
}

/// Announces one update state change and resends it until the app answers with a status fetch.
///
/// The stub owns a single socket and writes fire-and-forget: a frame handed to a socket the page
/// has abandoned is lost with no error and no retry, so one announcement can leave the pill
/// without the state the pins expect. Re-announcing an identical state is safe — the pill reads
/// `/api/v1/update/status` once per frame and keeps no state of its own — so a resend repeats a
/// read and nothing else.
pub(crate) fn announce_update(
    server: &StaticServer,
    socket: &WebSocketStub,
    announced: &str,
    frame: &str,
) {
    let answered = server.api_calls("update/status") + 1;
    let deadline = Instant::now() + UI_TIMEOUT;
    let mut attempts = 0usize;
    let mut unwritten = 0usize;
    while server.api_calls("update/status") < answered {
        assert!(
            Instant::now() < deadline,
            "the app never answered {attempts} announcement(s) for the {announced} update state \
             with a status fetch, and {unwritten} of them could not be written"
        );
        if socket.write_frame(frame).is_err() {
            unwritten += 1;
        }
        attempts += 1;
        let retry = Instant::now() + ANNOUNCE_RETRY;
        while Instant::now() < retry && server.api_calls("update/status") < answered {
            thread::sleep(Duration::from_millis(25));
        }
    }
}

/// Announces one task event and resends it until the board answers with a stats fetch.
///
/// A task event always refetches the board's stats, so that fetch is the witness that the frame
/// reached the app: the stub writes fire-and-forget, and a frame handed to a socket the page has
/// abandoned is lost with no error and no retry. Re-announcing a task event is safe — a column
/// places the row it names, and placing it twice leaves it where the first announcement put it.
pub(crate) fn announce_task_event(
    server: &StaticServer,
    socket: &WebSocketStub,
    stats_path: &str,
    frame: &str,
) {
    let answered = server.api_calls(stats_path) + 1;
    let deadline = Instant::now() + UI_TIMEOUT;
    let mut attempts = 0usize;
    let mut unwritten = 0usize;
    while server.api_calls(stats_path) < answered {
        assert!(
            Instant::now() < deadline,
            "the board never refetched {stats_path} after {attempts} task announcement(s), and \
             {unwritten} of them could not be written"
        );
        if socket.write_frame(frame).is_err() {
            unwritten += 1;
        }
        attempts += 1;
        let retry = Instant::now() + ANNOUNCE_RETRY;
        while Instant::now() < retry && server.api_calls(stats_path) < answered {
            thread::sleep(Duration::from_millis(25));
        }
    }
}

/// Clears the stored session, so the next boot is chrome and not a restore (decision 14).
pub(crate) async fn clear_session(page: &Page) {
    let _: bool = page
        .evaluate(CLEAR_SESSION_PROBE, Some(&SESSION_KEY))
        .await
        .expect("the page should clear the stored session");
}

/// Writes a session string, so the next boot restores what it holds (decision 14).
pub(crate) async fn write_session(page: &Page, raw: &str) {
    let _: bool = page
        .evaluate(WRITE_SESSION_PROBE, Some(&(SESSION_KEY, raw)))
        .await
        .expect("the page should write the stored session");
}

/// A session with one project the stub serves and one it does not, the missing surface active.
pub(crate) fn stale_session() -> String {
    format!(
        "{{\"version\":1,\"tabs\":[{{\"key\":{{\"kind\":\"project\",\"id\":\"{PROJECT_ID}\"}},\"title\":\"stale label\",\"parent\":null}},{{\"key\":{{\"kind\":\"project\",\"id\":\"{BOGUS_ID}\"}},\"title\":\"gone label\",\"parent\":null}}],\"active\":{{\"kind\":\"project\",\"id\":\"{BOGUS_ID}\"}}}}"
    )
}

/// Runs a control's own click handler, for a control an open surface's backdrop covers.
pub(crate) async fn click_through(page: &Page, selector: &str) {
    expect(page.locator(selector))
        .with_timeout(UI_TIMEOUT)
        .to_have_count(1)
        .await
        .unwrap_or_else(|error| panic!("{selector} should exist before its click: {error}"));

    let clicked: bool = page
        .evaluate(CLICK_THROUGH_PROBE, Some(&selector))
        .await
        .expect("the page should run the control's click handler");
    assert!(
        clicked,
        "{selector} should be reachable through its handler"
    );
}

/// Polls the strip until `predicate` holds.
pub(crate) async fn wait_for_strip(
    page: &Page,
    what: &str,
    predicate: impl Fn(&StripProbe) -> bool,
) -> StripProbe {
    let deadline = Instant::now() + UI_TIMEOUT;
    loop {
        let probe = strip_probe(page).await;
        if predicate(&probe) {
            return probe;
        }
        assert!(
            Instant::now() < deadline,
            "the strip never showed {what}: {probe:?}"
        );
        thread::sleep(Duration::from_millis(25));
    }
}

/// Parks the pointer away from the strip, so a `hover` rule cannot colour the chip a reading is
/// about. The strip owns the top of the window, so the bottom-left corner is always clear of it.
pub(crate) async fn park_pointer(page: &Page) {
    page.mouse()
        .move_to(4.0, 700.0, None)
        .await
        .expect("the pointer should park away from the strip");
}

/// Dispatches one synthetic `keydown` on the window and reports whether the app claimed it.
pub(crate) async fn press_chord(
    page: &Page,
    key: &str,
    meta: bool,
    ctrl: bool,
    shift: bool,
) -> bool {
    press_chord_repeat(page, key, meta, ctrl, shift, false).await
}

/// Dispatches one synthetic `keydown` that reports the key-hold state the webview sets.
pub(crate) async fn press_chord_repeat(
    page: &Page,
    key: &str,
    meta: bool,
    ctrl: bool,
    shift: bool,
    repeat: bool,
) -> bool {
    page.evaluate(KEYDOWN_PROBE, Some(&(key, meta, ctrl, shift, repeat)))
        .await
        .expect("the page should accept a synthetic keydown")
}

/// Polls the pill until `predicate` holds, so a websocket frame and the status fetch it triggers
/// have time to reach the app.
pub(crate) async fn wait_for_pill(
    page: &Page,
    what: &str,
    predicate: impl Fn(&PillProbe) -> bool,
) -> PillProbe {
    let deadline = Instant::now() + UI_TIMEOUT;
    loop {
        let probe = pill_probe(page).await;
        if predicate(&probe) {
            return probe;
        }
        assert!(
            Instant::now() < deadline,
            "the update pill never reached {what}: {probe:?}"
        );
        thread::sleep(Duration::from_millis(25));
    }
}

/// A session holding both stub projects, the second one active.
///
/// The first project therefore restores unmounted, which is the state a close has to activate without
/// blanking the content area.
pub(crate) fn two_project_session() -> String {
    format!(
        "{{\"version\":1,\"tabs\":[{{\"key\":{{\"kind\":\"project\",\"id\":\"{PROJECT_ID}\"}},\"title\":\"{PROJECT_TITLE}\",\"parent\":null}},{{\"key\":{{\"kind\":\"project\",\"id\":\"{SECOND_PROJECT_ID}\"}},\"title\":\"{SECOND_PROJECT_TITLE}\",\"parent\":null}}],\"active\":{{\"kind\":\"project\",\"id\":\"{SECOND_PROJECT_ID}\"}}}}"
    )
}
