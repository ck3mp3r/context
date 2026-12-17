//! The surface scenarios: every inline surface, and the deletion that follows a websocket frame.

use playwright_rs::expect;

use crate::fixture::{
    BOOT_TIMEOUT, LINKED_REPO_ID, LINKED_REPO_REMOTE, NOTE_ID, NOTE_PARENT_PROJECT_ID, NOTE_TITLE,
    PARENTLESS_NOTE_ID, PROJECT_ID, REPO_DISPLAY_NAME, REPO_ID, REPO_REMOTE, SKILL_ID, TASK_ID,
    TASK_LIST_ID, UI_TIMEOUT,
};
use crate::harness::{Harness, run_scenario};
use crate::interaction::{
    clear_session, click_through, settle_frame, wait_for_closed_surface, wait_for_container,
    wait_for_open_surface, wait_for_strip,
};
use crate::probes::{
    ROUTES_PROBE, RoutesProbe, container_probe, has_strip_row, page_path, strip_row, surface_probe,
};

#[test]
fn inline_surfaces() {
    run_scenario("inline surfaces", scenario_inline_surfaces);
}

async fn scenario_inline_surfaces(harness: Harness) {
    let Harness { page, origin, .. } = harness;

    // Setup: a fresh boot, and the body baseline the surface pins compare against. The scenario's
    // own opening clicks open the project tab and its task list child.
    clear_session(&page).await;
    page.goto(&origin, None)
        .await
        .expect("the SPA origin should load for the inline surface pins");
    expect(page.locator("[data-page=\"projects\"]"))
        .with_timeout(BOOT_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the Projects page should render before the inline surface pins");
    let body_children_before: usize = page
        .evaluate("() => document.body.childElementCount", None::<&()>)
        .await
        .expect("the page should report its body child count");

    // === Inline surfaces (decision 12): a surface renders inside its tab wrapper ===

    // The project tab hosts both surfaces: return to chrome and focus it.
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
        .expect("the chrome Projects view should render its cards again");
    host_card
        .click(None)
        .await
        .expect("the project card should focus its open tab");

    // Pin (inline dialog): a task card opens the detail surface inside the task list tab.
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

    // The stub serves one task, so every column renders it; any card opens a task detail surface.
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

    let dialog = wait_for_open_surface(&page, "task-detail").await;
    assert_eq!(
        dialog.open, 1,
        "exactly one task detail surface may open, got {}",
        dialog.open
    );
    assert!(
        !dialog.inside_tab.is_empty(),
        "the task detail surface must render inside a tab wrapper, not under document.body"
    );
    assert_eq!(
        dialog.body_overlays, 0,
        "no dialog, overlay, or backdrop node may render under document.body"
    );
    assert_eq!(
        dialog.body_children, body_children_before,
        "opening a surface must not add a node under document.body"
    );
    assert!(
        dialog.panel_width > 0.0 && dialog.panel_height > 0.0,
        "the open panel must paint, got {}x{}",
        dialog.panel_width,
        dialog.panel_height
    );
    assert_eq!(
        dialog.scroll_locks, 1,
        "an open surface in the active tab holds the page scroll"
    );
    assert!(
        dialog.focus_in_surface,
        "the open surface takes focus, so the page behind it gets no keystroke; focus sits on {}",
        dialog.active_element
    );

    // A Tab press stays inside the surface, which is the focus containment the active tab needs.
    page.keyboard()
        .press("Tab", None)
        .await
        .expect("the page should accept the Tab key");
    let tabbed = surface_probe(&page).await;
    assert!(
        tabbed.focus_in_surface,
        "a Tab press must not move focus behind the open surface"
    );

    // Escape closes the surface and releases the page.
    page.keyboard()
        .press("Escape", None)
        .await
        .expect("the page should accept the Escape key");
    let escaped = wait_for_closed_surface(&page).await;
    assert_eq!(
        escaped.scroll_locks, 0,
        "closing the surface must release the page scroll"
    );

    // Pin (backdrop): a click on the mask closes the surface too.
    task_card
        .click(None)
        .await
        .expect("the task card should reopen the task detail surface");
    wait_for_open_surface(&page, "task-detail").await;
    page.mouse()
        .click(5.0, 5.0, None)
        .await
        .expect("the mouse should click the backdrop");
    wait_for_closed_surface(&page).await;

    // Pin (inline drawer): a skill card opens the detail surface inside the project tab.
    page.locator("nav a[href=\"/\"]")
        .first()
        .click(None)
        .await
        .expect("the Projects nav link should return to chrome home");
    expect(host_card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the chrome Projects view should render its cards again");
    host_card
        .click(None)
        .await
        .expect("the project card should focus its open tab");

    page.locator("[data-tab-active=\"true\"] [data-panel=\"skills\"]")
        .click(None)
        .await
        .expect("the Skills pill should be clickable");
    let skill_card = page.locator(format!(
        "[data-tab-active=\"true\"] [data-skill-card=\"{SKILL_ID}\"]",
    ));
    expect(skill_card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the skills panel should list the fixture skill");
    skill_card
        .click(None)
        .await
        .expect("the skill card should open the skill detail surface");

    let drawer = wait_for_open_surface(&page, "skill-detail").await;
    assert!(
        !drawer.inside_tab.is_empty(),
        "the skill detail surface must render inside a tab wrapper, not under document.body"
    );
    assert_eq!(
        drawer.body_overlays, 0,
        "no dialog, overlay, or backdrop node may render under document.body"
    );
    assert_eq!(
        drawer.body_children, body_children_before,
        "opening a drawer must not add a node under document.body"
    );
    assert!(
        drawer.panel_width > 0.0 && drawer.panel_height > 0.0,
        "the open drawer must paint, got {}x{}",
        drawer.panel_width,
        drawer.panel_height
    );
    assert_eq!(
        drawer.scroll_locks, 1,
        "an open drawer in the active tab holds the page scroll"
    );

    page.keyboard()
        .press("Escape", None)
        .await
        .expect("the page should accept the Escape key");
    wait_for_closed_surface(&page).await;

    skill_card
        .click(None)
        .await
        .expect("the skill card should reopen the skill detail surface");
    wait_for_open_surface(&page, "skill-detail").await;
    page.mouse()
        .click(5.0, 5.0, None)
        .await
        .expect("the mouse should click the drawer backdrop");
    wait_for_closed_surface(&page).await;

    // Pin (decision 13): switching tabs keeps the open surface, paints it nowhere, and releases
    // the page; switching back restores it. The surface's backdrop covers the viewport, so the tab
    // trigger behind it runs its own click handler.
    skill_card
        .click(None)
        .await
        .expect("the skill card should reopen the skill detail surface");
    wait_for_open_surface(&page, "skill-detail").await;

    click_through(
        &page,
        "[data-tab-active=\"true\"] [data-panel=\"task-lists\"]",
    )
    .await;
    click_through(
        &page,
        &format!("[data-tab-id=\"1\"] [data-task-list-card=\"{TASK_LIST_ID}\"]"),
    )
    .await;

    let hidden = surface_probe(&page).await;
    assert_eq!(
        hidden.surfaces, drawer.surfaces,
        "the tab switch must not add or remove a surface node"
    );
    assert_eq!(
        hidden.open, 1,
        "the open drawer must survive the tab switch"
    );
    assert_eq!(
        hidden.open_names, "skill-detail",
        "the surviving surface is the skill drawer, got {:?}",
        hidden.open_names
    );
    assert_eq!(
        hidden.open_in_active_tab, 0,
        "a surface of a hidden tab belongs to no active tab"
    );
    assert_eq!(
        hidden.wrapper_display, "none",
        "the hidden tab's wrapper is display:none, got {:?}",
        hidden.wrapper_display
    );
    assert_eq!(
        (hidden.panel_width, hidden.panel_height),
        (0.0, 0.0),
        "a hidden surface must paint nowhere, got {}x{}",
        hidden.panel_width,
        hidden.panel_height
    );
    assert!(
        !hidden.hit_in_surface,
        "a hidden surface must not be hit-testable"
    );
    assert_eq!(
        hidden.scroll_locks, 0,
        "a hidden tab's open surface must not hold the page scroll"
    );
    assert_eq!(
        hidden.body_overlays, 0,
        "a tab switch must not move a surface under document.body"
    );

    // The pointer reaches the page again, because the hidden surface is inert.
    page.locator("nav a[href=\"/\"]")
        .first()
        .click(None)
        .await
        .expect("the Projects nav link should be clickable while a hidden tab holds a surface");
    expect(host_card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the chrome Projects view should render its cards again");
    host_card
        .click(None)
        .await
        .expect("the project card should take focus back");

    let restored = wait_for_open_surface(&page, "skill-detail").await;
    assert_eq!(
        restored.inside_tab, drawer.inside_tab,
        "the surface returns to the tab it was opened in, got {:?}",
        restored.inside_tab
    );
    assert!(
        restored.panel_width > 0.0 && restored.panel_height > 0.0,
        "the surface must paint again after the tab takes focus back, got {}x{}",
        restored.panel_width,
        restored.panel_height
    );
    assert_eq!(
        restored.scroll_locks, 1,
        "the restored surface holds the page scroll again"
    );

    page.keyboard()
        .press("Escape", None)
        .await
        .expect("the page should accept the Escape key");
    let closed_after_return = wait_for_closed_surface(&page).await;
    assert_eq!(
        closed_after_return.scroll_locks, 0,
        "closing the restored surface must release the page scroll"
    );
}

#[test]
fn websocket_deletion() {
    run_scenario("websocket deletion", scenario_websocket_deletion);
}

async fn scenario_websocket_deletion(harness: Harness) {
    let Harness {
        page,
        socket,
        origin,
        ..
    } = harness;

    // === The websocket deletion reaction ===

    // The reload starts an empty strip, which is what the last-close path needs, and re-opens the
    // stub's socket because the debug bundle dials it on mount.
    let connections = socket.connections();
    // A reload now restores the session (decision 14), so the pins that need a chrome boot clear it
    // first.
    clear_session(&page).await;
    page.goto(&origin, None)
        .await
        .expect("the SPA origin should load again for the deletion pins");
    expect(page.locator("[data-page=\"projects\"]"))
        .with_timeout(BOOT_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the Projects page should render on the reloaded SPA");
    socket.wait_for_connection_after(connections);

    // The project panel's card names its project, so the note attaches to that project: the project
    // tab is open first and the note tab hangs under it.
    let deletion_project = page.locator(format!("[data-project-card=\"{PROJECT_ID}\"]"));
    expect(deletion_project.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the chrome Projects view should render the fixture card");
    deletion_project
        .click(None)
        .await
        .expect("the project card should open its tab");
    wait_for_container(
        &page,
        "the project tab open for the deletion pins",
        |probe| probe.wrappers == 1 && probe.active_view == "project",
    )
    .await;

    page.locator("[data-tab-active=\"true\"] [data-panel=\"notes\"]")
        .click(None)
        .await
        .expect("the Notes pill should be clickable");
    let deletion_note = page.locator(format!(
        "[data-tab-active=\"true\"] [data-note-card=\"{NOTE_ID}\"]",
    ));
    expect(deletion_note.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the notes panel should list the fixture note card");
    deletion_note
        .click(None)
        .await
        .expect("the note card should open its tab");

    let open_note =
        wait_for_container(&page, "the note tab open beside its project tab", |probe| {
            probe.wrappers == 2 && probe.active_view == "note"
        })
        .await;
    let note_tab = open_note.active_id.clone();

    // The note detail surface carries the shared entity header: one id copy button and the note
    // title, inside the active tab wrapper.
    let note_header = page.locator(format!(
        "[data-tab-active=\"true\"] [data-entity-header=\"{NOTE_ID}\"]",
    ));
    expect(note_header.clone().locator("h2"))
        .with_timeout(UI_TIMEOUT)
        .to_have_text(NOTE_TITLE)
        .await
        .expect("the note detail header should show the fixture note title");
    expect(note_header.locator("button[title=\"Copy to clipboard\"]"))
        .with_timeout(UI_TIMEOUT)
        .to_have_count(1)
        .await
        .expect("the note detail header should show one id copy button");

    // A non-delete update keeps the tabs: each tab's own refetch arm stays the owner of those.
    socket.send(&format!(
        "{{\"type\":\"NoteUpdated\",\"data\":{{\"note_id\":\"{NOTE_ID}\"}}}}"
    ));
    settle_frame();
    let after_update = container_probe(&page).await;
    assert_eq!(
        after_update.wrappers, 2,
        "a NoteUpdated must neither open nor close a tab, got {} wrappers",
        after_update.wrappers
    );
    assert_eq!(
        after_update.active_id, note_tab,
        "a NoteUpdated must not move focus, got {:?}",
        after_update.active_id
    );

    // The deletion closes the note's tab; the project tab survives it and takes focus.
    socket.send(&format!(
        "{{\"type\":\"NoteDeleted\",\"data\":{{\"note_id\":\"{NOTE_ID}\"}}}}"
    ));
    let after_delete = wait_for_container(&page, "the deleted note's tab closed", |probe| {
        probe.wrappers == 1
    })
    .await;
    assert_eq!(
        after_delete.active, 1,
        "the surviving tab must be the active one, got {} active wrappers",
        after_delete.active
    );
    assert_ne!(
        after_delete.active_id, note_tab,
        "the closed tab must not keep focus, got {:?}",
        after_delete.active_id
    );
    assert_eq!(
        after_delete.active_view, "project",
        "the surviving tab is the note's project, got {:?}",
        after_delete.active_view
    );
    expect(page.locator(format!(
        "[data-tab-view=\"note\"][data-tab-entity-id=\"{NOTE_ID}\"]",
    )))
    .with_timeout(UI_TIMEOUT)
    .to_have_count(0)
    .await
    .expect("the deleted note's wrapper should be gone");

    // A surviving tab paints nothing beneath it: no detail view and no not-found view.
    let routes_after_delete: RoutesProbe = page
        .evaluate(ROUTES_PROBE, None::<&()>)
        .await
        .expect("the page should report the routed area");
    assert!(
        routes_after_delete.present,
        "the routed area must stay in the tree"
    );
    assert_eq!(
        routes_after_delete.children, 0,
        "a surviving tab renders nothing in the routed area, got {:?}",
        routes_after_delete.text
    );
    assert!(
        !routes_after_delete.text.contains("Page not found"),
        "the deletion must not paint a not-found view, got {:?}",
        routes_after_delete.text
    );

    // The reaction navigates nowhere: the one writer names the surviving tab, never a chrome list.
    let url_after_delete = page.url();
    assert!(
        !url_after_delete.ends_with("/notes")
            && !url_after_delete.ends_with("/repos")
            && !url_after_delete.ends_with("/task-lists"),
        "the deletion must not write a chrome list route, got {url_after_delete}"
    );
    let surviving_path = format!("/projects/{PROJECT_ID}");
    assert!(
        url_after_delete.ends_with(&surviving_path),
        "the one writer names the surviving tab {surviving_path}, got {url_after_delete}"
    );

    // A deletion that names no open tab changes nothing at all.
    socket.send("{\"type\":\"NoteDeleted\",\"data\":{\"note_id\":\"e2e000ff\"}}");
    settle_frame();
    let after_unknown = container_probe(&page).await;
    assert_eq!(
        after_unknown.wrappers, 1,
        "a deletion for a surface with no open tab must not close a tab, got {} wrappers",
        after_unknown.wrappers
    );
    assert_eq!(
        after_unknown.active_id, after_delete.active_id,
        "a deletion for a surface with no open tab must not move focus"
    );
    assert!(
        page.url().ends_with(&surviving_path),
        "a deletion for a surface with no open tab must not navigate, got {}",
        page.url()
    );

    // The last-close path needs an empty strip, so the page reloads again and opens the parentless
    // note, whose only tab it is.
    let connections = socket.connections();
    clear_session(&page).await;
    page.goto(&origin, None)
        .await
        .expect("the SPA origin should load again for the last-close pin");
    expect(page.locator("[data-page=\"projects\"]"))
        .with_timeout(BOOT_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the Projects page should render before the last-close pin");
    socket.wait_for_connection_after(connections);

    page.locator("nav a[href=\"/notes\"]")
        .first()
        .click(None)
        .await
        .expect("the Notes nav link should reach the chrome notes list");
    let parentless = page.locator(format!("[data-note-card=\"{PARENTLESS_NOTE_ID}\"]",));
    expect(parentless.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the chrome notes list should render the parentless note card");
    parentless
        .click(None)
        .await
        .expect("the parentless note card should open its tab");

    wait_for_container(&page, "the parentless note's tab alone", |probe| {
        probe.wrappers == 1 && probe.active_view == "note"
    })
    .await;
    let parentless_path = format!("/notes/{PARENTLESS_NOTE_ID}");
    assert!(
        page.url().ends_with(&parentless_path),
        "a parentless note opens without a project segment, got {}",
        page.url()
    );

    socket.send(&format!(
        "{{\"type\":\"NoteDeleted\",\"data\":{{\"note_id\":\"{PARENTLESS_NOTE_ID}\"}}}}"
    ));
    let emptied =
        wait_for_container(&page, "the last tab closed", |probe| probe.wrappers == 0).await;
    assert_eq!(
        emptied.active, 0,
        "the last close leaves no active tab, got {} active wrappers",
        emptied.active
    );
    expect(page.locator("[data-page=\"notes\"]"))
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the last close returns to the notes section it closed");
    assert_eq!(
        page_path(&page).await,
        "/notes",
        "the last close of a free note writes the notes list"
    );

    // The repo detail surface carries the same shared header. Its title is the name derived from
    // the remote, because a repo carries no title field.
    page.locator("nav a[href=\"/repos\"]")
        .first()
        .click(None)
        .await
        .expect("the Repos nav link should reach the chrome repos list");
    let repo_card = page.locator(format!("[data-repo-card=\"{REPO_ID}\"]"));
    expect(repo_card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the chrome repos list should render the fixture repo card");
    repo_card
        .click(None)
        .await
        .expect("the repo card should open its tab");

    wait_for_container(&page, "the repo's tab alone", |probe| {
        probe.wrappers == 1 && probe.active_view == "repo"
    })
    .await;
    let repo_header = page.locator(format!(
        "[data-tab-active=\"true\"] [data-entity-header=\"{REPO_ID}\"]",
    ));
    expect(repo_header.clone().locator("h2"))
        .with_timeout(UI_TIMEOUT)
        .to_have_text(REPO_DISPLAY_NAME)
        .await
        .expect("the repo detail header should show the name derived from the remote");
    expect(repo_header.locator("button[title=\"Copy to clipboard\"]"))
        .with_timeout(UI_TIMEOUT)
        .to_have_count(1)
        .await
        .expect("the repo detail header should show one id copy button");

    // Pin (the repos bar holds the row's repo): the chip sits in the repos row, labelled with the
    // remote it serves and marked active, and the project rows stay hidden.
    let free_repo_strip = wait_for_strip(&page, "the repos chip labelled", |probe| {
        probe.visible
            && strip_row(probe, "repos").len() == 1
            && strip_row(probe, "repos")[0].label == REPO_REMOTE
    })
    .await;
    let free_repo_chips = strip_row(&free_repo_strip, "repos");
    assert_eq!(
        free_repo_chips[0].kind, "repo",
        "the repos bar holds repo chips only: {free_repo_strip:?}"
    );
    assert!(
        free_repo_chips[0].active,
        "the opened repo's chip is active: {free_repo_strip:?}"
    );
    assert!(
        free_repo_chips[0].separated,
        "the repos chip keeps its close control beside the activate control: {free_repo_strip:?}"
    );
    assert!(
        !has_strip_row(&free_repo_strip, "projects")
            && !has_strip_row(&free_repo_strip, "parentless")
            && !has_strip_row(&free_repo_strip, "children"),
        "a repo tab surface outside a project panel hides every project row: {free_repo_strip:?}"
    );

    // A repo that links a project still opens into the repos bar from the repos list: the link
    // attaches nothing, so no project tab opens, the URL carries no project segment, and no project
    // chip renders beside the repo chips.
    page.locator("nav a[href=\"/repos\"]")
        .first()
        .click(None)
        .await
        .expect("the Repos nav link should return to the chrome repos list");
    let linked_repo_card = page.locator(format!(
        "[data-routes-area] [data-repo-card=\"{LINKED_REPO_ID}\"]",
    ));
    expect(linked_repo_card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the chrome repos list should render the project-linked repo card");
    linked_repo_card
        .click(None)
        .await
        .expect("the project-linked repo card should open its tab");

    let linked_repo_tab = wait_for_container(&page, "the linked repo's tab open", |probe| {
        probe.wrappers == 2 && probe.active_view == "repo"
    })
    .await;
    let linked_repo_path = format!("/repos/{LINKED_REPO_ID}");
    assert!(
        page.url().ends_with(&linked_repo_path),
        "a repos-list click opens without a project segment, got {}",
        page.url()
    );
    expect(page.locator(format!(
        "[data-tab-view=\"project\"][data-tab-entity-id=\"{NOTE_PARENT_PROJECT_ID}\"]",
    )))
    .to_have_count(0)
    .await
    .expect("a repos-list click must not open the project the repo links");

    let linked_repo_strip =
        wait_for_strip(&page, "the repos bar holding both repo chips", |probe| {
            probe.visible
                && strip_row(probe, "repos").len() == 2
                && strip_row(probe, "repos")
                    .iter()
                    .any(|chip| chip.label == LINKED_REPO_REMOTE)
        })
        .await;
    let linked_repo_chips = strip_row(&linked_repo_strip, "repos");
    assert!(
        linked_repo_chips.iter().all(|chip| chip.kind == "repo"),
        "the repos bar holds repo chips only: {linked_repo_strip:?}"
    );
    assert_eq!(
        linked_repo_chips.iter().filter(|chip| chip.active).count(),
        1,
        "the opened repo's chip alone is active: {linked_repo_strip:?}"
    );
    assert_eq!(
        linked_repo_chips
            .iter()
            .find(|chip| chip.id == linked_repo_tab.active_id)
            .map(|chip| chip.label.as_str()),
        Some(LINKED_REPO_REMOTE),
        "the active chip names the linked repo: {linked_repo_strip:?}"
    );
    assert!(
        !has_strip_row(&linked_repo_strip, "projects")
            && !has_strip_row(&linked_repo_strip, "parentless")
            && !has_strip_row(&linked_repo_strip, "children"),
        "a linked repo opens into the repos bar with no project row: {linked_repo_strip:?}"
    );
}
