use axum::Json;
use axum::extract::{Request, State};
use axum::http::{Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use super::StandaloneGatewayState;
use super::dto::app_error;
use crate::sync_client::{
    PushMediaError, PushMediaRequest, TestSyncConfigRequest, UpdateSyncConfigRequest,
};

pub(super) async fn get_sync_status(State(state): State<StandaloneGatewayState>) -> Response {
    Json(state.sync_client.status()).into_response()
}

pub(super) async fn update_sync_config(
    State(state): State<StandaloneGatewayState>,
    Json(input): Json<UpdateSyncConfigRequest>,
) -> Response {
    match state.sync_client.update_config(input).await {
        Ok(status) => Json(status).into_response(),
        Err(msg) => app_error(StatusCode::BAD_REQUEST, "sync_config_error", msg),
    }
}

pub(super) async fn clear_sync_config(State(state): State<StandaloneGatewayState>) -> Response {
    match state.sync_client.clear_config() {
        Ok(status) => Json(status).into_response(),
        Err(msg) => app_error(StatusCode::INTERNAL_SERVER_ERROR, "sync_clear_error", msg),
    }
}

pub(super) async fn test_sync_config(
    State(state): State<StandaloneGatewayState>,
    Json(input): Json<TestSyncConfigRequest>,
) -> Response {
    let result = state.sync_client.test_connection(input).await;
    Json(result).into_response()
}

pub(super) async fn trigger_sync_now(State(state): State<StandaloneGatewayState>) -> Response {
    match state.sync_client.sync_now().await {
        Ok(result) => Json(result).into_response(),
        Err(msg) => app_error(StatusCode::BAD_GATEWAY, "sync_failed", msg),
    }
}

pub(super) async fn push_media_to_sync_server(
    State(state): State<StandaloneGatewayState>,
    Json(input): Json<PushMediaRequest>,
) -> Response {
    match state.sync_client.push_media(input).await {
        Ok(result) => Json(result).into_response(),
        Err(PushMediaError::BadRequest(msg)) => {
            app_error(StatusCode::BAD_REQUEST, "sync_push_invalid", msg)
        }
        Err(PushMediaError::NotConfigured(msg)) => {
            app_error(StatusCode::BAD_REQUEST, "sync_not_configured", msg)
        }
        Err(PushMediaError::Forbidden(msg)) => {
            app_error(StatusCode::FORBIDDEN, "sync_upload_forbidden", msg)
        }
        Err(PushMediaError::Remote(msg)) => {
            app_error(StatusCode::BAD_GATEWAY, "sync_push_failed", msg)
        }
    }
}

/// Lightweight middleware that notifies the background sync debouncer whenever a local
/// state-mutating `/api/v1/*` request succeeds (progress, bookmarks, favorites, shelves,
/// preferences, activity heartbeats, plugins & plugin auth cookies).
pub(super) async fn notify_local_sync_on_mutation(
    State(state): State<StandaloneGatewayState>,
    req: Request,
    next: Next,
) -> Response {
    let is_mutation = matches!(
        *req.method(),
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    );
    let path = req.uri().path().to_string();
    let should_watch = is_mutation
        && path.starts_with("/api/v1/")
        && !path.starts_with("/api/v1/auth/login")
        && !path.starts_with("/api/v1/auth/logout")
        && !path.starts_with("/api/v1/sync/");

    let resp = next.run(req).await;
    if should_watch && resp.status().is_success() {
        state.sync_client.notify_local_change();
    }
    resp
}
