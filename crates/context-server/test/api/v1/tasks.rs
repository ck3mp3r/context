//! Co-located tests for task REST handlers.
//!
//! Covers the state-machine bypass fix: PUT/PATCH ignore `status`, and
//! `POST /api/v1/tasks/{id}/transitions` enforces the state machine.

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use utoipa::OpenApi;

use crate::api::{AppState, routes};
use context_core::Database;
use context_db::SqliteDatabase;
use context_sync::{MockGitOps, SyncManager};
use tempfile::TempDir;

/// Create a test app backed by an in-memory SQLite database.
async fn test_app() -> axum::Router {
    let db = SqliteDatabase::in_memory()
        .await
        .expect("Failed to create in-memory database");
    db.migrate().expect("Migration should succeed");

    let temp_dir = TempDir::new().unwrap();
    let state = AppState::new(
        db,
        SyncManager::new(MockGitOps::new()),
        crate::api::notifier::ChangeNotifier::new(),
        temp_dir.path().join("skills"),
    );
    routes::create_router(state, false)
}

/// Parse a JSON response body.
async fn json_body(response: axum::response::Response) -> Value {
    let body = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&body).unwrap()
}

/// Create a project, task list, and task; return the task ID.
async fn create_task(app: &axum::Router) -> String {
    let project = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/projects")
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::to_vec(&json!({"title": "Transition Project"})).unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let project_id = json_body(project).await["id"].as_str().unwrap().to_string();

    let list = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/task-lists")
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::to_vec(&json!({
                        "title": "Transition List",
                        "project_id": project_id
                    }))
                    .unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let list_id = json_body(list).await["id"].as_str().unwrap().to_string();

    let task = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/task-lists/{}/tasks", list_id))
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::to_vec(&json!({"title": "Transition Task"})).unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    json_body(task).await["id"].as_str().unwrap().to_string()
}

/// Send a POST transition request.
async fn post_transition(
    app: &axum::Router,
    task_id: &str,
    status: &str,
) -> axum::response::Response {
    app.clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/tasks/{}/transitions", task_id))
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::to_vec(&json!({ "status": status })).unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap()
}

// =============================================================================
// Criterion 1: PUT ignores the status field
// =============================================================================

#[tokio::test(flavor = "multi_thread")]
async fn put_ignores_status_field() {
    let app = test_app().await;
    let task_id = create_task(&app).await;

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!("/api/v1/tasks/{}", task_id))
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::to_vec(&json!({
                        "title": "Updated Title",
                        "status": "done"
                    }))
                    .unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["title"], "Updated Title");
    assert_eq!(body["status"], "backlog", "status must be ignored on PUT");
}

// =============================================================================
// Criterion 2: PATCH ignores the status field
// =============================================================================

#[tokio::test(flavor = "multi_thread")]
async fn patch_ignores_status_field() {
    let app = test_app().await;
    let task_id = create_task(&app).await;

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/v1/tasks/{}", task_id))
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::to_vec(&json!({
                        "title": "Patched Title",
                        "status": "done"
                    }))
                    .unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["title"], "Patched Title");
    assert_eq!(body["status"], "backlog", "status must be ignored on PATCH");
}

// =============================================================================
// Criterion 3: valid transition returns HTTP 200
// =============================================================================

#[tokio::test(flavor = "multi_thread")]
async fn post_transition_valid_returns_200() {
    let app = test_app().await;
    let task_id = create_task(&app).await;

    // backlog -> todo
    let response = post_transition(&app, &task_id, "todo").await;
    assert_eq!(response.status(), StatusCode::OK);

    // todo -> in_progress
    let response = post_transition(&app, &task_id, "in_progress").await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["task_id"], task_id);
    assert_eq!(body["status"], "in_progress");

    // Verify the status persisted
    let task = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/tasks/{}", task_id))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(json_body(task).await["status"], "in_progress");
}

// =============================================================================
// Criterion 4: invalid transition returns HTTP 400 with invalid_transition
// =============================================================================

#[tokio::test(flavor = "multi_thread")]
async fn post_transition_invalid_returns_400() {
    let app = test_app().await;
    let task_id = create_task(&app).await;

    // backlog -> done is not allowed
    let response = post_transition(&app, &task_id, "done").await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert!(
        body["error"]
            .as_str()
            .unwrap()
            .contains("invalid_transition"),
        "error should mention invalid_transition, got: {}",
        body["error"]
    );
}

// =============================================================================
// Criterion 5: non-existent task returns HTTP 404
// =============================================================================

#[tokio::test(flavor = "multi_thread")]
async fn post_transition_nonexistent_task_returns_404() {
    let app = test_app().await;

    let response = post_transition(&app, "nonexist", "todo").await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

// =============================================================================
// Criterion 6: invalid status string returns HTTP 400
// =============================================================================

#[tokio::test(flavor = "multi_thread")]
async fn post_transition_invalid_status_returns_400() {
    let app = test_app().await;
    let task_id = create_task(&app).await;

    let response = post_transition(&app, &task_id, "not_a_status").await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

// =============================================================================
// Review gate: in_progress -> done returns HTTP 400
// =============================================================================

#[tokio::test(flavor = "multi_thread")]
async fn post_transition_in_progress_to_done_returns_400() {
    let app = test_app().await;
    let task_id = create_task(&app).await;

    let response = post_transition(&app, &task_id, "todo").await;
    assert_eq!(response.status(), StatusCode::OK);
    let response = post_transition(&app, &task_id, "in_progress").await;
    assert_eq!(response.status(), StatusCode::OK);

    let response = post_transition(&app, &task_id, "done").await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = json_body(response).await;
    assert!(
        body["error"]
            .as_str()
            .unwrap()
            .contains("invalid_transition"),
        "error should mention invalid_transition, got: {}",
        body["error"]
    );
}

// =============================================================================
// Review gate: in_progress -> review -> done returns HTTP 200
// =============================================================================

#[tokio::test(flavor = "multi_thread")]
async fn post_transition_review_gate_returns_200() {
    let app = test_app().await;
    let task_id = create_task(&app).await;

    let response = post_transition(&app, &task_id, "todo").await;
    assert_eq!(response.status(), StatusCode::OK);
    let response = post_transition(&app, &task_id, "in_progress").await;
    assert_eq!(response.status(), StatusCode::OK);

    let response = post_transition(&app, &task_id, "review").await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["status"], "review");

    let response = post_transition(&app, &task_id, "done").await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["task_id"], task_id);
    assert_eq!(body["status"], "done");
}

// =============================================================================
// review -> backlog returns HTTP 200
// =============================================================================

#[tokio::test(flavor = "multi_thread")]
async fn post_transition_review_to_backlog_returns_200() {
    let app = test_app().await;
    let task_id = create_task(&app).await;

    let response = post_transition(&app, &task_id, "todo").await;
    assert_eq!(response.status(), StatusCode::OK);
    let response = post_transition(&app, &task_id, "in_progress").await;
    assert_eq!(response.status(), StatusCode::OK);
    let response = post_transition(&app, &task_id, "review").await;
    assert_eq!(response.status(), StatusCode::OK);

    let response = post_transition(&app, &task_id, "backlog").await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["status"], "backlog");
}

// =============================================================================
// OpenAPI registration
// =============================================================================

#[tokio::test(flavor = "multi_thread")]
async fn openapi_doc_includes_transition_endpoint() {
    let db = SqliteDatabase::in_memory()
        .await
        .expect("Failed to create in-memory database");
    db.migrate().expect("Migration should succeed");

    let temp_dir = TempDir::new().unwrap();
    let state = AppState::new(
        db,
        SyncManager::new(MockGitOps::new()),
        crate::api::notifier::ChangeNotifier::new(),
        temp_dir.path().join("skills"),
    );
    // Building the router with docs enabled exercises ApiDoc::openapi(),
    // which panics if a referenced schema is not registered.
    let _app = routes::create_router(state, true);
}

// =============================================================================
// List payload trimming
// =============================================================================

/// Create a project, task list, and task carrying a description.
///
/// Returns the task list ID and the task ID.
async fn create_described_task(
    app: &axum::Router,
    title: &str,
    description: &str,
) -> (String, String) {
    let project = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/projects")
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::to_vec(&json!({"title": "Description Project"})).unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let project_id = json_body(project).await["id"].as_str().unwrap().to_string();

    let list = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/task-lists")
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::to_vec(&json!({
                        "title": "Description List",
                        "project_id": project_id
                    }))
                    .unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let list_id = json_body(list).await["id"].as_str().unwrap().to_string();

    let task = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/task-lists/{}/tasks", list_id))
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::to_vec(&json!({
                        "title": title,
                        "description": description
                    }))
                    .unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let task_id = json_body(task).await["id"].as_str().unwrap().to_string();

    (list_id, task_id)
}

#[tokio::test(flavor = "multi_thread")]
async fn list_tasks_omits_description_by_default() {
    let app = test_app().await;
    let (list_id, task_id) = create_described_task(
        &app,
        "Task with a description",
        "A detailed specification that list results omit",
    )
    .await;

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/task-lists/{}/tasks", list_id))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["total"], 1);
    assert_eq!(body["limit"], 50);
    assert_eq!(body["offset"], 0);
    assert_eq!(body["items"][0]["id"], task_id);
    assert!(
        body["items"][0]["description"].is_null(),
        "list must omit descriptions, got: {}",
        body["items"][0]["description"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn list_tasks_include_description_returns_description() {
    let app = test_app().await;
    let (list_id, _task_id) = create_described_task(
        &app,
        "Task with a description",
        "A detailed specification that list results omit",
    )
    .await;

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/task-lists/{}/tasks?include_description=true",
                    list_id
                ))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["total"], 1);
    assert_eq!(
        body["items"][0]["description"],
        "A detailed specification that list results omit"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn list_tasks_search_returns_description() {
    let app = test_app().await;
    let (list_id, _task_id) = create_described_task(
        &app,
        "Rust Backend",
        "Machine learning research implementation",
    )
    .await;

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/task-lists/{}/tasks?q=machine+learning",
                    list_id
                ))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["total"], 1);
    assert_eq!(
        body["items"][0]["description"],
        "Machine learning research implementation"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn get_task_still_returns_description() {
    let app = test_app().await;
    let (_list_id, task_id) = create_described_task(
        &app,
        "Task with a description",
        "A detailed specification that single-entity responses keep",
    )
    .await;

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/tasks/{}", task_id))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(
        body["description"],
        "A detailed specification that single-entity responses keep"
    );
}

// =============================================================================
// Cursor pagination
// =============================================================================

/// Create a project and a task list; return the task list ID.
async fn create_empty_list(app: &axum::Router) -> String {
    let project = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/projects")
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::to_vec(&json!({"title": "Cursor Project"})).unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let project_id = json_body(project).await["id"].as_str().unwrap().to_string();

    let list = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/task-lists")
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::to_vec(&json!({
                        "title": "Cursor List",
                        "project_id": project_id
                    }))
                    .unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    json_body(list).await["id"].as_str().unwrap().to_string()
}

/// Create one task in a list; return the task ID.
async fn create_list_task(app: &axum::Router, list_id: &str, title: &str) -> String {
    let task = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/task-lists/{}/tasks", list_id))
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::to_vec(&json!({ "title": title })).unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    json_body(task).await["id"].as_str().unwrap().to_string()
}

/// Seed `count` tasks into a fresh list; return the task list ID.
async fn seed_tasks(app: &axum::Router, count: usize) -> String {
    let list_id = create_empty_list(app).await;
    for index in 0..count {
        create_list_task(app, &list_id, &format!("Cursor Task {index}")).await;
    }
    list_id
}

/// GET the task list endpoint and return the body, asserting HTTP 200.
async fn list_ok(app: &axum::Router, list_id: &str, query: &str) -> Value {
    let uri = if query.is_empty() {
        format!("/api/v1/task-lists/{}/tasks", list_id)
    } else {
        format!("/api/v1/task-lists/{}/tasks?{}", list_id, query)
    };
    let response = app
        .clone()
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK, "list failed: {query}");
    json_body(response).await
}

/// Item ids of a list body, in response order.
fn item_ids(body: &Value) -> Vec<String> {
    body["items"]
        .as_array()
        .expect("items must be an array")
        .iter()
        .map(|item| {
            item["id"]
                .as_str()
                .expect("every item carries an id")
                .to_string()
        })
        .collect()
}

/// Cursor of a list body, asserting the field holds a string.
fn body_cursor(body: &Value) -> String {
    body["cursor"]
        .as_str()
        .expect("the page must report a cursor")
        .to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn list_tasks_before_cursor_returns_range_through_anchor() {
    let app = test_app().await;
    let list_id = seed_tasks(&app, 6).await;

    let head = list_ok(&app, &list_id, "limit=3&sort=updated_at&order=desc").await;
    let anchor = body_cursor(&head);

    let range = list_ok(
        &app,
        &list_id,
        &format!("before_cursor={}&sort=updated_at&order=desc", anchor),
    )
    .await;

    assert_eq!(
        item_ids(&range),
        item_ids(&head),
        "a range read spans the top of the order through the anchor"
    );
    assert_eq!(
        range["cursor"], head["cursor"],
        "the range read's last row is still the anchor"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn list_tasks_after_cursor_returns_rows_after_anchor() {
    let app = test_app().await;
    let list_id = seed_tasks(&app, 6).await;

    let full = list_ok(&app, &list_id, "limit=100&sort=updated_at&order=desc").await;
    let head = list_ok(&app, &list_id, "limit=3&sort=updated_at&order=desc").await;

    let after = list_ok(
        &app,
        &list_id,
        &format!(
            "after_cursor={}&limit=3&sort=updated_at&order=desc",
            body_cursor(&head)
        ),
    )
    .await;

    assert_eq!(
        item_ids(&after),
        item_ids(&full)[3..6].to_vec(),
        "a continuation read starts strictly after the anchor and applies the limit"
    );
    assert!(
        !body_cursor(&after).is_empty(),
        "a continuation page reports the cursor of its last row"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn list_tasks_after_cursor_walk_covers_every_row_once() {
    let app = test_app().await;
    let list_id = seed_tasks(&app, 30).await;

    let expected = item_ids(&list_ok(&app, &list_id, "limit=100&sort=updated_at&order=desc").await);
    assert_eq!(expected.len(), 30, "the list seeds 30 tasks");

    let mut walked: Vec<String> = Vec::new();
    let mut cursor: Option<String> = None;

    loop {
        let query = match &cursor {
            Some(anchor) => format!(
                "after_cursor={}&limit=10&sort=updated_at&order=desc",
                anchor
            ),
            None => "limit=10&sort=updated_at&order=desc".to_string(),
        };
        let page = list_ok(&app, &list_id, &query).await;
        let ids = item_ids(&page);
        if ids.is_empty() {
            assert!(page["cursor"].is_null(), "an empty page reports no cursor");
            break;
        }
        walked.extend(ids);
        cursor = Some(body_cursor(&page));
    }

    assert_eq!(walked, expected, "the walk visits every row in sort order");
    let mut unique = walked.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), 30, "no row is served twice");
}

#[tokio::test(flavor = "multi_thread")]
async fn list_tasks_undecodable_cursor_returns_500() {
    let app = test_app().await;
    let list_id = seed_tasks(&app, 2).await;

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/task-lists/{}/tasks?after_cursor=bogus&sort=updated_at&order=desc",
                    list_id
                ))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    let body = json_body(response).await;
    let error = body["error"]
        .as_str()
        .expect("an ErrorResponse carries an error string")
        .to_lowercase();
    assert!(
        error.contains("cursor"),
        "the error names the cursor, got: {error}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn list_tasks_cursor_with_search_returns_500() {
    let app = test_app().await;
    let list_id = seed_tasks(&app, 2).await;

    let head = list_ok(&app, &list_id, "limit=1&sort=updated_at&order=desc").await;
    let anchor = body_cursor(&head);

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/task-lists/{}/tasks?q=cursor&after_cursor={}&sort=updated_at&order=desc",
                    list_id, anchor
                ))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    let body = json_body(response).await;
    let error = body["error"]
        .as_str()
        .expect("an ErrorResponse carries an error string")
        .to_lowercase();
    assert!(
        error.contains("search"),
        "the error names the unsupported combination, got: {error}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn list_tasks_without_cursor_reports_null_cursor() {
    let app = test_app().await;
    let list_id = seed_tasks(&app, 2).await;

    let body = list_ok(&app, &list_id, "").await;

    assert_eq!(body["total"], 2);
    assert_eq!(body["limit"], 50);
    assert_eq!(body["offset"], 0);
    assert_eq!(item_ids(&body).len(), 2);
    assert!(
        body["cursor"].is_null(),
        "an offset read reports no cursor, got: {}",
        body["cursor"]
    );
}

#[test]
fn openapi_doc_declares_the_cursor_params_and_nullable_cursor() {
    let doc = serde_json::to_value(routes::ApiDoc::openapi()).expect("OpenAPI doc serializes");

    let params = doc["paths"]["/api/v1/task-lists/{list_id}/tasks"]["get"]["parameters"]
        .as_array()
        .expect("the list path declares its parameters")
        .iter()
        .filter_map(|param| param["name"].as_str())
        .collect::<Vec<_>>();
    for name in ["after_cursor", "before_cursor"] {
        assert!(
            params.contains(&name),
            "the list path must declare {name}, got: {params:?}"
        );
    }

    let cursor = &doc["components"]["schemas"]["PaginatedTasks"]["properties"]["cursor"];
    let nullable = cursor["nullable"] == true
        || cursor["type"]
            .as_array()
            .is_some_and(|types| types.iter().any(|kind| kind == "null"));
    assert!(
        nullable,
        "PaginatedTasks.cursor must be nullable, got: {cursor}"
    );
}
