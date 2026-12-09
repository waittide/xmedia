use std::path::{Path, PathBuf};

use axum::Json;
use axum::extract::{Path as AxumPath, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use xmedia_core::domain::library::MediaKind;
use xmedia_core::infra::media_root::ManagedMediaRoot;

use super::dto::{app_error, remote_error_response, with_app_headers};
use super::{APP_HEADER_NAME, APP_HEADER_VALUE, StandaloneGatewayState};
use crate::mobile_ui::{
    DirectoryPickerResultDto, PermissionsStatusDto, current_platform, default_visible_storage_dir,
};

fn has_valid_standalone_header(headers: &HeaderMap) -> bool {
    headers
        .get(APP_HEADER_NAME)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.trim().eq_ignore_ascii_case(APP_HEADER_VALUE))
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AppOnboardingResponse {
    pub platform: String,
    pub onboarding_completed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storage_dir: Option<String>,
    pub active_storage_dir: String,
    pub default_storage_dir: String,
}

#[derive(Debug, Deserialize, Default)]
pub struct CompleteOnboardingRequest {
    #[serde(default)]
    pub storage_dir: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RequestPermissionPayload {
    pub permission: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RequestPermissionResponse {
    pub requested: bool,
    pub permission: String,
    pub status: PermissionsStatusDto,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AppStorageConfigResponse {
    pub platform: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storage_dir: Option<String>,
    pub active_root: String,
    pub default_storage_dir: String,
    pub fallback_data_dir: String,
    pub subfolders: AppStorageSubfoldersDto,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AppStorageSubfoldersDto {
    pub book: String,
    pub comic: String,
    pub music: String,
    pub video: String,
}

#[derive(Debug, Deserialize, Default)]
pub struct UpdateStorageConfigRequest {
    #[serde(default)]
    pub storage_dir: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PublicIncomingFileDto {
    pub id: String,
    pub filename: String,
    pub mime_type: String,
    pub size_bytes: u64,
    pub action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detected_kind: Option<MediaKind>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct IncomingFilesListResponse {
    pub files: Vec<PublicIncomingFileDto>,
}

#[derive(Debug, Deserialize)]
pub struct ImportIncomingFileRequest {
    pub id: String,
    #[serde(default)]
    pub kind: Option<MediaKind>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ImportIncomingFileResponse {
    pub id: String,
    pub kind: MediaKind,
    pub item_id: String,
    pub title: String,
    pub filename: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DismissIncomingFileResponse {
    pub dismissed: bool,
    pub id: String,
}

/// Detects the XMedia domain (`book`, `comic`, `music`, `video`) from filename extension first,
/// falling back to MIME type when the filename lacks a recognized extension.
pub fn detect_media_kind(filename: &str, mime_type: &str) -> Option<MediaKind> {
    let ext = Path::new(filename.trim())
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.trim().to_ascii_lowercase())
        .unwrap_or_default();

    match ext.as_str() {
        "epub" | "pdf" | "txt" | "mobi" | "prc" | "azw3" | "azw" | "kf8" | "fb2" => {
            return Some(MediaKind::Book);
        }
        "cbz" | "zip" | "cbr" | "cb7" => {
            return Some(MediaKind::Comic);
        }
        "mp3" | "flac" | "m4a" | "aac" | "alac" | "ogg" | "oga" | "opus" | "wav" | "aiff"
        | "aif" | "ape" | "wv" | "wma" => {
            return Some(MediaKind::Music);
        }
        "mp4" | "mkv" | "webm" | "mov" | "avi" | "ts" | "m2ts" | "mts" | "flv" | "m4v" => {
            return Some(MediaKind::Video);
        }
        _ => {}
    }

    let mime = mime_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();

    match mime.as_str() {
        "application/epub+zip"
        | "application/pdf"
        | "text/plain"
        | "application/x-mobipocket-ebook"
        | "application/vnd.amazon.ebook"
        | "application/x-fictionbook+xml"
        | "application/fb2+xml" => Some(MediaKind::Book),
        "application/vnd.comicbook+zip"
        | "application/x-cbz"
        | "application/vnd.comicbook-rar"
        | "application/x-cbr"
        | "application/zip"
        | "application/x-zip-compressed" => Some(MediaKind::Comic),
        "application/ogg" => Some(MediaKind::Music),
        other if other.starts_with("audio/") => Some(MediaKind::Music),
        other if other.starts_with("video/") => Some(MediaKind::Video),
        _ => None,
    }
}

async fn resolve_default_storage_dir(state: &StandaloneGatewayState) -> String {
    let perms = state
        .mobile_ui
        .permissions_status(&state.local_engine.data_dir)
        .await;
    if !perms.default_storage_dir.trim().is_empty() {
        perms.default_storage_dir
    } else {
        default_visible_storage_dir(&state.local_engine.data_dir)
            .to_string_lossy()
            .into_owned()
    }
}

async fn build_storage_response(state: &StandaloneGatewayState) -> AppStorageConfigResponse {
    let media_root = &state.local_engine.media_root;
    let default_dir = resolve_default_storage_dir(state).await;
    AppStorageConfigResponse {
        platform: current_platform().to_string(),
        storage_dir: media_root
            .custom_root()
            .map(|p| p.to_string_lossy().into_owned()),
        active_root: media_root.active_root().to_string_lossy().into_owned(),
        default_storage_dir: default_dir,
        fallback_data_dir: media_root
            .fallback_data_dir()
            .to_string_lossy()
            .into_owned(),
        subfolders: AppStorageSubfoldersDto {
            book: media_root
                .uploads_dir(MediaKind::Book)
                .to_string_lossy()
                .into_owned(),
            comic: media_root
                .uploads_dir(MediaKind::Comic)
                .to_string_lossy()
                .into_owned(),
            music: media_root
                .uploads_dir(MediaKind::Music)
                .to_string_lossy()
                .into_owned(),
            video: media_root
                .uploads_dir(MediaKind::Video)
                .to_string_lossy()
                .into_owned(),
        },
    }
}

async fn apply_storage_dir_update(
    media_root: &ManagedMediaRoot,
    raw_dir: Option<String>,
) -> Result<Option<String>, (StatusCode, &'static str, String)> {
    let cleaned = raw_dir
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let next_path = cleaned.as_ref().map(PathBuf::from);
    let root_clone = media_root.clone();
    let res = tokio::task::spawn_blocking(move || root_clone.set_custom_root(next_path)).await;
    match res {
        Ok(Ok(())) => Ok(cleaned),
        Ok(Err(err)) => Err((
            StatusCode::BAD_REQUEST,
            "storage_not_writable",
            err.to_string(),
        )),
        Err(err) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal_error",
            format!("Failed to validate storage directory: {err}"),
        )),
    }
}

pub(super) async fn get_onboarding_status(State(state): State<StandaloneGatewayState>) -> Response {
    let cfg = state.app_config.snapshot();
    let default_dir = resolve_default_storage_dir(&state).await;
    with_app_headers(
        Json(AppOnboardingResponse {
            platform: current_platform().to_string(),
            onboarding_completed: cfg.onboarding_completed,
            storage_dir: cfg.storage_dir,
            active_storage_dir: state
                .local_engine
                .media_root
                .active_root()
                .to_string_lossy()
                .into_owned(),
            default_storage_dir: default_dir,
        })
        .into_response(),
    )
}

pub(super) async fn complete_onboarding(
    State(state): State<StandaloneGatewayState>,
    headers: HeaderMap,
    payload: Option<Json<CompleteOnboardingRequest>>,
) -> Response {
    if !has_valid_standalone_header(&headers) {
        return app_error(
            StatusCode::FORBIDDEN,
            "missing_app_header",
            "Onboarding completion requires the X-XMedia-App: standalone header",
        );
    }

    let storage_dir_update = if let Some(Json(body)) = payload {
        if let Some(raw_dir) = body.storage_dir {
            match apply_storage_dir_update(&state.local_engine.media_root, Some(raw_dir)).await {
                Ok(cleaned) => Some(cleaned),
                Err((status, code, msg)) => return app_error(status, code, msg),
            }
        } else {
            None
        }
    } else {
        None
    };

    let cfg = match state
        .app_config
        .set_onboarding_completed(true, storage_dir_update)
    {
        Ok(cfg) => cfg,
        Err(err) => {
            tracing::error!(error = %err, "failed to persist standalone onboarding config");
            return app_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "storage_error",
                "Failed to save onboarding configuration",
            );
        }
    };

    let default_dir = resolve_default_storage_dir(&state).await;
    with_app_headers(
        Json(AppOnboardingResponse {
            platform: current_platform().to_string(),
            onboarding_completed: cfg.onboarding_completed,
            storage_dir: cfg.storage_dir,
            active_storage_dir: state
                .local_engine
                .media_root
                .active_root()
                .to_string_lossy()
                .into_owned(),
            default_storage_dir: default_dir,
        })
        .into_response(),
    )
}

pub(super) async fn get_permissions(State(state): State<StandaloneGatewayState>) -> Response {
    let status = state
        .mobile_ui
        .permissions_status(&state.local_engine.data_dir)
        .await;
    with_app_headers(Json(status).into_response())
}

pub(super) async fn request_permission(
    State(state): State<StandaloneGatewayState>,
    headers: HeaderMap,
    Json(input): Json<RequestPermissionPayload>,
) -> Response {
    if !has_valid_standalone_header(&headers) {
        return app_error(
            StatusCode::FORBIDDEN,
            "missing_app_header",
            "Permission request requires the X-XMedia-App: standalone header",
        );
    }
    let perm = input.permission.trim().to_ascii_lowercase();
    let requested = match perm.as_str() {
        "storage" => state.mobile_ui.request_storage_permission(),
        "notifications" => state.mobile_ui.request_notification_permission(),
        _ => {
            return app_error(
                StatusCode::BAD_REQUEST,
                "invalid_permission",
                format!(
                    "Unsupported permission type '{perm}'; expected 'storage' or 'notifications'"
                ),
            );
        }
    };
    let status = state
        .mobile_ui
        .permissions_status(&state.local_engine.data_dir)
        .await;
    with_app_headers(
        Json(RequestPermissionResponse {
            requested,
            permission: perm,
            status,
        })
        .into_response(),
    )
}

pub(super) async fn get_storage_config(State(state): State<StandaloneGatewayState>) -> Response {
    let resp = build_storage_response(&state).await;
    with_app_headers(Json(resp).into_response())
}

pub(super) async fn update_storage_config(
    State(state): State<StandaloneGatewayState>,
    headers: HeaderMap,
    Json(input): Json<UpdateStorageConfigRequest>,
) -> Response {
    if !has_valid_standalone_header(&headers) {
        return app_error(
            StatusCode::FORBIDDEN,
            "missing_app_header",
            "Storage configuration requires the X-XMedia-App: standalone header",
        );
    }
    let cleaned =
        match apply_storage_dir_update(&state.local_engine.media_root, input.storage_dir).await {
            Ok(dir) => dir,
            Err((status, code, msg)) => return app_error(status, code, msg),
        };

    if let Err(err) = state.app_config.set_storage_dir(cleaned) {
        tracing::error!(error = %err, "failed to persist standalone storage_dir");
        return app_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "storage_error",
            "Failed to save storage directory configuration",
        );
    }

    let resp = build_storage_response(&state).await;
    with_app_headers(Json(resp).into_response())
}

pub(super) async fn pick_storage_directory(
    State(state): State<StandaloneGatewayState>,
    headers: HeaderMap,
) -> Response {
    if !has_valid_standalone_header(&headers) {
        return app_error(
            StatusCode::FORBIDDEN,
            "missing_app_header",
            "Directory picker requires the X-XMedia-App: standalone header",
        );
    }
    let result: DirectoryPickerResultDto = state.mobile_ui.launch_directory_picker();
    with_app_headers(Json(result).into_response())
}

pub(super) async fn poll_storage_directory_pick(
    State(state): State<StandaloneGatewayState>,
) -> Response {
    let result = state.mobile_ui.poll_directory_picker_result().await;
    with_app_headers(Json(result).into_response())
}

pub(super) async fn list_incoming_files(State(state): State<StandaloneGatewayState>) -> Response {
    let items = state.mobile_ui.list_incoming_files().await;
    let files = items
        .into_iter()
        .map(|item| {
            let detected_kind = detect_media_kind(&item.filename, &item.mime_type);
            PublicIncomingFileDto {
                id: item.id,
                filename: item.filename,
                mime_type: item.mime_type,
                size_bytes: item.size_bytes,
                action: item.action,
                detected_kind,
            }
        })
        .collect();
    with_app_headers(Json(IncomingFilesListResponse { files }).into_response())
}

pub(super) async fn import_incoming_file(
    State(state): State<StandaloneGatewayState>,
    headers: HeaderMap,
    Json(input): Json<ImportIncomingFileRequest>,
) -> Response {
    if !has_valid_standalone_header(&headers) {
        return app_error(
            StatusCode::FORBIDDEN,
            "missing_app_header",
            "Incoming file import requires the X-XMedia-App: standalone header",
        );
    }

    let target_id = input.id.trim();
    if target_id.is_empty() {
        return app_error(
            StatusCode::BAD_REQUEST,
            "invalid_input",
            "Incoming file id is required",
        );
    }

    let items = state.mobile_ui.list_incoming_files().await;
    let Some(item) = items.into_iter().find(|entry| entry.id == target_id) else {
        return app_error(
            StatusCode::NOT_FOUND,
            "not_found",
            format!("Incoming file '{target_id}' was not found"),
        );
    };

    let Some(kind) = input
        .kind
        .or_else(|| detect_media_kind(&item.filename, &item.mime_type))
    else {
        return app_error(
            StatusCode::BAD_REQUEST,
            "unsupported_format",
            format!(
                "Cannot detect media category for '{}'; please pick a category or use a supported format",
                item.filename
            ),
        );
    };

    if !state.local_engine.enabled_modules.contains(&kind) {
        return app_error(
            StatusCode::BAD_REQUEST,
            "module_disabled",
            format!("Media module '{}' is not enabled", kind.as_str()),
        );
    }

    let imported = match state
        .local_engine
        .import_media_from_path(kind, item.filename.clone(), Path::new(&item.temp_path))
        .await
    {
        Ok(res) => res,
        Err(err) => return remote_error_response("incoming-file", err),
    };

    state.mobile_ui.remove_incoming_file(&item.id);
    if !item.temp_path.trim().is_empty() {
        let _ = tokio::fs::remove_file(&item.temp_path).await;
    }

    with_app_headers(
        (
            StatusCode::CREATED,
            Json(ImportIncomingFileResponse {
                id: item.id,
                kind,
                item_id: imported.id,
                title: imported.title,
                filename: item.filename,
            }),
        )
            .into_response(),
    )
}

pub(super) async fn dismiss_incoming_file(
    State(state): State<StandaloneGatewayState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Response {
    if !has_valid_standalone_header(&headers) {
        return app_error(
            StatusCode::FORBIDDEN,
            "missing_app_header",
            "Dismissing incoming files requires the X-XMedia-App: standalone header",
        );
    }
    let clean_id = id.trim().to_string();
    let items = state.mobile_ui.list_incoming_files().await;
    if let Some(item) = items.into_iter().find(|entry| entry.id == clean_id) {
        state.mobile_ui.remove_incoming_file(&clean_id);
        if !item.temp_path.trim().is_empty() {
            let _ = tokio::fs::remove_file(&item.temp_path).await;
        }
        return with_app_headers(
            Json(DismissIncomingFileResponse {
                dismissed: true,
                id: clean_id,
            })
            .into_response(),
        );
    }
    state.mobile_ui.remove_incoming_file(&clean_id);
    with_app_headers(
        Json(DismissIncomingFileResponse {
            dismissed: false,
            id: clean_id,
        })
        .into_response(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_media_kind_from_extension_and_mime() {
        assert_eq!(
            detect_media_kind("Foundation.epub", "application/octet-stream"),
            Some(MediaKind::Book)
        );
        assert_eq!(detect_media_kind("Notes.TXT", ""), Some(MediaKind::Book));
        assert_eq!(
            detect_media_kind("Paper.pdf", "application/pdf"),
            Some(MediaKind::Book)
        );
        assert_eq!(
            detect_media_kind("Vol01.cbz", "application/octet-stream"),
            Some(MediaKind::Comic)
        );
        assert_eq!(
            detect_media_kind("Track01.flac", "application/octet-stream"),
            Some(MediaKind::Music)
        );
        assert_eq!(
            detect_media_kind("Episode01.mkv", "application/octet-stream"),
            Some(MediaKind::Video)
        );
        assert_eq!(
            detect_media_kind("unnamed_download", "audio/mpeg"),
            Some(MediaKind::Music)
        );
        assert_eq!(
            detect_media_kind("unnamed_video", "video/mp4"),
            Some(MediaKind::Video)
        );
        assert_eq!(
            detect_media_kind("unknown.bin", "application/octet-stream"),
            None
        );
    }
}
