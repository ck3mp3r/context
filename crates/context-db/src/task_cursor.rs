//! Cursor codec for task list keyset pagination.
//!
//! A cursor pins a read to the sort position of one row instead of to a numeric
//! offset. The wire form is the base64url (no padding) encoding of a JSON object
//! with exactly three fields, in this order: `{"m":"u","k":"...","id":"..."}`.
//!
//! - `m` is the sort mode: `u` for `updated_at` descending, `p` for `priority`
//!   ascending (NULLs first).
//! - `k` is the sort key: a timestamp string for `u`, a priority number or null
//!   for `p`.
//! - `id` is the task id.
//!
//! Only this module encodes and decodes cursors. Clients pass the string through
//! unchanged.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};

use context_core::{DbError, DbResult};

/// Sort order a cursor was minted for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CursorMode {
    /// `updated_at` descending.
    UpdatedDesc,
    /// `priority` ascending, NULLs first.
    PriorityAsc,
}

impl CursorMode {
    /// Wire value of the mode.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::UpdatedDesc => "u",
            Self::PriorityAsc => "p",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "u" => Some(Self::UpdatedDesc),
            "p" => Some(Self::PriorityAsc),
            _ => None,
        }
    }
}

/// Sort key of the anchor row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CursorKey {
    /// Activity timestamp, used by the `updated_at` descending mode.
    Timestamp(String),
    /// Priority, used by the `priority` ascending mode. `None` is a NULL priority.
    Priority(Option<i64>),
}

/// Decoded cursor: the anchor row's sort position plus its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskCursor {
    pub(crate) mode: CursorMode,
    pub(crate) key: CursorKey,
    pub(crate) id: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CursorWire {
    m: String,
    k: serde_json::Value,
    id: String,
}

/// Encode a cursor into its wire form.
pub(crate) fn encode(cursor: &TaskCursor) -> DbResult<String> {
    let key = match &cursor.key {
        CursorKey::Timestamp(timestamp) => serde_json::Value::String(timestamp.clone()),
        CursorKey::Priority(Some(priority)) => serde_json::Value::from(*priority),
        CursorKey::Priority(None) => serde_json::Value::Null,
    };

    let wire = CursorWire {
        m: cursor.mode.as_str().to_string(),
        k: key,
        id: cursor.id.clone(),
    };

    let json = serde_json::to_vec(&wire).map_err(|e| DbError::Database {
        message: format!("Failed to serialize task cursor: {e}"),
    })?;

    Ok(URL_SAFE_NO_PAD.encode(json))
}

/// Decode a cursor from its wire form.
///
/// Every decode failure is a client error, not a database error: the string came
/// in on the request.
pub(crate) fn decode(raw: &str) -> DbResult<TaskCursor> {
    let bytes = URL_SAFE_NO_PAD
        .decode(raw)
        .map_err(|_| validation("Task cursor is not valid base64url"))?;

    let wire: CursorWire = serde_json::from_slice(&bytes)
        .map_err(|_| validation("Task cursor does not hold a valid cursor payload"))?;

    let mode = CursorMode::parse(&wire.m)
        .ok_or_else(|| validation(format!("Task cursor has an unknown sort mode '{}'", wire.m)))?;

    let key = match (mode, wire.k) {
        (CursorMode::UpdatedDesc, serde_json::Value::String(timestamp)) => {
            CursorKey::Timestamp(timestamp)
        }
        (CursorMode::PriorityAsc, serde_json::Value::Number(number)) => {
            let priority = number
                .as_i64()
                .ok_or_else(|| validation("Task cursor priority is not a whole number"))?;
            CursorKey::Priority(Some(priority))
        }
        (CursorMode::PriorityAsc, serde_json::Value::Null) => CursorKey::Priority(None),
        _ => return Err(validation("Task cursor key does not match its sort mode")),
    };

    if wire.id.is_empty() {
        return Err(validation("Task cursor has an empty task id"));
    }

    Ok(TaskCursor {
        mode,
        key,
        id: wire.id,
    })
}

fn validation(message: impl Into<String>) -> DbError {
    DbError::Validation {
        message: message.into(),
    }
}
