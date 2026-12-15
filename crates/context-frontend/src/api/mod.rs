// Allow dead code in API module - this is a library of functions used incrementally
#![allow(dead_code)]

use gloo_net::http::Request;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use std::marker::PhantomData;

use crate::models::{
    ApiError, Note, Paginated, Project, Repo, SettingsPayload, SettingsValues, Skill,
    SyncResponseEnvelope, Task, TaskList, TaskStats, UpdateStatusPayload,
};

// Development: Trunk proxy strips /dev prefix, forwards /api/v1/* to backend
#[cfg(debug_assertions)]
const API_BASE: &str = "/dev/api/v1";

// Production: Direct calls to backend at /api/v1/*
#[cfg(not(debug_assertions))]
const API_BASE: &str = "/api/v1";

/// The API base this build dials: the trunk `/dev` prefix in a debug build, `/api/v1` in release.
pub fn base() -> &'static str {
    API_BASE
}

/// Trait for types that have a list endpoint
pub trait ListEndpoint: DeserializeOwned {
    fn endpoint() -> &'static str;
}

impl ListEndpoint for Project {
    fn endpoint() -> &'static str {
        "projects"
    }
}

impl ListEndpoint for Repo {
    fn endpoint() -> &'static str {
        "repos"
    }
}

impl ListEndpoint for Note {
    fn endpoint() -> &'static str {
        "notes"
    }
}

impl ListEndpoint for Skill {
    fn endpoint() -> &'static str {
        "skills"
    }
}

impl ListEndpoint for TaskList {
    fn endpoint() -> &'static str {
        "task-lists"
    }
}

/// Generic query builder for list endpoints
pub struct QueryBuilder<T: ListEndpoint> {
    limit: Option<usize>,
    offset: Option<usize>,
    search: Option<String>,
    sort: Option<String>,
    order: Option<String>,
    params: Vec<(String, String)>,
    _phantom: PhantomData<T>,
}

impl<T: ListEndpoint> QueryBuilder<T> {
    pub fn new() -> Self {
        Self {
            limit: None,
            offset: None,
            search: None,
            sort: None,
            order: None,
            params: Vec::new(),
            _phantom: PhantomData,
        }
    }

    pub fn limit(mut self, limit: usize) -> Self {
        self.limit = Some(limit);
        self
    }

    pub fn offset(mut self, offset: usize) -> Self {
        self.offset = Some(offset);
        self
    }

    pub fn search(mut self, query: impl Into<String>) -> Self {
        self.search = Some(query.into());
        self
    }

    pub fn sort(mut self, field: impl Into<String>) -> Self {
        self.sort = Some(field.into());
        self
    }

    pub fn order(mut self, order: impl Into<String>) -> Self {
        self.order = Some(order.into());
        self
    }

    pub fn param(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.params.push((key.into(), value.into()));
        self
    }

    pub async fn fetch(self) -> Result<Paginated<T>> {
        let mut url = format!("{}/{}", API_BASE, T::endpoint());
        let mut query_params = vec![];

        // Add custom params first
        for (key, value) in self.params {
            query_params.push(format!("{}={}", key, value));
        }

        // Add search query with encoding
        if let Some(q) = self.search
            && !q.trim().is_empty()
        {
            let encoded = q
                .replace(' ', "+")
                .replace('&', "%26")
                .replace('=', "%3D")
                .replace('#', "%23");
            query_params.push(format!("q={}", encoded));
        }

        // Add pagination
        if let Some(lim) = self.limit {
            query_params.push(format!("limit={}", lim));
        }
        if let Some(off) = self.offset {
            query_params.push(format!("offset={}", off));
        }

        // Add sorting
        if let Some(s) = self.sort {
            query_params.push(format!("sort={}", s));
        }
        if let Some(o) = self.order {
            query_params.push(format!("order={}", o));
        }

        if !query_params.is_empty() {
            url = format!("{}?{}", url, query_params.join("&"));
        }

        handle_response(Request::get(&url)).await
    }
}

impl<T: ListEndpoint> Default for QueryBuilder<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// API client error type
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ApiClientError {
    Network(String),
    Server(ApiError),
    Deserialization(String),
}

impl std::fmt::Display for ApiClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiClientError::Network(msg) => write!(f, "Network error: {}", msg),
            ApiClientError::Server(err) => write!(f, "Server error: {}", err.error),
            ApiClientError::Deserialization(msg) => write!(f, "Deserialization error: {}", msg),
        }
    }
}

type Result<T> = std::result::Result<T, ApiClientError>;

/// Helper function to handle API responses
async fn handle_response<T: DeserializeOwned>(
    request: gloo_net::http::RequestBuilder,
) -> Result<T> {
    let response = request
        .send()
        .await
        .map_err(|e| ApiClientError::Network(e.to_string()))?;

    parse_response(response).await
}

/// Parse a sent response into `T`, or into the server error envelope.
async fn parse_response<T: DeserializeOwned>(response: gloo_net::http::Response) -> Result<T> {
    let status = response.status();

    if (200..300).contains(&status) {
        response
            .json::<T>()
            .await
            .map_err(|e| ApiClientError::Deserialization(e.to_string()))
    } else {
        let error = response
            .json::<ApiError>()
            .await
            .map_err(|e| ApiClientError::Deserialization(e.to_string()))?;
        Err(ApiClientError::Server(error))
    }
}

/// Projects API
pub mod projects {
    use super::*;

    pub async fn get(id: &str) -> Result<Project> {
        let url = format!("{}/projects/{}", API_BASE, id);
        handle_response(Request::get(&url)).await
    }

    pub async fn delete(id: &str) -> Result<()> {
        let url = format!("{}/projects/{}", API_BASE, id);
        let response = Request::delete(&url)
            .send()
            .await
            .map_err(|e| ApiClientError::Network(e.to_string()))?;

        if response.status() >= 200 && response.status() < 300 {
            Ok(())
        } else {
            let error = response
                .json::<ApiError>()
                .await
                .map_err(|e| ApiClientError::Deserialization(e.to_string()))?;
            Err(ApiClientError::Server(error))
        }
    }
}

/// Repos API
pub mod repos {
    use super::*;

    pub async fn get(id: &str) -> Result<Repo> {
        let url = format!("{}/repos/{}", API_BASE, id);
        handle_response(Request::get(&url)).await
    }

    pub async fn delete(id: &str) -> Result<()> {
        let url = format!("{}/repos/{}", API_BASE, id);
        let response = Request::delete(&url)
            .send()
            .await
            .map_err(|e| ApiClientError::Network(e.to_string()))?;

        if response.status() >= 200 && response.status() < 300 {
            Ok(())
        } else {
            let error = response
                .json::<ApiError>()
                .await
                .map_err(|e| ApiClientError::Deserialization(e.to_string()))?;
            Err(ApiClientError::Server(error))
        }
    }
}

/// Task Lists API
pub mod task_lists {
    use super::*;

    pub async fn get(id: &str) -> Result<TaskList> {
        let url = format!("{}/task-lists/{}", API_BASE, id);
        handle_response(Request::get(&url)).await
    }

    pub async fn get_stats(id: &str) -> Result<TaskStats> {
        let url = format!("{}/task-lists/{}/stats", API_BASE, id);
        handle_response(Request::get(&url)).await
    }
}

/// Tasks API
pub mod tasks {
    use super::*;

    #[allow(clippy::too_many_arguments)]
    pub async fn list_for_task_list(
        list_id: &str,
        limit: Option<usize>,
        offset: Option<usize>,
        status: Option<&str>,
        sort: Option<&str>,
        order: Option<&str>,
        parent_id: Option<&str>,
        task_type: Option<&str>,
        before_cursor: Option<&str>,
        after_cursor: Option<&str>,
    ) -> Result<Paginated<Task>> {
        let mut url = format!("{}/task-lists/{}/tasks", API_BASE, list_id);
        let mut query_params = vec![];

        if let Some(lim) = limit {
            query_params.push(format!("limit={}", lim));
        }
        if let Some(off) = offset {
            query_params.push(format!("offset={}", off));
        }
        if let Some(s) = status {
            query_params.push(format!("status={}", s));
        }
        if let Some(s) = sort {
            query_params.push(format!("sort={}", s));
        }
        if let Some(o) = order {
            query_params.push(format!("order={}", o));
        }
        if let Some(p) = parent_id {
            query_params.push(format!("parent_id={}", p));
        }
        if let Some(t) = task_type {
            query_params.push(format!("type={}", t));
        }
        if let Some(before) = before_cursor {
            query_params.push(format!("before_cursor={}", before));
        }
        if let Some(after) = after_cursor {
            query_params.push(format!("after_cursor={}", after));
        }
        query_params.push(format!("include_description={}", true));

        if !query_params.is_empty() {
            url = format!("{}?{}", url, query_params.join("&"));
        }

        handle_response(Request::get(&url)).await
    }

    pub async fn get(id: &str) -> Result<Task> {
        let url = format!("{}/tasks/{}", API_BASE, id);
        handle_response(Request::get(&url)).await
    }
}

/// Notes API
pub mod notes {
    use super::*;

    pub async fn get(id: &str) -> Result<Note> {
        let url = format!("{}/notes/{}", API_BASE, id);
        handle_response(Request::get(&url)).await
    }

    pub async fn delete(id: &str) -> Result<()> {
        let url = format!("{}/notes/{}", API_BASE, id);
        let response = Request::delete(&url)
            .send()
            .await
            .map_err(|e| ApiClientError::Network(e.to_string()))?;

        if response.status() >= 200 && response.status() < 300 {
            Ok(())
        } else {
            let error = response
                .json::<ApiError>()
                .await
                .map_err(|e| ApiClientError::Deserialization(e.to_string()))?;
            Err(ApiClientError::Server(error))
        }
    }
}

/// Settings API
pub mod settings {
    use super::*;

    /// Read the stored values, the built-in defaults, and the running config.
    pub async fn get() -> Result<SettingsPayload> {
        let url = format!("{}/settings", API_BASE);
        handle_response(Request::get(&url)).await
    }

    /// Replace the stored values; the response is the updated triple.
    pub async fn put(values: &SettingsValues) -> Result<SettingsPayload> {
        let url = format!("{}/settings", API_BASE);
        let request = Request::put(&url)
            .json(values)
            .map_err(|e| ApiClientError::Deserialization(e.to_string()))?;
        let response = request
            .send()
            .await
            .map_err(|e| ApiClientError::Network(e.to_string()))?;
        parse_response(response).await
    }
}

/// Update API
pub mod update {
    use super::*;

    /// Body of the manual check request.
    #[derive(Debug, Clone, Serialize)]
    struct CheckRequest {
        manual: bool,
    }

    /// Read the persisted update state.
    pub async fn status() -> Result<UpdateStatusPayload> {
        let url = format!("{}/update/status", API_BASE);
        handle_response(Request::get(&url)).await
    }

    /// Start an update check; `manual` marks a check the user asked for.
    pub async fn check(manual: bool) -> Result<()> {
        let url = format!("{}/update/check", API_BASE);
        let request = Request::post(&url)
            .json(&CheckRequest { manual })
            .map_err(|e| ApiClientError::Deserialization(e.to_string()))?;
        let response = request
            .send()
            .await
            .map_err(|e| ApiClientError::Network(e.to_string()))?;

        expect_success(response).await
    }

    /// Start installing the candidate that waits for consent.
    pub async fn install() -> Result<()> {
        let url = format!("{}/update/install", API_BASE);
        let request = Request::post(&url)
            .json(&())
            .map_err(|e| ApiClientError::Deserialization(e.to_string()))?;
        let response = request
            .send()
            .await
            .map_err(|e| ApiClientError::Network(e.to_string()))?;

        expect_success(response).await
    }

    /// Restart onto the bundle an install staged.
    ///
    /// The service owns the one restart sequence; this call only asks for it. A 409
    /// (nothing staged, or a run in flight) and a 503 (no flow attached) come back
    /// as the server's error envelope, which the pill renders as a failure.
    pub async fn restart() -> Result<()> {
        let url = format!("{}/update/restart", API_BASE);
        let request = Request::post(&url)
            .json(&())
            .map_err(|e| ApiClientError::Deserialization(e.to_string()))?;
        let response = request
            .send()
            .await
            .map_err(|e| ApiClientError::Network(e.to_string()))?;

        expect_success(response).await
    }

    /// Report success for an empty response, or the server error envelope.
    async fn expect_success(response: gloo_net::http::Response) -> Result<()> {
        if (200..300).contains(&response.status()) {
            return Ok(());
        }

        let error = response
            .json::<ApiError>()
            .await
            .map_err(|e| ApiClientError::Deserialization(e.to_string()))?;
        Err(ApiClientError::Server(error))
    }
}

/// Sync API
pub mod sync {
    use super::*;

    /// Read the sync status: whether sync is set up, and the state of both sides.
    ///
    /// `status` is `"not_initialized"` before the first init, which is the flag that decides
    /// whether the app renders the sync surface at all.
    pub async fn status() -> Result<SyncResponseEnvelope> {
        let url = format!("{}/sync/status", API_BASE);
        handle_response(Request::get(&url)).await
    }

    /// Set up the sync repository; `remote_url` names `origin` when it is absent.
    ///
    /// The call is idempotent: 201 on the first init, 200 when sync is already set up. Both are
    /// success. An existing `origin` with a different URL is refused by the server, never changed.
    pub async fn init(remote_url: Option<String>) -> Result<()> {
        let url = format!("{}/sync/init", API_BASE);
        let request = Request::post(&url)
            .json(&serde_json::json!({ "remote_url": remote_url }))
            .map_err(|e| ApiClientError::Deserialization(e.to_string()))?;
        let response = request
            .send()
            .await
            .map_err(|e| ApiClientError::Network(e.to_string()))?;

        expect_success(response).await
    }

    /// Import the sync files into the database, pulling from the remote first.
    ///
    /// The pull is skipped when no remote exists, so a local-only setup imports fine.
    pub async fn import() -> Result<()> {
        let url = format!("{}/sync/import", API_BASE);
        let request = Request::post(&url)
            .json(&serde_json::json!({ "remote": true }))
            .map_err(|e| ApiClientError::Deserialization(e.to_string()))?;
        let response = request
            .send()
            .await
            .map_err(|e| ApiClientError::Network(e.to_string()))?;

        expect_success(response).await
    }

    /// Export the database to the sync files, pushing to the remote afterwards.
    ///
    /// The push is skipped when no remote exists, so a local-only setup exports fine. The body the
    /// server returns holds the per-entity change counts, which the indicator does not read.
    pub async fn export() -> Result<()> {
        let url = format!("{}/sync/export", API_BASE);
        let request = Request::post(&url)
            .json(&serde_json::json!({ "remote": true }))
            .map_err(|e| ApiClientError::Deserialization(e.to_string()))?;
        let response = request
            .send()
            .await
            .map_err(|e| ApiClientError::Network(e.to_string()))?;

        expect_success(response).await
    }

    /// Pause sync on this machine; the data and the git history stay in place.
    ///
    /// The server answers 409 when sync is not initialized, which arrives as the error envelope
    /// the caller renders. The status answers with the sync still initialized and disabled.
    pub async fn disable() -> Result<()> {
        let url = format!("{}/sync/disable", API_BASE);
        let response = Request::post(&url)
            .send()
            .await
            .map_err(|e| ApiClientError::Network(e.to_string()))?;

        expect_success(response).await
    }

    /// Resume sync on this machine, reusing the directory and history that disable left in place.
    ///
    /// The server answers 409 when sync is not initialized, which arrives as the error envelope
    /// the caller renders.
    pub async fn enable() -> Result<()> {
        let url = format!("{}/sync/enable", API_BASE);
        let response = Request::post(&url)
            .send()
            .await
            .map_err(|e| ApiClientError::Network(e.to_string()))?;

        expect_success(response).await
    }

    /// Point `origin` at a new remote URL, or remove the remote when `remote_url` is `None`.
    ///
    /// A removal drops only the remote: the sync directory, the data, and the history stay, and
    /// the call is idempotent. The server refuses a blank URL with 400 and an uninitialized or
    /// disabled sync with 409; both arrive as the error envelope the caller renders.
    pub async fn set_remote(remote_url: Option<String>) -> Result<()> {
        let endpoint = format!("{}/sync/remote", API_BASE);
        let request = Request::post(&endpoint)
            .json(&serde_json::json!({ "remote_url": remote_url }))
            .map_err(|e| ApiClientError::Deserialization(e.to_string()))?;
        let response = request
            .send()
            .await
            .map_err(|e| ApiClientError::Network(e.to_string()))?;

        expect_success(response).await
    }

    /// Report success for a response the caller ignores, or the server error envelope.
    async fn expect_success(response: gloo_net::http::Response) -> Result<()> {
        if (200..300).contains(&response.status()) {
            return Ok(());
        }

        let error = response
            .json::<ApiError>()
            .await
            .map_err(|e| ApiClientError::Deserialization(e.to_string()))?;
        Err(ApiClientError::Server(error))
    }
}

/// Skills API
pub mod skills {
    use super::*;

    pub async fn get(id: &str) -> Result<Skill> {
        let url = format!("{}/skills/{}", API_BASE, id);
        handle_response(Request::get(&url)).await
    }

    pub async fn delete(id: &str) -> Result<()> {
        let url = format!("{}/skills/{}", API_BASE, id);
        let response = Request::delete(&url)
            .send()
            .await
            .map_err(|e| ApiClientError::Network(e.to_string()))?;

        if response.status() >= 200 && response.status() < 300 {
            Ok(())
        } else {
            let error = response
                .json::<ApiError>()
                .await
                .map_err(|e| ApiClientError::Deserialization(e.to_string()))?;
            Err(ApiClientError::Server(error))
        }
    }

    /// Enable a skill by extracting it to the cache.
    pub async fn enable(id_or_name: &str) -> Result<serde_json::Value> {
        let url = format!("{}/skills/{}/enable", API_BASE, id_or_name);
        handle_response(Request::post(&url)).await
    }

    /// Disable a skill by removing it from the cache.
    pub async fn disable(id_or_name: &str) -> Result<serde_json::Value> {
        let url = format!("{}/skills/{}/disable", API_BASE, id_or_name);
        handle_response(Request::post(&url)).await
    }

    /// Re-import a skill from its stored source.
    pub async fn refresh(id: &str) -> Result<Skill> {
        let url = format!("{}/skills/{}/refresh", API_BASE, id);
        handle_response(Request::post(&url)).await
    }
}
