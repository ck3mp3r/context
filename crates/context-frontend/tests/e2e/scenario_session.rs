//! The session scenarios: the restore from storage, and the scoped-liveness rule.

use playwright_rs::expect;

use crate::fixture::{
    BOGUS_ID, BOOT_TIMEOUT, NOTE_ID, NOTE_PARENT_PROJECT_ID, NOTE_PARENT_PROJECT_TITLE,
    OTHER_NOTE_ID, OTHER_TASK_LIST_ID, PARENTLESS_NOTE_ID, PROJECT_ID, SECOND_PROJECT_ID,
    TASK_LIST_ID, UI_TIMEOUT,
};
use crate::harness::{Harness, run_scenario};
use crate::interaction::{
    clear_session, settle_frame, stale_session, wait_for_api_calls, wait_for_container,
    wait_for_strip, write_session,
};
use crate::probes::{strip_chips, strip_row};

/// The page size a grid's first fetch carries, before the grid has measured its viewport.
const FALLBACK_PAGE_SIZE: usize = 12;

#[test]
fn session_restore() {
    run_scenario("session restore", scenario_session_restore);
}

async fn scenario_session_restore(harness: Harness) {
    let Harness {
        page,
        server,
        socket,
        origin,
        ..
    } = harness;

    // Decision 14, corrupt: one garbage value under the namespaced key drops to chrome, with no
    // error, no toast, and no tab. The last close left the URL on chrome home.
    write_session(&page, "not a session").await;
    let connections = socket.connections();
    page.goto(&origin, None)
        .await
        .expect("the SPA origin should load again with a corrupt session");
    expect(page.locator("[data-page=\"projects\"]"))
        .with_timeout(BOOT_TIMEOUT)
        .to_be_visible()
        .await
        .expect("a corrupt session boots to chrome home");
    expect(page.locator("[data-tab-id]"))
        .to_have_count(0)
        .await
        .expect("a corrupt session restores no tab");
    socket.wait_for_connection_after(connections);

    // Decision 14, restore: the project tab and its task list child, the child active. A reload of
    // that URL rebuilds both in stored order with the child active, and mounts the child alone.
    let restored_project = page.locator(format!("[data-project-card=\"{PROJECT_ID}\"]"));
    expect(restored_project.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the chrome Projects view should render the fixture card");
    restored_project
        .click(None)
        .await
        .expect("the project card should open its tab");
    wait_for_container(&page, "the project tab open", |probe| {
        probe.wrappers == 1 && probe.active_view == "project"
    })
    .await;

    let restored_task_list = page.locator(format!(
        "[data-tab-active=\"true\"] [data-task-list-card=\"{TASK_LIST_ID}\"]",
    ));
    expect(restored_task_list.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the project dashboard should list the fixture task list");
    restored_task_list
        .click(None)
        .await
        .expect("the task list card should open its child tab");
    wait_for_container(&page, "two stored tabs", |probe| {
        probe.wrappers == 2 && probe.active_view == "task-list"
    })
    .await;

    let deep_link = page.url();
    let project_path = format!("projects/{PROJECT_ID}");
    let project_calls_before = server.api_calls(&project_path);

    let connections = socket.connections();
    page.goto(&deep_link, None)
        .await
        .expect("the deep link should load again");
    let restored = wait_for_container(&page, "the stored strip rebuilt", |probe| {
        probe.wrappers == 2 && probe.active_view == "task-list"
    })
    .await;
    socket.wait_for_connection_after(connections);

    assert_eq!(
        restored.active_id, "2",
        "tab ids are issued in stored order, so the child keeps its place, got {:?}",
        restored.active_id
    );
    assert_eq!(
        restored.active_entity, TASK_LIST_ID,
        "the reload rebuilds the same active surface, got {:?}",
        restored.active_entity
    );
    assert_eq!(
        restored.hidden_id, "1",
        "the project tab is the first stored tab, got {:?}",
        restored.hidden_id
    );
    assert_eq!(
        restored.hidden_display, "none",
        "a restored tab that is not active paints nowhere"
    );
    assert_eq!(
        restored.hidden_children, 0,
        "a restored hidden tab mounts on first activation only, so it holds no view at boot"
    );
    assert_eq!(
        page.url(),
        deep_link,
        "boot restore writes no URL: the deep link it opened is still the URL"
    );

    wait_for_api_calls(&server, &project_path, project_calls_before + 1);
    settle_frame();
    assert_eq!(
        server.api_calls(&project_path),
        project_calls_before + 1,
        "the hidden tab costs one label request and no surface fetch"
    );

    // The hidden tab mounts on its first activation, through the card that focuses it (decision 6).
    page.locator("nav a[href=\"/\"]")
        .first()
        .click(None)
        .await
        .expect("the Projects nav link should reach chrome home");
    let focus_project = page.locator(format!("[data-project-card=\"{PROJECT_ID}\"]"));
    expect(focus_project.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the chrome Projects view should render the fixture card again");
    focus_project
        .click(None)
        .await
        .expect("the project card should focus the restored tab");
    let activated = wait_for_container(&page, "the restored tab mounted", |probe| {
        probe.wrappers == 2 && probe.active_view == "project"
    })
    .await;
    assert_eq!(
        activated.active_id, "1",
        "the stored project tab takes focus, got {:?}",
        activated.active_id
    );
    wait_for_api_calls(&server, &project_path, project_calls_before + 2);
    assert!(
        server.api_calls(&project_path) > project_calls_before + 1,
        "the restored tab fetches its surface on activation, and only then"
    );

    // Decision 14, 404: a stored surface the server no longer has is dropped, without a reload. The
    // session names one valid project and one bogus id, and the bogus one was the active tab.
    page.locator("nav a[href=\"/\"]")
        .first()
        .click(None)
        .await
        .expect("the Projects nav link should reach chrome home before the 404 session");
    write_session(&page, &stale_session()).await;

    let document_loads = server.calls("/");
    page.goto(&origin, None)
        .await
        .expect("the SPA origin should load again with a stale session");
    let dropped = wait_for_container(&page, "the missing surface dropped", |probe| {
        probe.wrappers == 1 && probe.active_entity == PROJECT_ID
    })
    .await;

    assert_eq!(
        dropped.active_view, "project",
        "the surviving tab is the project the server still has, got {:?}",
        dropped.active_view
    );
    expect(page.locator(format!(
        "[data-tab-view=\"project\"][data-tab-entity-id=\"{BOGUS_ID}\"]",
    )))
    .with_timeout(UI_TIMEOUT)
    .to_have_count(0)
    .await
    .expect("the missing surface must leave no wrapper behind");
    wait_for_api_calls(&server, &format!("projects/{BOGUS_ID}"), 1);
    assert_eq!(
        server.calls("/"),
        document_loads + 1,
        "the dropped tab must not reload the page"
    );

    // Decision 14, fresh deep link: no stored session, and a boot URL naming a note under its
    // project. The boot open enqueues the parent project beside the surface it opens, so the strip
    // labels that parent instead of rendering the "<Kind> <id>" fallback.
    clear_session(&page).await;
    let fresh_boot_path = format!("/projects/{NOTE_PARENT_PROJECT_ID}/notes/{NOTE_ID}");
    let connections = socket.connections();
    page.goto(&format!("{origin}{fresh_boot_path}"), None)
        .await
        .expect("the SPA should load the fresh deep link");
    let fresh_boot =
        wait_for_container(&page, "the deep-linked note beside its project", |probe| {
            probe.wrappers == 2 && probe.active_view == "note"
        })
        .await;
    socket.wait_for_connection_after(connections);

    assert_eq!(
        fresh_boot.active_entity, NOTE_ID,
        "the boot URL's own surface is the active tab, got {:?}",
        fresh_boot.active_entity
    );
    assert!(
        page.url().ends_with(&fresh_boot_path),
        "boot writes no URL: the deep link it opened is still the URL, got {}",
        page.url()
    );

    let boot_strip = wait_for_strip(&page, "the fresh boot's parent project labelled", |probe| {
        probe.visible
            && strip_row(probe, "projects")
                .iter()
                .any(|chip| chip.label == NOTE_PARENT_PROJECT_TITLE)
            && strip_chips(probe)
                .iter()
                .all(|chip| !chip.label.contains("e2e000"))
    })
    .await;
    let boot_project_titles: Vec<&str> = strip_row(&boot_strip, "projects")
        .iter()
        .map(|chip| chip.label.as_str())
        .collect();
    assert_eq!(
        boot_project_titles,
        vec![NOTE_PARENT_PROJECT_TITLE],
        "a fresh boot labels the parent project it opened, not its id: {boot_strip:?}"
    );
}

#[test]
fn scoped_liveness() {
    run_scenario("scoped liveness", scenario_scoped_liveness);
}

async fn scenario_scoped_liveness(harness: Harness) {
    let Harness {
        page,
        server,
        socket,
        origin,
        ..
    } = harness;

    // === Decision 15: scoped liveness ===
    //
    // A panel the user never opened fetches nothing; a hidden tab keeps the data it loaded live on
    // its own entity's message; another entity's message refetches nothing; one socket serves every
    // tab. The counts come from the stub's request log, so each pin is a fetch count and not a
    // side effect of the UI.
    let connections = socket.connections();
    clear_session(&page).await;
    page.goto(&origin, None)
        .await
        .expect("the SPA origin should load for the liveness pins");
    expect(page.locator("[data-page=\"projects\"]"))
        .with_timeout(BOOT_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the Projects page should render before the liveness pins");
    socket.wait_for_connection_after(connections);
    let sockets_with_no_tab = socket.connections();

    let task_lists_before = server.api_calls("task-lists");
    let notes_before = server.api_calls("notes");
    let repos_before = server.api_calls("repos");
    let skills_before = server.api_calls("skills");
    let project_path = format!("projects/{PROJECT_ID}");
    let project_calls_before = server.api_calls(&project_path);

    let liveness_card = page.locator(format!("[data-project-card=\"{PROJECT_ID}\"]"));
    expect(liveness_card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the fixture project card should render for the liveness pins");
    liveness_card
        .click(None)
        .await
        .expect("the project card should open its tab");
    wait_for_container(
        &page,
        "the project tab open for the liveness pins",
        |probe| probe.wrappers == 1 && probe.active_view == "project",
    )
    .await;

    // The visible panel's mount is a sequence of at most two fetches: the fallback page size
    // first, then one refetch with the count the grid measured, and none at all when the measured
    // count equals the fallback. The pin holds that shape and not a fixed count, so a viewport
    // that measures the fallback stays legal while a third fetch fails. The three panels the user
    // has not opened fetch nothing.
    let fallback_needle = format!("limit={FALLBACK_PAGE_SIZE}&offset=0&");
    wait_for_api_calls(&server, "task-lists", task_lists_before + 1);
    assert_eq!(
        server.api_calls_containing("task-lists", &fallback_needle),
        1,
        "the first fetch of the panel on screen asks for the fallback page size of \
         {FALLBACK_PAGE_SIZE}"
    );
    settle_frame();
    let mount_calls = server.api_calls("task-lists") - task_lists_before;
    assert!(
        mount_calls <= 2,
        "the panel on screen fetches the fallback size and at most one measured refetch on \
         mount, got {mount_calls} fetches"
    );
    assert_eq!(
        server.api_calls_containing("task-lists", &fallback_needle),
        1,
        "the measured refetch replaces the fallback size, and a measurement that equals it \
         refetches nothing: the fallback is never asked for twice"
    );
    assert_eq!(
        server.api_calls("notes"),
        notes_before,
        "the notes panel was never opened, so it fetches nothing"
    );
    assert_eq!(
        server.api_calls("repos"),
        repos_before,
        "the repos panel was never opened, so it fetches nothing"
    );
    assert_eq!(
        server.api_calls("skills"),
        skills_before,
        "the skills panel was never opened, so it fetches nothing"
    );
    assert_eq!(
        server.api_calls(&project_path),
        project_calls_before + 2,
        "the card click costs one label GET and the tab's own entity fetch, with no request for its panels"
    );

    // Opening the notes panel is what loads it, and only then.
    page.locator("[data-tab-active=\"true\"] [data-panel=\"notes\"]")
        .click(None)
        .await
        .expect("the Notes pill should be clickable");
    wait_for_api_calls(&server, "notes", notes_before + 1);
    expect(page.locator(format!(
        "[data-tab-active=\"true\"] [data-note-card=\"{NOTE_ID}\"]",
    )))
    .with_timeout(UI_TIMEOUT)
    .to_be_visible()
    .await
    .expect("the notes panel should list the fixture note once it is opened");

    // A task-list message refetches the task-list panel, which has loaded, and the notes panel,
    // which is now hidden, stays as it is: each panel answers only its own kind of message.
    let task_lists_loaded = server.api_calls("task-lists");
    let notes_loaded = server.api_calls("notes");
    socket.send(&format!(
        "{{\"type\":\"TaskListUpdated\",\"data\":{{\"task_list_id\":\"{OTHER_TASK_LIST_ID}\"}}}}"
    ));
    wait_for_api_calls(&server, "task-lists", task_lists_loaded + 1);
    settle_frame();
    assert_eq!(
        server.api_calls("task-lists"),
        task_lists_loaded + 1,
        "a hidden panel that already loaded refetches on its own kind of message"
    );
    assert_eq!(
        server.api_calls("notes"),
        notes_loaded,
        "a task-list message refetches no notes view"
    );

    // One socket serves the whole app: opening a second tab opens no second connection.
    page.locator("nav a[href=\"/notes\"]")
        .first()
        .click(None)
        .await
        .expect("the Notes nav link should reach the chrome notes list");
    let parentless_card = page.locator(format!(
        "[data-routes-area] [data-note-card=\"{PARENTLESS_NOTE_ID}\"]",
    ));
    expect(parentless_card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the chrome notes list should render the parentless note card");

    let note_path = format!("notes/{PARENTLESS_NOTE_ID}");
    let note_calls_before = server.api_calls(&note_path);
    parentless_card
        .click(None)
        .await
        .expect("the parentless note card should open its tab");
    wait_for_container(&page, "the note tab active over the project tab", |probe| {
        probe.wrappers == 2 && probe.active_view == "note"
    })
    .await;
    wait_for_api_calls(&server, &note_path, note_calls_before + 1);
    assert_eq!(
        socket.connections(),
        sockets_with_no_tab,
        "two tabs share the one websocket: no per-tab connection"
    );

    // The note surface loads its body and then its selected-note view, so both requests land before
    // the counts below are read.
    settle_frame();

    // Another entity's message refetches nothing: neither the hidden project tab nor the visible
    // note tab answers a message that names an entity it does not show.
    let note_calls_loaded = server.api_calls(&note_path);
    let project_calls_loaded = server.api_calls(&project_path);
    socket.send(&format!(
        "{{\"type\":\"ProjectUpdated\",\"data\":{{\"project_id\":\"{SECOND_PROJECT_ID}\"}}}}"
    ));
    settle_frame();
    assert_eq!(
        server.api_calls(&project_path),
        project_calls_loaded,
        "a message naming another project refetches no hidden project tab"
    );
    assert_eq!(
        server.api_calls(&note_path),
        note_calls_loaded,
        "a project message refetches no note tab"
    );

    // The hidden tab's own message still refreshes the data it already loaded (decision 15).
    socket.send(&format!(
        "{{\"type\":\"ProjectUpdated\",\"data\":{{\"project_id\":\"{PROJECT_ID}\"}}}}"
    ));
    wait_for_api_calls(&server, &project_path, project_calls_loaded + 1);
    assert_eq!(
        server.api_calls(&note_path),
        note_calls_loaded,
        "the hidden tab's own refresh costs the visible tab nothing"
    );

    // The visible note tab answers its own note's message and no other note's.
    socket.send(&format!(
        "{{\"type\":\"NoteUpdated\",\"data\":{{\"note_id\":\"{OTHER_NOTE_ID}\"}}}}"
    ));
    settle_frame();
    assert_eq!(
        server.api_calls(&note_path),
        note_calls_loaded,
        "a note message naming another note refetches no note tab"
    );
    socket.send(&format!(
        "{{\"type\":\"NoteUpdated\",\"data\":{{\"note_id\":\"{PARENTLESS_NOTE_ID}\"}}}}"
    ));
    wait_for_api_calls(&server, &note_path, note_calls_loaded + 1);
    assert_eq!(
        socket.connections(),
        sockets_with_no_tab,
        "a refetch opens no second websocket"
    );
}
