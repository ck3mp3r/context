//! The strip scenario: chip structure, rows, and the keyboard chords.

use playwright_rs::expect;
use playwright_rs::protocol::{ClickOptions, MouseButton};

use crate::fixture::{
    BOOT_TIMEOUT, PROJECT_ID, PROJECT_TITLE, SECOND_PROJECT_ID, SECOND_PROJECT_TITLE, TASK_LIST_ID,
    TASK_LIST_TITLE, UI_TIMEOUT,
};
use crate::harness::{Harness, run_scenario};
use crate::interaction::{
    clear_session, press_chord, press_chord_repeat, settle_frame, two_project_session,
    wait_for_container, wait_for_strip, write_session,
};
use crate::probes::{
    has_strip_row, page_path, strip_chips, strip_probe, strip_row, tab_entry, tabs_probe,
};

#[test]
fn strip_and_keyboard() {
    run_scenario("strip and keyboard", scenario_strip_and_keyboard);
}

async fn scenario_strip_and_keyboard(harness: Harness) {
    let Harness {
        page,
        server,
        socket,
        origin,
        ..
    } = harness;

    let project_path = format!("projects/{PROJECT_ID}");

    // === The strip and its keyboard (decisions 2, 5, 9, 10, 16, 17) ===
    //
    // The strip renders two levels, every close leaves a visible survivor, the `×` control sits beside
    // the activate control rather than inside it, and the ring and the two Cmd chords reach the same
    // registry as the strip.

    let connections = socket.connections();
    clear_session(&page).await;
    page.goto(&origin, None)
        .await
        .expect("the SPA origin should load for the strip pins");
    expect(page.locator("[data-page=\"projects\"]"))
        .with_timeout(BOOT_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the Projects page should render before the strip pins");
    socket.wait_for_connection_after(connections);

    // Pin (chrome home): no tab is open, so the strip paints nothing at all.
    let empty_strip = strip_probe(&page).await;
    assert!(
        empty_strip.present,
        "the strip stays in the tree, so it can show itself when a tab opens"
    );
    assert!(
        !empty_strip.visible,
        "chrome home hides the strip: {empty_strip:?}"
    );
    assert!(
        strip_chips(&empty_strip).is_empty(),
        "an empty strip holds no chip"
    );

    // Pin (one project tab): row one holds its chip, and the chip's close control is a sibling.
    let strip_project = page.locator(format!("[data-project-card=\"{PROJECT_ID}\"]"));
    expect(strip_project.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the chrome Projects view should render the fixture card");
    strip_project
        .click(None)
        .await
        .expect("the project card should open its tab");
    let one_tab = wait_for_container(&page, "the project tab open for the strip pins", |probe| {
        probe.wrappers == 1 && probe.active_view == "project"
    })
    .await;

    let strip = wait_for_strip(&page, "one project chip", |probe| {
        probe.visible && strip_chips(probe).len() == 1
    })
    .await;
    let projects = strip_row(&strip, "projects");
    assert_eq!(projects.len(), 1, "row one holds the project chip");
    assert_eq!(projects[0].kind, "project");
    assert_eq!(
        projects[0].id, one_tab.active_id,
        "the chip names the tab it activates"
    );
    assert!(projects[0].active, "the open tab's chip is the active chip");
    assert!(
        projects[0].separated,
        "the close control is a sibling of the activate control, never its child"
    );
    assert!(
        !projects[0].label.is_empty(),
        "a chip never renders a blank label"
    );
    assert!(
        !has_strip_row(&strip, "children"),
        "a project with no child row renders no level-two row"
    );
    assert!(
        !has_strip_row(&strip, "parentless"),
        "a project tab is not parentless"
    );

    // Pin (two levels): the child tab lands in row two while its project holds row one.
    let strip_task_list = page.locator(format!(
        "[data-tab-active=\"true\"] [data-task-list-card=\"{TASK_LIST_ID}\"]",
    ));
    expect(strip_task_list.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the project dashboard should list the fixture task list");
    strip_task_list
        .click(None)
        .await
        .expect("the task list card should open its child tab");
    let two_tabs = wait_for_container(&page, "the task list child tab open", |probe| {
        probe.wrappers == 2 && probe.active_view == "task-list"
    })
    .await;

    let strip = wait_for_strip(&page, "the child chip in row two", |probe| {
        strip_chips(probe).len() == 2
    })
    .await;
    let projects = strip_row(&strip, "projects");
    let children = strip_row(&strip, "children");
    assert_eq!(projects.len(), 1, "row one keeps the project chip");
    assert_eq!(projects[0].kind, "project");
    assert!(
        !projects[0].active,
        "the project chip is not the active chip any more"
    );
    assert_eq!(
        children.len(),
        1,
        "row two holds the active project's child"
    );
    assert_eq!(children[0].kind, "task-list");
    assert_eq!(children[0].id, two_tabs.active_id);
    assert!(children[0].active);
    assert!(
        projects.iter().all(|chip| chip.kind == "project")
            && children.iter().all(|chip| chip.kind != "project"),
        "no row mixes a project tab with a child"
    );

    // Pin (a chip labelled mid-session): both cards were clicked after chrome home, so neither tab
    // had a label. The open path resolves each identity once, so both chips render the server title
    // and no chip falls back to "<Kind> <id>" without a reload.
    let labelled = wait_for_strip(&page, "both chips labelled by their titles", |probe| {
        strip_row(probe, "projects")
            .first()
            .is_some_and(|chip| chip.label == PROJECT_TITLE)
            && strip_row(probe, "children")
                .first()
                .is_some_and(|chip| chip.label == TASK_LIST_TITLE)
    })
    .await;
    assert!(
        strip_chips(&labelled)
            .iter()
            .all(|chip| !chip.label.contains("e2e000")),
        "no chip falls back to the entity id once its label lands: {labelled:?}"
    );

    // Pin (no second GET): a tab whose label is known costs nothing when it is re-activated or
    // re-opened. The request log is the witness, so a duplicate label fetch would move a count.
    let task_list_path = format!("task-lists/{TASK_LIST_ID}");
    let project_calls_labelled = server.api_calls(&project_path);
    let task_list_calls_labelled = server.api_calls(&task_list_path);

    page.locator(format!("[data-tab-activate=\"{}\"]", projects[0].id))
        .click(None)
        .await
        .expect("the project chip should be clickable");
    wait_for_container(&page, "the project chip focused", |probe| {
        probe.wrappers == 2 && probe.active_view == "project"
    })
    .await;

    let task_list_card_again = page.locator(format!(
        "[data-tab-active=\"true\"] [data-task-list-card=\"{TASK_LIST_ID}\"]",
    ));
    expect(task_list_card_again.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the project dashboard should list the task list card again");
    task_list_card_again
        .click(None)
        .await
        .expect("the task list card should focus its open tab");
    wait_for_container(&page, "the task list card focused its own tab", |probe| {
        probe.wrappers == 2 && probe.active_view == "task-list"
    })
    .await;
    settle_frame();
    assert_eq!(
        server.api_calls(&project_path),
        project_calls_labelled,
        "re-activating a labelled tab issues no label GET"
    );
    assert_eq!(
        server.api_calls(&task_list_path),
        task_list_calls_labelled,
        "re-opening a surface whose label is known issues no label GET"
    );

    // Pin (activate): the strip's activate control focuses its own tab.
    let child_id = children[0].id.clone();
    page.locator(format!("[data-tab-activate=\"{}\"]", projects[0].id))
        .click(None)
        .await
        .expect("the project chip should be clickable");
    let back_on_project = wait_for_container(&page, "the project chip focused", |probe| {
        probe.wrappers == 2 && probe.active_view == "project"
    })
    .await;
    assert_eq!(back_on_project.active_id, projects[0].id);

    // Pin (close a background tab): the active tab's content is unchanged.
    page.locator(format!("[data-tab-close=\"{child_id}\"]"))
        .click(None)
        .await
        .expect("the background chip's × should be clickable");
    let after_background_close =
        wait_for_container(&page, "the background child tab closed", |probe| {
            probe.wrappers == 1
        })
        .await;
    assert_eq!(
        after_background_close.active_id, back_on_project.active_id,
        "closing a background tab leaves the active tab alone"
    );
    assert_eq!(after_background_close.active_view, "project");
    assert_eq!(after_background_close.active_display, "block");
    let strip = wait_for_strip(&page, "the child chip gone", |probe| {
        strip_chips(probe).len() == 1
    })
    .await;
    assert!(
        !has_strip_row(&strip, "children"),
        "an empty level-two row leaves the tree"
    );

    // Pin (close the active tab): the restored survivor must mount and paint. This is the first
    // build's failure: a close re-activated a removed id and the content area went blank.
    write_session(&page, &two_project_session()).await;
    let connections = socket.connections();
    page.goto(&origin, None)
        .await
        .expect("the SPA origin should restore the stored strip");
    let stored = wait_for_container(&page, "the two stored project tabs", |probe| {
        probe.wrappers == 2 && probe.active_entity == SECOND_PROJECT_ID
    })
    .await;
    socket.wait_for_connection_after(connections);
    assert_eq!(
        stored.active_id, "2",
        "tab ids follow stored order, so the active tab is the second"
    );
    assert_eq!(
        stored.hidden_children, 0,
        "the restored background tab mounts nothing at boot"
    );

    let strip = wait_for_strip(&page, "the stored labels", |probe| {
        probe.visible && strip_chips(probe).len() == 2
    })
    .await;
    let labels: Vec<&str> = strip_row(&strip, "projects")
        .iter()
        .map(|chip| chip.label.as_str())
        .collect();
    assert_eq!(
        labels,
        vec![PROJECT_TITLE, SECOND_PROJECT_TITLE],
        "the strip renders the labels the session restored"
    );
    assert!(
        strip_chips(&strip).iter().all(|chip| chip.separated),
        "every chip keeps its close control outside its activate control"
    );

    page.locator(format!("[data-tab-close=\"{}\"]", stored.active_id))
        .click(None)
        .await
        .expect("the active chip's × should be clickable");
    let survivor = wait_for_container(&page, "the survivor of an active close", |probe| {
        probe.wrappers == 1
    })
    .await;
    assert_eq!(survivor.active, 1, "exactly one tab takes focus");
    assert_eq!(survivor.active_entity, PROJECT_ID);
    assert_eq!(
        survivor.active_display, "block",
        "a close never leaves every tab hidden"
    );
    assert_eq!(
        survivor.active_view, "project",
        "the survivor the close activated is mounted, so the content area is not blank"
    );

    // Pin (middle click): it closes a tab too, and the last close lands on chrome home.
    let survivor_chip = page.locator(format!("[data-strip-tab=\"{}\"]", survivor.active_id));
    expect(survivor_chip.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the survivor's chip should be visible");
    survivor_chip
        .click(Some(
            ClickOptions::builder().button(MouseButton::Middle).build(),
        ))
        .await
        .expect("the chip should accept a middle click");
    let emptied = wait_for_container(&page, "the middle-clicked tab closed", |probe| {
        probe.wrappers == 0
    })
    .await;
    assert_eq!(emptied.active, 0, "the last close leaves no active tab");
    expect(page.locator("[data-page=\"projects\"]"))
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the last close returns to chrome home, never closes the window");
    assert_eq!(
        page_path(&page).await,
        "/",
        "the last close writes chrome home"
    );
    assert!(
        !strip_probe(&page).await.visible,
        "the empty strip hides again"
    );

    // Pin (ring): Ctrl+Tab walks the fixed ring and reaches a child of an inactive project, while
    // that child's chip is not rendered at all.
    let ring_project = page.locator(format!("[data-project-card=\"{PROJECT_ID}\"]"));
    expect(ring_project.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the chrome Projects view should render the fixture card for the ring pins");
    ring_project
        .click(None)
        .await
        .expect("the project card should open its tab");
    wait_for_container(&page, "the project tab open for the ring pins", |probe| {
        probe.wrappers == 1 && probe.active_view == "project"
    })
    .await;

    let ring_task_list = page.locator(format!(
        "[data-tab-active=\"true\"] [data-task-list-card=\"{TASK_LIST_ID}\"]",
    ));
    expect(ring_task_list.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the project dashboard should list the fixture task list");
    ring_task_list
        .click(None)
        .await
        .expect("the task list card should open its child tab");
    wait_for_container(&page, "the child tab open for the ring pins", |probe| {
        probe.wrappers == 2 && probe.active_view == "task-list"
    })
    .await;

    // Chrome navigation opens and closes no tab, so the second project card is reachable while both
    // tabs stay open (decision 8).
    page.locator("nav a[href=\"/\"]")
        .first()
        .click(None)
        .await
        .expect("the Projects nav link should reach chrome home");
    let ring_second_selector = format!("[data-project-card=\"{SECOND_PROJECT_ID}\"]");
    let ring_second = page.locator(ring_second_selector);
    expect(ring_second.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the chrome Projects view should render the second fixture card");
    ring_second
        .click(None)
        .await
        .expect("the second project card should open its own tab");
    wait_for_container(&page, "the second project tab open", |probe| {
        probe.wrappers == 3 && probe.active_entity == SECOND_PROJECT_ID
    })
    .await;

    let ring_child = tab_entry(&page, "task-list", TASK_LIST_ID).await;
    assert_eq!(
        ring_child.display, "none",
        "a child of an inactive project stays mounted and hidden"
    );
    assert!(!ring_child.active);

    let strip = wait_for_strip(&page, "the two project chips", |probe| {
        strip_chips(probe).len() == 2
    })
    .await;
    assert_eq!(
        strip_row(&strip, "projects").len(),
        2,
        "row one holds both project chips"
    );
    assert!(
        !has_strip_row(&strip, "children"),
        "the active project has no child, so level two renders nothing"
    );
    assert!(
        strip_chips(&strip)
            .iter()
            .all(|chip| chip.id != ring_child.id),
        "a child of an inactive project is not rendered in the strip"
    );

    assert!(
        press_chord(&page, "Tab", false, true, false).await,
        "the app claims Ctrl+Tab"
    );
    let on_ring_child = wait_for_container(
        &page,
        "the ring reached the other project's child",
        |probe| probe.wrappers == 3 && probe.active_view == "task-list",
    )
    .await;
    assert_eq!(
        on_ring_child.active_id, ring_child.id,
        "Ctrl+Tab advanced one step of the fixed ring"
    );
    assert_eq!(on_ring_child.active_entity, TASK_LIST_ID);
    assert_eq!(on_ring_child.active_display, "block");

    let strip = wait_for_strip(&page, "the active project's child row", |probe| {
        has_strip_row(probe, "children")
    })
    .await;
    let children = strip_row(&strip, "children");
    assert_eq!(
        children.len(),
        1,
        "row two holds the active project's child"
    );
    assert_eq!(children[0].id, ring_child.id);
    assert!(children[0].active);
    assert_eq!(
        strip_row(&strip, "projects").len(),
        2,
        "both project chips stay in row one"
    );
    assert!(
        strip_row(&strip, "projects")
            .iter()
            .all(|chip| chip.kind == "project")
            && children.iter().all(|chip| chip.kind == "task-list"),
        "row two never holds a project tab"
    );

    assert!(
        press_chord(&page, "Tab", false, true, true).await,
        "the app claims Ctrl+Shift+Tab"
    );
    let back_on_second = wait_for_container(&page, "the ring stepped back", |probe| {
        probe.wrappers == 3 && probe.active_entity == SECOND_PROJECT_ID
    })
    .await;
    assert_eq!(back_on_second.active_view, "project");
    let strip = wait_for_strip(&page, "the child row gone again", |probe| {
        !has_strip_row(probe, "children")
    })
    .await;
    assert_eq!(strip_chips(&strip).len(), 2);

    // Pin (Cmd+W): the active tab closes and a mounted survivor paints.
    assert!(
        press_chord(&page, "w", true, false, false).await,
        "the app claims Cmd+W"
    );
    let after_cmd_w = wait_for_container(&page, "Cmd+W closed the active tab", |probe| {
        probe.wrappers == 2
    })
    .await;
    assert_eq!(
        after_cmd_w.active_id, ring_child.id,
        "the ring's next survivor takes focus"
    );
    assert_eq!(after_cmd_w.active_view, "task-list");
    assert_eq!(after_cmd_w.active_display, "block");

    // Pin (Cmd+T): it reaches chrome Projects and opens no blank tab.
    let tabs_before_cmd_t = tabs_probe(&page).await.len();
    assert!(
        press_chord(&page, "t", true, false, false).await,
        "the app claims Cmd+T"
    );
    expect(page.locator("[data-page=\"projects\"]"))
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("Cmd+T reaches the Projects chrome view");
    assert_eq!(page_path(&page).await, "/", "Cmd+T writes chrome home");
    assert_eq!(
        tabs_probe(&page).await.len(),
        tabs_before_cmd_t,
        "Cmd+T opens no blank tab"
    );

    // Pin (the + control): it reaches the same chrome view, and a project chip restores the task
    // list that project last showed, writing its URL back through the one writer.
    let strip = strip_probe(&page).await;
    let project_chip = strip_row(&strip, "projects")
        .first()
        .expect("the project chip is still in row one")
        .id
        .clone();
    page.locator(format!("[data-tab-activate=\"{project_chip}\"]"))
        .click(None)
        .await
        .expect("the project chip should focus its tab");
    let restored_from_chrome =
        wait_for_container(&page, "the project chip restored its task list", |probe| {
            probe.wrappers == tabs_before_cmd_t
                && probe.active_view == "task-list"
                && probe.active_entity == TASK_LIST_ID
        })
        .await;
    assert_eq!(
        restored_from_chrome.active_id, after_cmd_w.active_id,
        "the chip focuses the child its project last showed, and opens no tab"
    );
    assert_eq!(
        page_path(&page).await,
        format!("/projects/{PROJECT_ID}/task-lists/{TASK_LIST_ID}"),
        "the one writer names the tab the strip focused"
    );

    // Pin (decision 17): Cmd+Shift+W stays the window's accelerator, so the SPA does not claim it.
    let tabs_before_shift = tabs_probe(&page).await.len();
    assert!(
        !press_chord(&page, "w", true, false, true).await,
        "Cmd+Shift+W belongs to the window, not to the tab shell"
    );
    settle_frame();
    let after_shift = tabs_probe(&page).await;
    assert_eq!(
        after_shift.len(),
        tabs_before_shift,
        "Cmd+Shift+W closes no tab in the page"
    );
    assert!(
        after_shift.iter().any(|tab| tab.active),
        "a tab is still active after Cmd+Shift+W"
    );

    // Pin (Cmd+,): the settings view is chrome, so the chord opens no tab and deactivates the ones
    // that are open. From a tab surface first: the one writer leaves the strip's count alone and the
    // deactivation hides every wrapper, so settings is the only surface.
    let tabs_before_cmd_comma = tabs_probe(&page).await;
    assert!(
        tabs_before_cmd_comma.iter().any(|tab| tab.active),
        "a tab is active before Cmd+,"
    );
    assert!(
        press_chord(&page, ",", true, false, false).await,
        "the app claims Cmd+,"
    );
    expect(page.locator("[data-page=\"settings\"]"))
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("Cmd+, reaches the settings view");
    assert_eq!(
        page_path(&page).await,
        "/settings",
        "Cmd+, writes the settings URL"
    );
    let after_cmd_comma = wait_for_container(&page, "no active tab on settings", |probe| {
        probe.active == 0
    })
    .await;
    assert_eq!(
        after_cmd_comma.wrappers,
        tabs_before_cmd_comma.len(),
        "Cmd+, opens no tab and closes no tab from a tab surface"
    );
    assert!(
        tabs_probe(&page)
            .await
            .iter()
            .all(|tab| tab.display == "none"),
        "settings is chrome, so no tab wrapper may paint under it"
    );

    // Pin (Cmd+, from chrome): it names settings from the same start point Cmd+T names home from.
    assert!(
        press_chord(&page, "t", true, false, false).await,
        "the app claims Cmd+T"
    );
    expect(page.locator("[data-page=\"projects\"]"))
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("Cmd+T returns to the Projects chrome view");
    assert_eq!(page_path(&page).await, "/", "Cmd+T writes chrome home");

    let tabs_before_chrome_comma = tabs_probe(&page).await.len();
    assert!(
        press_chord(&page, ",", true, false, false).await,
        "the app claims Cmd+, from chrome"
    );
    expect(page.locator("[data-page=\"settings\"]"))
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("Cmd+, reaches the settings view from chrome");
    assert_eq!(
        page_path(&page).await,
        "/settings",
        "Cmd+, writes the settings URL from chrome"
    );
    assert_eq!(
        tabs_probe(&page).await.len(),
        tabs_before_chrome_comma,
        "Cmd+, opens no tab from chrome"
    );

    // Pin (key hold): a repeat is dropped before any chord decides, so it stays unclaimed.
    assert!(
        !press_chord_repeat(&page, ",", true, false, false, true).await,
        "a repeated Cmd+, stays unclaimed"
    );
    settle_frame();
    assert_eq!(
        page_path(&page).await,
        "/settings",
        "a repeated Cmd+, navigates nowhere"
    );

    // Pin (Cmd+Shift+,): the shifted chord belongs to the window, so the SPA does not claim it.
    assert!(
        !press_chord(&page, ",", true, false, true).await,
        "Cmd+Shift+, stays unclaimed"
    );
    settle_frame();
    assert_eq!(
        page_path(&page).await,
        "/settings",
        "Cmd+Shift+, navigates nowhere"
    );

    // Pin (Ctrl+,): only plain Cmd chords reach the command arm, so Ctrl+, stays unclaimed.
    assert!(
        !press_chord(&page, ",", false, true, false).await,
        "Ctrl+, stays unclaimed"
    );
    settle_frame();
    assert_eq!(
        page_path(&page).await,
        "/settings",
        "Ctrl+, navigates nowhere"
    );
}
