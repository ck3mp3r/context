//! Tests for deterministic skill attachment ids.

use crate::SqliteDatabase;
use crate::attachment_id::{backfill_attachment_ids, generate_attachment_id};
use context_core::{Database, HasSkills, Skill, SkillAttachment, SkillRepository};

const SKILL_ID: &str = "sklatid1";

async fn setup_db() -> SqliteDatabase {
    let db = SqliteDatabase::in_memory()
        .await
        .expect("Failed to create in_memory database");
    db.migrate().expect("Migration should succeed");
    db
}

fn make_skill() -> Skill {
    Skill {
        id: SKILL_ID.to_string(),
        name: "attachment-id-skill".to_string(),
        description: "Attachment id test skill".to_string(),
        content: "---\nname: attachment-id-skill\ndescription: Attachment id test skill\n---\n"
            .to_string(),
        tags: vec![],
        project_ids: vec![],
        scripts: vec![],
        references: vec![],
        assets: vec![],
        created_at: Some("2025-01-01 00:00:00".to_string()),
        updated_at: Some("2025-01-01 00:00:00".to_string()),
        deleted_at: None,
        source: None,
        source_subpath: None,
    }
}

fn make_attachment(filename: &str) -> SkillAttachment {
    SkillAttachment {
        id: String::new(),
        skill_id: SKILL_ID.to_string(),
        type_: "script".to_string(),
        filename: filename.to_string(),
        content: "ZWNobyBoaQ==".to_string(),
        content_hash: "hash0001".to_string(),
        mime_type: Some("text/x-shellscript".to_string()),
        created_at: Some("2025-01-01 00:00:00".to_string()),
        updated_at: Some("2025-01-01 00:00:00".to_string()),
        deleted_at: None,
    }
}

async fn insert_legacy_attachment(db: &SqliteDatabase, id: &str, filename: &str) {
    sqlx::query(
        "INSERT INTO skill_attachment (id, skill_id, type, filename, content, content_hash, mime_type, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(id)
    .bind(SKILL_ID)
    .bind("script")
    .bind(filename)
    .bind("ZWNobyBoaQ==")
    .bind("hash0001")
    .bind(Some("text/x-shellscript"))
    .bind("2025-01-01 00:00:00")
    .bind("2025-01-01 00:00:00")
    .execute(db.pool())
    .await
    .expect("Insert legacy attachment should succeed");
}

#[test]
fn generate_attachment_id_is_stable_for_the_same_natural_key() {
    let first = generate_attachment_id("sklatid1", "script", "run.sh");
    let second = generate_attachment_id("sklatid1", "script", "run.sh");

    assert_eq!(
        first, second,
        "the same natural key must derive the same id"
    );
    assert_eq!(first.len(), 8, "id must be 8 characters, got: {first}");
    assert!(
        first
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
        "id must be 8 lowercase hex characters, got: {first}"
    );
}

#[test]
fn generate_attachment_id_differs_for_each_natural_key_part() {
    let base = generate_attachment_id("sklatid1", "script", "run.sh");

    assert_ne!(
        base,
        generate_attachment_id("sklatid2", "script", "run.sh"),
        "a different skill_id must derive a different id"
    );
    assert_ne!(
        base,
        generate_attachment_id("sklatid1", "asset", "run.sh"),
        "a different type must derive a different id"
    );
    assert_ne!(
        base,
        generate_attachment_id("sklatid1", "script", "deploy.sh"),
        "a different filename must derive a different id"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn create_attachment_derives_the_same_id_on_two_databases() {
    let db_one = setup_db().await;
    let db_two = setup_db().await;

    db_one.skills().create(&make_skill()).await.unwrap();
    db_two.skills().create(&make_skill()).await.unwrap();

    let first = db_one
        .skills()
        .create_attachment(&make_attachment("run.sh"))
        .await
        .expect("Create attachment should succeed");
    let second = db_two
        .skills()
        .create_attachment(&make_attachment("run.sh"))
        .await
        .expect("Create attachment should succeed");

    assert_eq!(
        first.id, second.id,
        "the same logical attachment must get the same id on every database"
    );
    assert_eq!(
        first.id,
        generate_attachment_id(SKILL_ID, "script", "run.sh"),
        "create_attachment must use the deterministic derivation"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn create_attachment_derives_distinct_ids_for_distinct_filenames() {
    let db = setup_db().await;
    db.skills().create(&make_skill()).await.unwrap();

    let first = db
        .skills()
        .create_attachment(&make_attachment("run.sh"))
        .await
        .expect("Create attachment should succeed");
    let second = db
        .skills()
        .create_attachment(&make_attachment("deploy.sh"))
        .await
        .expect("Create attachment should succeed");

    assert_ne!(
        first.id, second.id,
        "distinct filenames must derive distinct ids"
    );
    assert_eq!(
        second.id,
        generate_attachment_id(SKILL_ID, "script", "deploy.sh")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn backfill_rewrites_legacy_attachment_ids() {
    let db = setup_db().await;
    db.skills().create(&make_skill()).await.unwrap();
    insert_legacy_attachment(&db, "legacy01", "run.sh").await;

    let rewritten = backfill_attachment_ids(db.pool())
        .await
        .expect("Backfill should succeed");

    assert_eq!(rewritten, 1, "the legacy row must be rewritten");
    let ids: Vec<String> = sqlx::query_scalar("SELECT id FROM skill_attachment")
        .fetch_all(db.pool())
        .await
        .unwrap();
    assert_eq!(
        ids,
        vec![generate_attachment_id(SKILL_ID, "script", "run.sh")],
        "the legacy timestamp id must be replaced by the derived id"
    );

    let rewritten_again = backfill_attachment_ids(db.pool())
        .await
        .expect("Second backfill should succeed");
    assert_eq!(
        rewritten_again, 0,
        "the backfill must not rewrite deterministic ids"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn backfill_exchanges_ids_that_collide_across_rows() {
    let db = setup_db().await;
    db.skills().create(&make_skill()).await.unwrap();

    let run_id = generate_attachment_id(SKILL_ID, "script", "run.sh");
    let deploy_id = generate_attachment_id(SKILL_ID, "script", "deploy.sh");

    // Each row already holds the other row's derived id, so a naive in-place
    // update hits a primary key collision.
    insert_legacy_attachment(&db, &deploy_id, "run.sh").await;
    insert_legacy_attachment(&db, &run_id, "deploy.sh").await;

    let rewritten = backfill_attachment_ids(db.pool())
        .await
        .expect("Backfill should succeed");

    assert_eq!(rewritten, 2, "both rows must be rewritten");
    let mut rows: Vec<(String, String)> =
        sqlx::query_as("SELECT filename, id FROM skill_attachment ORDER BY filename")
            .fetch_all(db.pool())
            .await
            .unwrap();
    rows.sort();
    assert_eq!(
        rows,
        vec![
            ("deploy.sh".to_string(), deploy_id),
            ("run.sh".to_string(), run_id),
        ],
        "every row must end up on the id derived from its own natural key"
    );
}
