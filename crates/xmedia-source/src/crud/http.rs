use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use async_trait::async_trait;
use axum::body::Body;
use axum::extract::{DefaultBodyLimit, FromRef, Path, Query, State};
use axum::http::header::{CONTENT_TYPE, X_CONTENT_TYPE_OPTIONS};
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use uuid::Uuid;
use xmedia_core::application::auth::AuthService;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::library::MediaKind;
use xmedia_core::domain::user::User;
use xmedia_core::http::{ApiResult, WebAuth};

use super::dto::{
    BatchSourcesInput, BatchSourcesReportDto, ImportSourcesReportDto, ImportSourcesRequest,
    ListPluginsQuery, ReorderSourcesRequest, SourceSummaryDto, UpdateSourceInput,
};
use super::repo_market::{
    FetchRepoCatalogRequest, InstallRepoPluginsRequest, PluginRepoListResponseDto,
    RepoCatalogResponseDto, ResolvePluginUrlRequest, UpdatePluginReposRequest,
    download_and_verify_repo_plugins, fetch_repo_catalogs,
};
use super::service::{SourceCrudService, SourceSpecAdapter};
use crate::http::HttpClientConfig;
use crate::plugin_v2::{
    MAX_JS_PLUGIN_SOURCE_BYTES, PluginAuthActionRequest, PluginAuthActionResponseDto,
    PluginResolvedUrlDto, UpdatePluginSettingsRequest, inspect_js_plugin_manifest,
    inspect_js_plugin_manifest_async, is_js_plugin_source,
};

/// Maximum request body accepted by `/plugins/import` (`32 MiB`).
pub const SOURCE_IMPORT_BODY_LIMIT_BYTES: usize = 32 * 1024 * 1024;

/// Builds a `200 OK` HTTP response containing UTF-8 JavaScript plugin source with `nosniff`.
pub fn into_raw_plugin_export_response(raw: String) -> Response {
    let mut resp = Response::new(Body::from(raw));
    resp.headers_mut().insert(
        CONTENT_TYPE,
        HeaderValue::from_static("application/javascript; charset=utf-8"),
    );
    resp.headers_mut()
        .insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    resp
}

/// Per-domain plugin adapter registered into [`PluginRegistry`].
#[async_trait]
pub trait PluginDomainHandler: Send + Sync {
    fn domain(&self) -> MediaKind;

    async fn has_owned_plugin(&self, actor: &User, id: Uuid) -> DomainResult<bool>;

    async fn list_plugins(&self, actor: &User) -> DomainResult<Vec<SourceSummaryDto>>;

    async fn get_plugin(&self, actor: &User, id: Uuid) -> DomainResult<SourceSummaryDto>;

    async fn create_or_upsert_plugin(
        &self,
        actor: &User,
        raw_source: &str,
    ) -> DomainResult<SourceSummaryDto>;

    async fn import_plugins(
        &self,
        actor: &User,
        raw_sources: &[String],
    ) -> DomainResult<ImportSourcesReportDto>;

    async fn update_plugin(
        &self,
        actor: &User,
        id: Uuid,
        input: UpdateSourceInput,
    ) -> DomainResult<SourceSummaryDto>;

    async fn delete_plugin(&self, actor: &User, id: Uuid) -> DomainResult<()>;

    async fn reorder_plugins(
        &self,
        actor: &User,
        ordered_ids: Vec<Uuid>,
    ) -> DomainResult<Vec<SourceSummaryDto>>;

    async fn batch_plugins(
        &self,
        actor: &User,
        input: BatchSourcesInput,
    ) -> DomainResult<BatchSourcesReportDto>;

    async fn export_plugin(&self, actor: &User, id: Uuid) -> DomainResult<String>;

    async fn run_auth_action(
        &self,
        actor: &User,
        id: Uuid,
        req: PluginAuthActionRequest,
    ) -> DomainResult<PluginAuthActionResponseDto>;

    async fn update_plugin_settings(
        &self,
        actor: &User,
        id: Uuid,
        req: UpdatePluginSettingsRequest,
    ) -> DomainResult<SourceSummaryDto>;

    async fn test_plugin(
        &self,
        actor: &User,
        id: Uuid,
        payload: serde_json::Value,
    ) -> DomainResult<serde_json::Value>;

    async fn resolve_url(
        &self,
        actor: &User,
        target_url: &str,
        preferred_source_id: Option<Uuid>,
    ) -> DomainResult<Option<PluginResolvedUrlDto>>;

    fn http_config(&self) -> HttpClientConfig {
        HttpClientConfig::default()
    }

    async fn install_repo_plugins(
        &self,
        actor: &User,
        raw_sources: &[String],
    ) -> DomainResult<ImportSourcesReportDto> {
        self.import_plugins(actor, raw_sources).await
    }
}

type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
type TestHandlerFn = dyn Fn(User, Uuid, serde_json::Value) -> BoxFuture<'static, DomainResult<serde_json::Value>>
    + Send
    + Sync;

/// Zero-boilerplate [`PluginDomainHandler`] backed by [`SourceCrudService<Spec>`] plus
/// a domain-specific `test` closure.
pub struct CrudPluginDomainHandler<Spec: SourceSpecAdapter> {
    crud: Arc<SourceCrudService<Spec>>,
    http_config: HttpClientConfig,
    test_fn: Box<TestHandlerFn>,
}

impl<Spec: SourceSpecAdapter> CrudPluginDomainHandler<Spec> {
    pub fn into_arc<T, TFut>(
        crud: Arc<SourceCrudService<Spec>>,
        test_fn: T,
    ) -> Arc<dyn PluginDomainHandler>
    where
        T: Fn(User, Uuid, serde_json::Value) -> TFut + Send + Sync + 'static,
        TFut: Future<Output = DomainResult<serde_json::Value>> + Send + 'static,
    {
        Self::into_arc_with_http_config(crud, HttpClientConfig::default(), test_fn)
    }

    pub fn into_arc_with_http_config<T, TFut>(
        crud: Arc<SourceCrudService<Spec>>,
        http_config: HttpClientConfig,
        test_fn: T,
    ) -> Arc<dyn PluginDomainHandler>
    where
        T: Fn(User, Uuid, serde_json::Value) -> TFut + Send + Sync + 'static,
        TFut: Future<Output = DomainResult<serde_json::Value>> + Send + 'static,
    {
        Arc::new(Self {
            crud,
            http_config,
            test_fn: Box::new(move |u, id, payload| Box::pin(test_fn(u, id, payload))),
        })
    }
}

#[async_trait]
impl<Spec: SourceSpecAdapter> PluginDomainHandler for CrudPluginDomainHandler<Spec> {
    fn domain(&self) -> MediaKind {
        Spec::MEDIA_KIND
    }

    async fn has_owned_plugin(&self, actor: &User, id: Uuid) -> DomainResult<bool> {
        self.crud.has_owned_source(actor, id).await
    }

    async fn list_plugins(&self, actor: &User) -> DomainResult<Vec<SourceSummaryDto>> {
        self.crud.list_sources(actor).await
    }

    async fn get_plugin(&self, actor: &User, id: Uuid) -> DomainResult<SourceSummaryDto> {
        self.crud.get_source(actor, id).await
    }

    async fn create_or_upsert_plugin(
        &self,
        actor: &User,
        raw_source: &str,
    ) -> DomainResult<SourceSummaryDto> {
        self.crud.create_or_upsert_source(actor, raw_source).await
    }

    async fn import_plugins(
        &self,
        actor: &User,
        raw_sources: &[String],
    ) -> DomainResult<ImportSourcesReportDto> {
        self.crud.import_sources_list(actor, raw_sources).await
    }

    async fn install_repo_plugins(
        &self,
        actor: &User,
        raw_sources: &[String],
    ) -> DomainResult<ImportSourcesReportDto> {
        self.crud
            .install_repo_sources_list(actor, raw_sources)
            .await
    }

    async fn update_plugin(
        &self,
        actor: &User,
        id: Uuid,
        input: UpdateSourceInput,
    ) -> DomainResult<SourceSummaryDto> {
        self.crud.update_source(actor, id, input).await
    }

    async fn delete_plugin(&self, actor: &User, id: Uuid) -> DomainResult<()> {
        self.crud.delete_source(actor, id).await
    }

    async fn reorder_plugins(
        &self,
        actor: &User,
        ordered_ids: Vec<Uuid>,
    ) -> DomainResult<Vec<SourceSummaryDto>> {
        self.crud.reorder_sources(actor, ordered_ids).await
    }

    async fn batch_plugins(
        &self,
        actor: &User,
        input: BatchSourcesInput,
    ) -> DomainResult<BatchSourcesReportDto> {
        self.crud.batch_sources(actor, input).await
    }

    async fn export_plugin(&self, actor: &User, id: Uuid) -> DomainResult<String> {
        self.crud.export_source(actor, id).await
    }

    async fn run_auth_action(
        &self,
        actor: &User,
        id: Uuid,
        req: PluginAuthActionRequest,
    ) -> DomainResult<PluginAuthActionResponseDto> {
        self.crud
            .run_plugin_auth(actor, id, req, self.http_config.clone())
            .await
    }

    async fn update_plugin_settings(
        &self,
        actor: &User,
        id: Uuid,
        req: UpdatePluginSettingsRequest,
    ) -> DomainResult<SourceSummaryDto> {
        self.crud
            .update_plugin_settings(actor, id, req.values)
            .await
    }

    async fn test_plugin(
        &self,
        actor: &User,
        id: Uuid,
        payload: serde_json::Value,
    ) -> DomainResult<serde_json::Value> {
        (self.test_fn)(actor.clone(), id, payload).await
    }

    async fn resolve_url(
        &self,
        actor: &User,
        target_url: &str,
        preferred_source_id: Option<Uuid>,
    ) -> DomainResult<Option<PluginResolvedUrlDto>> {
        self.crud
            .resolve_url_across_sources(
                actor,
                target_url,
                preferred_source_id,
                self.http_config.clone(),
            )
            .await
    }

    fn http_config(&self) -> HttpClientConfig {
        self.http_config.clone()
    }
}

/// Multi-domain dispatcher backing unified `/api/v1/plugins` endpoints.
#[derive(Clone, Default)]
pub struct PluginRegistry {
    handlers: Arc<HashMap<MediaKind, Arc<dyn PluginDomainHandler>>>,
    ordered_domains: Arc<Vec<MediaKind>>,
}

impl PluginRegistry {
    pub fn new(handlers: Vec<Arc<dyn PluginDomainHandler>>) -> Self {
        let mut map = HashMap::with_capacity(handlers.len());
        let mut ordered = Vec::with_capacity(handlers.len());
        for h in handlers {
            let d = h.domain();
            if !map.contains_key(&d) {
                ordered.push(d);
            }
            map.insert(d, h);
        }
        Self {
            handlers: Arc::new(map),
            ordered_domains: Arc::new(ordered),
        }
    }

    pub fn single(handler: Arc<dyn PluginDomainHandler>) -> Self {
        Self::new(vec![handler])
    }

    pub fn get_domain(&self, domain: MediaKind) -> DomainResult<&Arc<dyn PluginDomainHandler>> {
        self.handlers.get(&domain).ok_or_else(|| {
            DomainError::UnsupportedFormat(format!("插件领域 '{}' 未启用", domain.as_str()))
        })
    }

    pub async fn resolve_owned_handler(
        &self,
        actor: &User,
        id: Uuid,
    ) -> DomainResult<&Arc<dyn PluginDomainHandler>> {
        actor.ensure_active()?;
        for domain in self.ordered_domains.iter() {
            if let Some(handler) = self.handlers.get(domain)
                && handler.has_owned_plugin(actor, id).await?
            {
                return Ok(handler);
            }
        }
        Err(DomainError::NotFound(format!("未找到插件 {id}")))
    }

    pub async fn resolve_target_domain_async(
        &self,
        explicit: Option<MediaKind>,
        raw_source: Option<&str>,
    ) -> DomainResult<&Arc<dyn PluginDomainHandler>> {
        if let Some(domain) = explicit {
            return self.get_domain(domain);
        }
        if let Some(raw) = raw_source {
            let trimmed = raw.trim().trim_start_matches('\u{feff}').trim();
            if trimmed.is_empty() {
                return Err(DomainError::Validation("插件内容不能为空".into()));
            }
            if trimmed.len() > MAX_JS_PLUGIN_SOURCE_BYTES {
                return Err(DomainError::Validation(format!(
                    "插件脚本体积超过上限 ({MAX_JS_PLUGIN_SOURCE_BYTES} bytes)"
                )));
            }
            if !is_js_plugin_source(trimmed) {
                return Err(DomainError::Validation(
                    "仅支持标准 JS 模块插件（export default definePlugin({ ... })），不支持 JSON 规则"
                        .into(),
                ));
            }
            let manifest = inspect_js_plugin_manifest_async(trimmed)
                .await
                .map_err(DomainError::Validation)?;
            return self.get_domain(manifest.domain);
        }
        if self.ordered_domains.len() == 1 {
            return self.get_domain(self.ordered_domains[0]);
        }
        Err(DomainError::Validation(
            "请指定插件所属领域 domain (book / comic / music / video)".into(),
        ))
    }

    pub fn resolve_target_domain(
        &self,
        explicit: Option<MediaKind>,
        raw_source: Option<&str>,
    ) -> DomainResult<&Arc<dyn PluginDomainHandler>> {
        if let Some(domain) = explicit {
            return self.get_domain(domain);
        }
        if let Some(raw) = raw_source {
            let trimmed = raw.trim().trim_start_matches('\u{feff}').trim();
            if trimmed.is_empty() {
                return Err(DomainError::Validation("插件内容不能为空".into()));
            }
            if !is_js_plugin_source(trimmed) {
                return Err(DomainError::Validation(
                    "仅支持标准 JS 模块插件（export default definePlugin({ ... })），不支持 JSON 规则"
                        .into(),
                ));
            }
            let manifest = inspect_js_plugin_manifest(trimmed).map_err(DomainError::Validation)?;
            return self.get_domain(manifest.domain);
        }
        if self.ordered_domains.len() == 1 {
            return self.get_domain(self.ordered_domains[0]);
        }
        Err(DomainError::Validation(
            "请指定插件所属领域 domain (book / comic / music / video)".into(),
        ))
    }
}

/// Infers `MediaKind` from a Plugin v2 JS module source.
pub fn infer_plugin_domain(raw: &str) -> Option<MediaKind> {
    let trimmed = raw.trim().trim_start_matches('\u{feff}').trim();
    if !is_js_plugin_source(trimmed) {
        return None;
    }
    inspect_js_plugin_manifest(trimmed).ok().map(|m| m.domain)
}

#[derive(Clone)]
pub struct PluginsHttpState {
    pub auth: Arc<AuthService>,
    pub registry: Arc<PluginRegistry>,
}

impl FromRef<PluginsHttpState> for Arc<AuthService> {
    fn from_ref(state: &PluginsHttpState) -> Self {
        state.auth.clone()
    }
}

impl FromRef<PluginsHttpState> for Arc<PluginRegistry> {
    fn from_ref(state: &PluginsHttpState) -> Self {
        state.registry.clone()
    }
}

/// Builds the unified `/plugins` router (mounted at `/api/v1/plugins`).
pub fn plugins_router(auth: Arc<AuthService>, registry: Arc<PluginRegistry>) -> Router {
    let state = PluginsHttpState { auth, registry };
    plugins_stateful_router::<PluginsHttpState>().with_state(state)
}

/// Generic `/plugins` router extractable from any outer `State` providing `Arc<AuthService>` and `Arc<PluginRegistry>`.
pub fn plugins_stateful_router<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    Arc<AuthService>: FromRef<S>,
    Arc<PluginRegistry>: FromRef<S>,
{
    Router::new()
        .route("/", get(list_plugins).post(create_plugin))
        .route("/repos", get(list_plugin_repos).put(update_plugin_repos))
        .route("/repos/catalog", post(fetch_plugin_repo_catalog))
        .route("/repos/install", post(install_repo_plugins))
        .route("/resolve-url", post(resolve_plugin_url))
        .route("/reorder", post(reorder_plugins))
        .route("/batch", post(batch_plugins))
        .route(
            "/import",
            post(import_plugins).layer(DefaultBodyLimit::max(SOURCE_IMPORT_BODY_LIMIT_BYTES)),
        )
        .route(
            "/{id}",
            get(get_plugin).patch(update_plugin).delete(delete_plugin),
        )
        .route("/{id}/export", get(export_plugin))
        .route("/{id}/auth", post(run_plugin_auth_action))
        .route("/{id}/settings", put(update_plugin_settings))
        .route("/{id}/test", post(test_plugin))
}

async fn list_plugins(
    State(registry): State<Arc<PluginRegistry>>,
    WebAuth(user): WebAuth,
    Query(query): Query<ListPluginsQuery>,
) -> ApiResult<Json<Vec<SourceSummaryDto>>> {
    if let Some(domain) = query.domain {
        let handler = registry.get_domain(domain)?;
        return Ok(Json(handler.list_plugins(&user).await?));
    }
    user.ensure_active()?;
    let mut out = Vec::new();
    for domain in registry.ordered_domains.iter() {
        if let Some(handler) = registry.handlers.get(domain) {
            out.extend(handler.list_plugins(&user).await?);
        }
    }
    out.sort_by(|a, b| b.weight.cmp(&a.weight).then_with(|| a.name.cmp(&b.name)));
    Ok(Json(out))
}

async fn get_plugin(
    State(registry): State<Arc<PluginRegistry>>,
    WebAuth(user): WebAuth,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<SourceSummaryDto>> {
    let handler = registry.resolve_owned_handler(&user, id).await?;
    Ok(Json(handler.get_plugin(&user, id).await?))
}

fn extract_import_sources(req: ImportSourcesRequest) -> DomainResult<Vec<String>> {
    if !req.sources.is_empty() {
        return Ok(req.sources);
    }
    if let Some(content) = req.content {
        return Ok(vec![content]);
    }
    Err(DomainError::Validation("插件内容不能为空".into()))
}

async fn create_plugin(
    State(registry): State<Arc<PluginRegistry>>,
    WebAuth(user): WebAuth,
    Query(query): Query<ListPluginsQuery>,
    Json(req): Json<ImportSourcesRequest>,
) -> ApiResult<Json<SourceSummaryDto>> {
    let domain = req.domain.or(query.domain);
    let mut list = extract_import_sources(req)?;
    if list.len() != 1 {
        return Err(DomainError::Validation("单条创建仅支持提交 1 个插件模块".into()).into());
    }
    let raw = list.remove(0);
    let handler = registry
        .resolve_target_domain_async(domain, Some(&raw))
        .await?;
    Ok(Json(handler.create_or_upsert_plugin(&user, &raw).await?))
}

async fn import_plugins(
    State(registry): State<Arc<PluginRegistry>>,
    WebAuth(user): WebAuth,
    Query(query): Query<ListPluginsQuery>,
    Json(req): Json<ImportSourcesRequest>,
) -> ApiResult<Json<ImportSourcesReportDto>> {
    let explicit_domain = req.domain.or(query.domain);
    let sources = extract_import_sources(req)?;
    if let Some(domain) = explicit_domain {
        let handler = registry.get_domain(domain)?;
        return Ok(Json(handler.import_plugins(&user, &sources).await?));
    }

    user.ensure_active()?;
    let mut imported_count = 0usize;
    let mut updated_count = 0usize;
    let mut all_sources = Vec::with_capacity(sources.len());
    for (idx, raw) in sources.iter().enumerate() {
        let handler = registry
            .resolve_target_domain_async(None, Some(raw))
            .await
            .map_err(|e| {
                if sources.len() == 1 {
                    e
                } else {
                    DomainError::Validation(format!("第 {} 个插件校验失败: {e}", idx + 1))
                }
            })?;
        let rep = handler
            .import_plugins(&user, std::slice::from_ref(raw))
            .await?;
        imported_count += rep.imported_count;
        updated_count += rep.updated_count;
        all_sources.extend(rep.sources);
    }
    Ok(Json(ImportSourcesReportDto {
        imported_count,
        updated_count,
        sources: all_sources,
    }))
}

async fn reorder_plugins(
    State(registry): State<Arc<PluginRegistry>>,
    WebAuth(user): WebAuth,
    Query(query): Query<ListPluginsQuery>,
    Json(req): Json<ReorderSourcesRequest>,
) -> ApiResult<Json<Vec<SourceSummaryDto>>> {
    if let Some(domain) = req.domain.or(query.domain) {
        let handler = registry.get_domain(domain)?;
        return Ok(Json(handler.reorder_plugins(&user, req.ordered_ids).await?));
    }
    if let Some(&first_id) = req.ordered_ids.first() {
        let handler = registry.resolve_owned_handler(&user, first_id).await?;
        return Ok(Json(handler.reorder_plugins(&user, req.ordered_ids).await?));
    }
    if registry.ordered_domains.len() == 1 {
        let handler = registry.get_domain(registry.ordered_domains[0])?;
        return Ok(Json(handler.reorder_plugins(&user, req.ordered_ids).await?));
    }
    user.ensure_active()?;
    Ok(Json(Vec::new()))
}

async fn batch_plugins(
    State(registry): State<Arc<PluginRegistry>>,
    WebAuth(user): WebAuth,
    Query(query): Query<ListPluginsQuery>,
    Json(req): Json<BatchSourcesInput>,
) -> ApiResult<Json<BatchSourcesReportDto>> {
    if let Some(domain) = req.domain.or(query.domain) {
        let handler = registry.get_domain(domain)?;
        return Ok(Json(handler.batch_plugins(&user, req).await?));
    }
    user.ensure_active()?;
    if req.ids.is_empty() {
        return Err(DomainError::Validation("请至少选择一条插件".into()).into());
    }
    let mut total_affected = 0usize;
    for domain in registry.ordered_domains.iter() {
        if let Some(handler) = registry.handlers.get(domain) {
            let report = handler.batch_plugins(&user, req.clone()).await?;
            total_affected += report.affected_count;
        }
    }
    Ok(Json(BatchSourcesReportDto {
        affected_count: total_affected,
    }))
}

async fn update_plugin(
    State(registry): State<Arc<PluginRegistry>>,
    WebAuth(user): WebAuth,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateSourceInput>,
) -> ApiResult<Json<SourceSummaryDto>> {
    let handler = registry.resolve_owned_handler(&user, id).await?;
    Ok(Json(handler.update_plugin(&user, id, req).await?))
}

async fn delete_plugin(
    State(registry): State<Arc<PluginRegistry>>,
    WebAuth(user): WebAuth,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    let handler = registry.resolve_owned_handler(&user, id).await?;
    handler.delete_plugin(&user, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn export_plugin(
    State(registry): State<Arc<PluginRegistry>>,
    WebAuth(user): WebAuth,
    Path(id): Path<Uuid>,
) -> ApiResult<Response> {
    let handler = registry.resolve_owned_handler(&user, id).await?;
    let raw = handler.export_plugin(&user, id).await?;
    Ok(into_raw_plugin_export_response(raw))
}

async fn run_plugin_auth_action(
    State(registry): State<Arc<PluginRegistry>>,
    WebAuth(user): WebAuth,
    Path(id): Path<Uuid>,
    Json(req): Json<PluginAuthActionRequest>,
) -> ApiResult<Json<PluginAuthActionResponseDto>> {
    let handler = registry.resolve_owned_handler(&user, id).await?;
    Ok(Json(handler.run_auth_action(&user, id, req).await?))
}

async fn update_plugin_settings(
    State(registry): State<Arc<PluginRegistry>>,
    WebAuth(user): WebAuth,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdatePluginSettingsRequest>,
) -> ApiResult<Json<SourceSummaryDto>> {
    let handler = registry.resolve_owned_handler(&user, id).await?;
    Ok(Json(handler.update_plugin_settings(&user, id, req).await?))
}

async fn test_plugin(
    State(registry): State<Arc<PluginRegistry>>,
    WebAuth(user): WebAuth,
    Path(id): Path<Uuid>,
    body: axum::body::Bytes,
) -> ApiResult<Json<serde_json::Value>> {
    let payload = if body.iter().all(|b| b.is_ascii_whitespace()) {
        serde_json::json!({})
    } else {
        serde_json::from_slice::<serde_json::Value>(&body)
            .map_err(|e| DomainError::Validation(format!("测试请求 JSON 格式无效: {e}")))?
    };
    let handler = registry.resolve_owned_handler(&user, id).await?;
    Ok(Json(handler.test_plugin(&user, id, payload).await?))
}

async fn list_plugin_repos(WebAuth(user): WebAuth) -> ApiResult<Json<PluginRepoListResponseDto>> {
    user.ensure_active()?;
    Ok(Json(PluginRepoListResponseDto {
        repos: user.preferences.plugin_repos(),
    }))
}

async fn update_plugin_repos(
    State(auth): State<Arc<AuthService>>,
    WebAuth(user): WebAuth,
    Json(req): Json<UpdatePluginReposRequest>,
) -> ApiResult<Json<PluginRepoListResponseDto>> {
    let repos = auth.update_plugin_repos(&user, req.repos).await?;
    Ok(Json(PluginRepoListResponseDto { repos }))
}

async fn fetch_plugin_repo_catalog(
    State(registry): State<Arc<PluginRegistry>>,
    WebAuth(user): WebAuth,
    Json(req): Json<FetchRepoCatalogRequest>,
) -> ApiResult<Json<RepoCatalogResponseDto>> {
    user.ensure_active()?;
    let target_repos = if let Some(single) = req
        .repo_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        vec![single.to_string()]
    } else {
        user.preferences.plugin_repos()
    };

    let mut installed = Vec::new();
    for domain in registry.ordered_domains.iter() {
        if let Some(df) = req.domain
            && *domain != df
        {
            continue;
        }
        if let Some(handler) = registry.handlers.get(domain) {
            installed.extend(handler.list_plugins(&user).await?);
        }
    }

    let http_cfg = registry
        .ordered_domains
        .first()
        .and_then(|d| registry.handlers.get(d))
        .map(|h| h.http_config())
        .unwrap_or_default();

    let catalog = fetch_repo_catalogs(&target_repos, req.domain, &installed, &http_cfg).await?;
    Ok(Json(catalog))
}

async fn install_repo_plugins(
    State(registry): State<Arc<PluginRegistry>>,
    WebAuth(user): WebAuth,
    Json(req): Json<InstallRepoPluginsRequest>,
) -> ApiResult<Json<ImportSourcesReportDto>> {
    user.ensure_active()?;
    let http_cfg = registry
        .ordered_domains
        .first()
        .and_then(|d| registry.handlers.get(d))
        .map(|h| h.http_config())
        .unwrap_or_default();

    let downloaded = download_and_verify_repo_plugins(&req.items, &http_cfg).await?;
    let mut imported_count = 0usize;
    let mut updated_count = 0usize;
    let mut sources = Vec::with_capacity(downloaded.len());

    for (explicit_domain, raw_js) in downloaded {
        let handler = registry
            .resolve_target_domain_async(explicit_domain, Some(&raw_js))
            .await?;
        let rep = handler
            .install_repo_plugins(&user, std::slice::from_ref(&raw_js))
            .await?;
        imported_count += rep.imported_count;
        updated_count += rep.updated_count;
        sources.extend(rep.sources);
    }

    Ok(Json(ImportSourcesReportDto {
        imported_count,
        updated_count,
        sources,
    }))
}

async fn resolve_plugin_url(
    State(registry): State<Arc<PluginRegistry>>,
    WebAuth(user): WebAuth,
    Json(req): Json<ResolvePluginUrlRequest>,
) -> ApiResult<Json<Option<PluginResolvedUrlDto>>> {
    user.ensure_active()?;
    let clean_url = req.url.trim();
    if clean_url.is_empty() {
        return Ok(Json(None));
    }

    if let Some(domain) = req.domain {
        let handler = registry.get_domain(domain)?;
        return Ok(Json(
            handler.resolve_url(&user, clean_url, req.source_id).await?,
        ));
    }

    for domain in registry.ordered_domains.iter() {
        if let Some(handler) = registry.handlers.get(domain)
            && let Some(found) = handler.resolve_url(&user, clean_url, req.source_id).await?
        {
            return Ok(Json(Some(found)));
        }
    }

    Ok(Json(None))
}
