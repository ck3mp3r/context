use crate::SqliteDatabase;
use crate::support::count_rows;
use context_core::{
    Database, DbError, HasTaskLists, HasTasks, PageSort, SortOrder, Task, TaskList,
    TaskListRepository, TaskListStatus, TaskQuery, TaskRepository, TaskStatus, generate_entity_id,
};

async fn setup_db() -> SqliteDatabase {
    let db = SqliteDatabase::in_memory()
        .await
        .expect("Failed to create in-memory database");
    db.migrate().expect("Migration should succeed");

    // Create a test project with known ID for tests
    sqlx::query("INSERT OR IGNORE INTO project (id, title, description, tags, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?)")
        .bind("test0000")
        .bind("Test Project")
        .bind("Default project for tests")
        .bind("[]")
        .bind("2025-01-01 00:00:00")
        .bind("2025-01-01 00:00:00")
        .execute(db.pool())
        .await
        .expect("Create test project should succeed");

    db
}

fn make_task_list(id: &str, title: &str) -> TaskList {
    TaskList {
        id: id.to_string(),
        title: title.to_string(),
        description: None,
        notes: None,
        tags: vec![],
        external_refs: vec![],
        status: TaskListStatus::Active,
        repo_ids: vec![],
        project_id: "test0000".to_string(), // Test project (created by setup_db)
        created_at: Some("2025-01-01 00:00:00".to_string()),
        updated_at: Some("2025-01-01 00:00:00".to_string()),
        archived_at: None,
        deleted_at: None,
    }
}

fn make_task(id: &str, list_id: &str, title: &str) -> Task {
    Task {
        id: id.to_string(),
        list_id: list_id.to_string(),
        parent_id: None,
        title: title.to_string(),
        description: None,
        status: TaskStatus::Backlog,
        priority: None,
        tags: vec![],
        external_refs: vec![],
        created_at: Some("2025-01-01 00:00:00".to_string()),
        updated_at: Some("2025-01-01 00:00:00".to_string()),
        deleted_at: None,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn task_list_by_parent_id() {
    let db = setup_db().await;

    // Create task list
    let task_lists = db.task_lists();
    task_lists
        .create(&make_task_list("listpar1", "Parent Test"))
        .await
        .expect("Create should succeed");

    let tasks = db.tasks();

    // Create parent task
    tasks
        .create(&make_task("taskpar1", "listpar1", "Parent Task"))
        .await
        .unwrap();

    // Create subtasks
    let mut subtask1 = make_task("subtask1", "listpar1", "Subtask 1");
    subtask1.parent_id = Some("taskpar1".to_string());
    tasks.create(&subtask1).await.unwrap();

    let mut subtask2 = make_task("subtask2", "listpar1", "Subtask 2");
    subtask2.parent_id = Some("taskpar1".to_string());
    tasks.create(&subtask2).await.unwrap();

    // Create another root task with no subtasks
    tasks
        .create(&make_task("taskpar2", "listpar1", "Another Root"))
        .await
        .unwrap();

    // Query subtasks using parent_id filter
    let query = TaskQuery {
        list_id: Some("listpar1".to_string()),
        parent_id: Some("taskpar1".to_string()),
        ..Default::default()
    };
    let subtasks = tasks
        .list(Some(&query))
        .await
        .expect("Query should succeed");
    assert_eq!(subtasks.items.len(), 2);
    assert_eq!(subtasks.total, 2);

    // Query with different parent - should find none
    let query = TaskQuery {
        list_id: Some("listpar1".to_string()),
        parent_id: Some("taskpar2".to_string()),
        ..Default::default()
    };
    let no_subtasks = tasks
        .list(Some(&query))
        .await
        .expect("Query should succeed");
    assert!(no_subtasks.items.is_empty());
    assert_eq!(no_subtasks.total, 0);
}

// ============================================================================
// Activity-Based Sorting Tests
// ============================================================================

#[tokio::test(flavor = "multi_thread")]
async fn subtask_update_does_not_update_parent_timestamp() {
    let db = setup_db().await;
    let task_lists = db.task_lists();
    let tasks = db.tasks();

    // Setup
    task_lists
        .create(&make_task_list("activity", "Activity Test"))
        .await
        .expect("Create task list should succeed");

    // Create parent task at T0
    let mut parent = make_task("", "activity", "Parent task");
    parent.status = TaskStatus::InProgress;
    parent.created_at = Some("2026-01-01 10:00:00".to_string());
    parent.updated_at = Some("2026-01-01 10:00:00".to_string());
    let created_parent = tasks
        .create(&parent)
        .await
        .expect("Create parent should succeed");

    // Capture parent's timestamp
    let parent_timestamp_before = created_parent.updated_at.clone();

    // Sleep to ensure timestamp difference
    tokio::time::sleep(tokio::time::Duration::from_millis(10)).await;

    // Create subtask at T1
    let mut subtask = make_task("", "activity", "Subtask");
    subtask.parent_id = Some(created_parent.id.clone());
    subtask.status = TaskStatus::InProgress;
    subtask.created_at = Some("2026-01-01 11:00:00".to_string());
    subtask.updated_at = Some("2026-01-01 11:00:00".to_string());
    let mut created_subtask = tasks
        .create(&subtask)
        .await
        .expect("Create subtask should succeed");

    // Sleep again
    tokio::time::sleep(tokio::time::Duration::from_millis(10)).await;

    // Update subtask at T2
    created_subtask.title = "Updated subtask".to_string();
    created_subtask.updated_at = Some("2026-01-01 12:00:00".to_string());
    tasks
        .update(&created_subtask)
        .await
        .expect("Update subtask should succeed");

    // Verify: Parent timestamp should NOT have changed
    let parent_after = tasks
        .get(&created_parent.id)
        .await
        .expect("Get parent should succeed");

    assert_eq!(
        parent_after.updated_at, parent_timestamp_before,
        "Parent's updated_at should NOT change when subtask is updated"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn parent_tasks_sorted_by_activity_include_subtask_updates() {
    let db = setup_db().await;
    let task_lists = db.task_lists();
    let tasks = db.tasks();

    // Setup
    task_lists
        .create(&make_task_list("sort0001", "Activity Sort Test"))
        .await
        .expect("Create task list should succeed");

    // Create parent1 at T0
    let mut parent1 = make_task("", "sort0001", "Parent 1");
    parent1.created_at = Some("2026-01-01 10:00:00".to_string());
    parent1.updated_at = Some("2026-01-01 10:00:00".to_string());
    let parent1 = tasks.create(&parent1).await.expect("Create parent1");

    // Create parent2 at T1 (more recent than parent1)
    let mut parent2 = make_task("", "sort0001", "Parent 2");
    parent2.created_at = Some("2026-01-01 11:00:00".to_string());
    parent2.updated_at = Some("2026-01-01 11:00:00".to_string());
    let parent2 = tasks.create(&parent2).await.expect("Create parent2");

    // Create subtask of parent1 at T2 (most recent activity)
    let mut subtask1 = make_task("", "sort0001", "Subtask of Parent 1");
    subtask1.parent_id = Some(parent1.id.clone());
    subtask1.created_at = Some("2026-01-01 12:00:00".to_string());
    subtask1.updated_at = Some("2026-01-01 12:00:00".to_string());
    tasks.create(&subtask1).await.expect("Create subtask1");

    // Query parent tasks sorted by updated_at DESC
    // Expected order: parent1 (last_activity=12:00), parent2 (last_activity=11:00)
    let query = TaskQuery {
        page: context_core::PageSort {
            limit: Some(10),
            offset: Some(0),
            sort_by: Some("updated_at".to_string()),
            sort_order: Some(context_core::SortOrder::Desc),
        },
        list_id: Some("sort0001".to_string()),
        parent_id: None,
        status: None,
        tags: None,
        task_type: Some("task".to_string()), // Parent tasks only
        after_cursor: None,
        before_cursor: None,
    };

    let result = tasks.list(Some(&query)).await.expect("List should succeed");

    assert_eq!(result.total, 2, "Should have 2 parent tasks");
    assert_eq!(result.items.len(), 2, "Should return 2 parent tasks");

    // Assert order: parent1 should come FIRST because subtask activity is more recent
    assert_eq!(
        result.items[0].id, parent1.id,
        "Parent 1 should be first (has most recent subtask activity at 12:00)"
    );
    assert_eq!(
        result.items[1].id, parent2.id,
        "Parent 2 should be second (last activity at 11:00)"
    );
}

// =============================================================================
// FTS5 Search Tests
// =============================================================================

#[tokio::test(flavor = "multi_thread")]
async fn fts5_search_finds_task_by_title() {
    let db = setup_db().await;
    let repo = db.tasks();

    // Create task list
    let list = make_task_list("list0001", "Test List");
    db.task_lists().create(&list).await.unwrap();

    // Create tasks
    repo.create(&Task {
        id: "task0001".to_string(),
        list_id: list.id.clone(),
        parent_id: None,
        title: "Implement Rust Backend API".to_string(),
        description: Some("Build REST endpoints".to_string()),
        tags: vec![],
        external_refs: vec![],
        status: TaskStatus::Todo,
        priority: Some(1),
        created_at: Some("2025-01-01 00:00:00".to_string()),
        updated_at: Some("2025-01-01 00:00:00".to_string()),
        deleted_at: None,
    })
    .await
    .unwrap();

    repo.create(&Task {
        id: "task0002".to_string(),
        list_id: list.id.clone(),
        parent_id: None,
        title: "Python Data Pipeline".to_string(),
        description: Some("ETL processing".to_string()),
        tags: vec![],
        external_refs: vec![],
        status: TaskStatus::Todo,
        priority: Some(1),
        created_at: Some("2025-01-01 00:00:01".to_string()),
        updated_at: Some("2025-01-01 00:00:01".to_string()),
        deleted_at: None,
    })
    .await
    .unwrap();

    // Search by title
    let result = repo
        .search("rust", Some(&TaskQuery::default()))
        .await
        .expect("Search should succeed");

    assert_eq!(result.items.len(), 1);
    assert_eq!(result.items[0].title, "Implement Rust Backend API");
}

#[tokio::test(flavor = "multi_thread")]
async fn fts5_search_finds_task_by_description() {
    let db = setup_db().await;
    let repo = db.tasks();

    let list = make_task_list("list0001", "Test List");
    db.task_lists().create(&list).await.unwrap();

    repo.create(&Task {
        id: "task0001".to_string(),
        list_id: list.id.clone(),
        parent_id: None,
        title: "Feature Alpha".to_string(),
        description: Some("Machine learning research implementation".to_string()),
        tags: vec![],
        external_refs: vec![],
        status: TaskStatus::Todo,
        priority: Some(1),
        created_at: Some("2025-01-01 00:00:00".to_string()),
        updated_at: Some("2025-01-01 00:00:00".to_string()),
        deleted_at: None,
    })
    .await
    .unwrap();

    repo.create(&Task {
        id: "task0002".to_string(),
        list_id: list.id.clone(),
        parent_id: None,
        title: "Feature Beta".to_string(),
        description: Some("Frontend web components".to_string()),
        tags: vec![],
        external_refs: vec![],
        status: TaskStatus::Todo,
        priority: Some(1),
        created_at: Some("2025-01-01 00:00:01".to_string()),
        updated_at: Some("2025-01-01 00:00:01".to_string()),
        deleted_at: None,
    })
    .await
    .unwrap();

    // Search by description
    let result = repo
        .search("machine learning", Some(&TaskQuery::default()))
        .await
        .expect("Search should succeed");

    assert_eq!(result.items.len(), 1);
    assert_eq!(result.items[0].title, "Feature Alpha");
}

#[tokio::test(flavor = "multi_thread")]
async fn fts5_search_finds_task_by_tags() {
    let db = setup_db().await;
    let repo = db.tasks();

    let list = make_task_list("list0001", "Test List");
    db.task_lists().create(&list).await.unwrap();

    repo.create(&Task {
        id: "task0001".to_string(),
        list_id: list.id.clone(),
        parent_id: None,
        title: "Frontend Task".to_string(),
        description: None,
        tags: vec!["react".to_string(), "typescript".to_string()],
        external_refs: vec![],
        status: TaskStatus::Todo,
        priority: Some(1),
        created_at: Some("2025-01-01 00:00:00".to_string()),
        updated_at: Some("2025-01-01 00:00:00".to_string()),
        deleted_at: None,
    })
    .await
    .unwrap();

    repo.create(&Task {
        id: "task0002".to_string(),
        list_id: list.id.clone(),
        parent_id: None,
        title: "Backend Task".to_string(),
        description: None,
        tags: vec!["rust".to_string(), "api".to_string()],
        external_refs: vec![],
        status: TaskStatus::Todo,
        priority: Some(1),
        created_at: Some("2025-01-01 00:00:01".to_string()),
        updated_at: Some("2025-01-01 00:00:01".to_string()),
        deleted_at: None,
    })
    .await
    .unwrap();

    // Search by tag
    let result = repo
        .search("typescript", Some(&TaskQuery::default()))
        .await
        .expect("Search should succeed");

    assert_eq!(result.items.len(), 1);
    assert_eq!(result.items[0].title, "Frontend Task");
}

#[tokio::test(flavor = "multi_thread")]
async fn fts5_search_finds_task_by_external_refs() {
    let db = setup_db().await;
    let repo = db.tasks();

    let list = make_task_list("list0001", "Test List");
    db.task_lists().create(&list).await.unwrap();

    repo.create(&Task {
        id: "task0001".to_string(),
        list_id: list.id.clone(),
        parent_id: None,
        title: "Fix GitHub Issue".to_string(),
        description: None,
        tags: vec![],
        external_refs: vec!["owner/repo#123".to_string(), "owner/repo#456".to_string()],
        status: TaskStatus::Todo,
        priority: Some(1),
        created_at: Some("2025-01-01 00:00:00".to_string()),
        updated_at: Some("2025-01-01 00:00:00".to_string()),
        deleted_at: None,
    })
    .await
    .unwrap();

    repo.create(&Task {
        id: "task0002".to_string(),
        list_id: list.id.clone(),
        parent_id: None,
        title: "Resolve Jira Ticket".to_string(),
        description: None,
        tags: vec![],
        external_refs: vec!["PROJ-789".to_string()],
        status: TaskStatus::Todo,
        priority: Some(1),
        created_at: Some("2025-01-01 00:00:01".to_string()),
        updated_at: Some("2025-01-01 00:00:01".to_string()),
        deleted_at: None,
    })
    .await
    .unwrap();

    // Search by external ref
    let result = repo
        .search("owner/repo#123", Some(&TaskQuery::default()))
        .await
        .expect("Search should succeed");

    assert_eq!(result.items.len(), 1);
    assert_eq!(result.items[0].title, "Fix GitHub Issue");
}

#[tokio::test(flavor = "multi_thread")]
async fn fts5_search_boolean_operators() {
    let db = setup_db().await;
    let repo = db.tasks();

    let list = make_task_list("list0001", "Test List");
    db.task_lists().create(&list).await.unwrap();

    repo.create(&Task {
        id: "task0001".to_string(),
        list_id: list.id.clone(),
        parent_id: None,
        title: "Rust Web API".to_string(),
        description: Some("Backend service implementation".to_string()),
        tags: vec![],
        external_refs: vec![],
        status: TaskStatus::Todo,
        priority: Some(1),
        created_at: Some("2025-01-01 00:00:00".to_string()),
        updated_at: Some("2025-01-01 00:00:00".to_string()),
        deleted_at: None,
    })
    .await
    .unwrap();

    repo.create(&Task {
        id: "task0002".to_string(),
        list_id: list.id.clone(),
        parent_id: None,
        title: "Rust CLI Tool".to_string(),
        description: Some("Command line utility".to_string()),
        tags: vec![],
        external_refs: vec![],
        status: TaskStatus::Todo,
        priority: Some(1),
        created_at: Some("2025-01-01 00:00:01".to_string()),
        updated_at: Some("2025-01-01 00:00:01".to_string()),
        deleted_at: None,
    })
    .await
    .unwrap();

    repo.create(&Task {
        id: "task0003".to_string(),
        list_id: list.id.clone(),
        parent_id: None,
        title: "Python API".to_string(),
        description: Some("Backend service implementation".to_string()),
        tags: vec![],
        external_refs: vec![],
        status: TaskStatus::Todo,
        priority: Some(1),
        created_at: Some("2025-01-01 00:00:02".to_string()),
        updated_at: Some("2025-01-01 00:00:02".to_string()),
        deleted_at: None,
    })
    .await
    .unwrap();

    // Search with AND operator
    let result = repo
        .search("rust AND backend", Some(&TaskQuery::default()))
        .await
        .expect("Search should succeed");

    assert_eq!(result.items.len(), 1);
    assert_eq!(result.items[0].title, "Rust Web API");
}

#[tokio::test(flavor = "multi_thread")]
async fn fts5_search_phrase_query() {
    let db = setup_db().await;
    let repo = db.tasks();

    let list = make_task_list("list0001", "Test List");
    db.task_lists().create(&list).await.unwrap();

    repo.create(&Task {
        id: "task0001".to_string(),
        list_id: list.id.clone(),
        parent_id: None,
        title: "Backend Service".to_string(),
        description: Some("RESTful API implementation".to_string()),
        tags: vec![],
        external_refs: vec![],
        status: TaskStatus::Todo,
        priority: Some(1),
        created_at: Some("2025-01-01 00:00:00".to_string()),
        updated_at: Some("2025-01-01 00:00:00".to_string()),
        deleted_at: None,
    })
    .await
    .unwrap();

    repo.create(&Task {
        id: "task0002".to_string(),
        list_id: list.id.clone(),
        parent_id: None,
        title: "API Documentation".to_string(),
        description: Some("Implementation guide for API".to_string()),
        tags: vec![],
        external_refs: vec![],
        status: TaskStatus::Todo,
        priority: Some(1),
        created_at: Some("2025-01-01 00:00:01".to_string()),
        updated_at: Some("2025-01-01 00:00:01".to_string()),
        deleted_at: None,
    })
    .await
    .unwrap();

    // Search with exact phrase
    let result = repo
        .search("\"API implementation\"", Some(&TaskQuery::default()))
        .await
        .expect("Search should succeed");

    assert_eq!(result.items.len(), 1);
    assert_eq!(result.items[0].title, "Backend Service");
}

#[tokio::test(flavor = "multi_thread")]
async fn fts5_search_combines_with_status_filter() {
    let db = setup_db().await;
    let repo = db.tasks();

    let list = make_task_list("list0001", "Test List");
    db.task_lists().create(&list).await.unwrap();

    // Create tasks with different statuses
    repo.create(&Task {
        id: "task0001".to_string(),
        list_id: list.id.clone(),
        parent_id: None,
        title: "Rust Feature".to_string(),
        description: Some("Active work".to_string()),
        tags: vec![],
        external_refs: vec![],
        status: TaskStatus::InProgress,
        priority: Some(1),
        created_at: Some("2025-01-01 00:00:00".to_string()),
        updated_at: Some("2025-01-01 00:00:00".to_string()),
        deleted_at: None,
    })
    .await
    .unwrap();

    repo.create(&Task {
        id: "task0002".to_string(),
        list_id: list.id.clone(),
        parent_id: None,
        title: "Rust Documentation".to_string(),
        description: Some("Completed work".to_string()),
        tags: vec![],
        external_refs: vec![],
        status: TaskStatus::Done,
        priority: Some(1),
        created_at: Some("2025-01-01 00:00:01".to_string()),
        updated_at: Some("2025-01-01 00:00:01".to_string()),
        deleted_at: None,
    })
    .await
    .unwrap();

    // Search with status filter
    let query = TaskQuery {
        status: Some("in_progress".to_string()),
        ..Default::default()
    };
    let result = repo
        .search("rust", Some(&query))
        .await
        .expect("Search should succeed");

    assert_eq!(result.items.len(), 1);
    assert_eq!(result.items[0].title, "Rust Feature");
}

#[tokio::test(flavor = "multi_thread")]
async fn fts5_search_handles_special_characters() {
    let db = setup_db().await;
    let repo = db.tasks();

    let list = make_task_list("list0001", "Test List");
    db.task_lists().create(&list).await.unwrap();

    repo.create(&Task {
        id: "task0001".to_string(),
        list_id: list.id.clone(),
        parent_id: None,
        title: "Test Task".to_string(),
        description: Some("Test data".to_string()),
        tags: vec![],
        external_refs: vec![],
        status: TaskStatus::Todo,
        priority: Some(1),
        created_at: Some("2025-01-01 00:00:00".to_string()),
        updated_at: Some("2025-01-01 00:00:00".to_string()),
        deleted_at: None,
    })
    .await
    .unwrap();

    // Should sanitize special chars and return results
    let result = repo
        .search("test@#$%", Some(&TaskQuery::default()))
        .await
        .expect("Search should succeed with sanitization");

    // Should match "test" after sanitization
    assert_eq!(result.items.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn create_task_rejects_grandparent_nesting() {
    let db = setup_db().await;
    db.task_lists()
        .create(&make_task_list("grdlist5", "Guardrail List 5"))
        .await
        .unwrap();

    // Level 0: top-level task
    let parent = make_task("grdpar04", "grdlist5", "Parent");
    db.tasks().create(&parent).await.unwrap();

    // Level 1: subtask (ok)
    let mut subtask = make_task("grdsub04", "grdlist5", "Subtask");
    subtask.parent_id = Some("grdpar04".to_string());
    db.tasks().create(&subtask).await.unwrap();

    // Level 2: sub-subtask (must be rejected)
    let mut subsubtask = make_task("grdss001", "grdlist5", "Sub-subtask");
    subsubtask.parent_id = Some("grdsub04".to_string());
    let result = db.tasks().create(&subsubtask).await;
    assert!(result.is_err(), "Sub-subtasks must be rejected");
    let err = result.unwrap_err().to_string();
    assert!(
        err.contains("level") || err.contains("subtask") || err.contains("Nesting"),
        "Error should mention depth limit: {err}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn update_task_rejects_grandparent_nesting() {
    let db = setup_db().await;
    db.task_lists()
        .create(&make_task_list("grdlist6", "Guardrail List 6"))
        .await
        .unwrap();

    let parent = make_task("grdpar05", "grdlist6", "Parent");
    db.tasks().create(&parent).await.unwrap();

    let mut subtask = make_task("grdsub05", "grdlist6", "Subtask");
    subtask.parent_id = Some("grdpar05".to_string());
    db.tasks().create(&subtask).await.unwrap();

    // A separate top-level task we'll try to re-parent under the subtask
    let mut reparented = make_task("grdflat1", "grdlist6", "Flat Task");
    db.tasks().create(&reparented).await.unwrap();

    reparented.parent_id = Some("grdsub05".to_string());
    let result = db.tasks().update(&reparented).await;
    assert!(
        result.is_err(),
        "Re-parenting under a subtask must be rejected"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn get_soft_deleted_returns_not_found() {
    let db = setup_db().await;
    db.task_lists()
        .create(&make_task_list("listdel3", "Delete List"))
        .await
        .unwrap();
    let tasks = db.tasks();

    tasks
        .create(&make_task("taskdel1", "listdel3", "Deleted Task"))
        .await
        .unwrap();
    tasks.delete("taskdel1").await.unwrap();

    let result = tasks.get("taskdel1").await;
    assert!(
        matches!(result, Err(context_core::DbError::NotFound { .. })),
        "get on a soft-deleted task should return NotFound, got: {:?}",
        result
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn list_excludes_soft_deleted() {
    let db = setup_db().await;
    db.task_lists()
        .create(&make_task_list("listdel4", "Delete List"))
        .await
        .unwrap();
    let tasks = db.tasks();

    tasks
        .create(&make_task("tasklive", "listdel4", "Live Task"))
        .await
        .unwrap();
    tasks
        .create(&make_task("taskdead", "listdel4", "Dead Task"))
        .await
        .unwrap();
    tasks.delete("taskdead").await.unwrap();

    let result = tasks.list(None).await.expect("List should succeed");
    assert_eq!(result.items.len(), 1, "list should exclude tombstones");
    assert_eq!(result.items[0].id, "tasklive");
    assert_eq!(result.total, 1, "list total should exclude tombstones");
    assert_eq!(
        tasks.count().await.expect("Count should succeed"),
        1,
        "count should exclude tombstones"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn count_deleted_counts_tombstones_only() {
    let db = setup_db().await;
    db.task_lists()
        .create(&make_task_list("listcnt1", "Count List"))
        .await
        .expect("Create should succeed");
    let tasks = db.tasks();

    tasks
        .create(&make_task("cntlive1", "listcnt1", "Live Task"))
        .await
        .expect("Create should succeed");
    tasks
        .create(&make_task("cntdead1", "listcnt1", "Dead Task"))
        .await
        .expect("Create should succeed");

    assert_eq!(
        tasks
            .count_deleted()
            .await
            .expect("Count deleted should succeed"),
        0,
        "count_deleted should be zero without tombstones"
    );

    tasks
        .delete("cntdead1")
        .await
        .expect("Delete should succeed");

    assert_eq!(
        tasks
            .count_deleted()
            .await
            .expect("Count deleted should succeed"),
        1,
        "count_deleted should count the tombstone"
    );
    assert_eq!(
        tasks.count().await.expect("Count should succeed"),
        1,
        "count should exclude the tombstone"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn fts5_search_excludes_soft_deleted() {
    let db = setup_db().await;
    db.task_lists()
        .create(&make_task_list("listfts1", "FTS List"))
        .await
        .unwrap();
    let tasks = db.tasks();

    tasks
        .create(&make_task("taskfts1", "listfts1", "Zebra Unique Task"))
        .await
        .unwrap();

    let found = tasks
        .search("Zebra", None)
        .await
        .expect("Search should succeed");
    assert_eq!(found.items.len(), 1, "live task should be searchable");

    tasks.delete("taskfts1").await.unwrap();

    let found = tasks
        .search("Zebra", None)
        .await
        .expect("Search should succeed");
    assert_eq!(
        found.items.len(),
        0,
        "FTS search must exclude soft-deleted tasks"
    );

    let fts_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM task_fts WHERE task_fts MATCH 'Zebra'")
            .fetch_one(db.pool())
            .await
            .expect("FTS query should succeed");
    assert_eq!(
        fts_count, 0,
        "soft-delete must remove the task from the FTS index"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn parent_last_activity_ignores_soft_deleted_subtasks() {
    let db = setup_db().await;
    db.task_lists()
        .create(&make_task_list("listact1", "Activity List"))
        .await
        .unwrap();
    let tasks = db.tasks();

    let mut parent_a = make_task("paract01", "listact1", "Parent A");
    parent_a.updated_at = Some("2025-01-01 00:00:00".to_string());
    tasks.create(&parent_a).await.unwrap();

    let mut parent_b = make_task("paract02", "listact1", "Parent B");
    parent_b.updated_at = Some("2025-01-02 00:00:00".to_string());
    tasks.create(&parent_b).await.unwrap();

    // Live subtask of A, updated later than both parents.
    let mut child_a = make_task("chiact01", "listact1", "Child A");
    child_a.parent_id = Some("paract01".to_string());
    child_a.updated_at = Some("2025-06-01 00:00:00".to_string());
    tasks.create(&child_a).await.unwrap();

    // Subtask of B, updated even later, then soft-deleted.
    let mut child_b = make_task("chibct01", "listact1", "Child B");
    child_b.parent_id = Some("paract02".to_string());
    child_b.updated_at = Some("2025-07-01 00:00:00".to_string());
    tasks.create(&child_b).await.unwrap();
    tasks.delete("chibct01").await.unwrap();

    let query = TaskQuery {
        task_type: Some("task".to_string()),
        page: PageSort {
            sort_by: Some("updated_at".to_string()),
            sort_order: Some(SortOrder::Desc),
            ..Default::default()
        },
        ..Default::default()
    };
    let result = tasks.list(Some(&query)).await.expect("List should succeed");
    let ids: Vec<&str> = result.items.iter().map(|task| task.id.as_str()).collect();
    assert_eq!(
        ids,
        vec!["paract01", "paract02"],
        "soft-deleted subtask activity must not affect parent ordering"
    );
}

// =============================================================================
// Tombstone purge tests
// =============================================================================

#[tokio::test(flavor = "multi_thread")]
async fn test_purge_deleted_removes_old_tombstones() {
    let db = setup_db().await;
    db.task_lists()
        .create(&make_task_list("listprg1", "Purge List"))
        .await
        .unwrap();

    let tasks = db.tasks();
    tasks
        .create(&make_task("tskprg01", "listprg1", "Old Tombstone"))
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO task_transition_log (id, task_id, status, transitioned_at) VALUES (?, ?, ?, ?)",
    )
    .bind("prglg001")
    .bind("tskprg01")
    .bind("in_progress")
    .bind("2025-01-01 00:00:00")
    .execute(db.pool())
    .await
    .unwrap();

    tasks.delete("tskprg01").await.unwrap();
    sqlx::query("UPDATE task SET deleted_at = '2020-01-01 00:00:00' WHERE id = ?")
        .bind("tskprg01")
        .execute(db.pool())
        .await
        .unwrap();

    tasks
        .purge_deleted("2021-01-01 00:00:00")
        .await
        .expect("purge should succeed");

    assert_eq!(
        count_rows(db.pool(), "task", "id = ?", "tskprg01").await,
        0,
        "an old task tombstone must be hard-deleted"
    );
    assert_eq!(
        count_rows(db.pool(), "task_transition_log", "task_id = ?", "tskprg01").await,
        0,
        "transition logs of purged tasks must be hard-deleted"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn test_purge_deleted_preserves_recent_tombstones() {
    let db = setup_db().await;
    db.task_lists()
        .create(&make_task_list("listprg2", "Purge List"))
        .await
        .unwrap();

    let tasks = db.tasks();
    tasks
        .create(&make_task("tskprg02", "listprg2", "Recent Tombstone"))
        .await
        .unwrap();
    tasks.delete("tskprg02").await.unwrap();

    tasks
        .purge_deleted("2021-01-01 00:00:00")
        .await
        .expect("purge should succeed");

    assert_eq!(
        count_rows(db.pool(), "task", "id = ?", "tskprg02").await,
        1,
        "a tombstone inside the retention period must be kept"
    );
}

// =============================================================================
// Metadata-only listing tests
// =============================================================================

async fn setup_metadata_list(db: &SqliteDatabase, list_id: &str) {
    db.task_lists()
        .create(&make_task_list(list_id, "Metadata List"))
        .await
        .expect("Create task list should succeed");
}

#[tokio::test(flavor = "multi_thread")]
async fn list_metadata_only_omits_description() {
    let db = setup_db().await;
    let list_id = generate_entity_id();
    setup_metadata_list(&db, &list_id).await;

    let tasks = db.tasks();
    let mut task = make_task(&generate_entity_id(), &list_id, "Task with description");
    task.description = Some("A description that metadata-only lists omit".to_string());
    task.tags = vec!["rust".to_string()];
    task.external_refs = vec!["owner/repo#1".to_string()];
    tasks
        .create(&task)
        .await
        .expect("Create task should succeed");

    let query = TaskQuery {
        list_id: Some(list_id.clone()),
        ..Default::default()
    };

    let full = tasks.list(Some(&query)).await.expect("list should succeed");
    assert_eq!(full.items.len(), 1);
    assert_eq!(
        full.items[0].description.as_deref(),
        Some("A description that metadata-only lists omit")
    );

    let metadata = tasks
        .list_metadata_only(Some(&query))
        .await
        .expect("list_metadata_only should succeed");

    assert_eq!(metadata.items.len(), 1);
    assert_eq!(metadata.total, 1);
    assert_eq!(
        metadata.items[0].description, None,
        "list_metadata_only must return description = None"
    );
    assert_eq!(metadata.items[0].id, task.id);
    assert_eq!(metadata.items[0].title, "Task with description");
    assert_eq!(metadata.items[0].tags, vec!["rust".to_string()]);
    assert_eq!(
        metadata.items[0].external_refs,
        vec!["owner/repo#1".to_string()]
    );
    assert_eq!(metadata.items[0].deleted_at, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn list_metadata_only_matches_list_with_filters() {
    let db = setup_db().await;
    let list_id = generate_entity_id();
    setup_metadata_list(&db, &list_id).await;

    let tasks = db.tasks();

    let mut alpha = make_task(&generate_entity_id(), &list_id, "Alpha");
    alpha.status = TaskStatus::Todo;
    alpha.tags = vec!["rust".to_string()];
    alpha.description = Some("alpha description".to_string());
    let alpha = tasks.create(&alpha).await.expect("Create alpha");

    let mut beta = make_task(&generate_entity_id(), &list_id, "Beta");
    beta.status = TaskStatus::Todo;
    beta.tags = vec!["rust".to_string(), "frontend".to_string()];
    beta.description = Some("beta description".to_string());
    tasks.create(&beta).await.expect("Create beta");

    let mut gamma = make_task(&generate_entity_id(), &list_id, "Gamma");
    gamma.status = TaskStatus::Done;
    gamma.tags = vec!["frontend".to_string()];
    gamma.description = None;
    tasks.create(&gamma).await.expect("Create gamma");

    let mut sub = make_task(&generate_entity_id(), &list_id, "Alpha subtask");
    sub.parent_id = Some(alpha.id.clone());
    sub.status = TaskStatus::Todo;
    sub.tags = vec!["rust".to_string()];
    sub.description = Some("subtask description".to_string());
    tasks.create(&sub).await.expect("Create subtask");

    let queries = [
        (
            "list_id",
            TaskQuery {
                list_id: Some(list_id.clone()),
                ..Default::default()
            },
        ),
        (
            "status",
            TaskQuery {
                list_id: Some(list_id.clone()),
                status: Some("todo".to_string()),
                ..Default::default()
            },
        ),
        (
            "multi-status",
            TaskQuery {
                list_id: Some(list_id.clone()),
                status: Some("todo,done".to_string()),
                ..Default::default()
            },
        ),
        (
            "tags",
            TaskQuery {
                list_id: Some(list_id.clone()),
                tags: Some(vec!["rust".to_string()]),
                ..Default::default()
            },
        ),
        (
            "parent_id",
            TaskQuery {
                list_id: Some(list_id.clone()),
                parent_id: Some(alpha.id.clone()),
                ..Default::default()
            },
        ),
        (
            "task_type task",
            TaskQuery {
                list_id: Some(list_id.clone()),
                task_type: Some("task".to_string()),
                ..Default::default()
            },
        ),
        (
            "task_type subtask",
            TaskQuery {
                list_id: Some(list_id.clone()),
                task_type: Some("subtask".to_string()),
                ..Default::default()
            },
        ),
        (
            "tags and status",
            TaskQuery {
                list_id: Some(list_id.clone()),
                status: Some("todo".to_string()),
                tags: Some(vec!["rust".to_string()]),
                ..Default::default()
            },
        ),
    ];

    for (label, query) in &queries {
        let full = tasks
            .list(Some(query))
            .await
            .unwrap_or_else(|e| panic!("list with {label} filters failed: {e}"));
        let metadata = tasks
            .list_metadata_only(Some(query))
            .await
            .unwrap_or_else(|e| panic!("list_metadata_only with {label} filters failed: {e}"));

        let mut full_ids: Vec<String> = full.items.iter().map(|t| t.id.clone()).collect();
        let mut metadata_ids: Vec<String> = metadata.items.iter().map(|t| t.id.clone()).collect();
        full_ids.sort();
        metadata_ids.sort();

        assert_eq!(
            metadata.total, full.total,
            "total mismatch for {label} filters"
        );
        assert_eq!(
            metadata.items.len(),
            full.items.len(),
            "item count mismatch for {label} filters"
        );
        assert_eq!(
            metadata_ids, full_ids,
            "id set mismatch for {label} filters"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn list_metadata_only_orders_by_activity_like_list() {
    let db = setup_db().await;
    let list_id = generate_entity_id();
    setup_metadata_list(&db, &list_id).await;

    let tasks = db.tasks();

    let mut parent1 = make_task(&generate_entity_id(), &list_id, "Parent 1");
    parent1.created_at = Some("2026-01-01 10:00:00".to_string());
    parent1.updated_at = Some("2026-01-01 10:00:00".to_string());
    let parent1 = tasks.create(&parent1).await.expect("Create parent1");

    let mut parent2 = make_task(&generate_entity_id(), &list_id, "Parent 2");
    parent2.created_at = Some("2026-01-01 11:00:00".to_string());
    parent2.updated_at = Some("2026-01-01 11:00:00".to_string());
    let parent2 = tasks.create(&parent2).await.expect("Create parent2");

    let mut subtask = make_task(&generate_entity_id(), &list_id, "Subtask of Parent 1");
    subtask.parent_id = Some(parent1.id.clone());
    subtask.created_at = Some("2026-01-01 12:00:00".to_string());
    subtask.updated_at = Some("2026-01-01 12:00:00".to_string());
    tasks.create(&subtask).await.expect("Create subtask");

    let query = TaskQuery {
        page: PageSort {
            limit: Some(10),
            offset: Some(0),
            sort_by: Some("updated_at".to_string()),
            sort_order: Some(SortOrder::Desc),
        },
        list_id: Some(list_id.clone()),
        task_type: Some("task".to_string()),
        ..Default::default()
    };

    let full = tasks.list(Some(&query)).await.expect("list should succeed");
    let metadata = tasks
        .list_metadata_only(Some(&query))
        .await
        .expect("list_metadata_only should succeed");

    let full_ids: Vec<String> = full.items.iter().map(|t| t.id.clone()).collect();
    let metadata_ids: Vec<String> = metadata.items.iter().map(|t| t.id.clone()).collect();

    assert_eq!(metadata_ids, full_ids, "ordering must match list");
    assert_eq!(
        metadata_ids,
        vec![parent1.id.clone(), parent2.id.clone()],
        "most recent subtask activity first"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn list_metadata_only_excludes_soft_deleted_tasks() {
    let db = setup_db().await;
    let list_id = generate_entity_id();
    setup_metadata_list(&db, &list_id).await;

    let tasks = db.tasks();
    let live = tasks
        .create(&make_task(&generate_entity_id(), &list_id, "Live task"))
        .await
        .expect("Create live task");
    let deleted = tasks
        .create(&make_task(&generate_entity_id(), &list_id, "Deleted task"))
        .await
        .expect("Create deleted task");
    tasks
        .delete(&deleted.id)
        .await
        .expect("Delete should succeed");

    let result = tasks
        .list_metadata_only(None)
        .await
        .expect("list_metadata_only should succeed");

    assert_eq!(result.total, 1, "soft-deleted tasks must not be counted");
    assert_eq!(result.items.len(), 1);
    assert_eq!(result.items[0].id, live.id);
    assert_eq!(result.items[0].description, None);
}

// =============================================================================
// Cursor (keyset) pagination
// =============================================================================

fn cursor_query(list_id: &str, sort_by: &str, order: SortOrder) -> TaskQuery {
    TaskQuery {
        page: PageSort {
            limit: None,
            offset: None,
            sort_by: Some(sort_by.to_string()),
            sort_order: Some(order),
        },
        list_id: Some(list_id.to_string()),
        ..Default::default()
    }
}

fn task_ids(items: &[Task]) -> Vec<&str> {
    items.iter().map(|task| task.id.as_str()).collect()
}

fn assert_validation<T: std::fmt::Debug>(result: Result<T, DbError>, label: &str) {
    match result {
        Err(DbError::Validation { .. }) => {}
        other => panic!("{label}: expected DbError::Validation, got {other:?}"),
    }
}

fn decode_cursor_text(cursor: &str) -> String {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(cursor)
        .expect("Cursor should be url-safe base64 without padding");
    String::from_utf8(bytes).expect("Cursor payload should be UTF-8")
}

fn decode_cursor_json(cursor: &str) -> serde_json::Value {
    serde_json::from_str(&decode_cursor_text(cursor)).expect("Cursor payload should be JSON")
}

async fn setup_cursor_list(db: &SqliteDatabase, list_id: &str) {
    db.task_lists()
        .create(&make_task_list(list_id, "Cursor List"))
        .await
        .expect("Create task list should succeed");
}

/// Four tasks whose activity rises with their id: act00001 at 10:00 through
/// act00004 at 13:00.
async fn setup_activity_tasks(db: &SqliteDatabase, list_id: &str) {
    for (index, id) in ["act00001", "act00002", "act00003", "act00004"]
        .iter()
        .enumerate()
    {
        let mut task = make_task(id, list_id, &format!("Task {index}"));
        task.updated_at = Some(format!("2026-01-01 1{index}:00:00"));
        db.tasks()
            .create(&task)
            .await
            .expect("Create task should succeed");
    }
}

async fn setup_priority_tasks(
    db: &SqliteDatabase,
    list_id: &str,
    priorities: &[(&str, Option<i32>)],
) {
    for (id, priority) in priorities {
        let mut task = make_task(id, list_id, &format!("Task {id}"));
        task.priority = *priority;
        db.tasks()
            .create(&task)
            .await
            .expect("Create task should succeed");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn cursor_after_activity_returns_rows_after_anchor() {
    let db = setup_db().await;
    let list_id = "curls001";
    setup_cursor_list(&db, list_id).await;
    setup_activity_tasks(&db, list_id).await;

    let tasks = db.tasks();
    let mut query = cursor_query(list_id, "updated_at", SortOrder::Desc);
    query.page.limit = Some(2);

    let first = tasks
        .list(Some(&query))
        .await
        .expect("First page should succeed");
    assert_eq!(task_ids(&first.items), vec!["act00004", "act00003"]);
    let anchor = first.cursor.expect("A cursor read returns a cursor");

    query.after_cursor = Some(anchor);
    let second = tasks
        .list(Some(&query))
        .await
        .expect("After-cursor page should succeed");
    assert_eq!(task_ids(&second.items), vec!["act00002", "act00001"]);

    query.after_cursor = second.cursor;
    let third = tasks
        .list(Some(&query))
        .await
        .expect("Final page should succeed");
    assert!(third.items.is_empty(), "Past the end no rows are left");
    assert_eq!(third.cursor, None, "An empty read has no cursor");
}

#[tokio::test(flavor = "multi_thread")]
async fn cursor_before_activity_returns_rows_through_anchor() {
    let db = setup_db().await;
    let list_id = "curls002";
    setup_cursor_list(&db, list_id).await;
    setup_activity_tasks(&db, list_id).await;

    let tasks = db.tasks();
    let mut query = cursor_query(list_id, "updated_at", SortOrder::Desc);
    query.page.limit = Some(2);

    let first = tasks
        .list(Some(&query))
        .await
        .expect("First page should succeed");
    assert_eq!(task_ids(&first.items), vec!["act00004", "act00003"]);
    let anchor = first.cursor.expect("A cursor read returns a cursor");

    query.page.limit = Some(1);
    query.before_cursor = Some(anchor.clone());
    let range = tasks
        .list(Some(&query))
        .await
        .expect("Range read should succeed");

    assert_eq!(task_ids(&range.items), vec!["act00004", "act00003"]);
    assert_eq!(range.limit, None, "A range read ignores limit");
    assert_eq!(range.offset, 0, "A range read ignores offset");
    assert_eq!(
        range.cursor,
        Some(anchor),
        "The anchor row is still in range, so it is the response cursor"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cursor_activity_ties_follow_the_id_tiebreaker() {
    let db = setup_db().await;
    let list_id = "curltie1";
    setup_cursor_list(&db, list_id).await;

    let tasks = db.tasks();
    for (id, timestamp) in [
        ("tie00001", "2026-01-01 10:00:00"),
        ("tie00002", "2026-01-01 12:00:00"),
        ("tie00003", "2026-01-01 12:00:00"),
        ("tie00004", "2026-01-01 11:00:00"),
    ] {
        let mut task = make_task(id, list_id, "Tied task");
        task.updated_at = Some(timestamp.to_string());
        tasks
            .create(&task)
            .await
            .expect("Create task should succeed");
    }

    // Order is updated_at DESC, then id ASC: tie00002, tie00003, tie00004, tie00001.
    let mut query = cursor_query(list_id, "updated_at", SortOrder::Desc);
    query.page.limit = Some(1);

    let first = tasks
        .list(Some(&query))
        .await
        .expect("First page should succeed");
    assert_eq!(
        task_ids(&first.items),
        vec!["tie00002"],
        "The smaller id wins the timestamp tie"
    );
    let smaller_tie = first.cursor.expect("A cursor read returns a cursor");

    query.after_cursor = Some(smaller_tie);
    query.page.limit = Some(10);
    let after = tasks
        .list(Some(&query))
        .await
        .expect("After-cursor page should succeed");
    assert_eq!(
        task_ids(&after.items),
        vec!["tie00003", "tie00004", "tie00001"],
        "The larger id of the anchor's timestamp comes after the anchor"
    );

    let mut query = cursor_query(list_id, "updated_at", SortOrder::Desc);
    query.page.limit = Some(2);
    let two = tasks
        .list(Some(&query))
        .await
        .expect("Two-row page should succeed");
    assert_eq!(task_ids(&two.items), vec!["tie00002", "tie00003"]);
    let larger_tie = two.cursor.expect("A cursor read returns a cursor");

    query.page.limit = Some(1);
    query.before_cursor = Some(larger_tie);
    let range = tasks
        .list(Some(&query))
        .await
        .expect("Range read should succeed");
    assert_eq!(
        task_ids(&range.items),
        vec!["tie00002", "tie00003"],
        "The smaller id of the anchor's timestamp stays inside the range"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cursor_priority_after_skips_rows_at_or_before_anchor() {
    let db = setup_db().await;
    let list_id = "curlpr01";
    setup_cursor_list(&db, list_id).await;
    setup_priority_tasks(
        &db,
        list_id,
        &[
            ("pri00001", Some(1)),
            ("pri00002", Some(2)),
            ("pri00003", Some(2)),
            ("pri00004", Some(3)),
        ],
    )
    .await;

    let tasks = db.tasks();
    let mut query = cursor_query(list_id, "priority", SortOrder::Asc);
    query.page.limit = Some(2);

    let first = tasks
        .list(Some(&query))
        .await
        .expect("First page should succeed");
    assert_eq!(task_ids(&first.items), vec!["pri00001", "pri00002"]);

    query.after_cursor = first.cursor;
    let rest = tasks
        .list(Some(&query))
        .await
        .expect("After-cursor page should succeed");

    assert_eq!(
        task_ids(&rest.items),
        vec!["pri00003", "pri00004"],
        "Same priority continues by id, then higher priorities follow"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cursor_priority_after_null_anchor_starts_at_null_rows() {
    let db = setup_db().await;
    let list_id = "curlpr02";
    setup_cursor_list(&db, list_id).await;
    setup_priority_tasks(
        &db,
        list_id,
        &[
            ("nul00001", None),
            ("nul00002", None),
            ("nul00003", Some(1)),
            ("nul00004", Some(2)),
        ],
    )
    .await;

    let tasks = db.tasks();
    let mut query = cursor_query(list_id, "priority", SortOrder::Asc);
    query.page.limit = Some(1);

    let first = tasks
        .list(Some(&query))
        .await
        .expect("First page should succeed");
    assert_eq!(task_ids(&first.items), vec!["nul00001"]);

    let anchor = first.cursor.expect("A cursor read returns a cursor");
    let payload = decode_cursor_json(&anchor);
    assert_eq!(payload["m"], "p", "Priority cursors carry mode p");
    assert_eq!(
        payload["k"],
        serde_json::Value::Null,
        "A NULL priority encodes as null"
    );

    query.after_cursor = Some(anchor);
    query.page.limit = Some(10);
    let rest = tasks
        .list(Some(&query))
        .await
        .expect("After-cursor page should succeed");

    assert_eq!(
        task_ids(&rest.items),
        vec!["nul00002", "nul00003", "nul00004"],
        "A NULL anchor continues through the NULL rows, then the non-NULL rows"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cursor_priority_before_includes_null_priority_rows() {
    let db = setup_db().await;
    let list_id = "curlpr03";
    setup_cursor_list(&db, list_id).await;
    setup_priority_tasks(
        &db,
        list_id,
        &[
            ("nul00001", None),
            ("nul00002", None),
            ("nul00003", Some(1)),
            ("nul00004", Some(2)),
        ],
    )
    .await;

    let tasks = db.tasks();
    let mut query = cursor_query(list_id, "priority", SortOrder::Asc);
    query.page.limit = Some(3);

    let first = tasks
        .list(Some(&query))
        .await
        .expect("First page should succeed");
    assert_eq!(
        task_ids(&first.items),
        vec!["nul00001", "nul00002", "nul00003"]
    );

    query.page.limit = Some(1);
    query.before_cursor = first.cursor;
    let range = tasks
        .list(Some(&query))
        .await
        .expect("Range read should succeed");

    assert_eq!(
        task_ids(&range.items),
        vec!["nul00001", "nul00002", "nul00003"],
        "A non-NULL anchor includes every NULL row above it"
    );
    assert_eq!(range.limit, None, "A range read ignores limit");
}

#[tokio::test(flavor = "multi_thread")]
async fn cursor_priority_before_null_anchor_stays_in_null_rows() {
    let db = setup_db().await;
    let list_id = "curlpr04";
    setup_cursor_list(&db, list_id).await;
    setup_priority_tasks(
        &db,
        list_id,
        &[
            ("nul00001", None),
            ("nul00002", None),
            ("nul00003", Some(1)),
            ("nul00004", Some(2)),
        ],
    )
    .await;

    let tasks = db.tasks();
    let mut query = cursor_query(list_id, "priority", SortOrder::Asc);
    query.page.limit = Some(2);

    let first = tasks
        .list(Some(&query))
        .await
        .expect("First page should succeed");
    assert_eq!(task_ids(&first.items), vec!["nul00001", "nul00002"]);

    query.before_cursor = first.cursor;
    let range = tasks
        .list(Some(&query))
        .await
        .expect("Range read should succeed");

    assert_eq!(
        task_ids(&range.items),
        vec!["nul00001", "nul00002"],
        "A NULL anchor covers only NULL rows with an id at or below it"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cursor_activity_key_uses_child_updates() {
    let db = setup_db().await;
    let list_id = "curlact1";
    setup_cursor_list(&db, list_id).await;

    let tasks = db.tasks();
    let mut parent1 = make_task("par00001", list_id, "Parent 1");
    parent1.created_at = Some("2026-01-01 10:00:00".to_string());
    parent1.updated_at = Some("2026-01-01 10:00:00".to_string());
    tasks.create(&parent1).await.expect("Create parent 1");

    let mut parent2 = make_task("par00002", list_id, "Parent 2");
    parent2.created_at = Some("2026-01-01 11:00:00".to_string());
    parent2.updated_at = Some("2026-01-01 11:00:00".to_string());
    tasks.create(&parent2).await.expect("Create parent 2");

    let mut child = make_task("chi00001", list_id, "Child of parent 1");
    child.parent_id = Some("par00001".to_string());
    child.created_at = Some("2026-01-01 12:00:00".to_string());
    child.updated_at = Some("2026-01-01 12:00:00".to_string());
    tasks.create(&child).await.expect("Create child");

    let mut query = cursor_query(list_id, "updated_at", SortOrder::Desc);
    query.task_type = Some("task".to_string());
    query.page.limit = Some(1);

    let first = tasks
        .list(Some(&query))
        .await
        .expect("First page should succeed");
    assert_eq!(task_ids(&first.items), vec!["par00001"]);

    let anchor = first.cursor.expect("A cursor read returns a cursor");
    let payload = decode_cursor_json(&anchor);
    assert_eq!(
        payload["k"], "2026-01-01 12:00:00",
        "The key is the parent's newest child update"
    );

    query.after_cursor = Some(anchor);
    let rest = tasks
        .list(Some(&query))
        .await
        .expect("After-cursor page should succeed");
    assert_eq!(
        task_ids(&rest.items),
        vec!["par00002"],
        "The WHERE compares against the same activity expression as ORDER BY"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cursor_mode_mismatch_is_rejected() {
    let db = setup_db().await;
    let list_id = "curlmm01";
    setup_cursor_list(&db, list_id).await;
    setup_priority_tasks(
        &db,
        list_id,
        &[("mis00001", Some(1)), ("mis00002", Some(2))],
    )
    .await;

    let tasks = db.tasks();
    let mut priority_query = cursor_query(list_id, "priority", SortOrder::Asc);
    priority_query.page.limit = Some(1);
    let priority_page = tasks
        .list(Some(&priority_query))
        .await
        .expect("Priority page should succeed");
    let priority_cursor = priority_page
        .cursor
        .expect("Priority read returns a cursor");

    let mut activity_query = cursor_query(list_id, "updated_at", SortOrder::Desc);
    activity_query.after_cursor = Some(priority_cursor);
    assert_validation(
        tasks.list(Some(&activity_query)).await,
        "priority cursor on an activity request",
    );

    let mut activity_query = cursor_query(list_id, "updated_at", SortOrder::Desc);
    activity_query.page.limit = Some(1);
    let activity_page = tasks
        .list(Some(&activity_query))
        .await
        .expect("Activity page should succeed");
    let activity_cursor = activity_page
        .cursor
        .expect("Activity read returns a cursor");

    let mut priority_query = cursor_query(list_id, "priority", SortOrder::Asc);
    priority_query.after_cursor = Some(activity_cursor);
    assert_validation(
        tasks.list(Some(&priority_query)).await,
        "activity cursor on a priority request",
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cursor_that_does_not_decode_is_rejected() {
    let db = setup_db().await;
    let list_id = "curlbd01";
    setup_cursor_list(&db, list_id).await;

    let tasks = db.tasks();
    let mut query = cursor_query(list_id, "updated_at", SortOrder::Desc);

    query.after_cursor = Some("not-a-cursor".to_string());
    assert_validation(tasks.list(Some(&query)).await, "garbage cursor");

    let payload = serde_json::json!({"m": "x", "k": serde_json::Value::Null, "id": "aaaaaaaa"});
    let encoded = {
        use base64::Engine;
        base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(serde_json::to_vec(&payload).expect("Payload should serialize"))
    };
    query.after_cursor = Some(encoded);
    assert_validation(tasks.list(Some(&query)).await, "unknown cursor mode");
}

#[tokio::test(flavor = "multi_thread")]
async fn cursor_after_with_offset_is_rejected() {
    let db = setup_db().await;
    let list_id = "curloft1";
    setup_cursor_list(&db, list_id).await;
    setup_activity_tasks(&db, list_id).await;

    let tasks = db.tasks();
    let mut query = cursor_query(list_id, "updated_at", SortOrder::Desc);
    query.page.limit = Some(1);
    let first = tasks
        .list(Some(&query))
        .await
        .expect("First page should succeed");

    query.after_cursor = first.cursor;
    query.page.offset = Some(5);
    assert_validation(
        tasks.list(Some(&query)).await,
        "after_cursor with a non-zero offset",
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cursor_with_tag_filter_is_rejected() {
    let db = setup_db().await;
    let list_id = "curltag1";
    setup_cursor_list(&db, list_id).await;
    setup_activity_tasks(&db, list_id).await;

    let tasks = db.tasks();
    let mut query = cursor_query(list_id, "updated_at", SortOrder::Desc);
    query.page.limit = Some(1);
    let first = tasks
        .list(Some(&query))
        .await
        .expect("First page should succeed");

    query.after_cursor = first.cursor;
    query.tags = Some(vec!["rust".to_string()]);
    assert_validation(tasks.list(Some(&query)).await, "cursor with a tag filter");
}

#[tokio::test(flavor = "multi_thread")]
async fn cursor_page_walk_covers_every_row_once() {
    let db = setup_db().await;
    let list_id = "curlwalk";
    setup_cursor_list(&db, list_id).await;

    let tasks = db.tasks();
    let mut expected: Vec<String> = Vec::new();
    for index in 0..30 {
        let id = format!("walk{index:04}");
        let mut task = make_task(&id, list_id, &format!("Walk {index}"));
        task.updated_at = Some(format!("2026-02-01 00:{index:02}:00"));
        tasks
            .create(&task)
            .await
            .expect("Create task should succeed");
        expected.push(id);
    }
    expected.reverse();

    let mut collected: Vec<String> = Vec::new();
    let mut after: Option<String> = None;
    let mut reads = 0;

    loop {
        let mut query = cursor_query(list_id, "updated_at", SortOrder::Desc);
        query.page.limit = Some(10);
        query.after_cursor = after.clone();

        let page = tasks
            .list(Some(&query))
            .await
            .expect("Walk page should succeed");
        reads += 1;
        assert!(reads <= 5, "The walk must terminate within five reads");

        if page.items.is_empty() {
            assert_eq!(page.cursor, None, "The final read has no cursor");
            break;
        }

        collected.extend(page.items.iter().map(|task| task.id.clone()));
        after = page.cursor;
        assert!(after.is_some(), "A non-empty page returns a cursor");
    }

    assert_eq!(collected, expected, "Every row exactly once, in sort order");
}

#[tokio::test(flavor = "multi_thread")]
async fn list_without_cursor_keeps_offset_behavior() {
    let db = setup_db().await;
    let list_id = "curlnone";
    setup_cursor_list(&db, list_id).await;

    let tasks = db.tasks();
    for index in 0..5 {
        let mut task = make_task(&format!("off{index:05}"), list_id, &format!("Off {index}"));
        task.updated_at = Some(format!("2026-03-01 00:{index:02}:00"));
        tasks
            .create(&task)
            .await
            .expect("Create task should succeed");
    }

    let mut query = cursor_query(list_id, "updated_at", SortOrder::Desc);
    query.page.limit = Some(2);
    query.page.offset = Some(1);

    let page = tasks.list(Some(&query)).await.expect("List should succeed");

    assert_eq!(page.items.len(), 2);
    assert_eq!(page.total, 5);
    assert_eq!(page.limit, Some(2));
    assert_eq!(page.offset, 1);
    let cursor = page
        .cursor
        .expect("A mintable sort returns the cursor of its last row");

    let metadata = tasks
        .list_metadata_only(Some(&query))
        .await
        .expect("list_metadata_only should succeed");

    assert_eq!(task_ids(&metadata.items), task_ids(&page.items));
    assert_eq!(metadata.total, page.total);
    assert_eq!(metadata.limit, page.limit);
    assert_eq!(metadata.offset, page.offset);
    assert_eq!(metadata.cursor.as_deref(), Some(cursor.as_str()));

    let mut next = cursor_query(list_id, "updated_at", SortOrder::Desc);
    next.page.limit = Some(2);
    next.after_cursor = Some(cursor);
    let after = tasks.list(Some(&next)).await.expect("After-cursor read");
    assert_eq!(
        task_ids(&after.items),
        vec!["off00001", "off00000"],
        "A first-page cursor continues the walk"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn list_metadata_only_supports_cursor_reads() {
    let db = setup_db().await;
    let list_id = "curlmeta";
    setup_cursor_list(&db, list_id).await;

    let tasks = db.tasks();
    for (index, id) in ["met00001", "met00002", "met00003"].iter().enumerate() {
        let mut task = make_task(id, list_id, &format!("Meta {index}"));
        task.updated_at = Some(format!("2026-04-01 1{index}:00:00"));
        tasks
            .create(&task)
            .await
            .expect("Create task should succeed");
    }

    let mut query = cursor_query(list_id, "updated_at", SortOrder::Desc);
    query.page.limit = Some(2);

    let first = tasks
        .list_metadata_only(Some(&query))
        .await
        .expect("Metadata page should succeed");
    assert_eq!(task_ids(&first.items), vec!["met00003", "met00002"]);
    assert!(
        first.items.iter().all(|task| task.description.is_none()),
        "list_metadata_only omits descriptions"
    );

    query.after_cursor = first.cursor;
    let rest = tasks
        .list_metadata_only(Some(&query))
        .await
        .expect("Metadata after-cursor page should succeed");
    assert_eq!(task_ids(&rest.items), vec!["met00001"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn cursor_payload_matches_the_wire_contract() {
    let db = setup_db().await;
    let list_id = "curlwire";
    setup_cursor_list(&db, list_id).await;

    let tasks = db.tasks();
    for (id, timestamp) in [
        ("wir00001", "2026-01-01 10:00:00"),
        ("wir00002", "2026-01-01 12:00:00"),
    ] {
        let mut task = make_task(id, list_id, "Wire task");
        task.updated_at = Some(timestamp.to_string());
        tasks
            .create(&task)
            .await
            .expect("Create task should succeed");
    }

    let mut query = cursor_query(list_id, "updated_at", SortOrder::Desc);
    query.page.limit = Some(1);
    let page = tasks.list(Some(&query)).await.expect("Page should succeed");
    let cursor = page.cursor.expect("A cursor read returns a cursor");

    assert_eq!(
        decode_cursor_text(&cursor),
        r#"{"m":"u","k":"2026-01-01 12:00:00","id":"wir00002"}"#,
        "The payload is JSON with m, k, id in that order"
    );
}
