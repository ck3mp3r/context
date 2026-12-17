//! The chrome scenarios: the nav's history, and the breadcrumb marker's movement.

use playwright_rs::expect;

use crate::fixture::{
    BOOT_TIMEOUT, NOTE_ID, PROJECT_ID, SECOND_PROJECT_ID, SECOND_TASK_LIST_ID, TASK_LIST_ID,
    UI_TIMEOUT,
};
use crate::harness::{Harness, run_scenario};
use crate::interaction::{clear_session, park_pointer, wait_for_container, wait_for_strip};
use crate::probes::{
    ROUTES_PROBE, RoutesProbe, active_chips, ancestor_chips, container_probe, has_strip_row,
    page_path, strip_chips, strip_row, tabs_probe,
};

#[test]
fn chrome_navigation() {
    run_scenario("chrome navigation", scenario_chrome_navigation);
}

async fn scenario_chrome_navigation(harness: Harness) {
    let Harness {
        page,
        socket,
        origin,
        ..
    } = harness;

    // === Chrome navigation deactivates the strip (decisions 5 and 6) ===
    //
    // Exactly one surface renders: chrome XOR one tab surface. Selecting a chrome view deactivates
    // the tab set without closing it, so no wrapper paints under that view. The projects overview
    // shows the opened project tabs in row one only, with no active chip and no second row.

    let connections = socket.connections();
    clear_session(&page).await;
    page.goto(&origin, None)
        .await
        .expect("the SPA origin should load for the chrome navigation pins");
    expect(page.locator("[data-page=\"projects\"]"))
        .with_timeout(BOOT_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the Projects page should render before the chrome navigation pins");
    socket.wait_for_connection_after(connections);

    let chrome_project = page.locator(format!("[data-project-card=\"{PROJECT_ID}\"]"));
    expect(chrome_project.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the chrome Projects view should render the fixture card");
    chrome_project
        .click(None)
        .await
        .expect("the project card should open its tab");
    let chrome_tab =
        wait_for_container(&page, "the project tab open for the chrome pins", |probe| {
            probe.wrappers == 1 && probe.active_view == "project"
        })
        .await;

    let chrome_task_list = page.locator(format!(
        "[data-tab-active=\"true\"] [data-task-list-card=\"{TASK_LIST_ID}\"]",
    ));
    expect(chrome_task_list.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the project dashboard should list the fixture task list");
    chrome_task_list
        .click(None)
        .await
        .expect("the task list card should open its child tab");
    wait_for_container(&page, "the task list child tab open", |probe| {
        probe.wrappers == 2 && probe.active_view == "task-list"
    })
    .await;

    // Pin (a chrome view deactivates): every chrome view hides the strip, paints no tab, and keeps
    // the tab set open. Its own view is the only surface in the routed area. The notes home and the
    // repos home hide their bar here because it holds no tab.
    for href in ["/notes", "/repos", "/skills", "/settings"] {
        page.locator(format!("nav a[href=\"{href}\"]"))
            .first()
            .click(None)
            .await
            .unwrap_or_else(|error| panic!("the {href} nav link should be clickable: {error}"));
        assert_eq!(
            page_path(&page).await,
            href,
            "the {href} nav link should reach {href}"
        );

        let hidden = wait_for_strip(&page, "the strip hidden on a chrome list", |probe| {
            !probe.visible
        })
        .await;
        assert!(!hidden.visible, "{href} hides the strip: {hidden:?}");

        let chrome = wait_for_container(&page, "no active tab on a chrome list", |probe| {
            probe.active == 0
        })
        .await;
        assert_eq!(
            chrome.wrappers, 2,
            "{href} keeps every open tab: {chrome:?}"
        );
        assert_eq!(chrome.active, 0, "{href} activates no tab: {chrome:?}");

        let entries = tabs_probe(&page).await;
        assert!(
            entries.iter().all(|tab| tab.display == "none"),
            "{href} must paint no tab: {entries:?}"
        );

        let routes: RoutesProbe = page
            .evaluate(ROUTES_PROBE, None::<&()>)
            .await
            .expect("the page should report the routed area");
        assert!(
            routes.present && routes.children > 0,
            "{href} renders its own view in the routed area: {routes:?}"
        );

        if href == "/notes" {
            expect(page.locator(format!("[data-routes-area] [data-note-card=\"{NOTE_ID}\"]",)))
                .with_timeout(UI_TIMEOUT)
                .to_be_visible()
                .await
                .expect("the notes overview renders while every tab hides");
        }
    }

    // Pin (the projects overview): row one only. The opened project tabs render with no active chip,
    // no second row, and no parentless row, and the overview is the only surface.
    page.locator("nav a[href=\"/\"]")
        .first()
        .click(None)
        .await
        .expect("the Projects nav link should return to the overview");
    assert_eq!(
        page_path(&page).await,
        "/",
        "the Projects nav link writes the overview URL"
    );

    let home = wait_for_strip(&page, "the projects row on the overview", |probe| {
        probe.visible && has_strip_row(probe, "projects")
    })
    .await;
    assert_eq!(
        strip_row(&home, "projects").len(),
        1,
        "row one holds the opened project tab: {home:?}"
    );
    assert!(
        strip_row(&home, "projects")[0].id == chrome_tab.active_id,
        "row one names the tab the card opened: {home:?}"
    );
    assert!(
        !has_strip_row(&home, "children"),
        "the overview renders no second row: {home:?}"
    );
    assert!(
        !has_strip_row(&home, "parentless"),
        "the overview renders no parentless row: {home:?}"
    );
    assert!(
        strip_chips(&home).iter().all(|chip| !chip.active),
        "no chip is active on the overview: {home:?}"
    );

    let overview = container_probe(&page).await;
    assert_eq!(
        overview.wrappers, 2,
        "the overview keeps both open tabs: {overview:?}"
    );
    assert_eq!(
        overview.active, 0,
        "the overview activates no tab: {overview:?}"
    );
    expect(page.locator("[data-page=\"projects\"]"))
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the overview is the only surface on the projects home");

    // Pin (a project chip returns): from the overview, the chip restores the task list the project
    // last showed, and a second click collapses to the project's own overview.
    let project_chip = strip_row(&home, "projects")[0].id.clone();
    page.locator(format!("[data-tab-activate=\"{project_chip}\"]"))
        .click(None)
        .await
        .expect("the project chip should focus its tab");
    let restored_kanban =
        wait_for_container(&page, "the project chip restored its task list", |probe| {
            probe.active_view == "task-list" && probe.active_entity == TASK_LIST_ID
        })
        .await;
    assert_eq!(
        restored_kanban.active, 1,
        "exactly one surface paints: {restored_kanban:?}"
    );
    assert_eq!(
        page_path(&page).await,
        format!("/projects/{PROJECT_ID}/task-lists/{TASK_LIST_ID}"),
        "the one writer names the tab the chip focused"
    );

    page.locator(format!("[data-tab-activate=\"{project_chip}\"]"))
        .click(None)
        .await
        .expect("the project chip should collapse to its overview");
    let back_on_project = wait_for_container(
        &page,
        "the project tab painted from its task list",
        |probe| probe.active_view == "project" && probe.active_entity == PROJECT_ID,
    )
    .await;
    assert_eq!(
        back_on_project.active, 1,
        "exactly one surface paints: {back_on_project:?}"
    );
    assert_eq!(
        page_path(&page).await,
        format!("/projects/{PROJECT_ID}"),
        "the one writer names the tab the chip focused"
    );

    let with_children = wait_for_strip(&page, "the project's task-list row", |probe| {
        has_strip_row(probe, "children")
    })
    .await;
    assert_eq!(
        strip_row(&with_children, "children").len(),
        1,
        "row two holds the project's task list: {with_children:?}"
    );
    assert!(
        strip_row(&with_children, "projects")[0].active,
        "the project chip is the active chip again: {with_children:?}"
    );

    // Pin (a task-list chip shows the kanban): selecting the child chip paints that tab alone.
    let child_chip = strip_row(&with_children, "children")[0].id.clone();
    page.locator(format!("[data-tab-activate=\"{child_chip}\"]"))
        .click(None)
        .await
        .expect("the task-list chip should focus its tab");
    let kanban = wait_for_container(&page, "the task-list tab painted", |probe| {
        probe.active_view == "task-list" && probe.active_entity == TASK_LIST_ID
    })
    .await;
    assert_eq!(kanban.active, 1, "exactly one surface paints: {kanban:?}");
    assert_eq!(
        page_path(&page).await,
        format!("/projects/{PROJECT_ID}/task-lists/{TASK_LIST_ID}"),
        "the one writer names the kanban surface"
    );
    let routes_under_tab: RoutesProbe = page
        .evaluate(ROUTES_PROBE, None::<&()>)
        .await
        .expect("the page should report the routed area");
    assert_eq!(
        routes_under_tab.children, 0,
        "a tab surface renders nothing in the routed area: {routes_under_tab:?}"
    );
}

#[test]
fn breadcrumb() {
    run_scenario("breadcrumb", scenario_breadcrumb);
}

async fn scenario_breadcrumb(harness: Harness) {
    let Harness { page, origin, .. } = harness;

    // Setup: a fresh boot, then the project tab and its task list child open with the child active,
    // which is the state the breadcrumb pins read.
    clear_session(&page).await;
    page.goto(&origin, None)
        .await
        .expect("the SPA origin should load for the breadcrumb pins");
    expect(page.locator("[data-page=\"projects\"]"))
        .with_timeout(BOOT_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the Projects page should render before the breadcrumb pins");
    let crumb_project = page.locator(format!("[data-project-card=\"{PROJECT_ID}\"]"));
    expect(crumb_project.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the chrome Projects view should render the fixture card");
    crumb_project
        .click(None)
        .await
        .expect("the project card should open its tab");
    wait_for_container(
        &page,
        "the project tab open for the breadcrumb pins",
        |probe| probe.wrappers == 1 && probe.active_view == "project",
    )
    .await;
    let crumb_task_list = page.locator(format!(
        "[data-tab-active=\"true\"] [data-task-list-card=\"{TASK_LIST_ID}\"]",
    ));
    expect(crumb_task_list.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the project dashboard should list the fixture task list");
    crumb_task_list
        .click(None)
        .await
        .expect("the task list card should open its child tab");
    wait_for_container(&page, "the task list child tab open", |probe| {
        probe.wrappers == 2 && probe.active_view == "task-list"
    })
    .await;

    // === The breadcrumb: a project chip restores the project's last selected surface ===
    //
    // Row one reads as projects and row two as the children of the active one. The chip of the
    // project that owns the active task-list child carries `data-tab-ancestor`, a marker of its
    // own, so the location and its parent never share one attribute. Clicking a project chip names
    // the last surface selected in that project: its own tab, or the task list it last showed.

    // Pin (the ancestor marker): the child is the location and its project the parent.
    let strip = wait_for_strip(&page, "the kanban's child chip", |probe| {
        has_strip_row(probe, "children") && strip_row(probe, "children").len() == 1
    })
    .await;
    let fixture_chip = strip_row(&strip, "projects")[0].id.clone();
    let fixture_child_chip = strip_row(&strip, "children")[0].id.clone();
    let kanban_wrappers = container_probe(&page).await.wrappers;

    assert!(
        strip_row(&strip, "projects")[0].ancestor,
        "the project that owns the active task-list child is its ancestor: {strip:?}"
    );
    assert!(
        !strip_row(&strip, "projects")[0].active,
        "the ancestor chip is not the active chip: {strip:?}"
    );
    let current = active_chips(&strip);
    assert_eq!(
        current.len(),
        1,
        "exactly one chip is the current location: {strip:?}"
    );
    assert_eq!(
        current[0].id, fixture_child_chip,
        "the location is the task-list child, not its project: {strip:?}"
    );
    assert_eq!(
        kanban_wrappers, 2,
        "the kanban is one wrapper beside its project tab, got {kanban_wrappers}"
    );

    // Pin (the project's own chip): while the child is the location, the project chip names the
    // overview and keeps the child open beside it.
    page.locator(format!("[data-tab-activate=\"{fixture_chip}\"]"))
        .click(None)
        .await
        .expect("the project chip should be clickable from the kanban");
    let project_focus = wait_for_container(
        &page,
        "the project's own chip painted its overview",
        |probe| probe.active_view == "project" && probe.active_entity == PROJECT_ID,
    )
    .await;
    assert_eq!(
        project_focus.wrappers, kanban_wrappers,
        "the project chip opens and closes no tab, got {} wrappers",
        project_focus.wrappers
    );
    assert_eq!(
        page_path(&page).await,
        format!("/projects/{PROJECT_ID}"),
        "the one writer names the overview the chip focused"
    );

    park_pointer(&page).await;
    let strip = wait_for_strip(
        &page,
        "the project chip active with its child row",
        |probe| {
            strip_row(probe, "projects")
                .first()
                .is_some_and(|chip| chip.active)
                && has_strip_row(probe, "children")
        },
    )
    .await;
    assert!(
        ancestor_chips(&strip).is_empty(),
        "the project tab itself is the location, so no ancestor marker: {strip:?}"
    );
    assert_eq!(
        active_chips(&strip).len(),
        1,
        "exactly one chip is the current location: {strip:?}"
    );
    assert!(
        !strip_row(&strip, "children")[0].active,
        "the child chip stays open and inactive in row two: {strip:?}"
    );
    // The base surface of a child chip, read while the chip is inactive.
    let child_base = strip_row(&strip, "children")[0].background.clone();

    // Pin (the owner's sequence): project → task list → project → other project → back restores
    // the project's own tab. The overview was the last surface selected in that project, so the
    // task list it showed before stays unselected and no chip carries the ancestor marker.
    page.locator("nav a[href=\"/\"]")
        .first()
        .click(None)
        .await
        .expect("the Projects nav link should reach chrome home");
    wait_for_container(&page, "no active tab on the projects overview", |probe| {
        probe.active == 0
    })
    .await;

    let second_card = page.locator(format!("[data-project-card=\"{SECOND_PROJECT_ID}\"]"));
    expect(second_card.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the chrome Projects view should render the second fixture card");
    second_card
        .click(None)
        .await
        .expect("the second project card should open its own tab");
    let two_projects = wait_for_container(&page, "the second project tab open", |probe| {
        probe.wrappers == kanban_wrappers + 1
            && probe.active_view == "project"
            && probe.active_entity == SECOND_PROJECT_ID
    })
    .await;

    park_pointer(&page).await;
    let strip = wait_for_strip(&page, "both project chips", |probe| {
        strip_row(probe, "projects").len() == 2
    })
    .await;
    let plain_project = strip_row(&strip, "projects")
        .iter()
        .find(|chip| chip.id == fixture_chip)
        .expect("the fixture project chip stays in row one");
    assert!(
        !plain_project.active && !plain_project.ancestor,
        "a project that is neither the location nor its parent carries no marker: {strip:?}"
    );
    // The base surface of a project chip, read while the chip is inactive.
    let project_base = plain_project.background.clone();
    assert_ne!(
        project_base, child_base,
        "a project chip and a child chip never share one base surface"
    );
    let second_chip = strip_row(&strip, "projects")
        .iter()
        .find(|chip| chip.id != fixture_chip)
        .expect("the second project chip sits in row one")
        .id
        .clone();

    page.locator(format!("[data-tab-activate=\"{fixture_chip}\"]"))
        .click(None)
        .await
        .expect("the fixture project chip should be clickable from the second project");
    let restored_project =
        wait_for_container(&page, "the project chip restored its own tab", |probe| {
            probe.wrappers == two_projects.wrappers
                && probe.active_view == "project"
                && probe.active_entity == PROJECT_ID
        })
        .await;
    assert_eq!(
        restored_project.wrappers,
        kanban_wrappers + 1,
        "restoring the project's own tab opens no tab, got {} wrappers",
        restored_project.wrappers
    );
    assert_eq!(
        page_path(&page).await,
        format!("/projects/{PROJECT_ID}"),
        "the one writer names the overview the chip restored"
    );

    park_pointer(&page).await;
    let strip = wait_for_strip(&page, "the restored project chip active", |probe| {
        strip_row(probe, "projects")
            .iter()
            .any(|chip| chip.id == fixture_chip && chip.active)
    })
    .await;
    assert!(
        ancestor_chips(&strip).is_empty(),
        "the project tab itself is the location, so no ancestor marker: {strip:?}"
    );
    assert_eq!(
        active_chips(&strip).len(),
        1,
        "exactly one chip is the current location: {strip:?}"
    );

    // Pin (a task list selected last): project → task list → other project → back restores the
    // task list, and the chip of the project that owns it is the ancestor.
    page.locator(format!("[data-tab-activate=\"{fixture_child_chip}\"]"))
        .click(None)
        .await
        .expect("the fixture task list chip should focus its tab again");
    let kanban_again = wait_for_container(&page, "the fixture task list focused again", |probe| {
        probe.wrappers == restored_project.wrappers
            && probe.active_view == "task-list"
            && probe.active_entity == TASK_LIST_ID
    })
    .await;
    assert_eq!(
        kanban_again.wrappers, restored_project.wrappers,
        "selecting an open child opens no tab, got {} wrappers",
        kanban_again.wrappers
    );

    page.locator(format!("[data-tab-activate=\"{second_chip}\"]"))
        .click(None)
        .await
        .expect("the second project chip should be clickable from the fixture task list");
    let away_again = wait_for_container(&page, "the second project's overview", |probe| {
        probe.wrappers == restored_project.wrappers
            && probe.active_view == "project"
            && probe.active_entity == SECOND_PROJECT_ID
    })
    .await;
    assert_eq!(
        away_again.wrappers, restored_project.wrappers,
        "the other project's chip opens and closes no tab, got {} wrappers",
        away_again.wrappers
    );

    page.locator(format!("[data-tab-activate=\"{fixture_chip}\"]"))
        .click(None)
        .await
        .expect("the fixture project chip should restore its task list");
    let restored_child =
        wait_for_container(&page, "the project chip restored its task list", |probe| {
            probe.wrappers == restored_project.wrappers
                && probe.active_view == "task-list"
                && probe.active_entity == TASK_LIST_ID
        })
        .await;
    assert_eq!(
        restored_child.wrappers,
        kanban_wrappers + 1,
        "restoring a remembered child opens no tab, got {} wrappers",
        restored_child.wrappers
    );
    assert_eq!(
        page_path(&page).await,
        format!("/projects/{PROJECT_ID}/task-lists/{TASK_LIST_ID}"),
        "the one writer names the restored task list"
    );

    park_pointer(&page).await;
    let strip = wait_for_strip(&page, "the restored child chip active", |probe| {
        strip_row(probe, "children")
            .first()
            .is_some_and(|chip| chip.active)
    })
    .await;
    assert_eq!(
        active_chips(&strip).len(),
        1,
        "exactly one chip is the current location: {strip:?}"
    );
    let ancestors = ancestor_chips(&strip);
    assert_eq!(
        ancestors.len(),
        1,
        "exactly one project chip is the parent of the location: {strip:?}"
    );
    assert_eq!(
        ancestors[0].id, fixture_chip,
        "the marker sits on the restored child's project: {strip:?}"
    );
    assert!(
        !ancestors[0].active,
        "the ancestor chip is not the active chip: {strip:?}"
    );
    let inactive_project = strip_row(&strip, "projects")
        .iter()
        .find(|chip| chip.id != fixture_chip)
        .expect("the second project chip stays in row one");
    assert!(
        !inactive_project.active && !inactive_project.ancestor,
        "the other project is neither the location nor an ancestor: {strip:?}"
    );
    assert_ne!(
        ancestors[0].background, inactive_project.background,
        "the ancestor chip paints a different background from an inactive non-ancestor chip"
    );

    // Pin (a closed child is forgotten): project → task list → close it → other project → back
    // names the project's own tab, because the close drops the surface that project remembered.
    page.locator(format!("[data-tab-close=\"{fixture_child_chip}\"]"))
        .click(None)
        .await
        .expect("the fixture task list should close from its own chip");
    let closed_child = wait_for_container(&page, "the fixture task list closed", |probe| {
        probe.wrappers == restored_child.wrappers - 1
    })
    .await;
    assert_eq!(
        closed_child.active_view, "project",
        "the close hands focus to the fixture project's own tab: {closed_child:?}"
    );
    assert_eq!(closed_child.active_entity, PROJECT_ID);

    page.locator(format!("[data-tab-activate=\"{second_chip}\"]"))
        .click(None)
        .await
        .expect("the second project chip should be clickable after the close");
    let away_after_close = wait_for_container(&page, "the second project's overview", |probe| {
        probe.wrappers == closed_child.wrappers
            && probe.active_view == "project"
            && probe.active_entity == SECOND_PROJECT_ID
    })
    .await;
    assert_eq!(
        away_after_close.wrappers, closed_child.wrappers,
        "the other project's chip opens and closes no tab, got {} wrappers",
        away_after_close.wrappers
    );

    page.locator(format!("[data-tab-activate=\"{fixture_chip}\"]"))
        .click(None)
        .await
        .expect("the fixture project chip should be clickable after the close");
    let forgotten = wait_for_container(&page, "the project chip named its own tab", |probe| {
        probe.wrappers == closed_child.wrappers
            && probe.active_view == "project"
            && probe.active_entity == PROJECT_ID
    })
    .await;
    assert_eq!(
        page_path(&page).await,
        format!("/projects/{PROJECT_ID}"),
        "a project whose task list closed writes its overview"
    );
    assert_eq!(
        forgotten.active, 1,
        "exactly one surface paints: {forgotten:?}"
    );

    // Pin (a project that selected only its own tab): project only → other project → back names
    // the overview, and the strip keeps exactly one active chip and no ancestor marker.
    page.locator(format!("[data-tab-activate=\"{second_chip}\"]"))
        .click(None)
        .await
        .expect("the second project chip should be clickable from the fixture overview");
    let second_project_again =
        wait_for_container(&page, "the second project's overview again", |probe| {
            probe.wrappers == forgotten.wrappers
                && probe.active_view == "project"
                && probe.active_entity == SECOND_PROJECT_ID
        })
        .await;

    page.locator(format!("[data-tab-activate=\"{fixture_chip}\"]"))
        .click(None)
        .await
        .expect("the fixture project chip should name its own tab");
    let only_project = wait_for_container(&page, "the fixture project's own tab", |probe| {
        probe.wrappers == second_project_again.wrappers
            && probe.active_view == "project"
            && probe.active_entity == PROJECT_ID
    })
    .await;
    assert_eq!(
        page_path(&page).await,
        format!("/projects/{PROJECT_ID}"),
        "a project with no child writes its overview"
    );
    assert_eq!(
        only_project.active, 1,
        "exactly one surface paints: {only_project:?}"
    );

    park_pointer(&page).await;
    let strip = wait_for_strip(&page, "the fixture project chip active", |probe| {
        strip_row(probe, "projects")
            .iter()
            .any(|chip| chip.id == fixture_chip && chip.active)
    })
    .await;
    assert!(
        ancestor_chips(&strip).is_empty(),
        "the project tab itself is the location, so no ancestor marker: {strip:?}"
    );
    assert_eq!(
        active_chips(&strip).len(),
        1,
        "exactly one chip is the current location: {strip:?}"
    );

    // Pin (the marker follows the location): a child of the other project moves the marker there.
    page.locator(format!("[data-tab-activate=\"{second_chip}\"]"))
        .click(None)
        .await
        .expect("the second project chip should be clickable");
    let second_project = wait_for_container(&page, "the second project's overview", |probe| {
        probe.active_view == "project" && probe.active_entity == SECOND_PROJECT_ID
    })
    .await;
    assert_eq!(
        second_project.wrappers, only_project.wrappers,
        "the other project's chip opens and closes no tab, got {} wrappers",
        second_project.wrappers
    );

    let second_task_list = page.locator(format!(
        "[data-tab-active=\"true\"] [data-task-list-card=\"{SECOND_TASK_LIST_ID}\"]",
    ));
    expect(second_task_list.clone())
        .with_timeout(UI_TIMEOUT)
        .to_be_visible()
        .await
        .expect("the second project's dashboard should list its own task list");
    second_task_list
        .click(None)
        .await
        .expect("the second project's task list card should open its child tab");
    let second_child_tab =
        wait_for_container(&page, "the second project's task list open", |probe| {
            probe.wrappers == second_project.wrappers + 1
                && probe.active_view == "task-list"
                && probe.active_entity == SECOND_TASK_LIST_ID
        })
        .await;
    assert_eq!(
        page_path(&page).await,
        format!("/projects/{SECOND_PROJECT_ID}/task-lists/{SECOND_TASK_LIST_ID}"),
        "the one writer names the second project's task list"
    );

    park_pointer(&page).await;
    let strip = wait_for_strip(&page, "the marker moved to the second project", |probe| {
        ancestor_chips(probe)
            .first()
            .is_some_and(|chip| chip.id == second_chip)
    })
    .await;
    assert_eq!(
        ancestor_chips(&strip).len(),
        1,
        "exactly one project chip is the parent of the location: {strip:?}"
    );
    assert!(
        strip_row(&strip, "projects")
            .iter()
            .filter(|chip| chip.id == fixture_chip)
            .all(|chip| !chip.ancestor && !chip.active),
        "the fixture project carries no marker once its child left: {strip:?}"
    );
    assert_eq!(
        active_chips(&strip).len(),
        1,
        "exactly one chip is the current location: {strip:?}"
    );
    assert_eq!(
        active_chips(&strip)[0].id,
        second_child_tab.active_id,
        "the location is the second project's task list: {strip:?}"
    );
}
