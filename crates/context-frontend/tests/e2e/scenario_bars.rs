//! The bar scenarios: the notes bar, the repos bar, and the subnote gate.

use playwright_rs::expect;

use crate::fixture::{
    BOOT_TIMEOUT, NOTE_ID, PARENTLESS_NOTE_ID, PARENTLESS_NOTE_TITLE, PROJECT_ID, REPO_ID,
    SUBNOTE_ID, UI_TIMEOUT,
};
use crate::harness::{Harness, run_scenario};
use crate::interaction::{
    clear_session, settle_frame, wait_for_api_calls, wait_for_container, wait_for_strip,
};
use crate::probes::{
    ROUTES_PROBE, RoutesProbe, container_probe, has_strip_row, page_path, strip_chips, strip_probe,
    strip_row,
};

#[test]
fn notes_bar() {
    run_scenario("notes bar", scenario_notes_bar);
}

async fn scenario_notes_bar(harness: Harness) {
    let Harness {
        page,
        socket,
        origin,
        ..
    } = harness;

    // === The notes bar (decisions 2, 5, and 19) ===
    //
    // A note that names no project leaves the parentless row for its own bar: the notes home shows
    // that bar alone, a note tab surface shows it instead of the project rows, and a surface whose
    // active tab sits elsewhere hides it again.

    let connections = socket.connections();
    clear_session(&page).await;
    page.goto(&origin, None)
        .await
        .expect("the SPA origin should load for the notes bar pins");
    expect(page.locator("[data-page=\"projects\"]"))
        .with_timeout(BOOT_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the Projects page should render before the notes bar pins");
    socket.wait_for_connection_after(connections);

    let notes_project = page.locator(format!("[data-project-card=\"{PROJECT_ID}\"]"));
    expect(notes_project.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the chrome Projects view should render the fixture card");
    notes_project
        .click(None)
        .await
        .expect("the project card should open its tab");
    wait_for_container(
        &page,
        "the project tab open for the notes bar pins",
        |probe| probe.wrappers == 1 && probe.active_view == "project",
    )
    .await;

    // Pin (the notes home with no note tab): the notes list renders and the bar has nothing to show.
    page.locator("nav a[href=\"/notes\"]")
        .first()
        .click(None)
        .await
        .expect("the Notes nav link should reach the notes home");
    assert_eq!(
        page_path(&page).await,
        "/notes",
        "the Notes nav link writes the notes home URL"
    );
    let empty_notes_bar = wait_for_strip(&page, "the notes home without a note tab", |probe| {
        !probe.visible
    })
    .await;
    assert!(
        !has_strip_row(&empty_notes_bar, "notes"),
        "an empty notes bar renders no row: {empty_notes_bar:?}"
    );

    // Pin (a free note tab): its chip sits in the notes bar, and no project row renders beside it.
    let notes_card = page.locator(format!(
        "[data-routes-area] [data-note-card=\"{PARENTLESS_NOTE_ID}\"]",
    ));
    expect(notes_card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the notes home should render the parentless note card");
    notes_card
        .click(None)
        .await
        .expect("the parentless note card should open its tab");
    let note_tab = wait_for_container(&page, "the free note's tab open", |probe| {
        probe.wrappers == 2 && probe.active_view == "note"
    })
    .await;
    let note_path = format!("/notes/{PARENTLESS_NOTE_ID}");
    assert!(
        page.url().ends_with(&note_path),
        "a free note opens without a project segment, got {}",
        page.url()
    );

    let notes_strip = wait_for_strip(&page, "the notes bar holding the note chip", |probe| {
        probe.visible && has_strip_row(probe, "notes")
    })
    .await;
    let notes = strip_row(&notes_strip, "notes");
    assert_eq!(
        notes.len(),
        1,
        "the notes bar holds the one note: {notes_strip:?}"
    );
    assert_eq!(notes[0].kind, "note", "the notes bar holds note chips only");
    assert_eq!(
        notes[0].id, note_tab.active_id,
        "the chip names the tab it activates"
    );
    assert!(notes[0].active, "the open note's chip is the active chip");
    assert!(
        notes[0].separated,
        "the notes chip keeps its close control beside the activate control"
    );
    assert!(
        !has_strip_row(&notes_strip, "projects")
            && !has_strip_row(&notes_strip, "parentless")
            && !has_strip_row(&notes_strip, "children"),
        "a note tab surface hides every project row: {notes_strip:?}"
    );
    assert_eq!(
        strip_chips(&notes_strip).len(),
        1,
        "the notes bar is the only bar on a note tab surface: {notes_strip:?}"
    );

    // Pin (the notes home with a note tab): the bar shows again, with no active chip.
    page.locator("nav a[href=\"/notes\"]")
        .first()
        .click(None)
        .await
        .expect("the Notes nav link should return to the notes home");
    let notes_home = wait_for_strip(&page, "the notes bar on the notes home", |probe| {
        probe.visible && has_strip_row(probe, "notes")
    })
    .await;
    assert_eq!(
        strip_row(&notes_home, "notes").len(),
        1,
        "the notes home renders the open note's chip: {notes_home:?}"
    );
    assert!(
        strip_chips(&notes_home).iter().all(|chip| !chip.active),
        "no chip is active on the notes home: {notes_home:?}"
    );
    assert!(
        !has_strip_row(&notes_home, "projects"),
        "the notes home renders no project row: {notes_home:?}"
    );

    // Pin (a project tab surface): the project rows come back and the notes bar hides again.
    page.locator("nav a[href=\"/\"]")
        .first()
        .click(None)
        .await
        .expect("the Projects nav link should return to the overview");
    let notes_overview = wait_for_strip(&page, "the projects row on the overview", |probe| {
        probe.visible && has_strip_row(probe, "projects")
    })
    .await;
    assert!(
        !has_strip_row(&notes_overview, "notes"),
        "the projects overview hides the notes bar: {notes_overview:?}"
    );

    let notes_project_chip = strip_row(&notes_overview, "projects")[0].id.clone();
    page.locator(format!("[data-tab-activate=\"{notes_project_chip}\"]"))
        .click(None)
        .await
        .expect("the project chip should focus its tab");
    wait_for_container(&page, "the project tab active again", |probe| {
        probe.active_view == "project"
    })
    .await;
    let projects_strip = wait_for_strip(&page, "the project rows back", |probe| {
        probe.visible && has_strip_row(probe, "projects") && !has_strip_row(probe, "notes")
    })
    .await;
    assert!(
        strip_row(&projects_strip, "projects")
            .iter()
            .any(|chip| chip.active),
        "the active project chip marks the location: {projects_strip:?}"
    );

    // Pin (two free notes, then a sibling close): closing the active note focuses the other note of
    // the bar, and the URL writer names that survivor. It never jumps to a project tab.
    page.locator("nav a[href=\"/notes\"]")
        .first()
        .click(None)
        .await
        .expect("the Notes nav link should return to the notes list for the close pins");
    let sibling_card = page.locator(format!(
        "[data-routes-area] [data-note-card=\"{PARENTLESS_NOTE_ID}\"]",
    ));
    expect(sibling_card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the notes list should render the first free note's card");
    sibling_card
        .click(None)
        .await
        .expect("the first free note's card should focus its open tab");
    wait_for_container(&page, "the first free note's tab focused", |probe| {
        probe.wrappers == 2 && probe.active_view == "note"
    })
    .await;

    page.locator("nav a[href=\"/notes\"]")
        .first()
        .click(None)
        .await
        .expect("the Notes nav link should reach the notes list again");
    let second_card = page.locator(format!("[data-routes-area] [data-note-card=\"{NOTE_ID}\"]",));
    expect(second_card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the notes list should render the second free note's card");
    second_card
        .click(None)
        .await
        .expect("the second free note's card should open its own tab");
    let closing_note = wait_for_container(&page, "the second free note's tab open", |probe| {
        probe.wrappers == 3 && probe.active_view == "note"
    })
    .await;
    assert_eq!(
        closing_note.active_entity, NOTE_ID,
        "the card opens the note it names: {closing_note:?}"
    );

    page.locator(format!("[data-tab-close=\"{}\"]", closing_note.active_id))
        .click(None)
        .await
        .expect("the active note chip's × should be clickable");
    let sibling = wait_for_container(&page, "the other note of the bar focused", |probe| {
        probe.wrappers == 2 && probe.active_view == "note"
    })
    .await;
    assert_eq!(
        sibling.active_entity, PARENTLESS_NOTE_ID,
        "the close focuses the other free note, never the project tab: {sibling:?}"
    );
    assert_eq!(
        page_path(&page).await,
        format!("/notes/{PARENTLESS_NOTE_ID}"),
        "the sibling close writes the surviving note's URL"
    );
    let sibling_bar = wait_for_strip(&page, "the notes bar holding the survivor", |probe| {
        probe.visible && has_strip_row(probe, "notes")
    })
    .await;
    let survivors = strip_row(&sibling_bar, "notes");
    assert_eq!(
        survivors.len(),
        1,
        "the closed note leaves one chip in the notes bar: {sibling_bar:?}"
    );
    assert_eq!(
        survivors[0].id, sibling.active_id,
        "the surviving chip names the tab the close focused"
    );
    assert!(
        survivors[0].active,
        "the surviving chip is the active chip: {sibling_bar:?}"
    );

    // Pin (the last close of a free note): the notes bar empties, no tab is focused, and the writer
    // returns to the notes list instead of the projects home.
    page.locator(format!("[data-tab-close=\"{}\"]", sibling.active_id))
        .click(None)
        .await
        .expect("the last note chip's × should be clickable");
    let emptied_notes = wait_for_container(&page, "the notes bar emptied", |probe| {
        probe.wrappers == 1 && probe.active == 0
    })
    .await;
    assert_eq!(
        emptied_notes.wrappers, 1,
        "the project tab stays open behind the notes list: {emptied_notes:?}"
    );
    expect(page.locator("[data-page=\"notes\"]"))
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the last close of a free note returns to the notes list");
    assert_eq!(
        page_path(&page).await,
        "/notes",
        "the last close of a free note writes the notes list, not the projects home"
    );
    let notes_home_again = wait_for_strip(&page, "the emptied notes bar hidden", |probe| {
        !probe.visible
    })
    .await;
    assert!(
        !has_strip_row(&notes_home_again, "notes"),
        "an empty notes bar renders no row: {notes_home_again:?}"
    );
}

#[test]
fn repos_bar() {
    run_scenario("repos bar", scenario_repos_bar);
}

async fn scenario_repos_bar(harness: Harness) {
    let Harness {
        page,
        socket,
        origin,
        ..
    } = harness;

    // === The repos bar (decisions 2, 5, and 19) ===
    //
    // A repo that names no project leaves the parentless row for its own bar: the repos home shows
    // that bar alone, a repo tab surface shows it instead of the project rows, and a surface whose
    // active tab sits elsewhere hides it again.

    let connections = socket.connections();
    clear_session(&page).await;
    page.goto(&origin, None)
        .await
        .expect("the SPA origin should load for the repos bar pins");
    expect(page.locator("[data-page=\"projects\"]"))
        .with_timeout(BOOT_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the Projects page should render before the repos bar pins");
    socket.wait_for_connection_after(connections);

    // Pin (the repos home with no repo tab): the repos list renders and the bar has nothing to show.
    page.locator("nav a[href=\"/repos\"]")
        .first()
        .click(None)
        .await
        .expect("the Repos nav link should reach the repos home");
    assert_eq!(
        page_path(&page).await,
        "/repos",
        "the Repos nav link writes the repos home URL"
    );
    let empty_repos_bar = wait_for_strip(&page, "the repos home without a repo tab", |probe| {
        !probe.visible
    })
    .await;
    assert!(
        !has_strip_row(&empty_repos_bar, "repos"),
        "an empty repos bar renders no row: {empty_repos_bar:?}"
    );

    // Pin (a free repo tab): its chip sits in the repos bar, and no project row renders beside it.
    let repos_card = page.locator(format!("[data-routes-area] [data-repo-card=\"{REPO_ID}\"]",));
    expect(repos_card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the repos home should render the fixture repo card");
    repos_card
        .click(None)
        .await
        .expect("the fixture repo card should open its tab");
    let repo_tab = wait_for_container(&page, "the free repo's tab open", |probe| {
        probe.wrappers == 1 && probe.active_view == "repo"
    })
    .await;
    let repo_path = format!("/repos/{REPO_ID}");
    assert!(
        page.url().ends_with(&repo_path),
        "a free repo opens without a project segment, got {}",
        page.url()
    );

    let repos_strip = wait_for_strip(&page, "the repos bar holding the repo chip", |probe| {
        probe.visible && has_strip_row(probe, "repos")
    })
    .await;
    let repos = strip_row(&repos_strip, "repos");
    assert_eq!(
        repos.len(),
        1,
        "the repos bar holds the one repo: {repos_strip:?}"
    );
    assert_eq!(repos[0].kind, "repo", "the repos bar holds repo chips only");
    assert_eq!(
        repos[0].id, repo_tab.active_id,
        "the chip names the tab it activates"
    );
    assert!(repos[0].active, "the open repo's chip is the active chip");
    assert!(
        repos[0].separated,
        "the repos chip keeps its close control beside the activate control"
    );
    assert!(
        !has_strip_row(&repos_strip, "projects")
            && !has_strip_row(&repos_strip, "parentless")
            && !has_strip_row(&repos_strip, "children"),
        "a repo tab surface hides every project row: {repos_strip:?}"
    );
    assert_eq!(
        strip_chips(&repos_strip).len(),
        1,
        "the repos bar is the only bar on a repo tab surface: {repos_strip:?}"
    );

    // Pin (the repos home with a repo tab): the bar shows again, with no active chip.
    page.locator("nav a[href=\"/repos\"]")
        .first()
        .click(None)
        .await
        .expect("the Repos nav link should return to the repos home");
    let repos_home = wait_for_strip(&page, "the repos bar on the repos home", |probe| {
        probe.visible && has_strip_row(probe, "repos")
    })
    .await;
    assert_eq!(
        strip_row(&repos_home, "repos").len(),
        1,
        "the repos home renders the open repo's chip: {repos_home:?}"
    );
    assert!(
        strip_chips(&repos_home).iter().all(|chip| !chip.active),
        "no chip is active on the repos home: {repos_home:?}"
    );
    assert!(
        !has_strip_row(&repos_home, "projects"),
        "the repos home renders no project row: {repos_home:?}"
    );

    // Pin (a project tab surface): the project rows come back and the repos bar hides again.
    page.locator("nav a[href=\"/\"]")
        .first()
        .click(None)
        .await
        .expect("the Projects nav link should return to the overview");
    let repos_project_card = page.locator(format!("[data-project-card=\"{PROJECT_ID}\"]"));
    expect(repos_project_card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the chrome Projects view should render the fixture card");
    repos_project_card
        .click(None)
        .await
        .expect("the project card should open its tab");
    wait_for_container(
        &page,
        "the project tab open for the repos bar pins",
        |probe| probe.wrappers == 2 && probe.active_view == "project",
    )
    .await;
    let projects_without_repos = wait_for_strip(
        &page,
        "the project rows with the repos bar hidden",
        |probe| probe.visible && has_strip_row(probe, "projects") && !has_strip_row(probe, "repos"),
    )
    .await;
    assert!(
        strip_row(&projects_without_repos, "projects")
            .iter()
            .any(|chip| chip.active),
        "the active project chip marks the location: {projects_without_repos:?}"
    );
}

#[test]
fn subnote_gate() {
    run_scenario("subnote gate", scenario_subnote_gate);
}

async fn scenario_subnote_gate(harness: Harness) {
    let Harness {
        page,
        server,
        origin,
        ..
    } = harness;

    // === Subnote deep links open no tab (the notes tab system) ===
    //
    // Only a top-level note has a tab, and a subnote shows inside the tab of its parent note. A
    // `/notes/{id}` deep link to a subnote therefore opens nothing: the gate's own fetch proves the
    // note exists, and no chip, no wrapper, and no further request follow it. A deep link to a
    // top-level note still opens its notes-bar chip, labelled by that same payload, so boot asks for
    // no label beside it.

    clear_session(&page).await;
    let subnote_path = format!("/notes/{SUBNOTE_ID}");
    let subnote_api = format!("notes/{SUBNOTE_ID}");
    let subnote_calls_before = server.api_calls(&subnote_api);
    page.goto(&format!("{origin}{subnote_path}"), None)
        .await
        .expect("the SPA should load the subnote deep link");
    expect(page.locator("[data-strip]"))
        .with_timeout(BOOT_TIMEOUT)
        .to_have_count(1)
        .await
        .expect("the shell should render under a subnote deep link");
    wait_for_api_calls(&server, &subnote_api, subnote_calls_before + 1);
    settle_frame();

    let suppressed_strip = strip_probe(&page).await;
    assert!(
        strip_chips(&suppressed_strip).is_empty(),
        "a subnote deep link opens no chip in any strip row: {suppressed_strip:?}"
    );
    let suppressed = container_probe(&page).await;
    assert_eq!(
        suppressed.wrappers, 0,
        "a subnote deep link opens no tab: {suppressed:?}"
    );
    let suppressed_routes: RoutesProbe = page
        .evaluate(ROUTES_PROBE, None::<&()>)
        .await
        .expect("the page should report the routed area");
    assert!(
        suppressed_routes.present && suppressed_routes.children == 0,
        "the content area under a subnote deep link stays blank: {suppressed_routes:?}"
    );
    assert_eq!(
        page_path(&page).await,
        subnote_path,
        "a suppressed boot writes no URL: the deep link stays in the address bar"
    );
    assert_eq!(
        server.api_calls(&subnote_api),
        subnote_calls_before + 1,
        "a suppressed boot enqueues no label request: the gate's fetch is the only one"
    );

    clear_session(&page).await;
    let boot_note_path = format!("/notes/{PARENTLESS_NOTE_ID}");
    let boot_note_api = format!("notes/{PARENTLESS_NOTE_ID}");
    let boot_note_calls_before = server.api_calls(&boot_note_api);
    page.goto(&format!("{origin}{boot_note_path}"), None)
        .await
        .expect("the SPA should load the top-level note deep link");
    let booted_note = wait_for_container(&page, "the deep-linked top-level note", |probe| {
        probe.wrappers == 1 && probe.active_view == "note"
    })
    .await;
    assert_eq!(
        booted_note.active_entity, PARENTLESS_NOTE_ID,
        "the boot URL's own surface is the active tab, got {:?}",
        booted_note.active_entity
    );
    assert_eq!(
        page_path(&page).await,
        boot_note_path,
        "boot writes no URL: the deep link it opened stays in the address bar"
    );

    let deep_link_bar = wait_for_strip(&page, "the notes bar of the deep-linked note", |probe| {
        probe.visible
            && has_strip_row(probe, "notes")
            && strip_row(probe, "notes")
                .iter()
                .any(|chip| chip.label == PARENTLESS_NOTE_TITLE)
    })
    .await;
    assert!(
        !has_strip_row(&deep_link_bar, "projects"),
        "a note deep link shows the notes bar alone: {deep_link_bar:?}"
    );
    assert_eq!(
        strip_chips(&deep_link_bar).len(),
        1,
        "the deep-linked top-level note is the only chip: {deep_link_bar:?}"
    );

    wait_for_api_calls(&server, &boot_note_api, boot_note_calls_before + 1);
    settle_frame();

    // The gate's payload labels the tab, so no label resolve is enqueued. The requests for the note
    // are the gate's own fetch and the two the mounted note surface makes for its body; a label
    // resolve would add a third.
    let boot_note_calls = server.api_calls(&boot_note_api);
    assert!(
        boot_note_calls <= boot_note_calls_before + 3,
        "the gate's payload labels the tab, so no label request follows the open: {boot_note_calls} \
         request(s) for {boot_note_api}, and the gate plus the note surface cost three"
    );
}
