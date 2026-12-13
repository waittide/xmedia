use std::sync::Arc;

use axum::extract::{FromRef, FromRequestParts, Path, Query, State};
use axum::http::header::{
    CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, X_CONTENT_TYPE_OPTIONS,
};
use axum::http::request::Parts;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use xmedia_core::application::auth::AuthService;
use xmedia_core::domain::library::MediaKind;
use xmedia_core::domain::user::User;
use xmedia_core::http::{ApiError, ApiResult, WebAuth};
use xmedia_scraper::{
    AggregateScrapeResponse, ProviderStatusDto, PublicScraperSettingsDto, ScrapeApplyReport,
    ScrapeCacheStatsDto, ScrapeCandidate, ScrapeEntityKind, ScrapeProviderCacheDto, ScrapeQuery,
    ScrapeTargetKind, ScrapedMetadata, UpdateScraperSettingsInput,
};

use super::{
    ApproveReviewInput, BatchScrapeInput, DetailFetchInput, EntityScrapeQueryDto,
    EntityScrapeStateDto, InstallMarketScraperPluginInput, SaveScraperPluginInput,
    ScrapeAuditQuery, ScrapeAuditResponseDto, ScrapeJobDto, ScrapeReviewItemDto,
    ScrapeShowEpisodesInput, ScrapeShowEpisodesReportDto, ScraperMarketCatalogDto,
    ScraperPluginDeleteOutcomeDto, ScraperPluginDetailDto, ScraperPluginSummaryDto,
    ServerApplyScrapeInput, ServerScraperService, UpdateEntityScrapeStateInput,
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

/// Admin-only extractor replacing 18 repetitive `user.ensure_admin()?` checks.
struct AdminAuth(User);

impl FromRequestParts<ScraperHttpState> for AdminAuth {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &ScraperHttpState,
    ) -> Result<Self, Self::Rejection> {
        let WebAuth(user) = WebAuth::from_request_parts(parts, state).await?;
        user.ensure_admin()?;
        Ok(Self(user))
    }
}

pub fn scraper_router(auth: Arc<AuthService>, scraper: Arc<ServerScraperService>) -> Router {
    let state = ScraperHttpState { auth, scraper };
    Router::new()
        .route("/settings", get(get_settings).put(update_settings))
        .route("/providers", get(list_providers))
        .route("/plugins", get(list_plugins).post(create_plugin))
        .route("/plugin-inspection", post(inspect_plugin))
        .route(
            "/plugins/by-id/{id}",
            get(get_plugin_detail)
                .put(update_plugin)
                .delete(delete_or_reset_plugin),
        )
        .route("/plugins/market", get(fetch_market_catalog))
        .route("/plugins/market/install", post(install_market_plugin))
        .route(
            "/plugins/{id}",
            get(get_plugin_detail).delete(delete_or_reset_plugin),
        )
        .route(
            "/providers/{id}/cache",
            get(get_provider_cache).delete(clear_provider_cache),
        )
        .route("/cache", get(get_cache_stats).delete(clear_cache))
        .route("/cache/{key}", delete(delete_cache_entry))
        .route("/image-proxy", get(image_proxy))
        .route("/audit", get(audit_catalog))
        .route("/entity-query", get(resolve_entity_query))
        .route(
            "/entity-state",
            get(get_entity_state).put(update_entity_state),
        )
        .route("/search", post(search_metadata))
        .route("/aggregate", post(aggregate_metadata))
        .route("/detail", post(fetch_detail))
        .route("/apply", post(apply_metadata))
        .route("/shows/{id}/scrape-episodes", post(scrape_show_episodes))
        .route("/batch", post(start_batch_scrape))
        .route("/jobs", get(list_jobs))
        .route("/jobs/{id}", delete(cancel_job))
        .route("/review-queue", get(list_review_queue))
        .route("/review-queue/{id}/approve", post(approve_review_item))
        .route("/review-queue/{id}", delete(dismiss_review_item))
        .with_state(state)
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct ProvidersQuery {
    target: Option<ScrapeTargetKind>,
    media_kind: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ImageProxyQuery {
    url: String,
}

#[derive(Debug, Deserialize)]
struct EntityQueryParams {
    entity_kind: ScrapeEntityKind,
    entity_id: Uuid,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct MarketCatalogQuery {
    repo_url: Option<String>,
}

#[derive(Serialize)]
struct ClearCacheDto {
    cleared: usize,
}

#[derive(Serialize)]
struct BoolOutcomeDto {
    removed: bool,
}

async fn get_settings(
    State(state): State<ScraperHttpState>,
    AdminAuth(_): AdminAuth,
) -> ApiResult<Json<PublicScraperSettingsDto>> {
    Ok(Json(state.scraper.get_settings().await))
}

async fn update_settings(
    State(state): State<ScraperHttpState>,
    AdminAuth(_): AdminAuth,
    Json(input): Json<UpdateScraperSettingsInput>,
) -> ApiResult<Json<PublicScraperSettingsDto>> {
    Ok(Json(state.scraper.update_settings(input).await?))
}

async fn list_providers(
    State(state): State<ScraperHttpState>,
    AdminAuth(_): AdminAuth,
    Query(q): Query<ProvidersQuery>,
) -> ApiResult<Json<Vec<ProviderStatusDto>>> {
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
    AdminAuth(_): AdminAuth,
) -> ApiResult<Json<ScrapeCacheStatsDto>> {
    Ok(Json(state.scraper.cache_stats().await))
}

async fn clear_cache(
    State(state): State<ScraperHttpState>,
    AdminAuth(_): AdminAuth,
) -> ApiResult<Json<ClearCacheDto>> {
    let cleared = state.scraper.clear_cache()?;
    Ok(Json(ClearCacheDto { cleared }))
}

async fn get_provider_cache(
    State(state): State<ScraperHttpState>,
    AdminAuth(_): AdminAuth,
    Path(id): Path<String>,
) -> ApiResult<Json<ScrapeProviderCacheDto>> {
    Ok(Json(state.scraper.provider_cache(&id).await?))
}

async fn clear_provider_cache(
    State(state): State<ScraperHttpState>,
    AdminAuth(_): AdminAuth,
    Path(id): Path<String>,
) -> ApiResult<Json<ClearCacheDto>> {
    let cleared = state.scraper.clear_provider_cache(&id).await?;
    Ok(Json(ClearCacheDto { cleared }))
}

async fn delete_cache_entry(
    State(state): State<ScraperHttpState>,
    AdminAuth(_): AdminAuth,
    Path(key): Path<String>,
) -> ApiResult<Json<BoolOutcomeDto>> {
    let removed = state.scraper.delete_cache_entry(&key).await?;
    Ok(Json(BoolOutcomeDto { removed }))
}

async fn image_proxy(
    State(state): State<ScraperHttpState>,
    AdminAuth(_): AdminAuth,
    Query(q): Query<ImageProxyQuery>,
) -> ApiResult<Response> {
    let (bytes, mime) = state.scraper.proxy_image(&q.url).await?;
    let mut res = (StatusCode::OK, bytes).into_response();
    if let Ok(hv) = HeaderValue::from_str(&mime) {
        res.headers_mut().insert(CONTENT_TYPE, hv);
    }
    res.headers_mut()
        .insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    res.headers_mut().insert(
        CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; sandbox"),
    );
    res.headers_mut().insert(
        CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=86400"),
    );
    Ok(res)
}

async fn audit_catalog(
    State(state): State<ScraperHttpState>,
    AdminAuth(_): AdminAuth,
    Query(q): Query<ScrapeAuditQuery>,
) -> ApiResult<Json<ScrapeAuditResponseDto>> {
    Ok(Json(state.scraper.audit(q).await?))
}

async fn resolve_entity_query(
    State(state): State<ScraperHttpState>,
    AdminAuth(_): AdminAuth,
    Query(q): Query<EntityQueryParams>,
) -> ApiResult<Json<EntityScrapeQueryDto>> {
    Ok(Json(
        state
            .scraper
            .resolve_entity_query(q.entity_kind, q.entity_id)
            .await?,
    ))
}

async fn get_entity_state(
    State(state): State<ScraperHttpState>,
    AdminAuth(_): AdminAuth,
    Query(q): Query<EntityQueryParams>,
) -> ApiResult<Json<EntityScrapeStateDto>> {
    Ok(Json(
        state
            .scraper
            .get_entity_state(q.entity_kind, q.entity_id)
            .await?,
    ))
}

async fn update_entity_state(
    State(state): State<ScraperHttpState>,
    AdminAuth(_): AdminAuth,
    Json(input): Json<UpdateEntityScrapeStateInput>,
) -> ApiResult<Json<EntityScrapeStateDto>> {
    Ok(Json(state.scraper.update_entity_state(input).await?))
}

async fn search_metadata(
    State(state): State<ScraperHttpState>,
    AdminAuth(_): AdminAuth,
    Json(query): Json<ScrapeQuery>,
) -> ApiResult<Json<Vec<ScrapeCandidate>>> {
    Ok(Json(state.scraper.search(query).await?))
}

async fn aggregate_metadata(
    State(state): State<ScraperHttpState>,
    AdminAuth(_): AdminAuth,
    Json(query): Json<ScrapeQuery>,
) -> ApiResult<Json<AggregateScrapeResponse>> {
    Ok(Json(state.scraper.aggregate(query).await?))
}

async fn fetch_detail(
    State(state): State<ScraperHttpState>,
    AdminAuth(_): AdminAuth,
    Json(input): Json<DetailFetchInput>,
) -> ApiResult<Json<ScrapedMetadata>> {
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
    AdminAuth(user): AdminAuth,
    Json(input): Json<ServerApplyScrapeInput>,
) -> ApiResult<Json<ScrapeApplyReport>> {
    Ok(Json(state.scraper.apply(&user, input).await?))
}

async fn scrape_show_episodes(
    State(state): State<ScraperHttpState>,
    AdminAuth(user): AdminAuth,
    Path(id): Path<Uuid>,
    Json(input): Json<ScrapeShowEpisodesInput>,
) -> ApiResult<Json<ScrapeShowEpisodesReportDto>> {
    Ok(Json(
        state.scraper.scrape_show_episodes(&user, id, input).await?,
    ))
}

async fn start_batch_scrape(
    State(state): State<ScraperHttpState>,
    AdminAuth(user): AdminAuth,
    Json(input): Json<BatchScrapeInput>,
) -> ApiResult<Json<ScrapeJobDto>> {
    Ok(Json(state.scraper.start_batch_scrape(user, input).await?))
}

async fn list_jobs(
    State(state): State<ScraperHttpState>,
    AdminAuth(_): AdminAuth,
) -> ApiResult<Json<Vec<ScrapeJobDto>>> {
    Ok(Json(state.scraper.list_jobs().await))
}

async fn cancel_job(
    State(state): State<ScraperHttpState>,
    AdminAuth(_): AdminAuth,
    Path(id): Path<String>,
) -> ApiResult<Json<BoolOutcomeDto>> {
    Ok(Json(BoolOutcomeDto {
        removed: state.scraper.cancel_job(&id),
    }))
}

async fn list_review_queue(
    State(state): State<ScraperHttpState>,
    AdminAuth(_): AdminAuth,
) -> ApiResult<Json<Vec<ScrapeReviewItemDto>>> {
    Ok(Json(state.scraper.list_review_queue().await?))
}

async fn approve_review_item(
    State(state): State<ScraperHttpState>,
    AdminAuth(user): AdminAuth,
    Path(id): Path<Uuid>,
    Json(input): Json<ApproveReviewInput>,
) -> ApiResult<Json<ScrapeApplyReport>> {
    Ok(Json(
        state.scraper.approve_review_item(&user, id, input).await?,
    ))
}

async fn dismiss_review_item(
    State(state): State<ScraperHttpState>,
    AdminAuth(_): AdminAuth,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<BoolOutcomeDto>> {
    let removed = state.scraper.dismiss_review_item(id).await?;
    Ok(Json(BoolOutcomeDto { removed }))
}

async fn list_plugins(
    State(state): State<ScraperHttpState>,
    AdminAuth(_): AdminAuth,
) -> ApiResult<Json<Vec<ScraperPluginSummaryDto>>> {
    Ok(Json(state.scraper.list_plugins().await?))
}

async fn inspect_plugin(
    AdminAuth(_): AdminAuth,
    Json(input): Json<SaveScraperPluginInput>,
) -> ApiResult<Json<serde_json::Value>> {
    let manifest = ServerScraperService::inspect_plugin(input.script).await?;
    Ok(Json(serde_json::json!({"id": manifest.id})))
}

async fn create_plugin(
    State(state): State<ScraperHttpState>,
    AdminAuth(_): AdminAuth,
    Json(input): Json<SaveScraperPluginInput>,
) -> ApiResult<Json<ScraperPluginSummaryDto>> {
    Ok(Json(state.scraper.save_plugin(None, input).await?))
}

async fn update_plugin(
    State(state): State<ScraperHttpState>,
    AdminAuth(_): AdminAuth,
    Path(id): Path<String>,
    Json(input): Json<SaveScraperPluginInput>,
) -> ApiResult<Json<ScraperPluginSummaryDto>> {
    if input.expected_sha256.is_none() {
        return Err(xmedia_core::domain::error::DomainError::Validation(
            "expected_sha256 is required when editing a plugin".into(),
        )
        .into());
    }
    Ok(Json(state.scraper.save_plugin(Some(&id), input).await?))
}

async fn fetch_market_catalog(
    State(state): State<ScraperHttpState>,
    AdminAuth(_): AdminAuth,
    Query(q): Query<MarketCatalogQuery>,
) -> ApiResult<Json<ScraperMarketCatalogDto>> {
    Ok(Json(state.scraper.fetch_market_catalog(q.repo_url).await?))
}

async fn install_market_plugin(
    State(state): State<ScraperHttpState>,
    AdminAuth(_): AdminAuth,
    Json(input): Json<InstallMarketScraperPluginInput>,
) -> ApiResult<Json<ScraperPluginSummaryDto>> {
    Ok(Json(state.scraper.install_market_plugin(input).await?))
}

async fn get_plugin_detail(
    State(state): State<ScraperHttpState>,
    AdminAuth(_): AdminAuth,
    Path(id): Path<String>,
) -> ApiResult<Json<ScraperPluginDetailDto>> {
    Ok(Json(state.scraper.get_plugin_detail(&id).await?))
}

async fn delete_or_reset_plugin(
    State(state): State<ScraperHttpState>,
    AdminAuth(_): AdminAuth,
    Path(id): Path<String>,
) -> ApiResult<Json<ScraperPluginDeleteOutcomeDto>> {
    Ok(Json(state.scraper.delete_or_reset_plugin(&id).await?))
}
