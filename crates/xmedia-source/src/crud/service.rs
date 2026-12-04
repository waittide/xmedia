use std::collections::HashMap;
use std::marker::PhantomData;
use std::sync::Arc;

use async_trait::async_trait;
use jiff::Timestamp;
use uuid::Uuid;
use xmedia_core::application::online_items::{OnlineSourceDirectory, OnlineSourceInfo};
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::library::MediaKind;
use xmedia_core::domain::user::{User, UserId};

use super::dto::{
    BatchSourceAction, BatchSourcesInput, BatchSourcesReportDto, ImportSourcesReportDto,
    MASKED_SECRET_PLACEHOLDER, SourceSummaryDto, UpdateSourceInput,
};
use super::helpers::{
    ParsedSourceSummaryMeta, SourceRecordSnapshot, build_source_summary, compute_reorder_targets,
    dedup_preserve_order_uuids, merge_auth_commit_state_with_base, merge_runtime_state_with_base,
};
use super::repository::{SourceMetadataUpdate, SourceRecord, SourceRepository};
use crate::concurrency::{AsyncLockMap, weak_lock};
use crate::http::{HttpClientConfig, has_origin_affinity};
use crate::model::SourceRuntimeState;
use crate::plugin_v2::{
    MAX_JS_PLUGIN_SOURCE_BYTES, PluginAuthActionRequest, PluginAuthActionResponseDto,
    PluginResolvedUrlDto, PluginV2Manifest, PluginV2Runner, flatten_setting_leaf_fields,
    inspect_js_plugin_manifest, inspect_js_plugin_manifest_async, is_js_plugin_source,
};

/// Adapter connecting a domain-specific Plugin v2 specification to [`SourceCrudService`].
#[async_trait]
pub trait SourceSpecAdapter: Clone + Send + Sync + Sized + 'static {
    /// Media domain to which this plugin specification belongs.
    const MEDIA_KIND: MediaKind;

    /// Human-readable label used in validation & not-found messages (e.g. `"书籍插件"`, `"音乐插件"`).
    const ENTITY_LABEL: &'static str;

    /// Constructs a domain `Spec` from a validated Plugin v2 JS manifest and source code.
    fn from_v2_manifest(manifest: PluginV2Manifest, js_code: String) -> Result<Self, String>;

    fn manifest(&self) -> &PluginV2Manifest;

    fn js_code(&self) -> &str;

    /// Validates pre-conditions on `raw_source` and returns the trimmed JS module body.
    fn validate_raw_js(raw_source: &str) -> Result<&str, String> {
        let trimmed = raw_source.trim().trim_start_matches('\u{feff}').trim();
        if trimmed.is_empty() {
            return Err(format!("{}内容不能为空", Self::ENTITY_LABEL));
        }
        if trimmed.len() > MAX_JS_PLUGIN_SOURCE_BYTES {
            return Err(format!(
                "{}脚本体积超过上限 ({MAX_JS_PLUGIN_SOURCE_BYTES} bytes)",
                Self::ENTITY_LABEL
            ));
        }
        if !is_js_plugin_source(trimmed) {
            return Err(format!(
                "{}仅支持标准 JS 模块插件（export default definePlugin({{ ... }})），不支持 JSON 规则",
                Self::ENTITY_LABEL
            ));
        }
        Ok(trimmed)
    }

    /// Parses and validates a single Plugin v2 JS module string.
    fn parse_single(raw_source: &str) -> Result<Self, String> {
        let trimmed = Self::validate_raw_js(raw_source)?;
        let manifest = inspect_js_plugin_manifest(trimmed)?;
        if manifest.domain != Self::MEDIA_KIND {
            return Err(format!(
                "插件声明领域 '{}' 与目标领域 '{}' 不匹配",
                manifest.domain.as_str(),
                Self::MEDIA_KIND.as_str()
            ));
        }
        Self::from_v2_manifest(manifest, trimmed.to_string())
    }

    /// Async counterpart of [`Self::parse_single`] offloading uncached QuickJS evaluation off Tokio worker threads.
    async fn parse_single_async(raw_source: &str) -> Result<Self, String> {
        let trimmed = Self::validate_raw_js(raw_source)?.to_string();
        let manifest = inspect_js_plugin_manifest_async(&trimmed).await?;
        if manifest.domain != Self::MEDIA_KIND {
            return Err(format!(
                "插件声明领域 '{}' 与目标领域 '{}' 不匹配",
                manifest.domain.as_str(),
                Self::MEDIA_KIND.as_str()
            ));
        }
        Self::from_v2_manifest(manifest, trimmed)
    }

    fn source_name(&self) -> &str {
        &self.manifest().name
    }

    fn effective_source_url(&self) -> &str {
        self.manifest().base_url.trim()
    }

    fn group_name(&self) -> Option<&str> {
        let g = self.manifest().group.trim();
        (!g.is_empty()).then_some(g)
    }

    fn enabled(&self) -> bool {
        self.manifest().enabled
    }

    fn weight(&self) -> i64 {
        self.manifest().weight
    }

    fn summary_meta(&self) -> ParsedSourceSummaryMeta {
        let m = self.manifest();
        ParsedSourceSummaryMeta {
            plugin_id: Some(m.id.clone()),
            version: Some(m.version.clone()),
            comment: m.description.clone(),
            check_keyword: m.check_keyword.clone(),
            auth: Some(m.auth.clone()),
            settings_schema: m.settings.clone(),
            filters_schema: m.filters.clone(),
            explore_categories: m.explore_categories.clone(),
            has_explore: m.has_explore,
            has_home: m.has_home,
            has_url_resolver: m.has_url_resolver,
            has_media_modifier: m.has_media_modifier,
            has_comments: m.has_comments,
            has_danmaku: m.has_danmaku,
            has_danmaku_search: m.has_danmaku_search,
            cover_aspect: m.cover_aspect.clone(),
        }
    }
}

/// Generic per-user isolated plugin CRUD, import/export, weight reorder, runtime-state merge, and
/// contract-auth service reusable across all media domains.
pub struct SourceCrudService<Spec: SourceSpecAdapter> {
    repo: Arc<dyn SourceRepository>,
    user_import_locks: AsyncLockMap<Uuid>,
    state_locks: AsyncLockMap<Uuid>,
    _marker: PhantomData<fn() -> Spec>,
}

impl<Spec: SourceSpecAdapter> SourceCrudService<Spec> {
    pub fn new(repo: Arc<dyn SourceRepository>) -> Self {
        Self {
            repo,
            user_import_locks: Arc::new(std::sync::Mutex::new(HashMap::new())),
            state_locks: Arc::new(std::sync::Mutex::new(HashMap::new())),
            _marker: PhantomData,
        }
    }

    pub fn state_lock_for(&self, id: Uuid) -> Arc<tokio::sync::Mutex<()>> {
        weak_lock(&self.state_locks, id)
    }

    fn user_import_lock(&self, user_id: Uuid) -> Arc<tokio::sync::Mutex<()>> {
        weak_lock(&self.user_import_locks, user_id)
    }

    /// Loads candidate plugins owned by `actor` for search/browse ordered by weight desc then name asc.
    pub async fn select_sources(
        &self,
        actor: &User,
        source_ids: Option<&[Uuid]>,
    ) -> DomainResult<Vec<SourceRecord>> {
        actor.ensure_active()?;
        let mut sources = self.repo.list_by_user(actor.id.0).await?;
        sources.retain(|s| s.enabled);
        if let Some(filter_ids) = source_ids.filter(|v| !v.is_empty()) {
            sources.retain(|s| filter_ids.contains(&s.id));
        }
        if sources.is_empty() {
            return Err(DomainError::Validation(format!(
                "没有可用的已启用{}",
                Spec::ENTITY_LABEL
            )));
        }
        sources.sort_by(|a, b| b.weight.cmp(&a.weight).then_with(|| a.name.cmp(&b.name)));
        Ok(sources)
    }

    pub fn record_to_summary(rec: &SourceRecord) -> SourceSummaryDto {
        let meta = Spec::parse_single(&rec.raw_source)
            .ok()
            .map(|spec| spec.summary_meta())
            .unwrap_or_default();

        build_source_summary(
            SourceRecordSnapshot {
                id: rec.id,
                domain: Spec::MEDIA_KIND,
                name: &rec.name,
                source_url: &rec.source_url,
                group_name: &rec.group_name,
                enabled: rec.enabled,
                weight: rec.weight,
                runtime_state: &rec.runtime_state,
                last_test_ok: rec.last_test_ok,
                last_test_msg: rec.last_test_msg.as_deref(),
                updated_at: rec.updated_at,
            },
            meta,
        )
    }

    /// Internal lookup by plugin `id` for background tasks whose item ownership was already verified.
    pub async fn load_source(&self, id: Uuid) -> DomainResult<SourceRecord> {
        self.repo
            .find_by_id(id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("未找到{} {id}", Spec::ENTITY_LABEL)))
    }

    /// Loads a plugin record strictly owned by `actor`, returning `NotFound` if missing or owned by another user.
    pub async fn load_owned_source(&self, actor: &User, id: Uuid) -> DomainResult<SourceRecord> {
        actor.ensure_active()?;
        let rec = self.load_source(id).await?;
        if rec.user_id != actor.id.0 {
            return Err(DomainError::NotFound(format!(
                "未找到{} {id}",
                Spec::ENTITY_LABEL
            )));
        }
        Ok(rec)
    }

    pub async fn has_owned_source(&self, actor: &User, id: Uuid) -> DomainResult<bool> {
        actor.ensure_active()?;
        Ok(self
            .repo
            .find_by_id(id)
            .await?
            .is_some_and(|rec| rec.user_id == actor.id.0))
    }

    pub async fn load_source_for_actor(
        &self,
        actor: &User,
        id: Uuid,
    ) -> DomainResult<SourceRecord> {
        let rec = self.load_owned_source(actor, id).await?;
        if !rec.enabled {
            return Err(DomainError::Validation(format!(
                "该{}已被停用",
                Spec::ENTITY_LABEL
            )));
        }
        Ok(rec)
    }

    async fn warm_manifest_cache(records: &[SourceRecord]) {
        for rec in records {
            let _ = inspect_js_plugin_manifest_async(&rec.raw_source).await;
        }
    }

    pub async fn get_source(&self, actor: &User, id: Uuid) -> DomainResult<SourceSummaryDto> {
        let rec = self.load_owned_source(actor, id).await?;
        let _ = inspect_js_plugin_manifest_async(&rec.raw_source).await;
        Ok(Self::record_to_summary(&rec))
    }

    pub async fn list_sources(&self, actor: &User) -> DomainResult<Vec<SourceSummaryDto>> {
        actor.ensure_active()?;
        let mut rows = self.repo.list_by_user(actor.id.0).await?;
        rows.sort_by(|a, b| b.weight.cmp(&a.weight).then_with(|| a.name.cmp(&b.name)));
        Self::warm_manifest_cache(&rows).await;
        Ok(rows.iter().map(Self::record_to_summary).collect())
    }

    pub async fn persist_runtime_state_with_base(
        &self,
        id: Uuid,
        base_state: &SourceRuntimeState,
        new_state: SourceRuntimeState,
    ) -> DomainResult<()> {
        if &new_state == base_state {
            return Ok(());
        }
        let lock = self.state_lock_for(id);
        let _guard = lock.lock().await;
        let current = self.repo.find_by_id(id).await?.map(|r| r.runtime_state);
        let merged = merge_runtime_state_with_base(base_state, current.clone(), new_state);
        if current.as_ref() == Some(&merged) {
            return Ok(());
        }
        self.repo
            .update_runtime_state(id, merged, Timestamp::now())
            .await
    }

    pub async fn record_test_outcome(
        &self,
        id: Uuid,
        ok: bool,
        message: String,
    ) -> DomainResult<()> {
        let lock = self.state_lock_for(id);
        let _guard = lock.lock().await;
        self.repo
            .update_test_result(id, ok, message, Timestamp::now())
            .await
    }

    /// Creates or upserts a single JS module plugin owned by `actor`.
    pub async fn create_or_upsert_source(
        &self,
        actor: &User,
        raw_source: &str,
    ) -> DomainResult<SourceSummaryDto> {
        actor.ensure_active()?;
        let spec = Spec::parse_single_async(raw_source)
            .await
            .map_err(DomainError::Validation)?;
        let clean = spec.js_code().to_string();
        let mut report = self
            .import_parsed_batch(actor.id.0, vec![(spec, clean)], false)
            .await?;
        report
            .sources
            .pop()
            .ok_or_else(|| DomainError::Validation(format!("未解析到有效的{}", Spec::ENTITY_LABEL)))
    }

    pub async fn import_sources(
        &self,
        actor: &User,
        raw_source: &str,
    ) -> DomainResult<ImportSourcesReportDto> {
        self.import_sources_list(actor, &[raw_source.to_string()])
            .await
    }

    pub async fn import_sources_list(
        &self,
        actor: &User,
        raw_sources: &[String],
    ) -> DomainResult<ImportSourcesReportDto> {
        self.import_sources_list_inner(actor, raw_sources, false)
            .await
    }

    /// Marketplace install/upgrade entrypoint: matches by `plugin_id` (or normalized URL+name)
    /// while preserving user-customized `enabled`, `weight`, and non-empty `group_name`.
    pub async fn install_repo_sources_list(
        &self,
        actor: &User,
        raw_sources: &[String],
    ) -> DomainResult<ImportSourcesReportDto> {
        self.import_sources_list_inner(actor, raw_sources, true)
            .await
    }

    async fn import_sources_list_inner(
        &self,
        actor: &User,
        raw_sources: &[String],
        preserve_user_overrides: bool,
    ) -> DomainResult<ImportSourcesReportDto> {
        actor.ensure_active()?;
        if raw_sources.is_empty() {
            return Err(DomainError::Validation(format!(
                "未提供要导入的{}",
                Spec::ENTITY_LABEL
            )));
        }
        let mut parsed_batch = Vec::with_capacity(raw_sources.len());
        for (idx, raw) in raw_sources.iter().enumerate() {
            let spec = Spec::parse_single_async(raw).await.map_err(|e| {
                if raw_sources.len() == 1 {
                    DomainError::Validation(e)
                } else {
                    DomainError::Validation(format!("第 {} 个插件校验失败: {e}", idx + 1))
                }
            })?;
            let clean = spec.js_code().to_string();
            parsed_batch.push((spec, clean));
        }
        self.import_parsed_batch(actor.id.0, parsed_batch, preserve_user_overrides)
            .await
    }

    async fn import_parsed_batch(
        &self,
        user_id: Uuid,
        parsed_batch: Vec<(Spec, String)>,
        preserve_user_overrides: bool,
    ) -> DomainResult<ImportSourcesReportDto> {
        let user_lock = self.user_import_lock(user_id);
        let _import_guard = user_lock.lock().await;
        let existing_all = self.repo.list_by_user(user_id).await?;
        Self::warm_manifest_cache(&existing_all).await;

        let norm_url = |u: &str| u.trim().trim_end_matches('/').to_ascii_lowercase();
        let mut pool: Vec<(Option<PluginV2Manifest>, SourceRecord)> = existing_all
            .into_iter()
            .map(|rec| {
                let old_manifest = Spec::parse_single(&rec.raw_source)
                    .ok()
                    .map(|s| s.manifest().clone());
                (old_manifest, rec)
            })
            .collect();

        let mut imported_count = 0usize;
        let mut updated_count = 0usize;
        let mut out_by_id: HashMap<Uuid, usize> = HashMap::new();
        let mut out: Vec<SourceSummaryDto> = Vec::with_capacity(parsed_batch.len());
        let now = Timestamp::now();

        for (src, item_raw) in parsed_batch {
            let incoming_manifest = src.manifest().clone();
            let name = src.source_name().trim().to_string();
            let group_name = src.group_name().unwrap_or_default().trim().to_string();
            let effective_url = src.effective_source_url().to_string();
            let enabled = src.enabled();
            let weight = src.weight();
            let incoming_pid = {
                let raw_pid = incoming_manifest.id.trim().to_ascii_lowercase();
                (!raw_pid.is_empty()).then_some(raw_pid)
            };
            let incoming_norm_url = norm_url(&effective_url);

            let matched_idx = pool
                .iter()
                .position(|(old_m, _)| {
                    incoming_pid.is_some()
                        && old_m
                            .as_ref()
                            .map(|m| m.id.trim().to_ascii_lowercase())
                            .filter(|s| !s.is_empty())
                            == incoming_pid
                })
                .or_else(|| {
                    pool.iter().position(|(_, rec)| {
                        norm_url(&rec.source_url) == incoming_norm_url && rec.name.trim() == name
                    })
                });

            if let Some(pool_idx) = matched_idx {
                let (_, existing_rec) = pool[pool_idx].clone();
                let id = existing_rec.id;
                let lock = self.state_lock_for(id);
                let _guard = lock.lock().await;

                let (next_enabled, next_weight, next_group) = if preserve_user_overrides {
                    let preserved_group = if existing_rec.group_name.trim().is_empty() {
                        group_name.clone()
                    } else {
                        existing_rec.group_name.clone()
                    };
                    (existing_rec.enabled, existing_rec.weight, preserved_group)
                } else {
                    (enabled, weight, group_name.clone())
                };

                let patch = SourceMetadataUpdate {
                    name: name.clone(),
                    source_url: effective_url.clone(),
                    group_name: next_group,
                    enabled: next_enabled,
                    weight: next_weight,
                    raw_source: item_raw.clone(),
                    updated_at: now,
                };
                if let Some(rec) = self.repo.update_metadata_if_exists(id, patch).await? {
                    let summary = Self::record_to_summary(&rec);
                    if let Some(&pos) = out_by_id.get(&rec.id) {
                        out[pos] = summary;
                    } else {
                        updated_count += 1;
                        out_by_id.insert(rec.id, out.len());
                        out.push(summary);
                    }
                    pool[pool_idx] = (Some(incoming_manifest), rec);
                    continue;
                }
            }

            let rec = SourceRecord {
                id: Uuid::now_v7(),
                user_id,
                domain: Spec::MEDIA_KIND,
                name,
                source_url: effective_url,
                group_name,
                enabled,
                weight,
                raw_source: item_raw,
                runtime_state: SourceRuntimeState::default(),
                last_test_ok: None,
                last_test_msg: None,
                created_at: now,
                updated_at: now,
            };
            self.repo.save(&rec).await?;
            imported_count += 1;
            out_by_id.insert(rec.id, out.len());
            out.push(Self::record_to_summary(&rec));
            pool.push((Some(incoming_manifest), rec));
        }

        Ok(ImportSourcesReportDto {
            imported_count,
            updated_count,
            sources: out,
        })
    }

    pub async fn update_source(
        &self,
        actor: &User,
        id: Uuid,
        input: UpdateSourceInput,
    ) -> DomainResult<SourceSummaryDto> {
        actor.ensure_active()?;
        let parsed_raw = if let Some(raw) = input.content {
            let spec = Spec::parse_single_async(&raw)
                .await
                .map_err(DomainError::Validation)?;
            let clean = spec.js_code().to_string();
            Some((spec, clean))
        } else {
            None
        };

        let lock = self.state_lock_for(id);
        let _guard = lock.lock().await;
        let mut rec = self.load_owned_source(actor, id).await?;
        let now = Timestamp::now();

        if let Some((parsed, clean_raw)) = parsed_raw {
            rec.name = parsed.source_name().trim().to_string();
            rec.source_url = parsed.effective_source_url().to_string();
            rec.group_name = parsed.group_name().unwrap_or_default().trim().to_string();
            rec.enabled = parsed.enabled();
            rec.weight = parsed.weight();
            rec.raw_source = clean_raw;
        }
        if let Some(en) = input.enabled {
            rec.enabled = en;
        }
        if let Some(w) = input.weight {
            rec.weight = w;
        }
        if let Some(ref g) = input.group_name {
            rec.group_name = g.trim().to_string();
        }

        let patch = SourceMetadataUpdate {
            name: rec.name,
            source_url: rec.source_url,
            group_name: rec.group_name,
            enabled: rec.enabled,
            weight: rec.weight,
            raw_source: rec.raw_source,
            updated_at: now,
        };
        let updated = self
            .repo
            .update_metadata_if_exists(id, patch)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("未找到{} {id}", Spec::ENTITY_LABEL)))?;
        Ok(Self::record_to_summary(&updated))
    }

    pub async fn set_source_enabled(
        &self,
        actor: &User,
        id: Uuid,
        enabled: bool,
    ) -> DomainResult<SourceSummaryDto> {
        self.update_source(
            actor,
            id,
            UpdateSourceInput {
                enabled: Some(enabled),
                ..Default::default()
            },
        )
        .await
    }

    pub async fn reorder_sources(
        &self,
        actor: &User,
        ordered_ids: Vec<Uuid>,
    ) -> DomainResult<Vec<SourceSummaryDto>> {
        actor.ensure_active()?;
        let rows = self.repo.list_by_user(actor.id.0).await?;
        let targets =
            compute_reorder_targets(rows, &ordered_ids, |r| r.id, |r| r.weight, |r| &r.name);

        let now = Timestamp::now();
        let mut persisted = Vec::with_capacity(targets.len());
        for (rec, target_weight) in targets {
            let lock = self.state_lock_for(rec.id);
            let _guard = lock.lock().await;
            if rec.weight != target_weight {
                if let Some(updated) = self
                    .repo
                    .update_weight_if_exists(rec.id, target_weight, now)
                    .await?
                {
                    persisted.push(updated);
                }
            } else if let Some(fresh) = self.repo.find_by_id(rec.id).await? {
                persisted.push(fresh);
            }
        }

        Ok(persisted.iter().map(Self::record_to_summary).collect())
    }

    pub async fn batch_sources(
        &self,
        actor: &User,
        input: BatchSourcesInput,
    ) -> DomainResult<BatchSourcesReportDto> {
        actor.ensure_active()?;
        if input.ids.is_empty() {
            return Err(DomainError::Validation(format!(
                "请至少选择一条{}",
                Spec::ENTITY_LABEL
            )));
        }

        let unique_ids = dedup_preserve_order_uuids(input.ids);
        let now = Timestamp::now();
        let mut affected_count = 0usize;

        for id in unique_ids {
            let lock = self.state_lock_for(id);
            let _guard = lock.lock().await;
            let Some(rec) = self.repo.find_by_id(id).await? else {
                continue;
            };
            if rec.user_id != actor.id.0 {
                continue;
            }
            match &input.action {
                BatchSourceAction::Enable => {
                    if self
                        .repo
                        .update_batch_fields_if_exists(id, Some(true), None, now)
                        .await?
                    {
                        affected_count += 1;
                    }
                }
                BatchSourceAction::Disable => {
                    if self
                        .repo
                        .update_batch_fields_if_exists(id, Some(false), None, now)
                        .await?
                    {
                        affected_count += 1;
                    }
                }
                BatchSourceAction::SetGroup { group_name } => {
                    if self
                        .repo
                        .update_batch_fields_if_exists(id, None, Some(group_name.clone()), now)
                        .await?
                    {
                        affected_count += 1;
                    }
                }
                BatchSourceAction::Delete => {
                    self.repo.delete(id).await?;
                    affected_count += 1;
                }
            }
        }

        Ok(BatchSourcesReportDto { affected_count })
    }

    pub async fn export_source(&self, actor: &User, id: Uuid) -> DomainResult<String> {
        let rec = self.load_owned_source(actor, id).await?;
        Ok(rec.raw_source)
    }

    pub async fn delete_source(&self, actor: &User, id: Uuid) -> DomainResult<()> {
        actor.ensure_active()?;
        let lock = self.state_lock_for(id);
        let _guard = lock.lock().await;
        let _ = self.load_owned_source(actor, id).await?;
        self.repo.delete(id).await
    }

    /// Executes a Plugin v2 Contract Auth action (`status`, `qr_create`, `qr_poll`, `otp_send`,
    /// `otp_verify`, `password_login`, `cookie_login`, `logout`) and persists isolated user state.
    pub async fn run_plugin_auth(
        &self,
        actor: &User,
        id: Uuid,
        req: PluginAuthActionRequest,
        http_config: HttpClientConfig,
    ) -> DomainResult<PluginAuthActionResponseDto> {
        let rec = self.load_owned_source(actor, id).await?;
        let js_code = rec.raw_source.clone();
        let manifest = inspect_js_plugin_manifest_async(&js_code)
            .await
            .map_err(DomainError::Validation)?;
        let prev_state = rec.runtime_state.clone();
        let base_state = prev_state.clone();
        let is_logout = matches!(req, PluginAuthActionRequest::Logout);
        let is_login_commit = matches!(
            req,
            PluginAuthActionRequest::QrPoll { .. }
                | PluginAuthActionRequest::OtpVerify { .. }
                | PluginAuthActionRequest::PasswordLogin { .. }
                | PluginAuthActionRequest::OAuthExchange { .. }
                | PluginAuthActionRequest::CookieLogin { .. }
        );

        let out = tokio::task::spawn_blocking(move || {
            PluginV2Runner::run_auth_action_sync(
                &js_code,
                &manifest,
                prev_state,
                req,
                &http_config,
                std::time::Duration::from_secs(30),
            )
        })
        .await
        .map_err(|e| DomainError::Storage(format!("执行插件认证线程失败: {e}")))?
        .map_err(|e| DomainError::Validation(e.message))?;

        if is_logout {
            let lock = self.state_lock_for(id);
            let _guard = lock.lock().await;
            let current = self.repo.find_by_id(id).await?.map(|r| r.runtime_state);
            let next_auth_epoch = current
                .as_ref()
                .map(|c| c.auth_epoch)
                .unwrap_or(out.state.auth_epoch)
                .saturating_add(1);
            let next_logout_epoch = current
                .as_ref()
                .map(|c| c.logout_epoch)
                .unwrap_or(out.state.logout_epoch)
                .saturating_add(1);
            let mut next_state =
                merge_auth_commit_state_with_base(&base_state, current.clone(), out.state);
            next_state.cookies.clear();
            next_state.cache.remove("oauth_access_token");
            next_state.cache.remove("oauth_refresh_token");
            next_state.cache.remove("__x_oauth_pending");
            next_state.auth_epoch = next_auth_epoch;
            next_state.logout_epoch = next_logout_epoch;
            if current.as_ref() != Some(&next_state) {
                self.repo
                    .update_runtime_state(id, next_state, Timestamp::now())
                    .await?;
            }
        } else if is_login_commit && out.data.ok {
            let lock = self.state_lock_for(id);
            let _guard = lock.lock().await;
            let current = self.repo.find_by_id(id).await?.map(|r| r.runtime_state);
            let merged = merge_auth_commit_state_with_base(&base_state, current.clone(), out.state);
            if current.as_ref() != Some(&merged) {
                self.repo
                    .update_runtime_state(id, merged, Timestamp::now())
                    .await?;
            }
        } else {
            self.persist_runtime_state_with_base(id, &base_state, out.state)
                .await?;
        }

        let refreshed = self.load_owned_source(actor, id).await?;
        Ok(PluginAuthActionResponseDto {
            ok: out.data.ok,
            status: out.data.status,
            message: out.data.message,
            qr_key: out.data.qr_key,
            qr_url: out.data.qr_url,
            qr_image: out.data.qr_image,
            captcha_id: out.data.captcha_id,
            captcha_image: out.data.captcha_image,
            oauth_url: out.data.oauth_url,
            oauth_state: out.data.oauth_state,
            cooldown_secs: out.data.cooldown_secs,
            profile: out.data.profile,
            refreshed_scopes: out.data.refreshed_scopes,
            diagnostics: out.diagnostics,
            source: Self::record_to_summary(&refreshed),
        })
    }

    /// Resolves a deep-link URL across the user's enabled sources in this domain.
    pub async fn resolve_url_across_sources(
        &self,
        actor: &User,
        target_url: &str,
        preferred_source_id: Option<Uuid>,
        http_config: HttpClientConfig,
    ) -> DomainResult<Option<PluginResolvedUrlDto>> {
        actor.ensure_active()?;
        let clean_url = target_url.trim();
        if clean_url.is_empty() {
            return Ok(None);
        }

        let filter_ids = preferred_source_id.map(|id| vec![id]);
        let candidates = self.select_sources(actor, filter_ids.as_deref()).await?;

        let mut parsed_candidates = Vec::new();
        for rec in candidates {
            let Ok(spec) = Spec::parse_single_async(&rec.raw_source).await else {
                continue;
            };
            let manifest = spec.manifest().clone();
            if !manifest.has_url_resolver {
                continue;
            }
            let origin_match = has_origin_affinity(&manifest.base_url, clean_url);
            parsed_candidates.push((origin_match, rec, manifest));
        }

        parsed_candidates.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| b.1.weight.cmp(&a.1.weight))
                .then_with(|| a.1.name.cmp(&b.1.name))
        });

        for (_, rec, manifest) in parsed_candidates {
            let sid = rec.id;
            let sname = rec.name.clone();
            let js_code = rec.raw_source.clone();
            let prev_state = rec.runtime_state.clone();
            let base_state = prev_state.clone();
            let url_owned = clean_url.to_string();
            let cfg = http_config.clone();

            let res = tokio::task::spawn_blocking(move || {
                PluginV2Runner::resolve_url_sync(
                    &js_code,
                    &manifest,
                    prev_state,
                    &cfg,
                    &url_owned,
                    std::time::Duration::from_secs(15),
                )
            })
            .await;

            if let Ok(Ok(out)) = res {
                if out.state != base_state {
                    let _ = self
                        .persist_runtime_state_with_base(sid, &base_state, out.state)
                        .await;
                }
                if let Some(resolved) = out.data {
                    return Ok(Some(PluginResolvedUrlDto {
                        source_id: sid,
                        source_name: sname,
                        domain: Spec::MEDIA_KIND,
                        resolved,
                    }));
                }
            }
        }

        Ok(None)
    }

    /// Evaluates `modifyMediaRequest` (if declared) for a loaded `SourceRecord` and persists any state updates.
    pub async fn resolve_source_media_request(
        &self,
        rec: &SourceRecord,
        target_url: &str,
        kind: &str,
        http_config: &HttpClientConfig,
    ) -> DomainResult<(String, HashMap<String, String>, bool)> {
        let spec = Spec::parse_single_async(&rec.raw_source)
            .await
            .map_err(DomainError::Validation)?;
        let manifest = spec.manifest().clone();
        if !manifest.has_media_modifier {
            let headers =
                manifest.build_media_headers_with_cookies(&rec.runtime_state.cookies, target_url);
            return Ok((target_url.to_string(), headers, false));
        }

        let sid = rec.id;
        let js_code = rec.raw_source.clone();
        let prev_state = rec.runtime_state.clone();
        let base_state = prev_state.clone();
        let url_owned = target_url.to_string();
        let kind_owned = kind.to_string();
        let cfg = http_config.clone();

        let out = tokio::task::spawn_blocking(move || {
            PluginV2Runner::resolve_media_request_sync(
                &js_code,
                &manifest,
                prev_state,
                &cfg,
                &url_owned,
                &kind_owned,
                std::time::Duration::from_secs(10),
            )
        })
        .await
        .map_err(|e| DomainError::Storage(format!("执行媒体请求钩子失败: {e}")))?
        .map_err(|e| DomainError::Validation(e.message))?;

        if out.state != base_state {
            let _ = self
                .persist_runtime_state_with_base(sid, &base_state, out.state)
                .await;
        }
        Ok((out.data.0, out.data.1, true))
    }

    /// Updates user-specific declarative settings for a plugin while preserving masked secrets.
    pub async fn update_plugin_settings(
        &self,
        actor: &User,
        id: Uuid,
        submitted: HashMap<String, serde_json::Value>,
    ) -> DomainResult<SourceSummaryDto> {
        let rec = self.load_owned_source(actor, id).await?;
        let meta = Spec::parse_single_async(&rec.raw_source)
            .await
            .map_err(DomainError::Validation)?
            .summary_meta();
        let base_state = rec.runtime_state.clone();
        let mut next_state = base_state.clone();

        let leaf_fields = flatten_setting_leaf_fields(&meta.settings_schema);
        let schema_by_key: HashMap<&str, &crate::plugin_v2::PluginSettingFieldDto> = leaf_fields
            .into_iter()
            .map(|f| (f.key.as_str(), f))
            .collect();

        for (k, v) in submitted {
            let Some(field) = schema_by_key.get(k.as_str()) else {
                continue;
            };
            if field.field_type == "password" && v.as_str() == Some(MASKED_SECRET_PLACEHOLDER) {
                continue;
            }
            next_state.settings.insert(k, v);
        }

        self.persist_runtime_state_with_base(id, &base_state, next_state)
            .await?;
        let refreshed = self.load_owned_source(actor, id).await?;
        Ok(Self::record_to_summary(&refreshed))
    }

    async fn directory_sources(
        &self,
        user_id: UserId,
    ) -> DomainResult<HashMap<Uuid, OnlineSourceInfo>> {
        let rows = self.repo.list_by_user(user_id.0).await?;
        Ok(rows
            .into_iter()
            .map(|r| {
                (
                    r.id,
                    OnlineSourceInfo {
                        name: r.name,
                        enabled: r.enabled,
                    },
                )
            })
            .collect())
    }

    async fn directory_source(
        &self,
        user_id: UserId,
        id: Uuid,
    ) -> DomainResult<Option<OnlineSourceInfo>> {
        Ok(self
            .repo
            .find_by_id(id)
            .await?
            .filter(|r| r.user_id == user_id.0)
            .map(|r| OnlineSourceInfo {
                name: r.name,
                enabled: r.enabled,
            }))
    }
}

#[async_trait]
impl<Spec: SourceSpecAdapter> OnlineSourceDirectory for SourceCrudService<Spec> {
    async fn list_sources(&self, user_id: UserId) -> DomainResult<HashMap<Uuid, OnlineSourceInfo>> {
        self.directory_sources(user_id).await
    }

    async fn find_source(
        &self,
        user_id: UserId,
        id: Uuid,
    ) -> DomainResult<Option<OnlineSourceInfo>> {
        self.directory_source(user_id, id).await
    }
}
