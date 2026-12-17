//! The boot scenario: first paint, the routed area, and the container's keep-alive pins.

use playwright_rs::expect;

use crate::fixture::{
    BOOT_TIMEOUT, NOTE_ID, NOTE_PARENT_PROJECT_ID, NOTE_TITLE, PROJECT_ID, PROJECT_TITLE,
    SECOND_PROJECT_ID, TASK_LIST_ID, TASK_LIST_TITLE, UI_TIMEOUT,
};
use crate::harness::{Harness, run_scenario};
use crate::interaction::wait_for_strip;
use crate::probes::{
    CONTAINER_PROBE, ContainerProbe, ROUTES_PROBE, RoutesProbe, has_strip_row, strip_row,
};

#[test]
fn boot_navigation_and_container_pins() {
    run_scenario("boot", scenario_boot_navigation_and_container_pins);
}

async fn scenario_boot_navigation_and_container_pins(harness: Harness) {
    let Harness { page, .. } = harness;

    // Smoke 1: the Projects chrome view renders.
    expect(page.locator("[data-page=\"projects\"]"))
        .with_timeout(BOOT_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the Projects page should render");

    // Baselines for the no-relocation and no-history pins, read before any tab exists.
    let body_children_before: usize = page
        .evaluate("() => document.body.childElementCount", None::<&()>)
        .await
        .expect("the page should report its body child count");
    let history_before: usize = page
        .evaluate("() => history.length", None::<&()>)
        .await
        .expect("the page should report its history length");

    let card = page.locator(format!("[data-project-card=\"{PROJECT_ID}\"]"));
    expect(card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the stubbed project should render as a card");

    // Smoke 2: clicking the card navigates to the project detail surface.
    card.click(None)
        .await
        .expect("the project card should be clickable");
    expect(page.locator("[data-page=\"project-detail\"]"))
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the project detail page should render");

    let expected_path = format!("/projects/{PROJECT_ID}");
    assert!(
        page.url().ends_with(&expected_path),
        "clicking the card should land on {expected_path}, got {}",
        page.url()
    );

    // The project dashboard renders inside the tab wrapper once its payload arrives, and its
    // section pills are internal tab state, so the Notes pill is a button, not a route link.
    expect(page.locator("[data-tab-active=\"true\"] [data-panel=\"notes\"]"))
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the project dashboard should render inside the active tab wrapper");

    // The project detail surface carries the shared entity header: one id copy button and the
    // project title, inside the active tab wrapper.
    let project_header = page.locator(format!(
        "[data-tab-active=\"true\"] [data-entity-header=\"{PROJECT_ID}\"]",
    ));
    expect(project_header.clone().locator("h2"))
        .with_timeout(UI_TIMEOUT)
        .to_have_text(PROJECT_TITLE)
        .await
        .expect("the project detail header should show the fixture project title");
    expect(project_header.locator("button[title=\"Copy to clipboard\"]"))
        .with_timeout(UI_TIMEOUT)
        .to_have_count(1)
        .await
        .expect("the project detail header should show one id copy button");

    // Pin 1 (container): the card opened exactly one tab wrapper, and it is the active one.
    let wrappers = page.locator("[data-tab-id]");
    expect(wrappers.clone())
        .with_timeout(UI_TIMEOUT)
        .to_have_count(1)
        .await
        .expect("opening a project card should render exactly one tab wrapper");
    expect(page.locator("[data-tab-active=\"true\"]"))
        .with_timeout(UI_TIMEOUT)
        .to_have_count(1)
        .await
        .expect("exactly one tab wrapper may be active at a time");

    // Pin 2: `data-tab-id` is the tab's id, so the first tab the registry issues is `1`.
    let first_tab_id = wrappers
        .nth(0)
        .get_attribute("data-tab-id")
        .await
        .expect("the wrapper should expose data-tab-id")
        .unwrap_or_default();
    assert_eq!(
        first_tab_id, "1",
        "the first tab renders as data-tab-id=\"1\", got {first_tab_id:?}"
    );
    expect(page.locator("[data-tab-id=\"1\"] [data-tab-view]"))
        .with_timeout(UI_TIMEOUT)
        .to_have_count(1)
        .await
        .expect("the wrapper should hold the tab's mount slot and render its view");

    let history_after_first: usize = page
        .evaluate("() => history.length", None::<&()>)
        .await
        .expect("the page should report its history length");
    assert_eq!(
        history_after_first, history_before,
        "the card click writes its URL with replace, so no history entry may appear"
    );

    // Pin 3 (keep-alive witness): the probe lives on the DOM node itself. A remount loses it.
    let probe_set: bool = page
        .evaluate(
            "() => {\n                const wrapper = document.querySelector('[data-tab-active=\"true\"]');\n                if (!wrapper) return false;\n                wrapper.__c5t_probe = true;\n                return wrapper.__c5t_probe === true;\n            }",
            None::<&()>,
        )
        .await
        .expect("the page should accept the probe property");
    assert!(
        probe_set,
        "the active wrapper should carry the probe property"
    );

    // The second card lives on the chrome Projects view, so return to chrome first. Chrome
    // navigation never closes a tab (decision 8), which is what makes the witness meaningful.
    page.locator("nav a[href=\"/\"]")
        .first()
        .click(None)
        .await
        .expect("the Projects nav link should return to chrome home");
    let history_after_chrome: usize = page
        .evaluate("() => history.length", None::<&()>)
        .await
        .expect("the page should report its history length");

    let second_card = page.locator(format!("[data-project-card=\"{SECOND_PROJECT_ID}\"]"));
    expect(second_card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the chrome Projects view should render its cards again");
    second_card
        .click(None)
        .await
        .expect("the second project card should be clickable");

    let expected_second = format!("/projects/{SECOND_PROJECT_ID}");
    assert!(
        page.url().ends_with(&expected_second),
        "the second card should land on {expected_second}, got {}",
        page.url()
    );

    expect(page.locator("[data-tab-id]"))
        .with_timeout(UI_TIMEOUT)
        .to_have_count(2)
        .await
        .expect("the second card should open a second wrapper, not replace the first");

    let probe: ContainerProbe = page
        .evaluate(CONTAINER_PROBE, None::<&()>)
        .await
        .expect("the page should report the container state");

    assert_eq!(
        probe.wrappers, 2,
        "two opened cards should mount two wrappers, got {}",
        probe.wrappers
    );
    assert_eq!(
        probe.active, 1,
        "exactly one wrapper may be active, got {}",
        probe.active
    );
    assert_eq!(
        probe.active_id, "2",
        "the second tab is the active wrapper, got {:?}",
        probe.active_id
    );
    assert_ne!(
        probe.active_display, "none",
        "the active wrapper must paint, got display {:?}",
        probe.active_display
    );
    assert_eq!(
        probe.hidden_id, "1",
        "the first tab is the hidden wrapper, got {:?}",
        probe.hidden_id
    );
    assert_eq!(
        probe.hidden_display, "none",
        "a tab that is not active renders display:none, got {:?}",
        probe.hidden_display
    );
    assert_eq!(
        probe.hidden_children, 1,
        "a hidden tab stays mounted: its view must still be in the DOM"
    );
    assert!(
        probe.hidden_probe,
        "the first wrapper's DOM node must survive the switch; the probe is gone, so it remounted"
    );
    assert!(
        probe.in_container,
        "every wrapper must sit inside the container, never under document.body"
    );
    assert_eq!(
        probe.body_children, body_children_before,
        "opening tabs must not add a node under document.body"
    );
    assert_eq!(
        probe.history, history_after_chrome,
        "the second card click writes its URL with replace, so no history entry may appear"
    );

    // Decision 6: a card for an already-open surface focuses its tab, never a duplicate.
    page.locator("nav a[href=\"/\"]")
        .first()
        .click(None)
        .await
        .expect("the Projects nav link should return to chrome home");
    let first_card = page.locator(format!("[data-project-card=\"{PROJECT_ID}\"]"));
    expect(first_card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the chrome Projects view should render its cards again");

    let history_before_refocus: usize = page
        .evaluate("() => history.length", None::<&()>)
        .await
        .expect("the page should report its history length");

    first_card
        .click(None)
        .await
        .expect("the first project card should be clickable again");

    let refocus: ContainerProbe = page
        .evaluate(CONTAINER_PROBE, None::<&()>)
        .await
        .expect("the page should report the container state");
    assert_eq!(
        refocus.wrappers, 2,
        "clicking an open card must focus its tab, not duplicate it, got {} wrappers",
        refocus.wrappers
    );
    assert_eq!(
        refocus.active_id, "1",
        "the open surface's tab takes focus, got {:?}",
        refocus.active_id
    );
    assert_eq!(
        refocus.active_view, "project",
        "the focused tab still shows its project, got {:?}",
        refocus.active_view
    );
    assert_eq!(
        refocus.history, history_before_refocus,
        "focusing an open tab writes its URL with replace, so no history entry may appear"
    );

    // Reviewer amendment: the tab URL matches no detail route, so the routed area renders
    // nothing beneath the tab wrapper: no detail view and no fallback paragraph.
    let routes: RoutesProbe = page
        .evaluate(ROUTES_PROBE, None::<&()>)
        .await
        .expect("the page should report the routed area");
    assert!(routes.present, "the routed area must be in the DOM");
    assert_eq!(
        routes.children, 0,
        "with a tab active the routed area must render nothing, got {} element(s): {:?}",
        routes.children, routes.text
    );
    assert!(
        !routes.text.contains("Page not found"),
        "the fallback paragraph must not render under a tab, got {:?}",
        routes.text
    );
    expect(page.locator("[data-page=\"projects\"]"))
        .to_have_count(0)
        .await
        .expect("no leftover chrome view may sit under an active tab");

    // Decision 3 and 20: a panel click changes the tab's own state, never the URL.
    let url_before_panel = page.url();
    let history_before_panel: usize = page
        .evaluate("() => history.length", None::<&()>)
        .await
        .expect("the page should report its history length");

    page.locator("[data-tab-active=\"true\"] [data-panel=\"notes\"]")
        .click(None)
        .await
        .expect("the Notes pill should be clickable");
    expect(page.locator("[data-tab-active=\"true\"] [data-panel-content=\"notes\"]"))
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the panel content should switch to notes");
    let note_in_panel = page.locator(format!(
        "[data-tab-active=\"true\"] [data-note-card=\"{NOTE_ID}\"]",
    ));
    expect(note_in_panel)
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the notes panel should list the fixture note");

    assert_eq!(
        page.url(),
        url_before_panel,
        "a panel click must not rewrite the URL"
    );
    let history_after_panel: usize = page
        .evaluate("() => history.length", None::<&()>)
        .await
        .expect("the page should report its history length");
    assert_eq!(
        history_after_panel, history_before_panel,
        "a panel click must create no history entry"
    );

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

    // Decisions 7 and 8: a child card opens a child tab with its parent project tab present.
    let history_before_child: usize = page
        .evaluate("() => history.length", None::<&()>)
        .await
        .expect("the page should report its history length");

    task_list_card
        .click(None)
        .await
        .expect("the task list card should be clickable");

    let child: ContainerProbe = page
        .evaluate(CONTAINER_PROBE, None::<&()>)
        .await
        .expect("the page should report the container state");
    assert_eq!(
        child.wrappers, 3,
        "the child card must add one wrapper beside the two project tabs, got {}",
        child.wrappers
    );
    assert_eq!(
        child.active_id, "3",
        "the child tab is the active one, got {:?}",
        child.active_id
    );
    assert_eq!(
        child.active_view, "task-list",
        "the active tab shows a task list, got {:?}",
        child.active_view
    );
    assert_eq!(
        child.active_entity, TASK_LIST_ID,
        "the active tab shows the clicked task list, got {:?}",
        child.active_entity
    );
    expect(page.locator("[data-tab-id=\"1\"]"))
        .to_have_count(1)
        .await
        .expect("the parent project tab must still be open beside the child");
    assert_eq!(
        child.history, history_before_child,
        "the child open writes its URL with replace, so no history entry may appear"
    );

    // The task list detail view carries its own header: the list title and an id copy button.
    let list_header = page.locator(format!(
        "[data-tab-active=\"true\"] [data-entity-header=\"{TASK_LIST_ID}\"]",
    ));
    expect(list_header.clone().locator("h2"))
        .with_timeout(UI_TIMEOUT)
        .to_have_text(TASK_LIST_TITLE)
        .await
        .expect("the task list detail header should show the fixture task list title");
    expect(list_header.locator("button[title=\"Copy to clipboard\"]"))
        .with_timeout(UI_TIMEOUT)
        .to_have_count(1)
        .await
        .expect("the task list detail header should show one id copy button");

    let child_url = page.url();
    let expected_child_path = format!("/projects/{PROJECT_ID}/task-lists/{TASK_LIST_ID}");
    assert!(
        child_url.ends_with(&expected_child_path),
        "opening the child should write {expected_child_path}, got {child_url}"
    );
    for banned in ["page=", "q=", "sort=", "order="] {
        assert!(
            !child_url.contains(banned),
            "the URL carries surface identity only: {banned} must not appear, got {child_url}"
        );
    }

    // Decision 6 again: neither an open project tab nor an open child tab is duplicated.
    page.locator("nav a[href=\"/\"]")
        .first()
        .click(None)
        .await
        .expect("the Projects nav link should return to chrome home");
    expect(first_card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the chrome Projects view should render its cards again");
    first_card
        .click(None)
        .await
        .expect("the first project card should focus its open tab");

    let project_refocus: ContainerProbe = page
        .evaluate(CONTAINER_PROBE, None::<&()>)
        .await
        .expect("the page should report the container state");
    assert_eq!(
        project_refocus.wrappers, 3,
        "focusing the project tab must not duplicate it, got {} wrappers",
        project_refocus.wrappers
    );
    assert_eq!(
        project_refocus.active_id, "1",
        "the project tab takes focus back, got {:?}",
        project_refocus.active_id
    );

    task_list_card
        .click(None)
        .await
        .expect("the task list card should be clickable again");
    let child_again: ContainerProbe = page
        .evaluate(CONTAINER_PROBE, None::<&()>)
        .await
        .expect("the page should report the container state");
    assert_eq!(
        child_again.wrappers, 3,
        "clicking an open child card must not duplicate it, got {} wrappers",
        child_again.wrappers
    );
    assert_eq!(
        child_again.active_id, "3",
        "the open child tab takes focus back, got {:?}",
        child_again.active_id
    );

    // Decision 11: the app never reads the address bar after boot. A URL mutation it did not
    // make moves no active tab.
    let pushed: bool = page
        .evaluate(
            "() => { history.pushState({}, '', '/some/other/route'); return true; }",
            None::<&()>,
        )
        .await
        .expect("the page should accept a pushed history entry");
    assert!(pushed, "the pushed history entry should be applied");

    let after_push: ContainerProbe = page
        .evaluate(CONTAINER_PROBE, None::<&()>)
        .await
        .expect("the page should report the container state");
    assert_eq!(
        after_push.active_id, "3",
        "a pushed URL must not change the active tab, got {:?}",
        after_push.active_id
    );
    assert_eq!(
        after_push.wrappers, 3,
        "a pushed URL must not open or close a tab, got {} wrappers",
        after_push.wrappers
    );
    assert!(
        page.url().ends_with("/some/other/route"),
        "the app must not rewrite a URL it did not write, got {}",
        page.url()
    );

    // Decision 21: Back moves no active tab, because the app created no in-app history.
    let _ = page
        .go_back(None)
        .await
        .expect("the browser should step back");

    let after_back: ContainerProbe = page
        .evaluate(CONTAINER_PROBE, None::<&()>)
        .await
        .expect("the page should report the container state");
    assert_eq!(
        after_back.active_id, "3",
        "Back must not change the active tab, got {:?}",
        after_back.active_id
    );
    assert_eq!(
        after_back.wrappers, 3,
        "Back must not open or close a tab, got {} wrappers",
        after_back.wrappers
    );
    let routes_after_back: RoutesProbe = page
        .evaluate(ROUTES_PROBE, None::<&()>)
        .await
        .expect("the page should report the routed area");
    assert_eq!(
        routes_after_back.children, 0,
        "a tab URL reached through Back still renders nothing in the routed area"
    );

    // The notes list belongs to the notes system: a row click opens the note into the notes bar,
    // even when the note itself links a project. No project tab opens and the URL carries no
    // project segment.
    page.locator("nav a[href=\"/notes\"]")
        .first()
        .click(None)
        .await
        .expect("the Notes nav link should reach the chrome notes list");
    let note_card = page.locator(format!("[data-routes-area] [data-note-card=\"{NOTE_ID}\"]"));
    expect(note_card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the chrome notes list should render the fixture note card");

    note_card
        .click(None)
        .await
        .expect("the note card should be clickable");

    let after_note: ContainerProbe = page
        .evaluate(CONTAINER_PROBE, None::<&()>)
        .await
        .expect("the page should report the container state");
    assert_eq!(
        after_note.wrappers, 4,
        "the row opens the note tab alone, with no parent project tab: expected 4 wrappers, got {}",
        after_note.wrappers
    );
    assert_eq!(
        after_note.active_id, "4",
        "the note tab is the active one, got {:?}",
        after_note.active_id
    );
    assert_eq!(
        after_note.active_view, "note",
        "the active tab shows a note, got {:?}",
        after_note.active_view
    );
    expect(page.locator(format!(
        "[data-tab-view=\"project\"][data-tab-entity-id=\"{NOTE_PARENT_PROJECT_ID}\"]",
    )))
    .to_have_count(0)
    .await
    .expect("a notes-list click must not open the project the note links");

    let note_url = page.url();
    let expected_note_path = format!("/notes/{NOTE_ID}");
    assert!(
        note_url.ends_with(&expected_note_path),
        "the note tab should write {expected_note_path}, got {note_url}"
    );

    // Pin (the notes bar holds the row's note): the chip sits in the notes row, labelled with the
    // served title and marked active, and the project rows stay hidden.
    let labelled = wait_for_strip(&page, "the notes chip labelled", |probe| {
        probe.visible
            && strip_row(probe, "notes").len() == 1
            && strip_row(probe, "notes")[0].label == NOTE_TITLE
    })
    .await;
    let notes = strip_row(&labelled, "notes");
    assert_eq!(
        notes[0].kind, "note",
        "the notes bar holds note chips only: {labelled:?}"
    );
    assert_eq!(
        notes[0].id, after_note.active_id,
        "the chip names the tab the click opened: {labelled:?}"
    );
    assert!(
        notes[0].active,
        "the opened note's chip is active: {labelled:?}"
    );
    assert!(
        notes[0].separated,
        "the notes chip keeps its close control beside the activate control: {labelled:?}"
    );
    assert!(
        !has_strip_row(&labelled, "projects")
            && !has_strip_row(&labelled, "parentless")
            && !has_strip_row(&labelled, "children"),
        "a note tab surface outside a project panel hides every project row: {labelled:?}"
    );
}
