use std::collections::HashMap;
use std::convert::Infallible;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::{FromRef, Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post, put};
use axum::{Json, Router};
use futures_core::Stream;
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::{RwLock, mpsc};
use uuid::Uuid;
use xmedia_core::Db;
use xmedia_core::application::activity::{
    ActivityDayDto, ActivityHeatmapDto, ActivityHeatmapQuery, ActivityService, RecordActivityInput,
};
use xmedia_core::application::auth::AuthService;
use xmedia_core::application::bindings::MediaBindingService;
use xmedia_core::application::dto::{
    ChangePasswordInput, CreateLibraryInput, CreateUserInput, FfmpegStatusDto, LibraryDto,
    LoginInput, PairTicketDto, PingResponseDto, RedeemPairTicketInput, RenameLibraryInput,
    SetupAdminInput, SetupStatusDto, SystemCapabilitiesDto, UpdateUserInput, UserDto,
};
use xmedia_core::application::library::LibraryService;
use xmedia_core::application::ports::{ByteRangeSpec, SystemEvent};
use xmedia_core::domain::error::DomainError;
use xmedia_core::domain::library::{LibraryId, LibraryKind, MediaKind, ScanStatus};
use xmedia_core::domain::repository::LibraryRepository;
use xmedia_core::domain::sync::{
    SyncExchangeRequest, SyncExchangeResponse, SyncInfoDto, SyncMediaCheckRequest,
    SyncMediaCheckResponse,
};
use xmedia_core::domain::user::{User, UserId, UserPreferences};
use xmedia_core::http::{
    AUTH_COOKIE_NAME, ApiError, ApiResult, ClientIp, PeerIp, attach_cookie, clear_cookie,
    core_fonts_router, error_json_response, extract_peer_ip, session_cookie, verify_cookie_csrf,
};
use xmedia_core::infra::events::BroadcastEventHub;
use xmedia_core::infra::ffmpeg::FfmpegToolkit;
use xmedia_core::infra::fonts::FsFontStore;
use xmedia_core::infra::host_discovery::{
    HostAddressesResponseDto, build_candidate_urls, discover_local_network_ips,
};
use xmedia_core::infra::storage_guard::{
    BackupSnapshotDto, BackupStatusDto, cancel_staged_sqlite_restore, create_sqlite_hot_backup,
    delete_sqlite_backup, list_sqlite_backups, resolve_sqlite_backup_download_path,
    stage_sqlite_restore, validate_backup_filename,
};
use xmedia_core::infra::stream::open_file_range_stream_spec;

const FFMPEG_STATUS_CACHE_TTL: Duration = Duration::from_secs(60);
const MAX_SSE_STREAMS_PER_USER: usize = 8;

#[derive(Clone, Default)]
pub struct SseConnectionLimiter {
    counts: Arc<Mutex<HashMap<UserId, usize>>>,
}

impl SseConnectionLimiter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn active_connections(&self) -> usize {
        self.counts
            .lock()
            .map(|guard| guard.values().copied().sum())
            .unwrap_or(0)
    }

    pub fn try_acquire(&self, user_id: UserId) -> Option<SseConnectionPermit> {
        let mut guard = self.counts.lock().ok()?;
        let count = guard.entry(user_id).or_insert(0);
        if *count >= MAX_SSE_STREAMS_PER_USER {
            return None;
        }
        *count += 1;
        Some(SseConnectionPermit {
            counts: self.counts.clone(),
            user_id,
        })
    }
}

pub struct SseConnectionPermit {
    counts: Arc<Mutex<HashMap<UserId, usize>>>,
    user_id: UserId,
}

impl Drop for SseConnectionPermit {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.counts.lock()
            && let Some(count) = guard.get_mut(&self.user_id)
        {
            if *count <= 1 {
                guard.remove(&self.user_id);
            } else {
                *count -= 1;
            }
        }
    }
}

#[derive(Clone)]
struct CachedFfmpegStatus {
    status: FfmpegStatusDto,
    fetched_at: Instant,
}

#[derive(Clone, Default)]
pub struct FfmpegStatusCache {
    inner: Arc<RwLock<Option<CachedFfmpegStatus>>>,
}

impl FfmpegStatusCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn get_or_refresh(&self, ffmpeg: &FfmpegToolkit) -> FfmpegStatusDto {
        self.get_or_refresh_with_ttl(ffmpeg, FFMPEG_STATUS_CACHE_TTL)
            .await
    }

    async fn get_or_refresh_with_ttl(
        &self,
        ffmpeg: &FfmpegToolkit,
        ttl: Duration,
    ) -> FfmpegStatusDto {
        {
            let guard = self.inner.read().await;
            if let Some(entry) = guard.as_ref()
                && entry.fetched_at.elapsed() < ttl
            {
                return entry.status.clone();
            }
        }
        let mut guard = self.inner.write().await;
        if let Some(entry) = guard.as_ref()
            && entry.fetched_at.elapsed() < ttl
        {
            return entry.status.clone();
        }
        let status = ffmpeg.check_status().await;
        *guard = Some(CachedFfmpegStatus {
            status: status.clone(),
            fetched_at: Instant::now(),
        });
        status
    }
}

#[derive(Clone)]
pub struct GatewayState {
    pub host_id: String,
    pub auth: Arc<AuthService>,
    pub libraries: Arc<LibraryService>,
    pub libraries_repo: Arc<dyn LibraryRepository>,
    pub bindings: Arc<MediaBindingService>,
    pub activity: Arc<ActivityService>,
    pub sync: Arc<crate::sync::SyncService>,
    pub fonts: Arc<FsFontStore>,
    pub events: Arc<BroadcastEventHub>,
    pub sse_limiter: SseConnectionLimiter,
    pub ffmpeg: FfmpegToolkit,
    pub ffmpeg_status_cache: FfmpegStatusCache,
    pub enabled_modules: Arc<Vec<MediaKind>>,
    pub external_web_dir: Option<PathBuf>,
    pub db: Db,
    pub database_url: String,
    pub backups_dir: PathBuf,
    pub shutdown_rx: tokio::sync::watch::Receiver<bool>,
}

impl FromRef<GatewayState> for Arc<AuthService> {
    fn from_ref(state: &GatewayState) -> Self {
        state.auth.clone()
    }
}

impl FromRef<GatewayState> for Arc<FsFontStore> {
    fn from_ref(state: &GatewayState) -> Self {
        state.fonts.clone()
    }
}

pub use xmedia_core::http::WebAuth as CoreWebAuth;

pub fn core_api_router() -> Router<GatewayState> {
    Router::new()
        .route("/ping", get(system_ping))
        .route("/host/addresses", get(host_addresses))
        .route("/auth/setup-status", get(setup_status))
        .route("/auth/setup", post(setup_admin))
        .route("/auth/login", post(login))
        .route("/auth/logout", post(logout))
        .route("/auth/me", get(get_me))
        .route("/auth/preferences", put(update_preferences))
        .route("/auth/password", post(change_password))
        .route("/auth/rotate-api-key", post(rotate_api_key))
        .route("/auth/pair-ticket", post(create_pair_ticket))
        .route("/auth/pair-redeem", post(redeem_pair_ticket))
        .route("/users", get(list_users).post(create_user))
        .route("/users/{id}", patch(update_user).delete(delete_user))
        .route("/libraries", get(list_libraries).post(create_library))
        .route(
            "/libraries/{id}",
            get(get_library)
                .patch(rename_library)
                .delete(delete_library),
        )
        .route("/libraries/{id}/scan", post(trigger_library_scan))
        .route("/system/capabilities", get(system_capabilities))
        .route("/system/overview", get(system_overview))
        .route("/system/metrics", get(system_metrics))
        .route(
            "/system/backups",
            get(list_system_backups).post(create_system_backup),
        )
        .route("/system/backups/{name}", delete(delete_system_backup))
        .route(
            "/system/backups/{name}/download",
            get(download_system_backup),
        )
        .route(
            "/system/backups/{name}/restore",
            post(stage_system_backup_restore),
        )
        .route(
            "/system/backups-restore",
            delete(cancel_system_backup_restore),
        )
        .route("/activity/heartbeat", post(record_activity_heartbeat))
        .route("/activity/heatmap", get(get_activity_heatmap))
        .route("/sync/info", get(get_sync_info))
        .route("/sync/exchange", post(post_sync_exchange))
        .route("/sync/media/check", post(post_sync_media_check))
        .route("/events/stream", get(events_stream))
        .merge(core_fonts_router())
}

#[derive(Serialize)]
struct OkResponse {
    ok: bool,
}

#[derive(Deserialize, Default)]
struct LibraryFilterParams {
    media_kind: Option<String>,
}

#[derive(Serialize)]
pub struct DomainStatSummary {
    pub media_kind: MediaKind,
    pub library_count: usize,
    pub item_count: u64,
    pub scanning: bool,
}

#[derive(Serialize)]
pub struct SystemOverviewDto {
    pub capabilities: SystemCapabilitiesDto,
    pub domains: Vec<DomainStatSummary>,
    pub libraries: Vec<LibraryDto>,
}

async fn setup_status(State(state): State<GatewayState>) -> ApiResult<Json<SetupStatusDto>> {
    Ok(Json(state.auth.setup_status().await?))
}

async fn setup_admin(
    State(state): State<GatewayState>,
    PeerIp(peer_ip): PeerIp,
    headers: HeaderMap,
    Json(input): Json<SetupAdminInput>,
) -> ApiResult<Response> {
    let session = state.auth.setup_initial_admin(input).await?;
    let cookie = session_cookie(
        &session.token,
        state.auth.token_ttl_seconds(),
        &headers,
        peer_ip,
    );
    let res = (StatusCode::CREATED, Json(session)).into_response();
    Ok(attach_cookie(res, cookie))
}

async fn login(
    State(state): State<GatewayState>,
    ClientIp(client_ip): ClientIp,
    PeerIp(peer_ip): PeerIp,
    headers: HeaderMap,
    Json(input): Json<LoginInput>,
) -> ApiResult<Response> {
    let session = state
        .auth
        .login(&input.username, &input.password, client_ip)
        .await?;
    let cookie = session_cookie(
        &session.token,
        state.auth.token_ttl_seconds(),
        &headers,
        peer_ip,
    );
    let res = (StatusCode::OK, Json(session)).into_response();
    Ok(attach_cookie(res, cookie))
}

async fn logout(State(state): State<GatewayState>, req: axum::extract::Request) -> Response {
    let (parts, _) = req.into_parts();
    let headers = &parts.headers;
    let mut has_bearer = false;
    if let Some(auth_val) = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        let trimmed = auth_val.trim();
        if trimmed.len() >= 7 && trimmed[..7].eq_ignore_ascii_case("bearer ") {
            let tok = trimmed[7..].trim();
            if !tok.is_empty() {
                has_bearer = true;
                state.auth.revoke_jwt_token(tok);
            }
        }
    }
    if !has_bearer
        && headers.contains_key(axum::http::header::COOKIE)
        && let Err(err) = verify_cookie_csrf(&parts)
    {
        return ApiError(err).into_response();
    }
    for cookie_hdr in headers.get_all(axum::http::header::COOKIE) {
        if let Ok(cookie_str) = cookie_hdr.to_str() {
            for pair in cookie_str.split(';') {
                if let Some((k, v)) = pair.trim().split_once('=') {
                    let key = k.trim();
                    if key == AUTH_COOKIE_NAME || key == "xmedia_session" {
                        let tok = v.trim();
                        if !tok.is_empty() {
                            state.auth.revoke_jwt_token(tok);
                        }
                    }
                }
            }
        }
    }
    let cookie = clear_cookie(headers, extract_peer_ip(&parts));
    let res = Json(OkResponse { ok: true }).into_response();
    attach_cookie(res, cookie)
}

async fn get_sync_info(
    State(state): State<GatewayState>,
    CoreWebAuth(user): CoreWebAuth,
) -> ApiResult<Json<SyncInfoDto>> {
    Ok(Json(state.sync.sync_info(&user).await?))
}

async fn post_sync_exchange(
    State(state): State<GatewayState>,
    CoreWebAuth(user): CoreWebAuth,
    Json(input): Json<SyncExchangeRequest>,
) -> ApiResult<Json<SyncExchangeResponse>> {
    Ok(Json(state.sync.exchange_as_server(&user, input).await?))
}

async fn post_sync_media_check(
    State(state): State<GatewayState>,
    CoreWebAuth(user): CoreWebAuth,
    Json(input): Json<SyncMediaCheckRequest>,
) -> ApiResult<Json<SyncMediaCheckResponse>> {
    Ok(Json(state.sync.check_and_bind_media(&user, input).await?))
}
async fn get_me(CoreWebAuth(user): CoreWebAuth) -> Json<UserDto> {
    Json(UserDto::from(user))
}

async fn update_preferences(
    State(state): State<GatewayState>,
    CoreWebAuth(user): CoreWebAuth,
    Json(prefs): Json<UserPreferences>,
) -> ApiResult<Json<UserDto>> {
    Ok(Json(state.auth.update_preferences(&user, prefs).await?))
}

async fn change_password(
    State(state): State<GatewayState>,
    CoreWebAuth(user): CoreWebAuth,
    ClientIp(client_ip): ClientIp,
    PeerIp(peer_ip): PeerIp,
    headers: HeaderMap,
    Json(input): Json<ChangePasswordInput>,
) -> ApiResult<Response> {
    let session = state
        .auth
        .change_own_password(&user, input, client_ip)
        .await?;
    let cookie = session_cookie(
        &session.token,
        state.auth.token_ttl_seconds(),
        &headers,
        peer_ip,
    );
    let res = (StatusCode::OK, Json(session)).into_response();
    Ok(attach_cookie(res, cookie))
}

fn extract_request_scheme_and_host(
    headers: &HeaderMap,
    peer_ip: Option<std::net::IpAddr>,
) -> (&'static str, Option<(String, Option<u16>)>) {
    let trust_fwd = peer_ip.is_some_and(|ip| ip.to_canonical().is_loopback())
        || std::env::var("XMEDIA_TRUST_PROXY")
            .ok()
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("true") || v.trim() == "1");
    let is_https = trust_fwd
        && headers
            .get("x-forwarded-proto")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.split(',').next())
            .is_some_and(|p| p.trim().eq_ignore_ascii_case("https"));
    let scheme = if is_https { "https" } else { "http" };

    let raw_host = if trust_fwd {
        headers
            .get("x-forwarded-host")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.split(',').next())
            .map(str::trim)
            .filter(|s| !s.is_empty())
    } else {
        None
    }
    .or_else(|| {
        headers
            .get(header::HOST)
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|s| !s.is_empty())
    });

    let parsed = raw_host
        .and_then(|h| h.parse::<axum::http::uri::Authority>().ok())
        .filter(|a| !a.as_str().contains('@'))
        .map(|a| {
            (
                a.host().trim_end_matches('.').to_ascii_lowercase(),
                a.port_u16(),
            )
        });
    (scheme, parsed)
}

async fn system_ping(State(state): State<GatewayState>) -> Json<PingResponseDto> {
    Json(PingResponseDto {
        ok: true,
        host_id: state.host_id.clone(),
        version: env!("CARGO_PKG_VERSION").to_string(),
    })
}

async fn host_addresses(
    State(state): State<GatewayState>,
    CoreWebAuth(_user): CoreWebAuth,
    PeerIp(peer_ip): PeerIp,
    headers: HeaderMap,
) -> ApiResult<Json<HostAddressesResponseDto>> {
    let (scheme, host_port) = extract_request_scheme_and_host(&headers, peer_ip);
    let discovered = tokio::task::spawn_blocking(discover_local_network_ips)
        .await
        .unwrap_or_default();
    let req_ref = host_port.as_ref().map(|(h, p)| (h.as_str(), *p));
    let addresses = build_candidate_urls(scheme, req_ref, &discovered);
    Ok(Json(HostAddressesResponseDto {
        host_id: state.host_id.clone(),
        addresses,
    }))
}

async fn create_pair_ticket(
    State(state): State<GatewayState>,
    CoreWebAuth(user): CoreWebAuth,
    PeerIp(peer_ip): PeerIp,
    headers: HeaderMap,
) -> ApiResult<(StatusCode, Json<PairTicketDto>)> {
    let (ticket, expires_in_secs) = state.auth.issue_pair_ticket(&user).await?;
    let (scheme, host_port) = extract_request_scheme_and_host(&headers, peer_ip);
    let discovered = tokio::task::spawn_blocking(discover_local_network_ips)
        .await
        .unwrap_or_default();
    let req_ref = host_port.as_ref().map(|(h, p)| (h.as_str(), *p));
    let candidate_urls = build_candidate_urls(scheme, req_ref, &discovered)
        .into_iter()
        .map(|c| c.url)
        .collect();
    Ok((
        StatusCode::CREATED,
        Json(PairTicketDto {
            ticket,
            expires_in_secs,
            host_id: state.host_id.clone(),
            candidate_urls,
        }),
    ))
}

async fn redeem_pair_ticket(
    State(state): State<GatewayState>,
    ClientIp(client_ip): ClientIp,
    PeerIp(peer_ip): PeerIp,
    headers: HeaderMap,
    Json(input): Json<RedeemPairTicketInput>,
) -> ApiResult<Response> {
    let session = state
        .auth
        .redeem_pair_ticket(&input.ticket, client_ip)
        .await?;
    let cookie = session_cookie(
        &session.token,
        state.auth.token_ttl_seconds(),
        &headers,
        peer_ip,
    );
    let res = (StatusCode::OK, Json(session)).into_response();
    Ok(attach_cookie(res, cookie))
}

async fn rotate_api_key(
    State(state): State<GatewayState>,
    CoreWebAuth(user): CoreWebAuth,
) -> ApiResult<Json<UserDto>> {
    Ok(Json(state.auth.rotate_api_key(&user).await?))
}

async fn list_users(
    State(state): State<GatewayState>,
    CoreWebAuth(user): CoreWebAuth,
) -> ApiResult<Json<Vec<UserDto>>> {
    Ok(Json(state.auth.list_users(&user).await?))
}

async fn create_user(
    State(state): State<GatewayState>,
    CoreWebAuth(user): CoreWebAuth,
    Json(input): Json<CreateUserInput>,
) -> ApiResult<(StatusCode, Json<UserDto>)> {
    let created = state.auth.create_user(&user, input).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

async fn update_user(
    State(state): State<GatewayState>,
    CoreWebAuth(user): CoreWebAuth,
    Path(id): Path<Uuid>,
    Json(input): Json<UpdateUserInput>,
) -> ApiResult<Json<UserDto>> {
    Ok(Json(
        state.auth.update_user(&user, UserId(id), input).await?,
    ))
}

async fn delete_user(
    State(state): State<GatewayState>,
    CoreWebAuth(user): CoreWebAuth,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<OkResponse>> {
    state.auth.delete_user(&user, UserId(id)).await?;
    Ok(Json(OkResponse { ok: true }))
}

fn redact_scan_message_for_non_admin(message: &str) -> String {
    match message.trim() {
        "library deleted"
        | "scan interrupted by server restart"
        | "library scan aborted or terminated unexpectedly"
        | "library scan finished without reporting completion" => message.to_string(),
        _ => "library scan failed".to_string(),
    }
}

fn redact_library_for_non_admin(lib: &mut LibraryDto) {
    if let LibraryKind::LocalMount { root_path } = &mut lib.kind {
        root_path.clear();
    }
    if let ScanStatus::Failed { message } = &mut lib.scan_status {
        *message = redact_scan_message_for_non_admin(message);
    }
}

fn sanitize_sse_event_for_role(mut event: SystemEvent, is_admin: bool) -> SystemEvent {
    if !is_admin && let SystemEvent::LibraryScanFailed { message, .. } = &mut event {
        *message = redact_scan_message_for_non_admin(message);
    }
    event
}

async fn list_libraries(
    State(state): State<GatewayState>,
    CoreWebAuth(user): CoreWebAuth,
    Query(q): Query<LibraryFilterParams>,
) -> ApiResult<Json<Vec<LibraryDto>>> {
    let kind = match q.media_kind.as_deref() {
        Some(raw) if !raw.trim().is_empty() => Some(MediaKind::parse(raw)?),
        _ => None,
    };
    let mut libs = state.libraries.list_libraries(kind).await?;
    if !user.role.is_admin() {
        for lib in &mut libs {
            redact_library_for_non_admin(lib);
        }
    }
    Ok(Json(libs))
}

async fn get_library(
    State(state): State<GatewayState>,
    CoreWebAuth(user): CoreWebAuth,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<LibraryDto>> {
    let mut lib = state.libraries.get_library(LibraryId(id)).await?;
    if !user.role.is_admin() {
        redact_library_for_non_admin(&mut lib);
    }
    Ok(Json(lib))
}

async fn create_library(
    State(state): State<GatewayState>,
    CoreWebAuth(user): CoreWebAuth,
    Json(input): Json<CreateLibraryInput>,
) -> ApiResult<(StatusCode, Json<LibraryDto>)> {
    let dto = state.libraries.create_local_mount(&user, input).await?;
    Ok((StatusCode::CREATED, Json(dto)))
}

async fn rename_library(
    State(state): State<GatewayState>,
    CoreWebAuth(user): CoreWebAuth,
    Path(id): Path<Uuid>,
    Json(input): Json<RenameLibraryInput>,
) -> ApiResult<Json<LibraryDto>> {
    Ok(Json(
        state
            .libraries
            .rename_library(&user, LibraryId(id), input)
            .await?,
    ))
}

async fn delete_library(
    State(state): State<GatewayState>,
    CoreWebAuth(user): CoreWebAuth,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<OkResponse>> {
    state.libraries.delete_library(&user, LibraryId(id)).await?;
    Ok(Json(OkResponse { ok: true }))
}

async fn trigger_library_scan(
    State(state): State<GatewayState>,
    CoreWebAuth(user): CoreWebAuth,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<LibraryDto>> {
    Ok(Json(
        state.libraries.trigger_scan(&user, LibraryId(id)).await?,
    ))
}

async fn system_capabilities(
    State(state): State<GatewayState>,
) -> ApiResult<Json<SystemCapabilitiesDto>> {
    let mut ffmpeg = state
        .ffmpeg_status_cache
        .get_or_refresh(&state.ffmpeg)
        .await;
    // Omit raw FFmpeg version banner on the unauthenticated capabilities endpoint.
    ffmpeg.ffmpeg_version = None;
    Ok(Json(SystemCapabilitiesDto {
        host_id: state.host_id.clone(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        modules: (*state.enabled_modules).clone(),
        ffmpeg,
    }))
}

async fn system_overview(
    State(state): State<GatewayState>,
    CoreWebAuth(user): CoreWebAuth,
) -> ApiResult<Json<SystemOverviewDto>> {
    let ffmpeg = state
        .ffmpeg_status_cache
        .get_or_refresh(&state.ffmpeg)
        .await;
    let mut libraries = state.libraries.list_libraries(None).await?;
    let mut domains = Vec::with_capacity(state.enabled_modules.len());

    for &kind in state.enabled_modules.iter() {
        let matching: Vec<&LibraryDto> =
            libraries.iter().filter(|l| l.media_kind == kind).collect();
        let item_count = state.bindings.count_bound_items(user.id, kind).await?;
        let scanning = matching.iter().any(|l| l.scan_status.is_scanning());
        domains.push(DomainStatSummary {
            media_kind: kind,
            library_count: matching.len(),
            item_count,
            scanning,
        });
    }

    if !user.role.is_admin() {
        for lib in &mut libraries {
            redact_library_for_non_admin(lib);
        }
    }

    Ok(Json(SystemOverviewDto {
        capabilities: SystemCapabilitiesDto {
            host_id: state.host_id.clone(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            modules: (*state.enabled_modules).clone(),
            ffmpeg,
        },
        domains,
        libraries,
    }))
}

fn require_admin_user(user: &User) -> Result<(), DomainError> {
    if user.role.is_admin() {
        Ok(())
    } else {
        Err(DomainError::Forbidden(
            "administrator privileges required".into(),
        ))
    }
}

#[derive(Deserialize, Default)]
struct MetricsQueryParams {
    format: Option<String>,
}

#[derive(Serialize)]
pub struct SystemMetricsDto {
    pub zip_index_cache: xmedia_formats::ZipIndexCacheStats,
    pub thumbnail_cache: xmedia_core::infra::thumbnail::ThumbnailCacheStats,
    pub js_bytecode_cache: xmedia_source::js_runtime::JsBytecodeCacheStats,
    pub http_client_cache: xmedia_source::http::HttpClientCacheStats,
    pub sse_active_connections: usize,
}

impl SystemMetricsDto {
    fn to_prometheus_text(&self) -> String {
        format!(
            "# HELP xmedia_zip_index_cache_archives Number of cached ZIP/EPUB/CBZ archive indexes.\n\
             # TYPE xmedia_zip_index_cache_archives gauge\n\
             xmedia_zip_index_cache_archives {}\n\
             # HELP xmedia_zip_index_cache_hits_total Total ZIP index cache hits.\n\
             # TYPE xmedia_zip_index_cache_hits_total counter\n\
             xmedia_zip_index_cache_hits_total {}\n\
             # HELP xmedia_zip_index_cache_misses_total Total ZIP index cache misses.\n\
             # TYPE xmedia_zip_index_cache_misses_total counter\n\
             xmedia_zip_index_cache_misses_total {}\n\
             # HELP xmedia_thumbnail_cache_hits_total Total disk thumbnail cache hits.\n\
             # TYPE xmedia_thumbnail_cache_hits_total counter\n\
             xmedia_thumbnail_cache_hits_total {}\n\
             # HELP xmedia_thumbnail_cache_misses_total Total disk thumbnail cache misses.\n\
             # TYPE xmedia_thumbnail_cache_misses_total counter\n\
             xmedia_thumbnail_cache_misses_total {}\n\
             # HELP xmedia_thumbnail_singleflight_coalesced_total Concurrent thumbnail misses coalesced via single-flight.\n\
             # TYPE xmedia_thumbnail_singleflight_coalesced_total counter\n\
             xmedia_thumbnail_singleflight_coalesced_total {}\n\
             # HELP xmedia_js_bytecode_cache_modules Number of compiled QuickJS ESM modules cached.\n\
             # TYPE xmedia_js_bytecode_cache_modules gauge\n\
             xmedia_js_bytecode_cache_modules {}\n\
             # HELP xmedia_js_bytecode_cache_hits_total Total QuickJS ESM bytecode cache hits.\n\
             # TYPE xmedia_js_bytecode_cache_hits_total counter\n\
             xmedia_js_bytecode_cache_hits_total {}\n\
             # HELP xmedia_js_bytecode_cache_misses_total Total QuickJS ESM bytecode cache misses.\n\
             # TYPE xmedia_js_bytecode_cache_misses_total counter\n\
             xmedia_js_bytecode_cache_misses_total {}\n\
             # HELP xmedia_http_client_cache_entries Total cached reqwest HTTP client pools.\n\
             # TYPE xmedia_http_client_cache_entries gauge\n\
             xmedia_http_client_cache_entries {}\n\
             # HELP xmedia_http_client_cache_hits_total Total HTTP client pool cache hits.\n\
             # TYPE xmedia_http_client_cache_hits_total counter\n\
             xmedia_http_client_cache_hits_total {}\n\
             # HELP xmedia_sse_active_connections Currently open SSE event streams.\n\
             # TYPE xmedia_sse_active_connections gauge\n\
             xmedia_sse_active_connections {}\n",
            self.zip_index_cache.cached_archives,
            self.zip_index_cache.hits,
            self.zip_index_cache.misses,
            self.thumbnail_cache.disk_hits,
            self.thumbnail_cache.disk_misses,
            self.thumbnail_cache.singleflight_coalesced,
            self.js_bytecode_cache.cached_modules,
            self.js_bytecode_cache.hits,
            self.js_bytecode_cache.misses,
            self.http_client_cache.blocking_entries
                + self.http_client_cache.no_redirect_blocking_entries
                + self.http_client_cache.async_entries,
            self.http_client_cache.hits,
            self.sse_active_connections,
        )
    }
}

async fn system_metrics(
    State(state): State<GatewayState>,
    CoreWebAuth(user): CoreWebAuth,
    Query(params): Query<MetricsQueryParams>,
) -> ApiResult<Response> {
    require_admin_user(&user)?;
    let metrics = SystemMetricsDto {
        zip_index_cache: xmedia_formats::zip_index_cache_stats(),
        thumbnail_cache: xmedia_core::infra::thumbnail::thumbnail_cache_stats(),
        js_bytecode_cache: xmedia_source::js_runtime::js_bytecode_cache_stats(),
        http_client_cache: xmedia_source::http::http_client_cache_stats(),
        sse_active_connections: state.sse_limiter.active_connections(),
    };
    if params
        .format
        .as_deref()
        .is_some_and(|f| f.eq_ignore_ascii_case("prometheus"))
    {
        let mut res = Response::new(Body::from(metrics.to_prometheus_text()));
        *res.status_mut() = StatusCode::OK;
        res.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/plain; version=0.0.4; charset=utf-8"),
        );
        return Ok(res);
    }
    Ok(Json(metrics).into_response())
}

async fn list_system_backups(
    State(state): State<GatewayState>,
    CoreWebAuth(user): CoreWebAuth,
) -> ApiResult<Json<BackupStatusDto>> {
    require_admin_user(&user)?;
    let status = list_sqlite_backups(&state.backups_dir, &state.database_url).await?;
    Ok(Json(status))
}

async fn create_system_backup(
    State(state): State<GatewayState>,
    CoreWebAuth(user): CoreWebAuth,
) -> ApiResult<(StatusCode, Json<BackupSnapshotDto>)> {
    require_admin_user(&user)?;
    let snap = create_sqlite_hot_backup(&state.db, &state.database_url, &state.backups_dir).await?;
    Ok((StatusCode::CREATED, Json(snap)))
}

async fn download_system_backup(
    State(state): State<GatewayState>,
    CoreWebAuth(user): CoreWebAuth,
    Path(name): Path<String>,
) -> ApiResult<Response> {
    require_admin_user(&user)?;
    let clean_name = validate_backup_filename(&name)?.to_string();
    let backups_dir = state.backups_dir.clone();
    let name_for_resolve = clean_name.clone();
    let file_path = tokio::task::spawn_blocking(move || {
        resolve_sqlite_backup_download_path(&backups_dir, &name_for_resolve)
    })
    .await
    .map_err(|e| DomainError::Storage(format!("failed to resolve backup file: {e}")))??;

    let stream = open_file_range_stream_spec(&file_path, ByteRangeSpec::Full).await?;
    let disposition = format!("attachment; filename=\"{clean_name}\"");
    let mut res = Response::new(Body::from_stream(stream.stream));
    *res.status_mut() = StatusCode::OK;
    res.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/vnd.sqlite3"),
    );
    if let Ok(len_hdr) = HeaderValue::from_str(&stream.total_size.to_string()) {
        res.headers_mut().insert(header::CONTENT_LENGTH, len_hdr);
    }
    if let Ok(disp_hdr) = HeaderValue::from_str(&disposition) {
        res.headers_mut()
            .insert(header::CONTENT_DISPOSITION, disp_hdr);
    }
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(res)
}

async fn stage_system_backup_restore(
    State(state): State<GatewayState>,
    CoreWebAuth(user): CoreWebAuth,
    Path(name): Path<String>,
) -> ApiResult<Json<BackupStatusDto>> {
    require_admin_user(&user)?;
    let status = stage_sqlite_restore(&state.backups_dir, &state.database_url, &name).await?;
    Ok(Json(status))
}

async fn cancel_system_backup_restore(
    State(state): State<GatewayState>,
    CoreWebAuth(user): CoreWebAuth,
) -> ApiResult<Json<BackupStatusDto>> {
    require_admin_user(&user)?;
    let status = cancel_staged_sqlite_restore(&state.backups_dir, &state.database_url).await?;
    Ok(Json(status))
}

async fn delete_system_backup(
    State(state): State<GatewayState>,
    CoreWebAuth(user): CoreWebAuth,
    Path(name): Path<String>,
) -> ApiResult<Json<BackupStatusDto>> {
    require_admin_user(&user)?;
    let status = delete_sqlite_backup(&state.backups_dir, &state.database_url, &name).await?;
    Ok(Json(status))
}

struct SseEventStream {
    rx: mpsc::Receiver<Result<Event, Infallible>>,
    _permit: Option<SseConnectionPermit>,
}

impl Stream for SseEventStream {
    type Item = Result<Event, Infallible>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.rx.poll_recv(cx)
    }
}

fn spawn_sse_event_stream(
    mut rx: tokio::sync::broadcast::Receiver<SystemEvent>,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
    initial_events: Vec<SystemEvent>,
    resync_modules: Vec<MediaKind>,
    is_admin: bool,
    permit: Option<SseConnectionPermit>,
) -> SseEventStream {
    let (tx, stream_rx) = mpsc::channel::<Result<Event, Infallible>>(64);
    tokio::spawn(async move {
        if *shutdown_rx.borrow() {
            return;
        }
        for ev in initial_events {
            let safe_ev = sanitize_sse_event_for_role(ev, is_admin);
            let Ok(event) = Event::default().json_data(&safe_ev) else {
                continue;
            };
            tokio::select! {
                biased;
                _ = shutdown_rx.changed() => return,
                sent = tx.send(Ok(event)) => {
                    if sent.is_err() {
                        return;
                    }
                }
            }
        }
        loop {
            tokio::select! {
                biased;
                _ = shutdown_rx.changed() => break,
                _ = tx.closed() => break,
                recv = rx.recv() => match recv {
                    Ok(event) => {
                        let safe_ev = sanitize_sse_event_for_role(event, is_admin);
                        let Ok(sse_event) = Event::default().json_data(&safe_ev) else {
                            continue;
                        };
                        if tx.send(Ok(sse_event)).await.is_err() {
                            break;
                        }
                    }
                    Err(RecvError::Lagged(_)) => {
                        for &media_kind in &resync_modules {
                            let resync = SystemEvent::MediaChanged { media_kind };
                            let Ok(sse_event) = Event::default().json_data(&resync) else {
                                continue;
                            };
                            if tx.send(Ok(sse_event)).await.is_err() {
                                return;
                            }
                        }
                    }
                    Err(RecvError::Closed) => break,
                }
            }
        }
    });
    SseEventStream {
        rx: stream_rx,
        _permit: permit,
    }
}

async fn record_activity_heartbeat(
    State(state): State<GatewayState>,
    CoreWebAuth(user): CoreWebAuth,
    Json(input): Json<RecordActivityInput>,
) -> ApiResult<Json<ActivityDayDto>> {
    Ok(Json(state.activity.record_heartbeat(user.id, input).await?))
}

async fn get_activity_heatmap(
    State(state): State<GatewayState>,
    CoreWebAuth(user): CoreWebAuth,
    Query(query): Query<ActivityHeatmapQuery>,
) -> ApiResult<Json<ActivityHeatmapDto>> {
    Ok(Json(state.activity.get_heatmap(user.id, query).await?))
}

async fn events_stream(
    State(state): State<GatewayState>,
    CoreWebAuth(user): CoreWebAuth,
) -> Response {
    let Some(permit) = state.sse_limiter.try_acquire(user.id) else {
        return error_json_response(
            StatusCode::TOO_MANY_REQUESTS,
            "rate_limited",
            "too many concurrent event stream connections for this user",
        );
    };
    let rx = state.events.subscribe();
    let initial_scans = state
        .libraries_repo
        .list(None)
        .await
        .unwrap_or_default()
        .into_iter()
        .filter_map(|lib| match lib.scan_status {
            ScanStatus::Scanning { scanned, total } => Some(SystemEvent::LibraryScanProgress {
                library_id: lib.id,
                library_name: lib.name,
                media_kind: lib.media_kind,
                scanned,
                total,
            }),
            _ => None,
        })
        .collect::<Vec<_>>();

    let stream = spawn_sse_event_stream(
        rx,
        state.shutdown_rx.clone(),
        initial_scans,
        (*state.enabled_modules).clone(),
        user.role.is_admin(),
        Some(permit),
    );
    let mut res = Sse::new(stream)
        .keep_alive(KeepAlive::default())
        .into_response();
    res.headers_mut()
        .insert("x-accel-buffering", HeaderValue::from_static("no"));
    res
}

#[cfg(test)]
#[path = "gateway_tests.rs"]
mod tests;
