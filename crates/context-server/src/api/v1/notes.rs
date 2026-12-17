//! Note management handlers.

use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use context_sync::GitOps;
use serde::{Deserialize, Serialize};
use tracing::instrument;
use utoipa::{IntoParams, ToSchema};

use crate::api::AppState;
use crate::api::notifier::UpdateMessage;
use context_core::update::UpdateFlow;
use context_core::{
    Database, DbError, Note, NoteQuery, NoteRepository, NoteStatus, PageSort, SortOrder,
};

use super::ErrorResponse;

// =============================================================================
// DTOs
// =============================================================================

#[derive(Serialize, ToSchema)]
pub struct NoteResponse {
    #[schema(example = "a1b2c3d4")]
    pub id: String,
    #[schema(example = "My Note")]
    pub title: String,
    #[schema(example = "Note content in markdown")]
    pub content: String,
    pub tags: Vec<String>,
    /// Parent note ID for hierarchical notes
    #[schema(example = "parent123")]
    pub parent_id: Option<String>,
    /// Index for manual ordering (lower values first)
    #[schema(example = 10)]
    pub idx: Option<i32>,
    /// Linked repository IDs (M:N relationship via note_repo)
    #[schema(example = json!(["repo123a", "repo456b"]))]
    pub repo_ids: Vec<String>,
    /// Linked project IDs (M:N relationship via project_note)
    #[schema(example = json!(["proj123a", "proj456b"]))]
    pub project_ids: Vec<String>,
    /// Count of subnotes (children) - computed field, not stored in DB
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(example = 3)]
    pub subnote_count: Option<i32>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    #[schema(example = "active")]
    pub status: String,
    pub archived_at: Option<String>,
}

impl From<Note> for NoteResponse {
    fn from(n: Note) -> Self {
        Self {
            id: n.id,
            title: n.title,
            content: n.content,
            tags: n.tags,
            parent_id: n.parent_id,
            idx: n.idx,
            repo_ids: n.repo_ids,
            project_ids: n.project_ids,
            subnote_count: n.subnote_count,
            created_at: n.created_at,
            updated_at: n.updated_at,
            status: match n.status {
                NoteStatus::Active => "active".to_string(),
                NoteStatus::Archived => "archived".to_string(),
            },
            archived_at: n.archived_at,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateNoteRequest {
    #[schema(example = "My Note")]
    pub title: String,
    #[schema(example = "Note content in markdown")]
    pub content: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Parent note ID for hierarchical notes
    #[schema(example = "parent123")]
    pub parent_id: Option<String>,
    /// Index for manual ordering (lower values first)
    #[schema(example = 10)]
    pub idx: Option<i32>,
    /// Linked repository IDs (M:N relationship via note_repo)
    #[schema(example = json!(["repo123a", "repo456b"]))]
    #[serde(default)]
    pub repo_ids: Vec<String>,
    /// Linked project IDs (M:N relationship via project_note)
    #[schema(example = json!(["proj123a", "proj456b"]))]
    #[serde(default)]
    pub project_ids: Vec<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateNoteRequest {
    #[schema(example = "Updated Note")]
    pub title: String,
    #[schema(example = "Updated content")]
    pub content: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Parent note ID for hierarchical notes
    #[schema(example = "parent123")]
    pub parent_id: Option<String>,
    /// Index for manual ordering (lower values first)
    #[schema(example = 10)]
    pub idx: Option<i32>,
    /// Linked repository IDs (M:N relationship via note_repo)
    #[schema(example = json!(["repo123a", "repo456b"]))]
    #[serde(default)]
    pub repo_ids: Vec<String>,
    /// Linked project IDs (M:N relationship via project_note)
    #[schema(example = json!(["proj123a", "proj456b"]))]
    #[serde(default)]
    pub project_ids: Vec<String>,
    /// Archive state (active, archived)
    #[schema(example = "active")]
    pub status: Option<String>,
}

#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct PatchNoteRequest {
    #[schema(example = "Updated Note")]
    pub title: Option<String>,
    #[schema(example = "Updated content")]
    pub content: Option<String>,
    pub tags: Option<Vec<String>>,
    /// Parent note ID for hierarchical notes
    #[schema(example = "parent123")]
    #[serde(default, deserialize_with = "crate::common::serde::double_option")]
    pub parent_id: Option<Option<String>>,
    /// Index for manual ordering (lower values first)
    #[schema(example = 10)]
    #[serde(default, deserialize_with = "crate::common::serde::double_option")]
    pub idx: Option<Option<i32>>,
    /// Linked repository IDs (M:N relationship via note_repo)
    #[schema(example = json!(["repo123a", "repo456b"]))]
    pub repo_ids: Option<Vec<String>>,
    /// Linked project IDs (M:N relationship via project_note)
    #[schema(example = json!(["proj123a", "proj456b"]))]
    pub project_ids: Option<Vec<String>>,
    /// Archive state (active, archived). Unrecognized values are ignored.
    #[schema(example = "archived")]
    pub status: Option<String>,
}

impl PatchNoteRequest {
    fn merge_into(self, target: &mut Note) {
        if let Some(title) = self.title {
            target.title = title;
        }
        if let Some(content) = self.content {
            target.content = content;
        }
        if let Some(tags) = self.tags {
            target.tags = tags;
        }
        if let Some(parent_id) = self.parent_id {
            target.parent_id = parent_id;
        }
        if let Some(idx) = self.idx {
            target.idx = idx;
        }
        if let Some(repo_ids) = self.repo_ids {
            target.repo_ids = repo_ids;
        }
        if let Some(project_ids) = self.project_ids {
            target.project_ids = project_ids;
        }
        if let Some(status_str) = self.status
            && let Ok(status) = status_str.parse::<NoteStatus>()
        {
            target.status = status;
        }
        // Clear updated_at to force new timestamp generation
        target.updated_at = None;
    }
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct ListNotesQuery {
    /// FTS5 search query (optional)
    #[param(example = "rust programming")]
    pub q: Option<String>,
    /// Filter by tags (comma-separated)
    #[param(example = "api,session")]
    pub tags: Option<String>,
    /// Filter by project ID
    #[param(example = "a1b2c3d4")]
    pub project_id: Option<String>,
    /// Filter by parent note ID to list subnotes
    #[param(example = "parent123")]
    pub parent_id: Option<String>,
    /// Filter by note type: "note" (parent notes only) or "subnote" (subnotes only)
    /// Omit to return both parent notes and subnotes (default)
    #[param(example = "note")]
    #[serde(rename = "type")]
    pub note_type: Option<String>,
    /// Filter by status (active, archived)
    #[param(example = "active")]
    pub status: Option<String>,
    /// Maximum number of items to return
    #[param(example = 20)]
    pub limit: Option<usize>,
    /// Number of items to skip
    #[param(example = 0)]
    pub offset: Option<usize>,
    /// Field to sort by (title, note_type, created_at, updated_at, last_activity_at)
    #[param(example = "created_at")]
    pub sort: Option<String>,
    /// Sort order (asc, desc)
    #[param(example = "desc")]
    pub order: Option<String>,
    /// Include note content in response (default: false for lighter list responses)
    #[param(example = false)]
    pub include_content: Option<bool>,
}

#[derive(Serialize, ToSchema)]
pub struct PaginatedNotes {
    pub items: Vec<NoteResponse>,
    pub total: usize,
    pub limit: usize,
    pub offset: usize,
}

// =============================================================================
// Handlers
// =============================================================================

#[utoipa::path(
    get,
    path = "/api/v1/notes",
    tag = "notes",
    params(ListNotesQuery),
    responses(
        (status = 200, description = "Paginated list of notes", body = PaginatedNotes),
        (status = 500, description = "Internal server error", body = ErrorResponse)
    )
)]
#[instrument(skip(state))]
pub async fn list_notes<D: Database, G: GitOps + Send + Sync, U: UpdateFlow>(
    State(state): State<AppState<D, G, U>>,
    Query(query): Query<ListNotesQuery>,
) -> Result<Json<PaginatedNotes>, (StatusCode, Json<ErrorResponse>)> {
    let internal_error = |e: context_core::DbError| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: e.to_string(),
            }),
        )
    };

    // Build database query with tag filtering at DB level
    let tags = query.tags.as_ref().map(|t| {
        t.split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
    });

    let db_query = NoteQuery {
        page: PageSort {
            limit: query.limit,
            offset: query.offset,
            sort_by: query.sort.clone(),
            sort_order: match query.order.as_deref() {
                Some("desc") => Some(SortOrder::Desc),
                Some("asc") => Some(SortOrder::Asc),
                _ => None,
            },
        },
        tags,
        project_id: query.project_id.clone(),
        parent_id: query.parent_id.clone(),
        note_type: query.note_type.clone(),
        status: query.status.clone(),
    };

    // Get notes - either search or list all (at database level)
    let include_content = query.include_content.unwrap_or(false);
    let result = if let Some(q) = &query.q {
        if q.is_empty() {
            // Empty search returns empty result
            context_core::ListResult {
                items: vec![],
                total: 0,
                limit: query.limit,
                offset: query.offset.unwrap_or(0),
                cursor: None,
            }
        } else {
            state
                .db()
                .notes()
                .search(q, Some(&db_query))
                .await
                .map_err(internal_error)?
        }
    } else if include_content {
        state
            .db()
            .notes()
            .list(Some(&db_query))
            .await
            .map_err(internal_error)?
    } else {
        state
            .db()
            .notes()
            .list_metadata_only(Some(&db_query))
            .await
            .map_err(internal_error)?
    };

    let items: Vec<NoteResponse> = result.items.into_iter().map(NoteResponse::from).collect();

    Ok(Json(PaginatedNotes {
        items,
        total: result.total,
        limit: result.limit.unwrap_or(50),
        offset: result.offset,
    }))
}

#[utoipa::path(
    get,
    path = "/api/v1/notes/{id}",
    tag = "notes",
    params(("id" = String, Path, description = "Note ID")),
    responses(
        (status = 200, description = "Note found", body = NoteResponse),
        (status = 404, description = "Note not found", body = ErrorResponse),
        (status = 500, description = "Internal server error", body = ErrorResponse)
    )
)]
#[instrument(skip(state))]
pub async fn get_note<D: Database, G: GitOps + Send + Sync, U: UpdateFlow>(
    State(state): State<AppState<D, G, U>>,
    Path(id): Path<String>,
) -> Result<Json<NoteResponse>, (StatusCode, Json<ErrorResponse>)> {
    let note = state.db().notes().get(&id).await.map_err(|e| match e {
        DbError::NotFound { .. } => (
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: format!("Note '{}' not found", id),
            }),
        ),
        _ => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: e.to_string(),
            }),
        ),
    })?;

    Ok(Json(NoteResponse::from(note)))
}

#[utoipa::path(
    post,
    path = "/api/v1/notes",
    tag = "notes",
    request_body = CreateNoteRequest,
    responses(
        (status = 201, description = "Note created", body = NoteResponse),
        (status = 500, description = "Internal server error", body = ErrorResponse)
    )
)]
#[instrument(skip(state))]
pub async fn create_note<D: Database, G: GitOps + Send + Sync, U: UpdateFlow>(
    State(state): State<AppState<D, G, U>>,
    Json(req): Json<CreateNoteRequest>,
) -> Result<(StatusCode, Json<NoteResponse>), (StatusCode, Json<ErrorResponse>)> {
    // Create note with placeholder values - repository will generate ID and timestamps
    let note = Note {
        id: String::new(), // Repository will generate this
        title: req.title,
        content: req.content,
        tags: req.tags,
        parent_id: req.parent_id,
        idx: req.idx,
        repo_ids: req.repo_ids,
        project_ids: req.project_ids,
        subnote_count: None,
        status: NoteStatus::Active,
        created_at: None, // Repository will generate this
        updated_at: None, // Repository will generate this
        archived_at: None,
        deleted_at: None,
    };

    let created_note = state.db().notes().create(&note).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: e.to_string(),
            }),
        )
    })?;

    // Broadcast notification
    state.notifier().notify(UpdateMessage::NoteCreated {
        note_id: created_note.id.clone(),
    });

    Ok((StatusCode::CREATED, Json(NoteResponse::from(created_note))))
}

#[utoipa::path(
    put,
    path = "/api/v1/notes/{id}",
    tag = "notes",
    params(("id" = String, Path, description = "Note ID")),
    request_body = UpdateNoteRequest,
    responses(
        (status = 200, description = "Note updated", body = NoteResponse),
        (status = 404, description = "Note not found", body = ErrorResponse),
        (status = 500, description = "Internal server error", body = ErrorResponse)
    )
)]
#[instrument(skip(state))]
pub async fn update_note<D: Database, G: GitOps + Send + Sync, U: UpdateFlow>(
    State(state): State<AppState<D, G, U>>,
    Path(id): Path<String>,
    Json(req): Json<UpdateNoteRequest>,
) -> Result<Json<NoteResponse>, (StatusCode, Json<ErrorResponse>)> {
    let mut note = state.db().notes().get(&id).await.map_err(|e| match e {
        DbError::NotFound { .. } => (
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: format!("Note '{}' not found", id),
            }),
        ),
        _ => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: e.to_string(),
            }),
        ),
    })?;

    note.title = req.title;
    note.content = req.content;
    note.tags = req.tags;
    note.parent_id = req.parent_id;
    note.idx = req.idx;
    note.repo_ids = req.repo_ids;
    note.project_ids = req.project_ids;
    if let Some(status) = req.status {
        note.status = match status.as_str() {
            "archived" => NoteStatus::Archived,
            _ => NoteStatus::Active,
        };
    }
    // Clear updated_at to ensure proper timestamp refresh on PUT
    note.updated_at = None;

    state.db().notes().update(&note).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: e.to_string(),
            }),
        )
    })?;

    // Broadcast notification
    state.notifier().notify(UpdateMessage::NoteUpdated {
        note_id: note.id.clone(),
    });

    // Re-fetch so the response carries the repository-managed archived_at
    let updated = state.db().notes().get(&id).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: e.to_string(),
            }),
        )
    })?;

    Ok(Json(NoteResponse::from(updated)))
}

#[utoipa::path(
    patch,
    path = "/api/v1/notes/{id}",
    tag = "notes",
    params(("id" = String, Path, description = "Note ID")),
    request_body = PatchNoteRequest,
    responses(
        (status = 200, description = "Note partially updated", body = NoteResponse),
        (status = 404, description = "Note not found", body = ErrorResponse),
        (status = 500, description = "Internal server error", body = ErrorResponse)
    )
)]
#[instrument(skip(state))]
pub async fn patch_note<D: Database, G: GitOps + Send + Sync, U: UpdateFlow>(
    State(state): State<AppState<D, G, U>>,
    Path(id): Path<String>,
    Json(req): Json<PatchNoteRequest>,
) -> Result<Json<NoteResponse>, (StatusCode, Json<ErrorResponse>)> {
    // Fetch existing note
    let mut note = state.db().notes().get(&id).await.map_err(|e| match e {
        DbError::NotFound { .. } => (
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: format!("Note '{}' not found", id),
            }),
        ),
        _ => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: e.to_string(),
            }),
        ),
    })?;

    // Merge PATCH changes
    req.merge_into(&mut note);

    // Clear updated_at to ensure proper timestamp refresh on PATCH
    note.updated_at = None;

    // Save
    state.db().notes().update(&note).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: e.to_string(),
            }),
        )
    })?;

    // Re-fetch to get auto-generated updated_at timestamp
    let note = state.db().notes().get(&id).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: e.to_string(),
            }),
        )
    })?;

    // Broadcast notification
    state.notifier().notify(UpdateMessage::NoteUpdated {
        note_id: note.id.clone(),
    });

    Ok(Json(NoteResponse::from(note)))
}

#[utoipa::path(
    delete,
    path = "/api/v1/notes/{id}",
    tag = "notes",
    params(("id" = String, Path, description = "Note ID")),
    responses(
        (status = 204, description = "Note deleted"),
        (status = 404, description = "Note not found", body = ErrorResponse),
        (status = 500, description = "Internal server error", body = ErrorResponse)
    )
)]
#[instrument(skip(state))]
pub async fn delete_note<D: Database, G: GitOps + Send + Sync, U: UpdateFlow>(
    State(state): State<AppState<D, G, U>>,
    Path(id): Path<String>,
) -> Result<StatusCode, (StatusCode, Json<ErrorResponse>)> {
    state.db().notes().delete(&id).await.map_err(|e| match e {
        DbError::NotFound { .. } => (
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: format!("Note '{}' not found", id),
            }),
        ),
        _ => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: e.to_string(),
            }),
        ),
    })?;

    // Broadcast notification
    state.notifier().notify(UpdateMessage::NoteDeleted {
        note_id: id.clone(),
    });

    Ok(StatusCode::NO_CONTENT)
}

/// Restore a soft-deleted note
///
/// Clears the note's deletion tombstone and returns the restored note.
#[utoipa::path(
    post,
    path = "/api/v1/notes/{id}/restore",
    tag = "notes",
    params(("id" = String, Path, description = "Note ID")),
    responses(
        (status = 200, description = "Note restored", body = NoteResponse),
        (status = 400, description = "Restore blocked by a deleted ancestor", body = ErrorResponse),
        (status = 404, description = "Note not found", body = ErrorResponse),
        (status = 500, description = "Internal server error", body = ErrorResponse)
    )
)]
#[instrument(skip(state))]
pub async fn restore_note<D: Database, G: GitOps + Send + Sync, U: UpdateFlow>(
    State(state): State<AppState<D, G, U>>,
    Path(id): Path<String>,
) -> Result<Json<NoteResponse>, (StatusCode, Json<ErrorResponse>)> {
    state.db().notes().restore(&id).await.map_err(|e| match e {
        DbError::NotFound { .. } => (
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: format!("Note '{}' not found", id),
            }),
        ),
        DbError::Validation { message } => (
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse { error: message }),
        ),
        _ => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: e.to_string(),
            }),
        ),
    })?;

    // Broadcast notification
    state.notifier().notify(UpdateMessage::NoteUpdated {
        note_id: id.clone(),
    });

    let restored = state.db().notes().get(&id).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: e.to_string(),
            }),
        )
    })?;

    Ok(Json(NoteResponse::from(restored)))
}

// =============================================================================
// Helpers
// =============================================================================
