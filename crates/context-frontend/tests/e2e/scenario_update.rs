//! The update scenario: the pill's phases, its stacking order, and its dismissal.

use playwright_rs::expect;

use crate::fixture::{
    PROJECT_ID, TASK_ID, TASK_LIST_ID, UI_TIMEOUT, UPDATE_LIVE_VERSION, UPDATE_NEWER_VERSION,
    UPDATE_VERSION,
};
use crate::harness::{Harness, run_scenario};
use crate::interaction::{
    announce_update, settle_frame, wait_for_api_calls, wait_for_closed_surface,
    wait_for_open_surface, wait_for_pill,
};
use crate::probes::pill_probe;
use crate::update_stub::{update_phase_frame, update_state_frame};

#[test]
fn update_pill() {
    run_scenario("update pill", scenario_update_pill);
}

async fn scenario_update_pill(harness: Harness) {
    let Harness {
        page,
        server,
        socket,
        browser,
        ..
    } = harness;

    // Setup: let the mount's own update check land, so no answer still in flight can overwrite the
    // state the pins announce.
    wait_for_api_calls(&server, "update/status", 1);

    // === Update pill (one surface, app level, bottom right) ===

    // Pin (idle): nothing is announced, so nothing shows. The mount fetch has long landed.
    let idle = pill_probe(&page).await;
    assert!(
        !idle.present,
        "an idle update state shows no pill, got {idle:?}"
    );

    // Pin (available): the candidate version, the Update call to action, and a dismiss control.
    server.set_update_status("available", Some(UPDATE_VERSION), None);
    announce_update(
        &server,
        &socket,
        "available",
        &update_state_frame("available", UPDATE_VERSION),
    );
    let available = wait_for_pill(&page, "available", |probe| {
        probe.present && probe.phase == "available"
    })
    .await;
    assert_eq!(
        available.text,
        format!("Update {UPDATE_VERSION} available"),
        "the available pill names the candidate version"
    );
    assert_eq!(
        available.update_cta, 1,
        "the available pill offers Update: {available:?}"
    );
    assert_eq!(
        available.dismiss_cta, 1,
        "the available pill can be dismissed: {available:?}"
    );
    assert_eq!(
        available.restart_cta, 0,
        "no restart is offered before an install: {available:?}"
    );

    // Pin (dismissal, per version): the dismissal names one candidate, so re-announcing the same
    // version keeps the pill hidden and a newer one brings it back.
    page.locator("[data-update-pill] [data-update-dismiss]")
        .click(None)
        .await
        .expect("the dismiss control should be clickable");
    let dismissed = wait_for_pill(&page, "dismissed", |probe| !probe.present).await;
    assert!(
        !dismissed.present,
        "a dismissal hides the pill: {dismissed:?}"
    );

    announce_update(
        &server,
        &socket,
        "dismissed",
        &update_state_frame("available", UPDATE_VERSION),
    );
    settle_frame();
    let still_dismissed = pill_probe(&page).await;
    assert!(
        !still_dismissed.present,
        "a same-version re-announcement keeps the dismissed pill hidden: {still_dismissed:?}"
    );

    // Pin (dismissal survives an install): `downloading` arrives without the candidate fields, and
    // the dismissed candidate stays hidden through it.
    server.set_update_status("downloading", None, None);
    announce_update(
        &server,
        &socket,
        "installing",
        &update_phase_frame("downloading"),
    );
    settle_frame();
    let during_install = pill_probe(&page).await;
    assert!(
        !during_install.present,
        "a dismissed candidate stays hidden through the install: {during_install:?}"
    );

    // Pin (stacking): the pill floats above the app chrome but below an open inline surface, which
    // covers it completely, so a dialog never sits under an update notice.
    page.locator("nav a[href=\"/\"]")
        .first()
        .click(None)
        .await
        .expect("the Projects nav link should return to chrome home");
    let host_card = page.locator(format!("[data-project-card=\"{PROJECT_ID}\"]"));
    expect(host_card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the chrome Projects view should render its cards");
    host_card
        .click(None)
        .await
        .expect("the project card should focus its open tab");
    page.locator("[data-tab-active=\"true\"] [data-panel=\"task-lists\"]")
        .click(None)
        .await
        .expect("the Task Lists pill should be clickable");
    let host_task_list = page.locator(format!(
        "[data-tab-active=\"true\"] [data-task-list-card=\"{TASK_LIST_ID}\"]",
    ));
    expect(host_task_list.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the task lists panel should list the fixture task list");
    host_task_list
        .click(None)
        .await
        .expect("the task list card should focus its open tab");
    let task_card = page
        .locator(format!(
            "[data-tab-active=\"true\"] [data-task-card=\"{TASK_ID}\"]",
        ))
        .first();
    expect(task_card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the task list tab should render the fixture task card");
    task_card
        .click(None)
        .await
        .expect("the task card should open the task detail surface");
    wait_for_open_surface(&page, "task-detail").await;

    // Pin (dismissal, newer candidate): a version newer than the dismissed one brings the pill back,
    // even with a surface open, and the surface still covers it.
    server.set_update_status("available", Some(UPDATE_NEWER_VERSION), None);
    announce_update(
        &server,
        &socket,
        "newer",
        &update_state_frame("available", UPDATE_NEWER_VERSION),
    );
    let newer = wait_for_pill(&page, "a newer candidate", |probe| {
        probe.present && probe.text.contains(UPDATE_NEWER_VERSION)
    })
    .await;
    assert_eq!(
        newer.text,
        format!("Update {UPDATE_NEWER_VERSION} available"),
        "a newer candidate brings the pill back"
    );

    let layered = pill_probe(&page).await;
    assert!(
        layered.present,
        "the pill stays mounted under an open surface: {layered:?}"
    );
    assert_eq!(
        layered.position, "fixed",
        "the pill is fixed to the viewport: {layered:?}"
    );
    assert_eq!(
        layered.pill_z,
        Some(40),
        "the pill paints at z-index 40: {layered:?}"
    );
    assert!(
        layered.nav_z.unwrap_or_default() < 40,
        "the pill sits above the app chrome: {layered:?}"
    );
    assert_eq!(
        layered.surface_z,
        Some(50),
        "the open inline surface paints at z-index 50: {layered:?}"
    );
    assert!(
        !layered.hit_in_pill,
        "an open surface covers the pill: {layered:?}"
    );
    assert!(
        layered.hit_in_surface,
        "the pointer at the pill's centre lands in the open surface: {layered:?}"
    );
    assert!(
        layered.in_right_half && layered.in_bottom_half,
        "the pill hugs the bottom right corner: {layered:?}"
    );
    assert!(
        (0..=32).contains(&layered.right_gap) && (0..=32).contains(&layered.bottom_gap),
        "the pill keeps a small gap to both viewport edges: {layered:?}"
    );

    page.keyboard()
        .press("Escape", None)
        .await
        .expect("the page should accept the Escape key");
    wait_for_closed_surface(&page).await;

    // Pin (phases): a spinner and the phase sentence, with no percentage and no progress bar. The
    // phase carries no candidate version, and the pill still shows it: the newer candidate was never
    // dismissed.
    server.set_update_status("downloading", None, None);
    announce_update(
        &server,
        &socket,
        "downloading",
        &update_phase_frame("downloading"),
    );
    let downloading = wait_for_pill(&page, "downloading", |probe| {
        probe.present && probe.phase == "downloading"
    })
    .await;
    assert_eq!(downloading.text, "Downloading update…");
    assert_eq!(
        downloading.spinners, 1,
        "a running phase shows the spinner: {downloading:?}"
    );
    assert_eq!(
        downloading.thaw_spinners, 1,
        "the phase reuses the thaw Spinner: {downloading:?}"
    );
    assert!(
        !downloading.percent,
        "a phase shows no percentage: {downloading:?}"
    );
    assert_eq!(
        downloading.progress_bars, 0,
        "a phase shows no progress bar: {downloading:?}"
    );
    assert_eq!(
        downloading.dismiss_cta, 0,
        "a running phase carries no dismiss control: {downloading:?}"
    );

    // Pin (ready): the restart sentence and the Restart call to action.
    server.set_update_status("ready", Some(UPDATE_NEWER_VERSION), None);
    announce_update(
        &server,
        &socket,
        "ready",
        &update_state_frame("ready", UPDATE_NEWER_VERSION),
    );
    let ready = wait_for_pill(&page, "ready", |probe| {
        probe.present && probe.phase == "ready"
    })
    .await;
    assert_eq!(ready.text, "Update installed — restart to apply");
    assert_eq!(
        ready.restart_cta, 1,
        "the ready pill offers Restart: {ready:?}"
    );
    assert_eq!(
        ready.dismiss_cta, 1,
        "the ready pill can be dismissed: {ready:?}"
    );

    // Pin (one restart path): the CTA posts to /update/restart and nothing else. A 202 leaves the
    // staged state in place, which is what a restarting app would report.
    server.set_restart_status(202);
    let restart_calls = server.api_calls("update/restart");
    page.locator("[data-update-pill] [data-update-restart]")
        .click(None)
        .await
        .expect("the Restart control should be clickable");
    wait_for_api_calls(&server, "update/restart", restart_calls + 1);
    settle_frame();
    let restarted = pill_probe(&page).await;
    assert_eq!(
        restarted.phase, "ready",
        "a 202 keeps the restart state: {restarted:?}"
    );

    // Pin (refused restart): a 409 ends at the failed pill state, not a spinner that never ends.
    server.set_restart_status(409);
    page.locator("[data-update-pill] [data-update-restart]")
        .click(None)
        .await
        .expect("the Restart control should be clickable a second time");
    let refused = wait_for_pill(&page, "a refused restart", |probe| {
        probe.present && probe.phase == "failed"
    })
    .await;
    assert!(
        refused.text.contains("restart failed"),
        "the failed pill reports the refused restart: {refused:?}"
    );
    assert_eq!(
        refused.spinners, 0,
        "a refused restart ends the spinner: {refused:?}"
    );
    assert_eq!(
        refused.dismiss_cta, 1,
        "the failed pill is dismissible: {refused:?}"
    );

    // Pin (no flow): a 503 takes the same failed-pill path.
    server.set_update_status("ready", Some(UPDATE_NEWER_VERSION), None);
    announce_update(
        &server,
        &socket,
        "re-announced ready",
        &update_state_frame("ready", UPDATE_NEWER_VERSION),
    );
    wait_for_pill(&page, "ready again", |probe| {
        probe.present && probe.phase == "ready"
    })
    .await;
    server.set_restart_status(503);
    page.locator("[data-update-pill] [data-update-restart]")
        .click(None)
        .await
        .expect("the Restart control should be clickable after the state moved on");
    let unavailable = wait_for_pill(&page, "a restart with no flow", |probe| {
        probe.present && probe.phase == "failed"
    })
    .await;
    assert!(
        unavailable.text.contains("The restart failed"),
        "a 503 ends at the failed pill state: {unavailable:?}"
    );
    assert_eq!(
        unavailable.spinners, 0,
        "a 503 leaves no spinner behind: {unavailable:?}"
    );

    // Pin (failure surface): the service's own failure message renders in the pill, with a dismiss
    // control and one retry, so no second error surface exists and the failure is not a dead end.
    server.set_update_status("failed", None, Some("GitHub refused the manifest"));
    announce_update(&server, &socket, "failed", &update_phase_frame("failed"));
    let failed = wait_for_pill(&page, "a failed update", |probe| {
        probe.present
            && probe.phase == "failed"
            && probe.text.contains("GitHub refused the manifest")
    })
    .await;
    assert_eq!(
        failed.dismiss_cta, 1,
        "the failed pill is dismissible: {failed:?}"
    );
    assert_eq!(failed.spinners, 0, "a failure shows no spinner: {failed:?}");
    assert_eq!(
        failed.update_cta + failed.restart_cta,
        0,
        "a failure offers no install and no restart: {failed:?}"
    );
    assert_eq!(
        failed.check_cta, 1,
        "a failure offers the one retry the state machine allows: {failed:?}"
    );

    // Pin (retry): the retry is a manual check, and the pill keeps reporting the failure until the
    // next announcement arrives.
    let check_calls = server.api_calls("update/check");
    page.locator("[data-update-pill] [data-update-check]")
        .click(None)
        .await
        .expect("the Check again control should be clickable");
    wait_for_api_calls(&server, "update/check", check_calls + 1);
    settle_frame();
    let retried = pill_probe(&page).await;
    assert!(
        retried.present && retried.phase == "failed",
        "a retry keeps the failed pill until the next announcement: {retried:?}"
    );
    assert_eq!(
        server.api_calls("update/check"),
        check_calls + 1,
        "one click posts exactly one check"
    );

    // Pin (dismissed failure, ephemeral): the failed state names no candidate, so its dismissal
    // writes no version key and the next announcement brings the pill back.
    page.locator("[data-update-pill] [data-update-dismiss]")
        .click(None)
        .await
        .expect("the failed pill should be dismissible");
    let dismissed_failure =
        wait_for_pill(&page, "a dismissed failure", |probe| !probe.present).await;
    assert!(
        !dismissed_failure.present,
        "dismissing the failed pill hides it: {dismissed_failure:?}"
    );
    announce_update(
        &server,
        &socket,
        "failed again",
        &update_phase_frame("failed"),
    );
    let failed_again = wait_for_pill(
        &page,
        "the failed pill after another announcement",
        |probe| probe.present && probe.phase == "failed",
    )
    .await;
    assert_eq!(
        failed_again.check_cta, 1,
        "the re-shown failure still offers the retry: {failed_again:?}"
    );

    // Pin (a failure never shadows an offer): the candidate-less failure left no version key, so an
    // offer announced afterwards is still the offer it is.
    server.set_update_status("available", Some(UPDATE_LIVE_VERSION), None);
    announce_update(
        &server,
        &socket,
        "live offer",
        &update_state_frame("available", UPDATE_LIVE_VERSION),
    );
    let live = wait_for_pill(&page, "the offer after a dismissed failure", |probe| {
        probe.present && probe.text.contains(UPDATE_LIVE_VERSION)
    })
    .await;
    assert_eq!(
        live.update_cta, 1,
        "an offer after a dismissed failure is installable: {live:?}"
    );
    assert_eq!(live.check_cta, 0, "an offer offers no retry: {live:?}");

    // Pin (dismissed local failure): the stub answers the unstubbed install path with a 404, so the
    // pill renders the local-failure view over a still-available payload. Its dismissal records no
    // version, so the live offer comes back instead of staying dismissed forever.
    page.locator("[data-update-pill] [data-update-install]")
        .click(None)
        .await
        .expect("the Update control should be clickable");
    let refused_install = wait_for_pill(&page, "a refused install", |probe| {
        probe.present && probe.phase == "failed"
    })
    .await;
    assert!(
        refused_install.text.contains("The install failed"),
        "a 404 ends at the failed pill state: {refused_install:?}"
    );
    assert_eq!(
        refused_install.check_cta, 1,
        "the local failure offers the retry too: {refused_install:?}"
    );
    assert_eq!(
        refused_install.dismiss_cta, 1,
        "the local failure is dismissible: {refused_install:?}"
    );
    page.locator("[data-update-pill] [data-update-dismiss]")
        .click(None)
        .await
        .expect("the local failure should be dismissible");
    let offer_back = wait_for_pill(
        &page,
        "the offer after a dismissed local failure",
        |probe| probe.present && probe.text.contains(UPDATE_LIVE_VERSION),
    )
    .await;
    assert_eq!(
        offer_back.update_cta, 1,
        "dismissing the local failure hands the live offer back: {offer_back:?}"
    );

    browser.close().await.expect("the browser should close");
    drop(server);
}
