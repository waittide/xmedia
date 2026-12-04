use std::sync::Arc;

use tracing::{info, warn};
use uuid::Uuid;
use xmedia_core::application::ports::SystemEvent;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::library::{LibraryId, MediaKind};
use xmedia_core::domain::user::User;
use xmedia_scraper::{
    AggregateScrapeResponse, DomainScrapeApplyInput, ScrapeApplyReport, ScrapeAuditItemDto,
    ScrapeCandidate, ScrapeConfidence, ScrapeEntityKind, ScrapeQuery, ScrapeTargetKind,
    ScrapedMetadata, compute_match_confidence,
};

use super::{
    ApproveReviewInput, BatchScrapeInput, EntityScrapeQueryDto, ScrapeAuditCountsDto,
    ScrapeAuditQuery, ScrapeAuditResponseDto, ScrapeJobDto, ScrapeReviewItemDto,
    ServerApplyScrapeInput, ServerScraperService, now_iso, should_auto_apply,
};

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

    async fn collect_all_audit_items(
        &self,
        media_kind: Option<MediaKind>,
        library_id: Option<LibraryId>,
    ) -> DomainResult<Vec<ScrapeAuditItemDto>> {
        let mut items = Vec::new();
        #[cfg(feature = "book")]
        if media_kind.is_none() || media_kind == Some(MediaKind::Book) {
            items.extend(
                self.book_catalog
                    .audit_scrape_candidates(library_id)
                    .await?,
            );
        }
        #[cfg(feature = "comic")]
        if media_kind.is_none() || media_kind == Some(MediaKind::Comic) {
            items.extend(
                self.comic_catalog
                    .audit_scrape_candidates(library_id)
                    .await?,
            );
        }
        #[cfg(feature = "music")]
        if media_kind.is_none() || media_kind == Some(MediaKind::Music) {
            items.extend(
                self.music_ingest
                    .audit_scrape_candidates(library_id)
                    .await?,
            );
        }
        #[cfg(feature = "video")]
        if media_kind.is_none() || media_kind == Some(MediaKind::Video) {
            items.extend(
                self.video_ingest
                    .audit_scrape_candidates(library_id)
                    .await?,
            );
        }
        items.sort_by(|a, b| {
            a.completeness
                .is_complete
                .cmp(&b.completeness.is_complete)
                .then_with(|| b.missing_fields.len().cmp(&a.missing_fields.len()))
                .then_with(|| b.updated_at.cmp(&a.updated_at))
        });
        Ok(items)
    }

    /// Zero-disk-IO completeness audit across all 4 domains.
    pub async fn audit(&self, q: ScrapeAuditQuery) -> DomainResult<ScrapeAuditResponseDto> {
        let media_kind = match q.media_kind.as_deref().map(str::trim) {
            Some(raw) if !raw.is_empty() && !raw.eq_ignore_ascii_case("all") => {
                Some(MediaKind::parse(raw)?)
            }
            _ => None,
        };
        let library_id = q.library_id.map(LibraryId);
        let all = self.collect_all_audit_items(media_kind, library_id).await?;
        let review_pending = self.review_queue.read().await.len();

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
            .filter(|item| match filter_mode.as_str() {
                "all" => true,
                "complete" => item.completeness.is_complete,
                "missing_cover" => !item.completeness.has_cover,
                "missing_summary" => !item.completeness.has_summary,
                _ => !item.completeness.is_complete,
            })
            .filter(|item| {
                let Some(ref term) = search_low else {
                    return true;
                };
                item.title.to_lowercase().contains(term)
                    || item
                        .subtitle
                        .as_deref()
                        .is_some_and(|s| s.to_lowercase().contains(term))
                    || item.library_name.to_lowercase().contains(term)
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
        let (lib, query) = match entity_kind {
            ScrapeEntityKind::Book => {
                #[cfg(feature = "book")]
                {
                    self.book_catalog.resolve_scrape_query(entity_id).await?
                }
                #[cfg(not(feature = "book"))]
                {
                    return Err(DomainError::UnsupportedFormat(
                        "book module is disabled".into(),
                    ));
                }
            }
            ScrapeEntityKind::ComicSeries => {
                #[cfg(feature = "comic")]
                {
                    self.comic_catalog.resolve_scrape_query(entity_id).await?
                }
                #[cfg(not(feature = "comic"))]
                {
                    return Err(DomainError::UnsupportedFormat(
                        "comic module is disabled".into(),
                    ));
                }
            }
            ScrapeEntityKind::MusicAlbum | ScrapeEntityKind::MusicTrack => {
                #[cfg(feature = "music")]
                {
                    self.music_ingest
                        .resolve_scrape_query(entity_kind, entity_id)
                        .await?
                }
                #[cfg(not(feature = "music"))]
                {
                    return Err(DomainError::UnsupportedFormat(
                        "music module is disabled".into(),
                    ));
                }
            }
            ScrapeEntityKind::VideoMovie
            | ScrapeEntityKind::VideoShow
            | ScrapeEntityKind::VideoEpisode => {
                #[cfg(feature = "video")]
                {
                    self.video_ingest
                        .resolve_scrape_query(entity_kind, entity_id)
                        .await?
                }
                #[cfg(not(feature = "video"))]
                {
                    return Err(DomainError::UnsupportedFormat(
                        "video module is disabled".into(),
                    ));
                }
            }
        };

        Ok(EntityScrapeQueryDto {
            entity_kind,
            entity_id,
            library_id: lib.id,
            library_name: lib.name,
            write_sidecar_default: lib.settings.write_sidecar_on_scrape,
            query,
        })
    }

    pub async fn apply(
        &self,
        actor: &User,
        req: ServerApplyScrapeInput,
    ) -> DomainResult<ScrapeApplyReport> {
        actor.ensure_admin()?;
        let cfg = self.settings.read().await.clone();
        let prov_hint = (!req.metadata.provider_id.trim().is_empty())
            .then_some(req.metadata.provider_id.as_str());

        let cover_url = req
            .selected_cover_url
            .as_deref()
            .or(req.metadata.cover_url.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let cover_bytes = if req.apply_cover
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
        };

        let backdrop_url = req
            .selected_backdrop_url
            .as_deref()
            .or(req.metadata.backdrop_url.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let backdrop_bytes = if req.apply_cover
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
        };

        let thumb_bytes = if req.apply_cover
            && req.entity_kind == ScrapeEntityKind::VideoEpisode
            && let Some(u) = req
                .metadata
                .episode_still_url
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        {
            self.engine
                .download_artwork(&cfg, prov_hint, u, self.allow_private_ips)
                .await
                .ok()
        } else {
            None
        };

        let domain_req = DomainScrapeApplyInput {
            entity_kind: req.entity_kind,
            entity_id: req.entity_id,
            metadata: req.metadata,
            only_fill_missing: req.only_fill_missing,
            apply_cover: req.apply_cover,
            write_sidecar: req.write_sidecar,
            cover_bytes,
            backdrop_bytes,
            thumb_bytes,
        };

        let report = match req.entity_kind {
            ScrapeEntityKind::Book => {
                #[cfg(feature = "book")]
                {
                    self.book_catalog
                        .apply_scraped_metadata(actor, domain_req)
                        .await?
                }
                #[cfg(not(feature = "book"))]
                {
                    return Err(DomainError::UnsupportedFormat(
                        "book module is disabled".into(),
                    ));
                }
            }
            ScrapeEntityKind::ComicSeries => {
                #[cfg(feature = "comic")]
                {
                    self.comic_catalog
                        .apply_scraped_metadata(actor, domain_req)
                        .await?
                }
                #[cfg(not(feature = "comic"))]
                {
                    return Err(DomainError::UnsupportedFormat(
                        "comic module is disabled".into(),
                    ));
                }
            }
            ScrapeEntityKind::MusicAlbum | ScrapeEntityKind::MusicTrack => {
                #[cfg(feature = "music")]
                {
                    self.music_ingest
                        .apply_scraped_metadata(actor, domain_req)
                        .await?
                }
                #[cfg(not(feature = "music"))]
                {
                    return Err(DomainError::UnsupportedFormat(
                        "music module is disabled".into(),
                    ));
                }
            }
            ScrapeEntityKind::VideoMovie
            | ScrapeEntityKind::VideoShow
            | ScrapeEntityKind::VideoEpisode => {
                #[cfg(feature = "video")]
                {
                    self.video_ingest
                        .apply_scraped_metadata(actor, domain_req)
                        .await?
                }
                #[cfg(not(feature = "video"))]
                {
                    return Err(DomainError::UnsupportedFormat(
                        "video module is disabled".into(),
                    ));
                }
            }
        };

        self.remove_review_for_entity(req.entity_kind, req.entity_id)
            .await;
        Ok(report)
    }

    pub async fn approve_review_item(
        &self,
        actor: &User,
        review_id: Uuid,
        input: ApproveReviewInput,
    ) -> DomainResult<ScrapeApplyReport> {
        actor.ensure_admin()?;
        let item = self
            .review_queue
            .read()
            .await
            .iter()
            .find(|r| r.id == review_id)
            .cloned()
            .ok_or_else(|| DomainError::NotFound("review item not found".into()))?;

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
        let report = self.apply(actor, apply_req).await?;
        let _ = self.dismiss_review_item(review_id).await;
        Ok(report)
    }

    /// Starts an asynchronous batch scraping job; high-confidence hits are applied immediately,
    /// while medium/low-confidence hits are routed into the persistent Review Queue.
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
        let limit = input.limit.unwrap_or(100).clamp(1, 500);

        let items: Vec<ScrapeAuditItemDto> = if !input.targets.is_empty() {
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
            resolved
        } else {
            self.collect_all_audit_items(media_kind, input.library_id.map(LibraryId))
                .await?
                .into_iter()
                .filter(|item| !item.completeness.is_complete)
                .take(limit)
                .collect()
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
            return Ok(initial_job);
        }

        let threshold = input.min_auto_apply_confidence.unwrap_or(82).clamp(40, 100);
        let only_fill_missing = input.only_fill_missing.unwrap_or(true);
        let apply_cover = input.apply_cover.unwrap_or(true);
        let write_sidecar = input.write_sidecar;

        let svc = Arc::clone(self);
        tokio::spawn(async move {
            let mut job = initial_job;
            for item in items {
                match svc.aggregate(item.suggested_query.clone()).await {
                    Ok(agg) => {
                        let conf: ScrapeConfidence =
                            agg.merged.confidence.clone().unwrap_or_else(|| {
                                compute_match_confidence(
                                    &item.suggested_query,
                                    &agg.merged.metadata,
                                    agg.details_by_provider.len(),
                                )
                            });
                        let has_hit = agg
                            .merged
                            .metadata
                            .title
                            .as_deref()
                            .is_some_and(|s| !s.trim().is_empty())
                            || agg.merged.metadata.cover_url.is_some();

                        if !has_hit {
                            job.skipped += 1;
                        } else if should_auto_apply(&conf, threshold) {
                            let apply_res = svc
                                .apply(
                                    &actor,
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
                            match apply_res {
                                Ok(_) => job.applied += 1,
                                Err(err) => {
                                    warn!(entity_id = %item.entity_id, error = %err, "batch scrape apply failed");
                                    job.failed += 1;
                                }
                            }
                        } else {
                            svc.upsert_review_item(ScrapeReviewItemDto {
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
                            })
                            .await;
                            job.review_queued += 1;
                        }
                    }
                    Err(err) => {
                        warn!(entity_id = %item.entity_id, error = %err, "batch scrape aggregate failed");
                        job.failed += 1;
                    }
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
            }

            job.status = "completed".to_string();
            job.finished_at = Some(now_iso());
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
        });

        Ok(self
            .jobs
            .read()
            .await
            .iter()
            .find(|j| j.id == job_id)
            .cloned()
            .unwrap_or_else(|| ScrapeJobDto {
                id: job_id,
                status: "running".into(),
                total,
                completed: 0,
                applied: 0,
                review_queued: 0,
                skipped: 0,
                failed: 0,
                started_at: now_iso(),
                finished_at: None,
                message: None,
            }))
    }

    /// Invoked automatically after a library scan finishes with newly added items when
    /// `library.settings.auto_scrape_on_scan` is enabled.
    pub async fn auto_scrape_library_after_scan(self: &Arc<Self>, library_id: LibraryId) {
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
