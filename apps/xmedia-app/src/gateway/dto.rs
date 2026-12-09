use axum::Json;
use axum::http::header::CACHE_CONTROL;
use axum::http::{HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use xmedia_core::domain::library::MediaKind;

use super::{APP_HEADER_NAME, APP_HEADER_VALUE, StandaloneGatewayState};
use crate::mobile_ui::{SafeAreaInsetsDto, SystemFontFaceDto};
use crate::remote_common::RemoteClientError;
use crate::repositories::{
    Repository, RepositoryProtocol, RepositoryStoreError, RepositorySummaryDto,
};
use crate::subsonic_client::SubsonicAlbumDto;

#[derive(Debug, Serialize, Deserialize)]
struct ErrorBody {
    code: String,
    message: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct ErrorEnvelope {
    error: ErrorBody,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AppHealthResponse {
    pub mode: String,
    pub version: String,
    #[serde(default)]
    pub platform: String,
    #[serde(default)]
    pub onboarding_completed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storage_dir: Option<String>,
    #[serde(default)]
    pub default_storage_dir: String,
    pub repository_count: usize,
    pub enabled_modules: Vec<MediaKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safe_area: Option<SafeAreaInsetsDto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub system_fonts: Vec<SystemFontFaceDto>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AppAppearanceResponse {
    pub dark: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safe_area: Option<SafeAreaInsetsDto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub system_fonts: Vec<SystemFontFaceDto>,
}

#[derive(Debug, Deserialize)]
pub struct SetAppAppearanceRequest {
    pub dark: bool,
}

#[derive(Debug, Deserialize)]
pub struct SetAppFullscreenRequest {
    pub fullscreen: bool,
    #[serde(default)]
    pub orientation: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AppFullscreenResponse {
    pub fullscreen: bool,
    pub orientation: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safe_area: Option<SafeAreaInsetsDto>,
}

#[derive(Debug, Deserialize)]
pub struct SetAppMediaSessionRequest {
    #[serde(default)]
    pub active: Option<bool>,
    pub playing: bool,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub album: String,
    #[serde(default)]
    pub duration_ms: i64,
    #[serde(default)]
    pub position_ms: i64,
    #[serde(default = "default_media_playback_rate")]
    pub playback_rate: f32,
    #[serde(default)]
    pub artwork_url: String,
}

fn default_media_playback_rate() -> f32 {
    1.0
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AppMediaSessionResponse {
    pub ok: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AppIconResponse {
    pub icon: String,
}

#[derive(Debug, Deserialize)]
pub struct SetAppIconRequest {
    pub icon: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RepositoriesListResponse {
    pub repositories: Vec<RepositorySummaryDto>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MutatedRepositoryResponse {
    pub repository: RepositorySummaryDto,
    pub repositories: Vec<RepositorySummaryDto>,
}

#[derive(Debug, Deserialize)]
pub struct TestRepositoryRequest {
    pub protocol: RepositoryProtocol,
    pub url: String,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub allow_insecure_tls: bool,
    #[serde(default)]
    pub repository_id: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TestRepositoryResponse {
    pub ok: bool,
    pub latency_ms: u64,
    pub protocol: RepositoryProtocol,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub(super) struct OpdsBrowseQuery {
    #[serde(default)]
    pub(super) url: Option<String>,
    #[serde(default)]
    pub(super) q: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(super) struct OpdsProxyImageQuery {
    pub(super) url: String,
    #[serde(default)]
    pub(super) page: Option<u64>,
    #[serde(default, rename = "maxWidth")]
    pub(super) max_width: Option<u32>,
}

#[derive(Debug, Deserialize)]
pub(super) struct OpdsImportRequest {
    pub(super) url: String,
    #[serde(default)]
    pub(super) filename: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub(super) struct SubsonicAlbumsQuery {
    #[serde(rename = "type", default)]
    pub(super) list_type: Option<String>,
    #[serde(default)]
    pub(super) size: Option<u32>,
    #[serde(default)]
    pub(super) offset: Option<u32>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SubsonicAlbumsResponse {
    pub albums: Vec<SubsonicAlbumDto>,
}

#[derive(Debug, Deserialize, Default)]
pub(super) struct SubsonicSearchQuery {
    #[serde(default)]
    pub(super) q: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub(super) struct SubsonicImportRequest {
    #[serde(default)]
    pub(super) filename: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub(super) struct JellyfinItemsQuery {
    #[serde(default)]
    pub(super) kind: Option<String>,
    #[serde(default)]
    pub(super) q: Option<String>,
    #[serde(default)]
    pub(super) limit: Option<u32>,
    #[serde(default)]
    pub(super) offset: Option<u32>,
}

pub(super) fn with_app_headers(mut res: Response) -> Response {
    res.headers_mut().insert(
        HeaderName::from_static(APP_HEADER_NAME),
        HeaderValue::from_static(APP_HEADER_VALUE),
    );
    res.headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

pub(super) fn app_error(status: StatusCode, code: &str, message: impl Into<String>) -> Response {
    let body = ErrorEnvelope {
        error: ErrorBody {
            code: code.to_string(),
            message: message.into(),
        },
    };
    with_app_headers((status, Json(body)).into_response())
}

pub(super) fn store_error_response(err: RepositoryStoreError) -> Response {
    match err {
        RepositoryStoreError::InvalidUrl(msg) => {
            app_error(StatusCode::BAD_REQUEST, "invalid_url", msg)
        }
        RepositoryStoreError::InvalidInput(msg) => {
            app_error(StatusCode::BAD_REQUEST, "invalid_input", msg)
        }
        RepositoryStoreError::NotFound(msg) => app_error(StatusCode::NOT_FOUND, "not_found", msg),
        RepositoryStoreError::Io(msg) => {
            tracing::error!(error = %msg, "repository store I/O error");
            app_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "storage_error",
                "Failed to persist repositories",
            )
        }
    }
}

pub(super) fn remote_error_response(
    protocol_label: &'static str,
    err: RemoteClientError,
) -> Response {
    match err {
        RemoteClientError::Internal(msg) => {
            tracing::error!(
                protocol = protocol_label,
                error = %msg,
                "internal remote gateway error"
            );
            app_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal_error",
                format!("Internal {protocol_label} processing error"),
            )
        }
        other => app_error(other.status_code(), other.code(), other.to_string()),
    }
}

pub(super) struct AppApiError {
    status: StatusCode,
    code: &'static str,
    message: String,
}

impl AppApiError {
    pub(super) fn into_response(self) -> Response {
        app_error(self.status, self.code, self.message)
    }
}

pub(super) fn load_repository_with_protocol(
    state: &StandaloneGatewayState,
    id: &str,
    expected: RepositoryProtocol,
) -> Result<Repository, AppApiError> {
    let guard = state.repositories.read().map_err(|_| AppApiError {
        status: StatusCode::INTERNAL_SERVER_ERROR,
        code: "store_poisoned",
        message: "Repository store lock poisoned".to_string(),
    })?;
    let Some(repo) = guard.get(id) else {
        return Err(AppApiError {
            status: StatusCode::NOT_FOUND,
            code: "not_found",
            message: format!("Repository '{id}' not found"),
        });
    };
    if repo.protocol != expected {
        return Err(AppApiError {
            status: StatusCode::BAD_REQUEST,
            code: "protocol_mismatch",
            message: format!(
                "Repository '{id}' uses protocol '{}', expected '{}'",
                repo.protocol.as_str(),
                expected.as_str()
            ),
        });
    }
    Ok(repo)
}

pub(super) fn mark_repository_ok(state: &StandaloneGatewayState, id: &str) {
    let pending = if let Ok(mut guard) = state.repositories.write() {
        guard.mark_ok_throttled(id)
    } else {
        None
    };
    if let Some(task) = pending {
        tokio::task::spawn_blocking(move || {
            if let Err(err) = task.persist() {
                tracing::warn!(error = %err, "failed to persist repository last_ok_at");
            }
        });
    }
}

pub(super) async fn app_not_found() -> Response {
    app_error(
        StatusCode::NOT_FOUND,
        "not_found",
        "Unknown client API route",
    )
}
