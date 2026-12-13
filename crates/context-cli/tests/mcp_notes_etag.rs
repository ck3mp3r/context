//! Tests for the note etag contract
//!
//! Covers etag length, determinism, distinctness across updated_at values,
//! stale per-patch etag rejection in note_edit, and the empty-ranges rejection
//! in note_read. Uses the test harness in common::setup_db().

mod common;

use context_core::{HasNotes, Note, NoteRepository, NoteStatus};
use context_db::SqliteDatabase;
use context_server::api::notifier::ChangeNotifier;
use context_server::mcp::tools::notes::{
    EditNoteParams, LinePatch, LineRange, NoteTools, ReadNoteParams,
};
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{ContentBlock, ErrorCode};
use std::sync::Arc;

async fn setup_db() -> SqliteDatabase {
    common::setup_db().await
}

async fn read_etag<D: HasNotes + 'static>(tools: &NoteTools<D>, note_id: &str) -> String {
    let params = ReadNoteParams {
        note_id: note_id.to_string(),
        format: Some("json".to_string()),
        ranges: None,
        anchor: None,
    };
    let result = tools
        .note_read(Parameters(params))
        .await
        .expect("note_read should succeed for an existing note");
    let content_text = match &result.content[0] {
        ContentBlock::Text(text) => text.text.as_str(),
        _ => panic!("Expected text content"),
    };
    let response: serde_json::Value =
        serde_json::from_str(content_text).expect("note_read output should be valid JSON");
    response["etag"]
        .as_str()
        .expect("note_read response should contain an etag")
        .to_string()
}

fn read_note_json(result: &rmcp::model::CallToolResult) -> serde_json::Value {
    let content_text = match &result.content[0] {
        ContentBlock::Text(text) => text.text.as_str(),
        _ => panic!("Expected text content"),
    };
    serde_json::from_str(content_text).expect("note_read output should be valid JSON")
}

async fn read_range_etag<D: HasNotes + 'static>(
    tools: &NoteTools<D>,
    note_id: &str,
    start: usize,
    end: usize,
) -> String {
    let params = ReadNoteParams {
        note_id: note_id.to_string(),
        format: Some("json".to_string()),
        ranges: Some(vec![LineRange { start, end }]),
        anchor: None,
    };
    let result = tools
        .note_read(Parameters(params))
        .await
        .expect("a range read should succeed for an existing note");
    read_note_json(&result)["etags"][0]["etag"]
        .as_str()
        .expect("a range read should return an etag per range")
        .to_string()
}

async fn read_section_etag<D: HasNotes + 'static>(
    tools: &NoteTools<D>,
    note_id: &str,
    anchor: &str,
) -> String {
    let params = ReadNoteParams {
        note_id: note_id.to_string(),
        format: Some("json".to_string()),
        ranges: None,
        anchor: Some(anchor.to_string()),
    };
    let result = tools
        .note_read(Parameters(params))
        .await
        .expect("an anchor read should succeed for an existing section");
    read_note_json(&result)["etags"][0]["etag"]
        .as_str()
        .expect("an anchor read should return the section etag")
        .to_string()
}

fn make_note(id: &str, updated_at: &str) -> Note {
    Note {
        id: id.to_string(),
        title: "Test Note".to_string(),
        content: "Test content".to_string(),
        tags: vec![],
        parent_id: None,
        idx: None,
        repo_ids: vec![],
        project_ids: vec![],
        subnote_count: None,
        status: NoteStatus::Active,
        archived_at: None,
        created_at: Some("2025-01-01 00:00:00".to_string()),
        updated_at: Some(updated_at.to_string()),
        deleted_at: None,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn test_note_read_etag_is_eight_characters() {
    let db = setup_db().await;
    let db = Arc::new(db);
    let tools = NoteTools::new(db.clone(), ChangeNotifier::new());

    db.notes()
        .create(&make_note("note0001", "2025-01-01 00:00:00"))
        .await
        .expect("Create should succeed");

    let etag = read_etag(&tools, "note0001").await;

    assert_eq!(etag.len(), 8, "etag should be 8 characters, got: {etag}");
    assert!(
        etag.chars().all(|c| c.is_ascii_hexdigit()),
        "etag should be hex, got: {etag}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn test_note_read_etag_is_deterministic() {
    let db = setup_db().await;
    let db = Arc::new(db);
    let tools = NoteTools::new(db.clone(), ChangeNotifier::new());

    db.notes()
        .create(&make_note("note0001", "2025-01-01 00:00:00"))
        .await
        .expect("Create should succeed");

    let first = read_etag(&tools, "note0001").await;
    let second = read_etag(&tools, "note0001").await;

    assert_eq!(
        first, "a938adc3",
        "etag should be the first 8 hex chars of SHA256(updated_at)"
    );
    assert_eq!(
        first, second,
        "etag should not change while the note is unmodified"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn test_note_read_etag_differs_for_different_updated_at() {
    let db = setup_db().await;
    let db = Arc::new(db);
    let tools = NoteTools::new(db.clone(), ChangeNotifier::new());

    db.notes()
        .create(&make_note("note0001", "2025-01-01 00:00:00"))
        .await
        .expect("Create should succeed");
    db.notes()
        .create(&make_note("note0002", "2025-01-01 00:00:01"))
        .await
        .expect("Create should succeed");

    let first = read_etag(&tools, "note0001").await;
    let second = read_etag(&tools, "note0002").await;

    assert_ne!(
        first, second,
        "notes with different updated_at should have different etags"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn test_note_edit_rejects_a_stale_range_etag() {
    let db = setup_db().await;
    let db = Arc::new(db);
    let tools = NoteTools::new(db.clone(), ChangeNotifier::new());

    db.notes()
        .create(&make_note("note0001", "2025-01-01 00:00:00"))
        .await
        .expect("Create should succeed");

    let stale = read_range_etag(&tools, "note0001", 1, 1).await;

    let first = EditNoteParams {
        note_id: "note0001".to_string(),
        title: None,
        tags: None,
        project_ids: None,
        repo_ids: None,
        parent_id: None,
        idx: None,
        status: None,
        patches: vec![LinePatch {
            start: Some(1),
            end: Some(1),
            content: "First edit".to_string(),
            etag: Some(stale.clone()),
            anchor: None,
        }],
    };
    tools
        .note_edit(Parameters(first))
        .await
        .expect("a range patch with the current range etag must succeed");

    let second = EditNoteParams {
        note_id: "note0001".to_string(),
        title: None,
        tags: None,
        project_ids: None,
        repo_ids: None,
        parent_id: None,
        idx: None,
        status: None,
        patches: vec![LinePatch {
            start: Some(1),
            end: Some(1),
            content: "Second edit".to_string(),
            etag: Some(stale.clone()),
            anchor: None,
        }],
    };

    let error = tools
        .note_edit(Parameters(second))
        .await
        .expect_err("note_edit should reject a stale range etag");

    assert_eq!(
        error.code,
        ErrorCode::INVALID_PARAMS,
        "a stale range etag should be reported as invalid_params"
    );
    assert!(
        error.message.contains("re-read"),
        "error should tell the caller to re-read, got: {}",
        error.message
    );

    let data = error.data.expect("error should carry a data payload");
    assert_eq!(data["note_id"], "note0001");
    assert_eq!(data["start"], 1);
    assert_eq!(data["end"], 1);
    assert_eq!(data["provided_etag"], stale.as_str());

    let unchanged = db
        .notes()
        .get("note0001")
        .await
        .expect("Get should succeed");
    assert_eq!(
        unchanged.content, "First edit",
        "note should keep the first edit after a rejected edit"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn test_note_read_rejects_empty_ranges() {
    let db = setup_db().await;
    let db = Arc::new(db);
    let tools = NoteTools::new(db.clone(), ChangeNotifier::new());

    db.notes()
        .create(&make_note("note0001", "2025-01-01 00:00:00"))
        .await
        .expect("Create should succeed");

    let params = ReadNoteParams {
        note_id: "note0001".to_string(),
        format: None,
        ranges: Some(vec![]),
        anchor: None,
    };

    let error = tools
        .note_read(Parameters(params))
        .await
        .expect_err("note_read should reject an empty ranges array");

    assert_eq!(
        error.code,
        ErrorCode::INVALID_PARAMS,
        "empty ranges should be reported as invalid_params"
    );
    assert_eq!(
        error.message.as_ref(),
        "Empty ranges array. Omit ranges for a full read or specify one or more line ranges.",
        "error message should explain the empty-ranges rejection"
    );
    assert_eq!(
        error.data.expect("error should carry a data payload")["note_id"],
        "note0001"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn test_note_edit_rejects_a_stale_section_etag() {
    let db = setup_db().await;
    let db = Arc::new(db);
    let tools = NoteTools::new(db.clone(), ChangeNotifier::new());

    let mut note = make_note("note0001", "2025-01-01 00:00:00");
    note.content = "## Foo\nFoo body one\nFoo body two\n## Bar\nBar body".to_string();
    db.notes()
        .create(&note)
        .await
        .expect("Create should succeed");

    let stale = read_section_etag(&tools, "note0001", "## Foo").await;

    let first = EditNoteParams {
        note_id: "note0001".to_string(),
        title: None,
        tags: None,
        project_ids: None,
        repo_ids: None,
        parent_id: None,
        idx: None,
        status: None,
        patches: vec![LinePatch {
            start: None,
            end: None,
            content: "## Foo\nCHANGED".to_string(),
            etag: Some(stale.clone()),
            anchor: Some("## Foo".to_string()),
        }],
    };
    tools
        .note_edit(Parameters(first))
        .await
        .expect("an anchor patch with the current section etag must succeed");

    let second = EditNoteParams {
        note_id: "note0001".to_string(),
        title: None,
        tags: None,
        project_ids: None,
        repo_ids: None,
        parent_id: None,
        idx: None,
        status: None,
        patches: vec![LinePatch {
            start: None,
            end: None,
            content: "## Foo\nSECOND".to_string(),
            etag: Some(stale),
            anchor: Some("## Foo".to_string()),
        }],
    };

    let error = tools
        .note_edit(Parameters(second))
        .await
        .expect_err("note_edit should reject a stale section etag");

    assert_eq!(
        error.code,
        ErrorCode::INVALID_PARAMS,
        "a stale section etag should be reported as invalid_params"
    );
    assert!(
        error.message.contains("Section") && error.message.contains("re-read"),
        "error should name the section and tell the caller to re-read, got: {}",
        error.message
    );

    let unchanged = db
        .notes()
        .get("note0001")
        .await
        .expect("Get should succeed");
    assert_eq!(
        unchanged.content, "## Foo\nCHANGED\n## Bar\nBar body",
        "note should keep the first edit after a rejected edit"
    );
}
