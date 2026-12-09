use axum::Json;
use axum::body::Body;
use axum::extract::{Path as AxumPath, State};
use axum::http::header::{
    CACHE_CONTROL, CONTENT_LENGTH, CONTENT_TYPE, SET_COOKIE, X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use url::Url;

use super::dto::{
    AppAppearanceResponse, AppFullscreenResponse, AppHealthResponse, AppIconResponse,
    AppMediaSessionResponse, MutatedRepositoryResponse, RepositoriesListResponse,
    SetAppAppearanceRequest, SetAppFullscreenRequest, SetAppIconRequest, SetAppMediaSessionRequest,
    TestRepositoryRequest, TestRepositoryResponse, app_error, mark_repository_ok,
    store_error_response, with_app_headers,
};
use super::{APP_HEADER_NAME, APP_HEADER_VALUE, APP_LAUNCH_TOKEN_HEADER, StandaloneGatewayState};
use crate::app_icon::AppIconVariant;
use crate::mobile_ui::{
    MediaPlaybackStateDto, ScreenOrientationMode, SystemFontSource, current_platform,
    default_visible_storage_dir,
};
use crate::repositories::{
    CreateRepositoryInput, PendingRepositoryMutation, RepositoryProtocol, RepositoryStore,
    RepositoryStoreError, RepositorySummaryDto, UpdateRepositoryInput, is_same_origin,
    normalize_repository_url,
};

fn has_valid_standalone_header(headers: &HeaderMap) -> bool {
    headers
        .get(APP_HEADER_NAME)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.trim().eq_ignore_ascii_case(APP_HEADER_VALUE))
}

fn has_valid_launch_token(state: &StandaloneGatewayState, headers: &HeaderMap) -> bool {
    let Some(ref expected) = state.launch_token else {
        return true;
    };
    let Some(provided) = headers
        .get(APP_LAUNCH_TOKEN_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
    else {
        return false;
    };
    xmedia_core::application::auth::constant_time_eq(provided.as_bytes(), expected.as_bytes())
}

pub(super) async fn app_health(State(state): State<StandaloneGatewayState>) -> Response {
    let repository_count = match state.repositories.read() {
        Ok(guard) => guard.count(),
        Err(_) => {
            return app_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "store_poisoned",
                "Repository store lock poisoned",
            );
        }
    };
    let safe_area = state
        .mobile_ui
        .query_safe_area()
        .await
        .filter(|insets| insets.is_non_zero());
    let system_fonts = state.mobile_ui.system_font_dtos();
    let app_cfg = state.app_config.snapshot();
    let default_storage_dir = default_visible_storage_dir(&state.local_engine.data_dir)
        .to_string_lossy()
        .into_owned();
    with_app_headers(
        Json(AppHealthResponse {
            mode: "standalone".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            platform: current_platform().to_string(),
            onboarding_completed: app_cfg.onboarding_completed,
            storage_dir: app_cfg.storage_dir,
            default_storage_dir,
            repository_count,
            enabled_modules: state.local_engine.enabled_modules.clone(),
            safe_area,
            system_fonts,
        })
        .into_response(),
    )
}

pub(super) async fn set_app_appearance(
    State(state): State<StandaloneGatewayState>,
    headers: HeaderMap,
    Json(input): Json<SetAppAppearanceRequest>,
) -> Response {
    if !has_valid_standalone_header(&headers) {
        return app_error(
            StatusCode::FORBIDDEN,
            "missing_app_header",
            "Appearance sync requires the X-XMedia-App: standalone header",
        );
    }
    let safe_area = state
        .mobile_ui
        .sync_appearance(input.dark)
        .await
        .filter(|insets| insets.is_non_zero());
    let system_fonts = state.mobile_ui.system_font_dtos();
    with_app_headers(
        Json(AppAppearanceResponse {
            dark: input.dark,
            safe_area,
            system_fonts,
        })
        .into_response(),
    )
}

pub(super) async fn set_app_fullscreen(
    State(state): State<StandaloneGatewayState>,
    headers: HeaderMap,
    Json(input): Json<SetAppFullscreenRequest>,
) -> Response {
    if !has_valid_standalone_header(&headers) {
        return app_error(
            StatusCode::FORBIDDEN,
            "missing_app_header",
            "Fullscreen orientation sync requires the X-XMedia-App: standalone header",
        );
    }
    let mode = if input.fullscreen {
        ScreenOrientationMode::parse_or_default(input.orientation.as_deref())
    } else {
        ScreenOrientationMode::Auto
    };
    let safe_area = state.mobile_ui.set_fullscreen(input.fullscreen, mode).await;
    with_app_headers(
        Json(AppFullscreenResponse {
            fullscreen: input.fullscreen,
            orientation: mode.as_str().to_string(),
            safe_area,
        })
        .into_response(),
    )
}

pub(super) fn normalize_media_artwork_url(raw: &str, expected_port: u16) -> (String, bool) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (String::new(), false);
    }
    let candidate = if trimmed.starts_with('/') && !trimmed.starts_with("//") {
        format!("http://127.0.0.1:{expected_port}{trimmed}")
    } else {
        trimmed.to_string()
    };
    let Ok(parsed) = Url::parse(&candidate) else {
        return (candidate, false);
    };
    let is_local_gateway = parsed.scheme() == "http"
        && parsed.port_or_known_default() == Some(expected_port)
        && parsed.host_str().is_some_and(|h| {
            h.eq_ignore_ascii_case("127.0.0.1")
                || h.eq_ignore_ascii_case("localhost")
                || h == "[::1]"
                || h == "::1"
        });
    (candidate, is_local_gateway)
}

pub(super) async fn set_app_media_session(
    State(state): State<StandaloneGatewayState>,
    headers: HeaderMap,
    Json(input): Json<SetAppMediaSessionRequest>,
) -> Response {
    if !has_valid_standalone_header(&headers) {
        return app_error(
            StatusCode::FORBIDDEN,
            "missing_app_header",
            "Media session sync requires the X-XMedia-App: standalone header",
        );
    }
    let active = input.active.unwrap_or(input.playing);
    let playback_rate = if input.playback_rate.is_finite() && input.playback_rate > 0.0 {
        input.playback_rate.clamp(0.25, 4.0)
    } else {
        1.0
    };
    let (artwork_url, is_local_gateway) = if active {
        normalize_media_artwork_url(&input.artwork_url, state.expected_port)
    } else {
        (String::new(), false)
    };
    let artwork_auth_header = if active && is_local_gateway {
        let token = match super::security::extract_local_session_token(&headers) {
            Some(tok) => Some(tok),
            None if has_valid_launch_token(&state, &headers) => state
                .local_engine
                .issue_auto_session()
                .await
                .ok()
                .map(|s| s.token),
            None => None,
        };
        token.map(|t| format!("Bearer {t}")).unwrap_or_default()
    } else {
        String::new()
    };
    state.mobile_ui.sync_media_playback(MediaPlaybackStateDto {
        active,
        playing: active && input.playing,
        title: input.title,
        artist: input.artist,
        album: input.album,
        duration_ms: input.duration_ms.max(0),
        position_ms: input.position_ms.max(0),
        playback_rate,
        artwork_url,
        artwork_auth_header,
    });
    with_app_headers(Json(AppMediaSessionResponse { ok: true }).into_response())
}

pub(super) async fn get_app_system_font(
    State(state): State<StandaloneGatewayState>,
    AxumPath(slot): AxumPath<usize>,
) -> Response {
    let Some(entry) = state.mobile_ui.get_system_font(slot) else {
        return app_error(
            StatusCode::NOT_FOUND,
            "not_found",
            "Host system font slot not available",
        );
    };
    let (body, content_len) = match entry.source {
        SystemFontSource::File(path) => match tokio::fs::read(&path).await {
            Ok(bytes) => {
                let len = bytes.len();
                (Body::from(bytes), len)
            }
            Err(_) => {
                return app_error(
                    StatusCode::NOT_FOUND,
                    "not_found",
                    "Host system font file could not be read",
                );
            }
        },
        SystemFontSource::Memory(bytes) => {
            let len = bytes.len();
            (Body::from(bytes.to_vec()), len)
        }
    };

    let mut res = (StatusCode::OK, body).into_response();
    let headers = res.headers_mut();
    headers.insert(
        HeaderName::from_static(APP_HEADER_NAME),
        HeaderValue::from_static(APP_HEADER_VALUE),
    );
    if let Ok(ct) = HeaderValue::from_str(entry.mime_type) {
        headers.insert(CONTENT_TYPE, ct);
    }
    if let Ok(cl) = HeaderValue::from_str(&content_len.to_string()) {
        headers.insert(CONTENT_LENGTH, cl);
    }
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(
        CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=300"),
    );
    res
}

pub(super) async fn get_app_icon(State(state): State<StandaloneGatewayState>) -> Response {
    with_app_headers(
        Json(AppIconResponse {
            icon: state.app_icon.current().as_str().to_string(),
        })
        .into_response(),
    )
}

pub(super) async fn set_app_icon(
    State(state): State<StandaloneGatewayState>,
    headers: HeaderMap,
    Json(input): Json<SetAppIconRequest>,
) -> Response {
    let trusted_standalone =
        has_valid_standalone_header(&headers) && has_valid_launch_token(&state, &headers);
    if !trusted_standalone
        && let Some(err_res) = super::security::check_app_session_error(&state, &headers).await
    {
        return err_res;
    }
    let Some(variant) = AppIconVariant::parse(&input.icon) else {
        return app_error(
            StatusCode::BAD_REQUEST,
            "invalid_icon",
            "Icon must be one of: cobalt, porcelain, obsidian, monolith",
        );
    };
    match state.app_icon.set_async(variant).await {
        Ok(saved) => with_app_headers(
            Json(AppIconResponse {
                icon: saved.as_str().to_string(),
            })
            .into_response(),
        ),
        Err(err) => {
            tracing::error!(error = %err, "failed to persist standalone app icon");
            app_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "storage_error",
                "Failed to persist app icon preference",
            )
        }
    }
}

pub(super) async fn app_auto_session(
    State(state): State<StandaloneGatewayState>,
    headers: HeaderMap,
) -> Response {
    if !has_valid_standalone_header(&headers) {
        return app_error(
            StatusCode::FORBIDDEN,
            "missing_app_header",
            "Auto-session requires the X-XMedia-App: standalone header",
        );
    }
    if !has_valid_launch_token(&state, &headers) {
        return app_error(
            StatusCode::FORBIDDEN,
            "invalid_launch_token",
            "Auto-session requires a valid standalone launch token",
        );
    }
    match state.local_engine.issue_auto_session().await {
        Ok(session) => {
            let cookie = state.local_engine.session_cookie_header(&session.token);
            let mut res = with_app_headers((StatusCode::OK, Json(session)).into_response());
            res.headers_mut().append(SET_COOKIE, cookie);
            res
        }
        Err(err) => {
            tracing::error!(error = %err, "failed to issue standalone auto-session");
            app_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "auto_session_failed",
                "Failed to issue local session",
            )
        }
    }
}

pub(super) async fn list_repositories(State(state): State<StandaloneGatewayState>) -> Response {
    let repositories = match state.repositories.read() {
        Ok(guard) => guard.list_summaries(),
        Err(_) => {
            return app_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "store_poisoned",
                "Repository store lock poisoned",
            );
        }
    };
    with_app_headers(Json(RepositoriesListResponse { repositories }).into_response())
}

async fn execute_repository_mutation<F>(
    state: &StandaloneGatewayState,
    op_label: &'static str,
    prepare: F,
) -> Result<(Option<RepositorySummaryDto>, Vec<RepositorySummaryDto>), Box<Response>>
where
    F: FnOnce(&RepositoryStore) -> Result<PendingRepositoryMutation, RepositoryStoreError>,
{
    let _write_guard = state.repositories_write_lock.lock().await;
    let pending = match state.repositories.read() {
        Ok(guard) => prepare(&guard).map_err(|err| Box::new(store_error_response(err)))?,
        Err(_) => {
            return Err(Box::new(app_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "store_poisoned",
                "Repository store lock poisoned",
            )));
        }
    };
    let persisted = match tokio::task::spawn_blocking(move || pending.persist()).await {
        Ok(Ok(p)) => p,
        Ok(Err(err)) => return Err(Box::new(store_error_response(err))),
        Err(err) => {
            tracing::error!(op = op_label, error = %err, "repository persist task failed");
            return Err(Box::new(app_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "storage_error",
                "Failed to persist repositories",
            )));
        }
    };
    match state.repositories.write() {
        Ok(mut guard) => Ok(guard.commit_mutation(persisted)),
        Err(_) => Err(Box::new(app_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "store_poisoned",
            "Repository store lock poisoned",
        ))),
    }
}

pub(super) async fn create_repository(
    State(state): State<StandaloneGatewayState>,
    Json(input): Json<CreateRepositoryInput>,
) -> Response {
    let (repository, repositories) =
        match execute_repository_mutation(&state, "create", |store| store.prepare_create(input))
            .await
        {
            Ok(res) => res,
            Err(err_res) => return *err_res,
        };
    let Some(repository) = repository else {
        return app_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "storage_error",
            "Failed to persist repositories",
        );
    };
    with_app_headers(
        (
            StatusCode::CREATED,
            Json(MutatedRepositoryResponse {
                repository,
                repositories,
            }),
        )
            .into_response(),
    )
}

pub(super) async fn update_repository(
    State(state): State<StandaloneGatewayState>,
    AxumPath(id): AxumPath<String>,
    Json(input): Json<UpdateRepositoryInput>,
) -> Response {
    let (repository, repositories) = match execute_repository_mutation(&state, "update", |store| {
        store.prepare_update(&id, input)
    })
    .await
    {
        Ok(res) => res,
        Err(err_res) => return *err_res,
    };
    let Some(repository) = repository else {
        return app_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "storage_error",
            "Failed to persist repositories",
        );
    };
    with_app_headers(
        Json(MutatedRepositoryResponse {
            repository,
            repositories,
        })
        .into_response(),
    )
}

pub(super) async fn delete_repository(
    State(state): State<StandaloneGatewayState>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    let (_, repositories) = match execute_repository_mutation(&state, "delete", |store| {
        store.prepare_delete(&id)
    })
    .await
    {
        Ok(res) => res,
        Err(err_res) => return *err_res,
    };
    with_app_headers(Json(RepositoriesListResponse { repositories }).into_response())
}

pub(super) async fn test_repository(
    State(state): State<StandaloneGatewayState>,
    Json(input): Json<TestRepositoryRequest>,
) -> Response {
    let username = input.username.unwrap_or_default();
    let mut password = input.password.unwrap_or_default();
    if password.is_empty()
        && let Some(repository_id) = &input.repository_id
        && let Ok(guard) = state.repositories.read()
        && let Some(existing) = guard.get(repository_id)
        && !existing.password.is_empty()
    {
        let input_norm = match normalize_repository_url(&input.url) {
            Ok(u) => u,
            Err(err) => return store_error_response(err),
        };
        let (Ok(input_parsed), Ok(existing_parsed)) =
            (Url::parse(&input_norm), Url::parse(&existing.url))
        else {
            return app_error(
                StatusCode::BAD_REQUEST,
                "invalid_url",
                "Invalid repository URL",
            );
        };
        if !is_same_origin(&input_parsed, &existing_parsed) {
            return app_error(
                StatusCode::BAD_REQUEST,
                "origin_mismatch",
                "Cannot reuse stored credentials when testing a different origin",
            );
        }
        password = existing.password;
    }

    let response = match input.protocol {
        RepositoryProtocol::Opds => {
            let res = state
                .opds
                .test_opds(&input.url, &username, &password, input.allow_insecure_tls)
                .await;
            let detail = if res.ok {
                let ver = res.opds_version.as_deref().unwrap_or("1.2");
                let title = res.title.as_deref().unwrap_or("OPDS Catalog");
                let count = res.entry_count.unwrap_or(0);
                Some(format!("OPDS {ver} · {title} ({count})"))
            } else {
                None
            };
            TestRepositoryResponse {
                ok: res.ok,
                latency_ms: res.latency_ms,
                protocol: RepositoryProtocol::Opds,
                detail,
                error: res.error,
            }
        }
        RepositoryProtocol::Subsonic => {
            let res = state
                .subsonic
                .test_subsonic(&input.url, &username, &password, input.allow_insecure_tls)
                .await;
            let detail = if res.ok {
                let label = if res.open_subsonic.unwrap_or(false) {
                    "OpenSubsonic"
                } else {
                    "Subsonic"
                };
                match res.server_version.as_deref() {
                    Some(v) if !v.is_empty() => Some(format!("{label} {v}")),
                    _ => Some(label.to_string()),
                }
            } else {
                None
            };
            TestRepositoryResponse {
                ok: res.ok,
                latency_ms: res.latency_ms,
                protocol: RepositoryProtocol::Subsonic,
                detail,
                error: res.error,
            }
        }
        RepositoryProtocol::Jellyfin => {
            let res = state
                .jellyfin
                .test_jellyfin(&input.url, &username, &password, input.allow_insecure_tls)
                .await;
            let detail = if res.ok {
                match (res.server_name.as_deref(), res.server_version.as_deref()) {
                    (Some(name), Some(ver)) => Some(format!("Jellyfin {ver} · {name}")),
                    (Some(name), None) => Some(format!("Jellyfin · {name}")),
                    (None, Some(ver)) => Some(format!("Jellyfin {ver}")),
                    (None, None) => Some("Jellyfin".to_string()),
                }
            } else {
                None
            };
            TestRepositoryResponse {
                ok: res.ok,
                latency_ms: res.latency_ms,
                protocol: RepositoryProtocol::Jellyfin,
                detail,
                error: res.error,
            }
        }
    };

    if response.ok
        && let Some(repository_id) = &input.repository_id
    {
        mark_repository_ok(&state, repository_id);
    }

    with_app_headers(Json(response).into_response())
}
