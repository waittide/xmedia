use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

use jiff::Timestamp;
use tokio::sync::watch;
use tokio::task::JoinSet;
use tracing::{info, warn};
use uuid::Uuid;
use xmedia_core::application::ports::SystemEvent;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::library::{LibraryId, MediaKind};
use xmedia_core::domain::scrape_state::{MediaScrapeState, media_scrape_entity_key};
use xmedia_core::domain::user::User;
use xmedia_scraper::{
    AggregateScrapeResponse, DomainScrapeApplyInput, ScrapeApplyReport, ScrapeAuditItemDto,
    ScrapeCandidate, ScrapeConfidence, ScrapeEntityKind, ScrapeQuery, ScrapeTargetKind,
    ScrapedMetadata, compute_match_confidence,
};

use super::{
    AUDIT_CACHE_TTL, ApproveReviewInput, AuditCacheSnapshot, BatchScrapeInput,
    EntityScrapeQueryDto, SELF_WRITE_SUPPRESS_TTL, ScrapeAuditCountsDto, ScrapeAuditQuery,
    ScrapeAuditResponseDto, ScrapeJobDto, ScrapeReviewItemDto, ScrapeShowEpisodesInput,
    ScrapeShowEpisodesReportDto, ServerApplyScrapeInput, ServerScraperService, now_iso,
    review_dto_to_record, review_record_to_dto, should_auto_apply,
};

const MAX_BATCH_CONCURRENCY: usize = 6;
const MAX_STILL_DOWNLOAD_CONCURRENCY: usize = 4;

impl ServerScraperService {
    pub async fn search(&self, query: ScrapeQuery) -> DomainResult<Vec<ScrapeCandidate>> {
        let cfg = self.settings.read().await.clone();
        self.engine.search(&cfg, query).await
    }

    pub async fn aggregate(&self, query: ScrapeQuery) -> DomainResult<AggregateScrapeResponse> {
        let cfg = self.settings.read().await.clone();
        self.engine.aggregate(&cfg, query).await
    }

    pub async fn fetch_detail(
        &self,
        provider_id: &str,
        external_id: &str,
        target: ScrapeTargetKind,
        locale: Option<&str>,
    ) -> DomainResult<ScrapedMetadata> {
        let cfg = self.settings.read().await.clone();
        self.engine
            .fetch_detail(&cfg, provider_id, external_id, target, locale)
            .await
    }

    /// Parallel 4-domain completeness collector backed by an event-invalidated 30s memory snapshot.
    async fn collect_all_audit_items(
        &self,
        media_kind: Option<MediaKind>,
        library_id: Option<LibraryId>,
    ) -> DomainResult<Vec<ScrapeAuditItemDto>> {
        let all_snapshot: Vec<ScrapeAuditItemDto> = if let Some(ref snap) =
            *self.audit_cache.read().await
            && snap.created_at.elapsed() < AUDIT_CACHE_TTL
        {
            snap.items.clone()
        } else {
            // Query all 4 domain adapters concurrently via JoinSet!
            let mut set = JoinSet::new();
            for adapter in &self.adapters {
                let ad = Arc::clone(adapter);
                set.spawn(async move { ad.audit(None).await });
            }
            let mut fresh = Vec::new();
            while let Some(res) = set.join_next().await {
                match res {
                    Ok(Ok(items)) => fresh.extend(items),
                    Ok(Err(err)) => return Err(err),
                    Err(e) => {
                        return Err(DomainError::Storage(format!("audit task panicked: {e}")));
                    }
                }
            }
            fresh.sort_by(|a, b| {
                a.completeness
                    .is_complete
                    .cmp(&b.completeness.is_complete)
                    .then_with(|| b.missing_fields.len().cmp(&a.missing_fields.len()))
                    .then_with(|| b.updated_at.cmp(&a.updated_at))
            });
            *self.audit_cache.write().await = Some(AuditCacheSnapshot {
                created_at: Instant::now(),
                items: fresh.clone(),
            });
            fresh
        };

        let filtered = all_snapshot
            .into_iter()
            .filter(|item| {
                if let Some(mk) = media_kind
                    && item.media_kind != mk
                {
                    return false;
                }
                if let Some(lid) = library_id
                    && item.library_id != lid.0
                {
                    return false;
                }
                true
            })
            .collect();
        Ok(filtered)
    }

    /// Zero-disk-IO completeness audit across all 4 domains with cached fast-path pagination.
    pub async fn audit(&self, q: ScrapeAuditQuery) -> DomainResult<ScrapeAuditResponseDto> {
        let media_kind = match q.media_kind.as_deref().map(str::trim) {
            Some(raw) if !raw.is_empty() && !raw.eq_ignore_ascii_case("all") => {
                Some(MediaKind::parse(raw)?)
            }
            _ => None,
        };
        let library_id = q.library_id.map(LibraryId);
        let (all, review_pending) = tokio::try_join!(
            self.collect_all_audit_items(media_kind, library_id),
            self.scrape_store.count_reviews(),
        )?;

        let mut counts = ScrapeAuditCountsDto {
            total: all.len(),
            review_pending,
            ..Default::default()
        };
        for item in &all {
            if item.completeness.is_complete {
                counts.complete += 1;
            } else {
                counts.incomplete += 1;
            }
            if !item.completeness.has_cover {
                counts.missing_cover += 1;
            }
            if !item.completeness.has_summary {
                counts.missing_summary += 1;
            }
        }

        let filter_mode = q
            .filter
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("incomplete")
            .to_ascii_lowercase();
        let search_low = q
            .search
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_lowercase);

        let filtered: Vec<ScrapeAuditItemDto> = all
            .into_iter()
            .filter(|item| {
                let status_ok = match filter_mode.as_str() {
                    "all" => true,
                    "complete" => item.completeness.is_complete,
                    "missing_cover" => !item.completeness.has_cover,
                    "missing_summary" => !item.completeness.has_summary,
                    _ => !item.completeness.is_complete,
                };
                if !status_ok {
                    return false;
                }
                if let Some(ref needle) = search_low {
                    let in_title = item.title.to_lowercase().contains(needle);
                    let in_sub = item
                        .subtitle
                        .as_deref()
                        .is_some_and(|s| s.to_lowercase().contains(needle));
                    let in_lib = item.library_name.to_lowercase().contains(needle);
                    return in_title || in_sub || in_lib;
                }
                true
            })
            .collect();

        let total = filtered.len();
        let page_size = q.page_size.unwrap_or(50).clamp(1, 200);
        let page = q.page.unwrap_or(1).max(1);
        let start = (page - 1).saturating_mul(page_size);
        let items = filtered.into_iter().skip(start).take(page_size).collect();

        Ok(ScrapeAuditResponseDto {
            counts,
            items,
            total,
            page,
            page_size,
        })
    }

    pub async fn resolve_entity_query(
        &self,
        entity_kind: ScrapeEntityKind,
        entity_id: Uuid,
    ) -> DomainResult<EntityScrapeQueryDto> {
        let adapter = self.adapter_for(entity_kind)?;
        let (lib, query) = adapter.resolve_query(entity_kind, entity_id).await?;
        let state = self
            .scrape_store
            .get_state(entity_kind.as_str(), entity_id)
            .await
            .ok()
            .flatten();
        Ok(EntityScrapeQueryDto {
            entity_kind,
            entity_id,
            library_id: lib.id.0,
            library_name: lib.name,
            write_sidecar_default: lib.settings.write_sidecar_on_scrape,
            query,
            external_ids: state
                .as_ref()
                .map(|s| s.external_ids.clone())
                .unwrap_or_default(),
            locked_fields: state
                .as_ref()
                .map(|s| s.locked_fields.clone())
                .unwrap_or_default(),
        })
    }

    /// Applies scraped metadata to a single entity with per-entity lock, parallel artwork downloads,
    /// `locked_fields` enforcement, self-write watcher suppression, and persistent external IDs.
    pub async fn apply(
        &self,
        actor: &User,
        req: ServerApplyScrapeInput,
    ) -> DomainResult<ScrapeApplyReport> {
        actor.ensure_admin()?;
        let entity_mutex = self.entity_locks.lock_for(req.entity_kind, req.entity_id);
        let _entity_guard = entity_mutex.lock().await;

        let adapter = self.adapter_for(req.entity_kind)?;
        let cfg = self.settings.read().await.clone();
        let prov_hint = (!req.metadata.provider_id.trim().is_empty())
            .then_some(req.metadata.provider_id.as_str());

        let existing_state = self
            .scrape_store
            .get_state(req.entity_kind.as_str(), req.entity_id)
            .await
            .ok()
            .flatten();
        let locked_fields: HashSet<String> = existing_state
            .as_ref()
            .map(|s| s.locked_fields.iter().cloned().collect())
            .unwrap_or_default();

        // Download cover, backdrop, and episode still CONCURRENTLY via tokio::join!
        let cover_url = req
            .selected_cover_url
            .as_deref()
            .or(req.metadata.cover_url.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let backdrop_url = req
            .selected_backdrop_url
            .as_deref()
            .or(req.metadata.backdrop_url.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let thumb_url = req
            .metadata
            .episode_still_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let cover_fut = async {
            if req.apply_cover
                && !locked_fields.contains("cover")
                && let Some(u) = cover_url
            {
                match self
                    .engine
                    .download_artwork(&cfg, prov_hint, u, self.allow_private_ips)
                    .await
                {
                    Ok(pair) => Some(pair),
                    Err(err) => {
                        warn!(url = %u, error = %err, "failed downloading scraped cover artwork");
                        None
                    }
                }
            } else {
                None
            }
        };
        let backdrop_fut = async {
            if req.apply_cover
                && matches!(
                    req.entity_kind,
                    ScrapeEntityKind::VideoMovie | ScrapeEntityKind::VideoShow
                )
                && let Some(u) = backdrop_url
            {
                self.engine
                    .download_artwork(&cfg, prov_hint, u, self.allow_private_ips)
                    .await
                    .ok()
            } else {
                None
            }
        };
        let thumb_fut = async {
            if req.apply_cover
                && req.entity_kind == ScrapeEntityKind::VideoEpisode
                && let Some(u) = thumb_url
            {
                self.engine
                    .download_artwork(&cfg, prov_hint, u, self.allow_private_ips)
                    .await
                    .ok()
            } else {
                None
            }
        };

        let (cover_bytes, backdrop_bytes, thumb_bytes) =
            tokio::join!(cover_fut, backdrop_fut, thumb_fut);

        // Snapshot external IDs & provider info before moving metadata into adapter
        let mut merged_ext_ids = existing_state
            .as_ref()
            .map(|s| s.external_ids.clone())
            .unwrap_or_default();
        if !req.metadata.provider_id.trim().is_empty()
            && !req.metadata.external_id.trim().is_empty()
        {
            merged_ext_ids.insert(
                req.metadata.provider_id.trim().to_string(),
                req.metadata.external_id.trim().to_string(),
            );
        }
        for (k, v) in &req.metadata.external_ids {
            if !k.trim().is_empty() && !v.trim().is_empty() {
                merged_ext_ids.insert(k.trim().to_string(), v.trim().to_string());
            }
        }
        let lib_id_opt = adapter
            .resolve_query(req.entity_kind, req.entity_id)
            .await
            .ok()
            .map(|(l, _)| l.id);

        let domain_req = DomainScrapeApplyInput {
            entity_kind: req.entity_kind,
            entity_id: req.entity_id,
            metadata: req.metadata,
            only_fill_missing: req.only_fill_missing,
            apply_cover: req.apply_cover,
            write_sidecar: req.write_sidecar,
            locked_fields,
            cover_bytes,
            backdrop_bytes,
            thumb_bytes,
        };

        let report = adapter.apply(actor, domain_req).await?;

        // Suppress watcher events for every sidecar/in-place path we just wrote!
        if !report.written_paths.is_empty() {
            self.write_suppress
                .suppress_paths(&report.written_paths, SELF_WRITE_SUPPRESS_TTL);
        }

        // Persist external IDs & scrape timestamp into `media_scrape_states`
        if let Some(library_id) = lib_id_opt {
            let now = Timestamp::now();
            let state = MediaScrapeState {
                entity_key: media_scrape_entity_key(req.entity_kind.as_str(), req.entity_id),
                media_kind: req.entity_kind.media_kind(),
                entity_kind: req.entity_kind.as_str().to_string(),
                entity_id: req.entity_id,
                library_id,
                external_ids: merged_ext_ids,
                locked_fields: existing_state.map(|s| s.locked_fields).unwrap_or_default(),
                last_scraped_at: Some(now),
                updated_at: now,
            };
            let _ = self.scrape_store.upsert_state(&state).await;
        }

        let _ = self
            .scrape_store
            .delete_reviews_by_entity(req.entity_kind.as_str(), req.entity_id)
            .await;
        self.invalidate_audit_cache().await;
        Ok(report)
    }

    /// Atomically pops a review queue item (eliminating TOCTOU double-approval races) and applies it.
    pub async fn approve_review_item(
        &self,
        actor: &User,
        review_id: Uuid,
        input: ApproveReviewInput,
    ) -> DomainResult<ScrapeApplyReport> {
        actor.ensure_admin()?;
        let rec = self
            .scrape_store
            .take_review(review_id)
            .await?
            .ok_or_else(|| DomainError::NotFound("review item not found".into()))?;
        let item = review_record_to_dto(rec.clone())?;

        let metadata = input.metadata.unwrap_or(item.proposed);
        let apply_req = ServerApplyScrapeInput {
            entity_kind: item.entity_kind,
            entity_id: item.entity_id,
            metadata,
            only_fill_missing: input.only_fill_missing.unwrap_or(true),
            apply_cover: input.apply_cover.unwrap_or(true),
            selected_cover_url: input.selected_cover_url,
            selected_backdrop_url: None,
            write_sidecar: input.write_sidecar,
        };
        match self.apply(actor, apply_req).await {
            Ok(report) => Ok(report),
            Err(err) => {
                // Restore the review item on failure unless the target entity itself was deleted (404)
                if !matches!(err, DomainError::NotFound(_)) {
                    let _ = self.scrape_store.upsert_review(&rec).await;
                }
                Err(err)
            }
        }
    }

    /// Batch-enriches all local episodes of a TV show using 1 upstream API call per season (TMDB).
    #[cfg(feature = "video")]
    pub async fn scrape_show_episodes(
        &self,
        actor: &User,
        show_id: Uuid,
        input: ScrapeShowEpisodesInput,
    ) -> DomainResult<ScrapeShowEpisodesReportDto> {
        actor.ensure_admin()?;
        let entity_mutex = self
            .entity_locks
            .lock_for(ScrapeEntityKind::VideoShow, show_id);
        let _entity_guard = entity_mutex.lock().await;

        let state = self
            .scrape_store
            .get_state(ScrapeEntityKind::VideoShow.as_str(), show_id)
            .await
            .ok()
            .flatten();
        let locked_fields: HashSet<String> = state
            .as_ref()
            .map(|s| s.locked_fields.iter().cloned().collect())
            .unwrap_or_default();

        let (provider_id, external_id) = match (input.provider_id, input.external_id) {
            (Some(p), Some(e)) if !p.trim().is_empty() && !e.trim().is_empty() => {
                (p.trim().to_string(), e.trim().to_string())
            }
            _ => {
                if let Some(tmdb_id) = state
                    .as_ref()
                    .and_then(|s| s.external_ids.get("tmdb"))
                    .filter(|v| !v.trim().is_empty())
                {
                    ("tmdb".to_string(), tmdb_id.clone())
                } else {
                    return Err(DomainError::Validation(
                        "该剧集尚未绑定 TMDB ID，请先识别刮削剧集主体后再抓取整季分集".into(),
                    ));
                }
            }
        };

        let seasons = self.video_ingest.list_show_season_numbers(show_id).await?;
        if seasons.is_empty() {
            return Ok(ScrapeShowEpisodesReportDto {
                show_id,
                seasons_fetched: 0,
                episodes_updated: 0,
                sidecar_warning: None,
            });
        }

        let cfg = self.settings.read().await.clone();
        let mut all_ep_meta = Vec::new();
        let mut seasons_fetched = 0usize;
        for s in seasons {
            match self
                .engine
                .fetch_season_episodes(&cfg, &provider_id, &external_id, s, None)
                .await
            {
                Ok(eps) if !eps.is_empty() => {
                    seasons_fetched += 1;
                    all_ep_meta.extend(eps);
                }
                Ok(_) => {}
                Err(err) => {
                    warn!(show_id = %show_id, season = s, error = %err, "failed fetching season episodes");
                }
            }
        }

        // Download episode stills with bounded concurrency
        let mut stills_by_ep: HashMap<(u32, u32), (Vec<u8>, String)> = HashMap::new();
        if !locked_fields.contains("cover") {
            let mut still_jobs: Vec<((u32, u32), String)> = all_ep_meta
                .iter()
                .filter_map(|e| {
                    let url = e.still_url.as_deref()?.trim();
                    (!url.is_empty())
                        .then(|| ((e.season_number, e.episode_number), url.to_string()))
                })
                .collect();
            let mut set = JoinSet::new();
            let mut next_idx = 0usize;
            while next_idx < still_jobs.len() && set.len() < MAX_STILL_DOWNLOAD_CONCURRENCY {
                let (key, url) = still_jobs[next_idx].clone();
                next_idx += 1;
                let engine = self.engine.clone();
                let cfg_c = cfg.clone();
                let pid = provider_id.clone();
                let allow_priv = self.allow_private_ips;
                set.spawn(async move {
                    let res = engine
                        .download_artwork(&cfg_c, Some(&pid), &url, allow_priv)
                        .await;
                    (key, res)
                });
            }
            while let Some(res) = set.join_next().await {
                if let Ok((key, Ok(pair))) = res {
                    stills_by_ep.insert(key, pair);
                }
                if next_idx < still_jobs.len() {
                    let (key, url) = std::mem::take(&mut still_jobs[next_idx]);
                    next_idx += 1;
                    let engine = self.engine.clone();
                    let cfg_c = cfg.clone();
                    let pid = provider_id.clone();
                    let allow_priv = self.allow_private_ips;
                    set.spawn(async move {
                        let res = engine
                            .download_artwork(&cfg_c, Some(&pid), &url, allow_priv)
                            .await;
                        (key, res)
                    });
                }
            }
        }

        let (episodes_updated, written_paths, warnings) = self
            .video_ingest
            .apply_season_episodes(
                actor,
                show_id,
                &all_ep_meta,
                &stills_by_ep,
                input.only_fill_missing.unwrap_or(true),
                input.write_sidecar,
                &locked_fields,
            )
            .await?;

        if !written_paths.is_empty() {
            self.write_suppress
                .suppress_paths(&written_paths, SELF_WRITE_SUPPRESS_TTL);
        }
        self.invalidate_audit_cache().await;

        Ok(ScrapeShowEpisodesReportDto {
            show_id,
            seasons_fetched,
            episodes_updated,
            sidecar_warning: (!warnings.is_empty()).then(|| warnings.join("; ")),
        })
    }

    #[cfg(not(feature = "video"))]
    pub async fn scrape_show_episodes(
        &self,
        actor: &User,
        _show_id: Uuid,
        _input: ScrapeShowEpisodesInput,
    ) -> DomainResult<ScrapeShowEpisodesReportDto> {
        actor.ensure_admin()?;
        Err(DomainError::UnsupportedFormat(
            "video module is disabled".into(),
        ))
    }

    /// Starts a bounded-concurrency asynchronous batch scraping job with per-scope single-flight
    /// protection, per-entity locks, DB review queue routing, and graceful shutdown/cancel support.
    pub async fn start_batch_scrape(
        self: &Arc<Self>,
        actor: User,
        input: BatchScrapeInput,
    ) -> DomainResult<ScrapeJobDto> {
        actor.ensure_admin()?;
        let media_kind = match input.media_kind.as_deref().map(str::trim) {
            Some(raw) if !raw.is_empty() && !raw.eq_ignore_ascii_case("all") => {
                Some(MediaKind::parse(raw)?)
            }
            _ => None,
        };
        let scope_key = format!(
            "{}:{}",
            media_kind.map(MediaKind::as_str).unwrap_or("all"),
            input
                .library_id
                .map(|id| id.to_string())
                .unwrap_or_else(|| "all".into())
        );
        {
            let mut active = self
                .active_batch_scopes
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if !active.insert(scope_key.clone()) {
                return Err(DomainError::Conflict(
                    "该范围已有批量刮削任务正在运行，请等待完成或先取消".into(),
                ));
            }
        }
        let release_scope = |svc: &ServerScraperService, key: &str| {
            svc.active_batch_scopes
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(key);
        };

        let limit = input.limit.unwrap_or(100).clamp(1, 500);
        let items_res: DomainResult<Vec<ScrapeAuditItemDto>> = if !input.targets.is_empty() {
            let mut resolved = Vec::new();
            for t in input.targets.into_iter().take(limit) {
                if let Ok(q) = self.resolve_entity_query(t.entity_kind, t.entity_id).await {
                    resolved.push(ScrapeAuditItemDto {
                        media_kind: t.entity_kind.media_kind(),
                        entity_kind: t.entity_kind,
                        entity_id: t.entity_id,
                        library_id: q.library_id,
                        library_name: q.library_name,
                        title: q.query.keyword.clone(),
                        subtitle: q.query.artist_or_author.clone(),
                        year: q.query.year,
                        cover_url: None,
                        item_count: None,
                        suggested_query: q.query,
                        completeness: Default::default(),
                        missing_fields: Vec::new(),
                        write_sidecar_default: q.write_sidecar_default,
                        updated_at: now_iso(),
                    });
                }
            }
            Ok(resolved)
        } else {
            self.collect_all_audit_items(media_kind, input.library_id.map(LibraryId))
                .await
                .map(|list| {
                    list.into_iter()
                        .filter(|item| !item.completeness.is_complete)
                        .take(limit)
                        .collect()
                })
        };
        let items = match items_res {
            Ok(v) => v,
            Err(e) => {
                release_scope(self, &scope_key);
                return Err(e);
            }
        };

        let job_id = Uuid::now_v7().to_string();
        let total = items.len();
        let initial_job = ScrapeJobDto {
            id: job_id.clone(),
            status: if total == 0 {
                "completed".into()
            } else {
                "running".into()
            },
            total,
            completed: 0,
            applied: 0,
            review_queued: 0,
            skipped: 0,
            failed: 0,
            started_at: now_iso(),
            finished_at: (total == 0).then(now_iso),
            message: (total == 0).then(|| "没有需要刮削的缺失条目".into()),
        };
        self.upsert_job(initial_job.clone()).await;
        if total == 0 {
            release_scope(self, &scope_key);
            return Ok(initial_job);
        }

        let (cancel_tx, mut cancel_rx) = watch::channel(false);
        self.job_cancels
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(job_id.clone(), cancel_tx);

        let threshold = input.min_auto_apply_confidence.unwrap_or(82).clamp(40, 100);
        let only_fill_missing = input.only_fill_missing.unwrap_or(true);
        let apply_cover = input.apply_cover.unwrap_or(true);
        let write_sidecar = input.write_sidecar;

        let svc = Arc::clone(self);
        let mut shutdown_rx = self.shutdown_rx.clone();
        let initial_return = initial_job.clone();

        tokio::spawn(async move {
            enum ItemOutcome {
                Applied,
                ReviewQueued,
                Skipped,
                Failed,
            }

            let mut job = initial_job;
            let mut iter = items.into_iter();
            let mut in_flight: JoinSet<ItemOutcome> = JoinSet::new();
            let mut cancelled = false;

            let spawn_one = |set: &mut JoinSet<ItemOutcome>, item: ScrapeAuditItemDto| {
                let svc_c = Arc::clone(&svc);
                let actor_c = actor.clone();
                set.spawn(async move {
                    match svc_c.aggregate(item.suggested_query.clone()).await {
                        Ok(agg) => {
                            let conf: ScrapeConfidence =
                                agg.merged.confidence.clone().unwrap_or_else(|| {
                                    compute_match_confidence(
                                        &item.suggested_query,
                                        &agg.merged.metadata,
                                        agg.details_by_provider.len(),
                                    )
                                });
                            let has_data = agg.merged.metadata.title.is_some()
                                || agg.merged.metadata.cover_url.is_some()
                                || agg.merged.metadata.summary.is_some();
                            if !has_data {
                                return ItemOutcome::Skipped;
                            }
                            if should_auto_apply(&conf, threshold) {
                                let res = svc_c
                                    .apply(
                                        &actor_c,
                                        ServerApplyScrapeInput {
                                            entity_kind: item.entity_kind,
                                            entity_id: item.entity_id,
                                            metadata: agg.merged.metadata,
                                            only_fill_missing,
                                            apply_cover,
                                            selected_cover_url: None,
                                            selected_backdrop_url: None,
                                            write_sidecar,
                                        },
                                    )
                                    .await;
                                match res {
                                    Ok(_) => ItemOutcome::Applied,
                                    Err(err) => {
                                        warn!(entity_id = %item.entity_id, error = %err, "batch scrape apply failed");
                                        ItemOutcome::Failed
                                    }
                                }
                            } else {
                                let dto = ScrapeReviewItemDto {
                                    id: Uuid::now_v7(),
                                    media_kind: item.media_kind,
                                    entity_kind: item.entity_kind,
                                    entity_id: item.entity_id,
                                    library_id: item.library_id,
                                    library_name: item.library_name.clone(),
                                    current_title: item.title.clone(),
                                    current_subtitle: item.subtitle.clone(),
                                    query: item.suggested_query.clone(),
                                    proposed: agg.merged.metadata,
                                    field_sources: agg.merged.field_sources,
                                    artwork_candidates: agg.merged.artwork_candidates,
                                    confidence: conf,
                                    write_sidecar_default: item.write_sidecar_default,
                                    created_at: now_iso(),
                                };
                                match review_dto_to_record(&dto) {
                                    Ok(rec) => {
                                        if let Err(err) = svc_c.scrape_store.upsert_review(&rec).await {
                                            warn!(entity_id = %item.entity_id, error = %err, "failed saving review item");
                                            ItemOutcome::Failed
                                        } else {
                                            ItemOutcome::ReviewQueued
                                        }
                                    }
                                    Err(_) => ItemOutcome::Failed,
                                }
                            }
                        }
                        Err(err) => {
                            warn!(entity_id = %item.entity_id, error = %err, "batch scrape aggregate failed");
                            ItemOutcome::Failed
                        }
                    }
                });
            };

            // Prime bounded concurrency pipeline (up to MAX_BATCH_CONCURRENCY in flight)
            for _ in 0..MAX_BATCH_CONCURRENCY {
                if let Some(item) = iter.next() {
                    spawn_one(&mut in_flight, item);
                }
            }

            while !in_flight.is_empty() {
                tokio::select! {
                    _ = shutdown_rx.changed(), if !cancelled => {
                        if *shutdown_rx.borrow() {
                            cancelled = true;
                            in_flight.abort_all();
                            break;
                        }
                    }
                    _ = cancel_rx.changed(), if !cancelled => {
                        if *cancel_rx.borrow() {
                            cancelled = true;
                            in_flight.abort_all();
                            break;
                        }
                    }
                    maybe_res = in_flight.join_next() => {
                        let Some(res) = maybe_res else { break; };
                        match res {
                            Ok(ItemOutcome::Applied) => job.applied += 1,
                            Ok(ItemOutcome::ReviewQueued) => job.review_queued += 1,
                            Ok(ItemOutcome::Skipped) => job.skipped += 1,
                            Ok(ItemOutcome::Failed) | Err(_) => job.failed += 1,
                        }
                        job.completed += 1;
                        svc.upsert_job(job.clone()).await;
                        svc.events.publish(SystemEvent::ScrapeJobProgress {
                            job_id: job.id.clone(),
                            status: job.status.clone(),
                            completed: job.completed,
                            total: job.total,
                            applied: job.applied,
                            review_queued: job.review_queued,
                            failed: job.failed,
                        });
                        if !cancelled
                            && !*cancel_rx.borrow()
                            && !*shutdown_rx.borrow()
                            && let Some(next_item) = iter.next()
                        {
                            spawn_one(&mut in_flight, next_item);
                        }
                    }
                }
            }

            job.status = if cancelled {
                "cancelled".to_string()
            } else {
                "completed".to_string()
            };
            job.finished_at = Some(now_iso());
            svc.upsert_job(job.clone()).await;
            svc.invalidate_audit_cache().await;
            svc.job_cancels
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&job.id);
            svc.active_batch_scopes
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&scope_key);
            svc.events.publish(SystemEvent::ScrapeJobProgress {
                job_id: job.id.clone(),
                status: job.status.clone(),
                completed: job.completed,
                total: job.total,
                applied: job.applied,
                review_queued: job.review_queued,
                failed: job.failed,
            });
        });

        Ok(initial_return)
    }

    /// Invoked automatically after a library scan finishes with newly added items when
    /// `library.settings.auto_scrape_on_scan` is enabled.
    pub async fn auto_scrape_library_after_scan(self: &Arc<Self>, library_id: LibraryId) {
        self.invalidate_audit_cache().await;
        let Ok(Some(lib)) = self.libraries_repo.find_by_id(library_id).await else {
            return;
        };
        if !lib.settings.auto_scrape_on_scan {
            return;
        }
        let Ok(admin) = self.resolve_system_admin().await else {
            return;
        };
        info!(library_id = %library_id, library = %lib.name, "starting post-scan automatic silent scrape");
        let _ = self
            .start_batch_scrape(
                admin,
                BatchScrapeInput {
                    media_kind: Some(lib.media_kind.as_str().to_string()),
                    library_id: Some(library_id.0),
                    targets: Vec::new(),
                    min_auto_apply_confidence: Some(82),
                    only_fill_missing: Some(lib.settings.only_fill_missing_on_auto_scrape),
                    apply_cover: Some(true),
                    write_sidecar: Some(lib.settings.write_sidecar_on_scrape),
                    limit: Some(100),
                },
            )
            .await;
    }
}
