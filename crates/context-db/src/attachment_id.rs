//! Deterministic identifiers for skill attachments.

use sha2::{Digest, Sha256};
use sqlx::{Row, SqlitePool};

use context_core::{DbError, DbResult};

/// Derive the deterministic id of a skill attachment from its natural key.
///
/// `(skill_id, type, filename)` is unique in `skill_attachment`, so hashing it
/// yields one stable id per logical attachment on every machine. Mirrors
/// `generate_skill_id`: SHA-256 over the natural key, first four bytes, eight
/// lowercase hex characters. NUL separators keep the parts from running into
/// each other.
pub fn generate_attachment_id(skill_id: &str, type_: &str, filename: &str) -> String {
    let mut hasher = Sha256::new();
    for part in [skill_id, type_, filename] {
        hasher.update(part.as_bytes());
        hasher.update([0u8]);
    }

    let hash = hasher.finalize();
    let mut value = 0u32;
    for byte in &hash[..4] {
        value = (value << 8) | u32::from(*byte);
    }
    format!("{value:08x}")
}

/// Rewrite attachment ids that do not match their deterministic value.
///
/// SQLite has no SHA-256 function, so this reconciliation runs in Rust after the
/// SQL migrations instead of as a `.sql` migration. It is idempotent: a row
/// whose id already equals the derivation is not touched, so a migrated database
/// pays one read of the (small) `skill_attachment` table.
///
/// Legacy rows were written with a timestamp-derived id, which can also be the
/// derived id of a different row. Parking every stale row on a temporary id
/// first keeps such an exchange from violating the primary key.
///
/// Returns the number of rewritten rows.
pub async fn backfill_attachment_ids(pool: &SqlitePool) -> DbResult<usize> {
    let rows = sqlx::query("SELECT id, skill_id, type, filename FROM skill_attachment")
        .fetch_all(pool)
        .await
        .map_err(|e| DbError::Database {
            message: e.to_string(),
        })?;

    let stale: Vec<(String, String)> = rows
        .iter()
        .filter_map(|row| {
            let id: String = row.get("id");
            let derived_id = generate_attachment_id(
                &row.get::<String, _>("skill_id"),
                &row.get::<String, _>("type"),
                &row.get::<String, _>("filename"),
            );
            (id != derived_id).then_some((id, derived_id))
        })
        .collect();

    if stale.is_empty() {
        return Ok(0);
    }

    let mut tx = pool.begin().await.map_err(|e| DbError::Database {
        message: e.to_string(),
    })?;

    for (index, (legacy_id, _)) in stale.iter().enumerate() {
        sqlx::query("UPDATE skill_attachment SET id = ? WHERE id = ?")
            .bind(parking_id(index))
            .bind(legacy_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DbError::Database {
                message: e.to_string(),
            })?;
    }

    for (index, (_, derived_id)) in stale.iter().enumerate() {
        sqlx::query("UPDATE skill_attachment SET id = ? WHERE id = ?")
            .bind(derived_id)
            .bind(parking_id(index))
            .execute(&mut *tx)
            .await
            .map_err(|e| DbError::Database {
                message: e.to_string(),
            })?;
    }

    tx.commit().await.map_err(|e| DbError::Database {
        message: e.to_string(),
    })?;

    Ok(stale.len())
}

/// Temporary id for the backfill. Derived ids are lowercase hex, so the `zz`
/// prefix cannot collide with one.
fn parking_id(index: usize) -> String {
    format!("zz{index:06x}")
}
