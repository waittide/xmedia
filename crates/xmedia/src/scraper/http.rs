use std::sync::Arc;

use axum::extract::{FromRef, Path, Query, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use xmedia_core::application::auth::AuthService;
use xmedia_core::domain::library::MediaKind;
use xmedia_core::http::{ApiResult, WebAuth};
use xmedia_scraper::{
    AggregateScrapeResponse, ProviderStatusDto, PublicScraperSettingsDto, ScrapeApplyReport,
    ScrapeCacheStatsDto, ScrapeCandidate, ScrapeEntityKind, ScrapeQuery, ScrapeTargetKind,
    ScrapedMetadata, UpdateScraperSettingsInput,
};

use super::{
    ApproveReviewInput, BatchScrapeInput, DetailFetchInput, EntityScrapeQueryDto, ScrapeAuditQuery,
    ScrapeAuditResponseDto, ScrapeJobDto, ScrapeReviewItemDto, ServerApplyScrapeInput,
    ServerScraperService,
};

#[derive(Clone)]
pub struct ScraperHttpState {
    auth: Arc<AuthService>,
    scraper: Arc<ServerScraperService>,
}

impl FromRef<ScraperHttpState> for Arc<AuthService> {
    fn from_ref(state: &ScraperHttpState) -> Self {
        state.auth.clone()
    }
}

pub fn scraper_router(auth: Arc<AuthService>, scraper: Arc<ServerScraperService>) -> Router {
    let state = ScraperHttpState { auth, scraper };
    Router::new()
        .route("/settings", get(get_settings).put(update_settings))
        .route("/providers", get(list_providers))
        .route("/cache", get(get_cache_stats).delete(clear_cache))
        .route("/image-proxy", get(image_proxy))
        .route("/audit", get(audit_catalog))
        .route("/entity-query", get(resolve_entity_query))
        .route("/search", post(search_metadata))
        .route("/aggregate", post(aggregate_metadata))
        .route("/detail", post(fetch_detail))
        .route("/apply", post(apply_metadata))
        .route("/batch", post(start_batch_scrape))
        .route("/jobs", get(list_jobs))
        .route("/review-queue", get(list_review_queue))
        .route("/review-queue/{id}/approve", post(approve_review_item))
        .route("/review-queue/{id}", delete(dismiss_review_item))
        .with_state(state)
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ProvidersQuery {
    target: Option<ScrapeTargetKind>,
    media_kind: Option<String>,
}

#[derive(Deserialize)]
struct ImageProxyQuery {
    url: String,
}

#[derive(Deserialize)]
struct EntityQueryParams {
    entity_kind: ScrapeEntityKind,
    entity_id: Uuid,
}

#[derive(Serialize)]
struct ClearCacheDto {
    cleared: usize,
}

#[derive(Serialize)]
struct DismissDto {
    removed: bool,
}

async fn get_settings(
    State(state): State<ScraperHttpState>,
    WebAuth(user): WebAuth,
) -> ApiResult<Json<PublicScraperSettingsDto>> {
    user.ensure_admin()?;
    Ok(Json(state.scraper.get_settings().await))
}

async fn update_settings(
    State(state): State<ScraperHttpState>,
    WebAuth(user): WebAuth,
    Json(input): Json<UpdateScraperSettingsInput>,
) -> ApiResult<Json<PublicScraperSettingsDto>> {
    user.ensure_admin()?;
    Ok(Json(state.scraper.update_settings(input).await?))
}

async fn list_providers(
    State(state): State<ScraperHttpState>,
    WebAuth(user): WebAuth,
    Query(q): Query<ProvidersQuery>,
) -> ApiResult<Json<Vec<ProviderStatusDto>>> {
    user.ensure_admin()?;
    let domain = match q.media_kind.as_deref().map(str::trim) {
        Some(raw) if !raw.is_empty() && !raw.eq_ignore_ascii_case("all") => {
            Some(MediaKind::parse(raw)?)
        }
        _ => None,
    };
    Ok(Json(state.scraper.list_providers(q.target, domain).await))
}

async fn get_cache_stats(
    State(state): State<ScraperHttpState>,
    WebAuth(user): WebAuth,
) -> ApiResult<Json<ScrapeCacheStatsDto>> {
    user.ensure_admin()?;
    Ok(Json(state.scraper.cache_stats().await))
}

async fn clear_cache(
    State(state): State<ScraperHttpState>,
    WebAuth(user): WebAuth,
) -> ApiResult<Json<ClearCacheDto>> {
    user.ensure_admin()?;
    let cleared = state.scraper.clear_cache()?;
    Ok(Json(ClearCacheDto { cleared }))
}

async fn image_proxy(
    State(state): State<ScraperHttpState>,
    WebAuth(user): WebAuth,
    Query(q): Query<ImageProxyQuery>,
) -> ApiResult<Response> {
    user.ensure_admin()?;
    let (bytes, mime) = state.scraper.proxy_image(&q.url).await?;
    let mut res = (StatusCode::OK, bytes).into_response();
    if let Ok(hv) = HeaderValue::from_str(&mime) {
        res.headers_mut().insert(CONTENT_TYPE, hv);
    }
    res.headers_mut().insert(
        CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=86400"),
    );
    Ok(res)
}

async fn audit_catalog(
    State(state): State<ScraperHttpState>,
    WebAuth(user): WebAuth,
    Query(q): Query<ScrapeAuditQuery>,
) -> ApiResult<Json<ScrapeAuditResponseDto>> {
    user.ensure_admin()?;
    Ok(Json(state.scraper.audit(q).await?))
}

async fn resolve_entity_query(
    State(state): State<ScraperHttpState>,
    WebAuth(user): WebAuth,
    Query(q): Query<EntityQueryParams>,
) -> ApiResult<Json<EntityScrapeQueryDto>> {
    user.ensure_admin()?;
    Ok(Json(
        state
            .scraper
            .resolve_entity_query(q.entity_kind, q.entity_id)
            .await?,
    ))
}

async fn search_metadata(
    State(state): State<ScraperHttpState>,
    WebAuth(user): WebAuth,
    Json(query): Json<ScrapeQuery>,
) -> ApiResult<Json<Vec<ScrapeCandidate>>> {
    user.ensure_admin()?;
    Ok(Json(state.scraper.search(query).await?))
}

async fn aggregate_metadata(
    State(state): State<ScraperHttpState>,
    WebAuth(user): WebAuth,
    Json(query): Json<ScrapeQuery>,
) -> ApiResult<Json<AggregateScrapeResponse>> {
    user.ensure_admin()?;
    Ok(Json(state.scraper.aggregate(query).await?))
}

async fn fetch_detail(
    State(state): State<ScraperHttpState>,
    WebAuth(user): WebAuth,
    Json(input): Json<DetailFetchInput>,
) -> ApiResult<Json<ScrapedMetadata>> {
    user.ensure_admin()?;
    Ok(Json(
        state
            .scraper
            .fetch_detail(
                &input.provider_id,
                &input.external_id,
                input.target,
                input.locale.as_deref(),
            )
            .await?,
    ))
}

async fn apply_metadata(
    State(state): State<ScraperHttpState>,
    WebAuth(user): WebAuth,
    Json(input): Json<ServerApplyScrapeInput>,
) -> ApiResult<Json<ScrapeApplyReport>> {
    user.ensure_admin()?;
    Ok(Json(state.scraper.apply(&user, input).await?))
}

async fn start_batch_scrape(
    State(state): State<ScraperHttpState>,
    WebAuth(user): WebAuth,
    Json(input): Json<BatchScrapeInput>,
) -> ApiResult<Json<ScrapeJobDto>> {
    user.ensure_admin()?;
    Ok(Json(state.scraper.start_batch_scrape(user, input).await?))
}

async fn list_jobs(
    State(state): State<ScraperHttpState>,
    WebAuth(user): WebAuth,
) -> ApiResult<Json<Vec<ScrapeJobDto>>> {
    user.ensure_admin()?;
    Ok(Json(state.scraper.list_jobs().await))
}

async fn list_review_queue(
    State(state): State<ScraperHttpState>,
    WebAuth(user): WebAuth,
) -> ApiResult<Json<Vec<ScrapeReviewItemDto>>> {
    user.ensure_admin()?;
    Ok(Json(state.scraper.list_review_queue().await))
}

async fn approve_review_item(
    State(state): State<ScraperHttpState>,
    WebAuth(user): WebAuth,
    Path(id): Path<Uuid>,
    Json(input): Json<ApproveReviewInput>,
) -> ApiResult<Json<ScrapeApplyReport>> {
    user.ensure_admin()?;
    Ok(Json(
        state.scraper.approve_review_item(&user, id, input).await?,
    ))
}

async fn dismiss_review_item(
    State(state): State<ScraperHttpState>,
    WebAuth(user): WebAuth,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<DismissDto>> {
    user.ensure_admin()?;
    let removed = state.scraper.dismiss_review_item(id).await?;
    Ok(Json(DismissDto { removed }))
}
