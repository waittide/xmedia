use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use jiff::Timestamp;
use uuid::Uuid;
use xmedia_core::application::ports::SystemEvent;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::library::{Library, LibraryId, MediaKind};
use xmedia_core::domain::user::User;
use xmedia_formats::video::filename::{dir_has_single_video, is_season_dir};
use xmedia_formats::video::nfo::{
    NfoActor, NfoRootKind, NfoUniqueId, VideoNfoMeta, find_existing_nfo, find_show_nfo_for_episode,
};
use xmedia_formats::video::nfo_write::{
    render_tvshow_nfo_xml_preserving, render_video_nfo_xml_preserving,
};
use xmedia_scraper::{
    DomainScrapeApplyInput, FillPolicy, ScrapeApplyReport, ScrapeAuditItemDto,
    ScrapeCompletenessDto, ScrapeEntityKind, ScrapeQuery, ScrapeTargetKind, ScrapedMetadata,
    SeasonEpisodeMetadata, SidecarWriteOutcome, image_ext_for_mime, run_sidecar_write_blocking,
    write_file_atomic,
};

use crate::application::ingest::VideoIngestService;
use crate::domain::id::{ShowId, VideoId};
use crate::domain::repository::{ShowScope, VideoCatalogMutation, VideoScope};
use crate::domain::show::{ShowMetadataPatch, ShowSource, VideoShow};
use crate::domain::video::{ShowQueryFilter, VideoItem, VideoMetadataPatch, VideoSource};

fn build_unique_ids(meta: &ScrapedMetadata) -> Vec<NfoUniqueId> {
    let mut out = Vec::new();
    let mut first = true;
    for (k, v) in &meta.external_ids {
        let val = v.trim();
        if !val.is_empty() {
            out.push(NfoUniqueId {
                id_type: k.clone(),
                value: val.to_string(),
                is_default: first,
            });
            first = false;
        }
    }
    if out.is_empty() && !meta.provider_id.trim().is_empty() && !meta.external_id.trim().is_empty()
    {
        out.push(NfoUniqueId {
            id_type: meta.provider_id.clone(),
            value: meta.external_id.clone(),
            is_default: true,
        });
    }
    out
}

/// Shared NFO struct builder eliminating duplication between TV shows, movies, and episodes.
#[allow(clippy::too_many_arguments)]
fn build_video_nfo_meta(
    root_kind: NfoRootKind,
    is_episode: bool,
    title: &str,
    show_title: Option<String>,
    season_number: Option<u32>,
    episode_number: Option<u32>,
    year: Option<i32>,
    summary: &str,
    genres: &[String],
    tags: &[String],
    meta: &ScrapedMetadata,
) -> VideoNfoMeta {
    VideoNfoMeta {
        root_kind,
        is_episode,
        title: Some(title.to_string()),
        original_title: meta.original_title.clone(),
        show_title,
        season_number,
        episode_number,
        year,
        premiered: meta.published_date.clone(),
        summary: (!summary.trim().is_empty()).then(|| summary.to_string()),
        genres: genres.to_vec(),
        tags: tags.to_vec(),
        directors: meta.illustrators_or_directors.clone(),
        actors: meta.cast.clone(),
        actor_details: meta
            .cast
            .iter()
            .map(|name| NfoActor {
                name: name.clone(),
                role: None,
                thumb: None,
            })
            .collect(),
        studio: meta.publisher_or_studio.clone(),
        rating: meta.rating,
        tmdb_id: meta.external_ids.get("tmdb").cloned(),
        bangumi_id: meta.external_ids.get("bangumi").cloned(),
        unique_ids: build_unique_ids(meta),
        ..Default::default()
    }
}

fn show_to_audit_item(show: &VideoShow, lib: &Library) -> ScrapeAuditItemDto {
    let (completeness, missing_fields) = ScrapeCompletenessDto::evaluate(
        !show.title.trim().is_empty(),
        true,
        !show.summary.trim().is_empty(),
        show.poster_key.is_some(),
        show.year.is_some(),
        !show.genres.is_empty() || !show.tags.is_empty(),
        false,
        true,
        true,
    );
    ScrapeAuditItemDto {
        media_kind: MediaKind::Video,
        entity_kind: ScrapeEntityKind::VideoShow,
        entity_id: show.id.0,
        library_id: lib.id.0,
        library_name: lib.name.clone(),
        title: show.title.clone(),
        subtitle: Some(format!(
            "{} 季 · {} 集",
            show.season_count, show.episode_count
        )),
        year: show.year,
        cover_url: show
            .poster_key
            .as_ref()
            .map(|_| format!("/api/v1/video/shows/{}/poster", show.id.0)),
        item_count: Some(show.episode_count),
        suggested_query: ScrapeQuery {
            target: Some(ScrapeTargetKind::TvShow),
            keyword: show.title.clone(),
            year: show.year,
            ..Default::default()
        },
        completeness,
        missing_fields,
        write_sidecar_default: lib.settings.write_sidecar_on_scrape,
        updated_at: show.updated_at.to_string(),
    }
}

fn movie_to_audit_item(video: &VideoItem, lib: &Library) -> ScrapeAuditItemDto {
    let is_episode = video.show_id.is_some();
    let (completeness, missing_fields) = ScrapeCompletenessDto::evaluate(
        !video.title.trim().is_empty(),
        true,
        !video.summary.trim().is_empty(),
        video.poster_key.is_some(),
        video.year.is_some(),
        !video.genres.is_empty() || !video.tags.is_empty(),
        false,
        true,
        true,
    );
    let keyword = if is_episode {
        video
            .show_title
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| video.title.clone())
    } else {
        video.title.clone()
    };
    ScrapeAuditItemDto {
        media_kind: MediaKind::Video,
        entity_kind: if is_episode {
            ScrapeEntityKind::VideoEpisode
        } else {
            ScrapeEntityKind::VideoMovie
        },
        entity_id: video.id.0,
        library_id: lib.id.0,
        library_name: lib.name.clone(),
        title: video.title.clone(),
        subtitle: video.show_title.clone(),
        year: video.year,
        cover_url: video
            .poster_key
            .as_ref()
            .map(|_| format!("/api/v1/video/videos/{}/poster", video.id.0)),
        item_count: None,
        suggested_query: ScrapeQuery {
            target: Some(if is_episode {
                ScrapeTargetKind::TvShow
            } else {
                ScrapeTargetKind::Movie
            }),
            keyword,
            year: video.year,
            season: video.season_number,
            episode: video.episode_number,
            ..Default::default()
        },
        completeness,
        missing_fields,
        write_sidecar_default: lib.settings.write_sidecar_on_scrape,
        updated_at: video.updated_at.to_string(),
    }
}

fn resolve_show_dir_from_episode(ep_path: &Path) -> Option<PathBuf> {
    let parent = ep_path.parent()?;
    if is_season_dir(parent) {
        parent
            .parent()
            .map(Path::to_path_buf)
            .or_else(|| Some(parent.to_path_buf()))
    } else {
        Some(parent.to_path_buf())
    }
}

fn write_show_nfo_blocking(
    show_dir: &Path,
    show: &VideoShow,
    meta: &ScrapedMetadata,
    poster: Option<&(Vec<u8>, String)>,
    backdrop: Option<&(Vec<u8>, String)>,
) -> SidecarWriteOutcome {
    let mut outcome = SidecarWriteOutcome::default();
    let nfo_path = show_dir.join("tvshow.nfo");
    let existing = std::fs::read(&nfo_path).ok();
    let nfo_meta = build_video_nfo_meta(
        NfoRootKind::TvShow,
        false,
        &show.title,
        Some(show.title.clone()),
        None,
        None,
        show.year,
        &show.summary,
        &show.genres,
        &show.tags,
        meta,
    );
    let xml = render_tvshow_nfo_xml_preserving(
        &nfo_meta,
        nfo_meta.summary.as_deref(),
        existing.as_deref(),
    );
    match write_file_atomic(&nfo_path, xml.as_bytes()) {
        Ok(()) => outcome.written_paths.push(nfo_path),
        Err(msg) => outcome.warnings.push(msg),
    }
    if let Some((bytes, mime)) = poster
        && !bytes.is_empty()
    {
        let p = show_dir.join(format!("poster.{}", image_ext_for_mime(mime)));
        match write_file_atomic(&p, bytes) {
            Ok(()) => outcome.written_paths.push(p),
            Err(msg) => outcome.warnings.push(msg),
        }
    }
    if let Some((bytes, mime)) = backdrop
        && !bytes.is_empty()
    {
        let p = show_dir.join(format!("fanart.{}", image_ext_for_mime(mime)));
        match write_file_atomic(&p, bytes) {
            Ok(()) => outcome.written_paths.push(p),
            Err(msg) => outcome.warnings.push(msg),
        }
    }
    outcome
}

fn write_video_nfo_blocking(
    video_path: &Path,
    video: &VideoItem,
    meta: &ScrapedMetadata,
    poster: Option<&(Vec<u8>, String)>,
    backdrop: Option<&(Vec<u8>, String)>,
    thumb: Option<&(Vec<u8>, String)>,
) -> SidecarWriteOutcome {
    let mut outcome = SidecarWriteOutcome::default();
    let is_episode = video.show_id.is_some();
    let nfo_path = find_existing_nfo(video_path, is_episode)
        .unwrap_or_else(|| video_path.with_extension("nfo"));
    let existing = std::fs::read(&nfo_path).ok();
    let nfo_meta = build_video_nfo_meta(
        if is_episode {
            NfoRootKind::EpisodeDetails
        } else {
            NfoRootKind::Movie
        },
        is_episode,
        &video.title,
        video.show_title.clone(),
        video.season_number,
        video.episode_number,
        video.year,
        &video.summary,
        &video.genres,
        &video.tags,
        meta,
    );
    let xml = render_video_nfo_xml_preserving(&nfo_meta, existing.as_deref());
    match write_file_atomic(&nfo_path, xml.as_bytes()) {
        Ok(()) => outcome.written_paths.push(nfo_path),
        Err(msg) => outcome.warnings.push(msg),
    }

    let parent = video_path.parent().unwrap_or_else(|| Path::new("."));
    let stem = video_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("video");

    if is_episode {
        if let Some((bytes, mime)) = thumb.or(poster)
            && !bytes.is_empty()
        {
            let p = parent.join(format!("{stem}-thumb.{}", image_ext_for_mime(mime)));
            match write_file_atomic(&p, bytes) {
                Ok(()) => outcome.written_paths.push(p),
                Err(msg) => outcome.warnings.push(msg),
            }
        }
        if find_show_nfo_for_episode(video_path).is_none()
            && let Some(show_dir) = resolve_show_dir_from_episode(video_path)
            && let Some(ref show_title) = video.show_title
        {
            let show_nfo = show_dir.join("tvshow.nfo");
            let show_meta = build_video_nfo_meta(
                NfoRootKind::TvShow,
                false,
                show_title,
                Some(show_title.clone()),
                None,
                None,
                video.year,
                meta.show_summary.as_deref().unwrap_or(""),
                &video.genres,
                &video.tags,
                meta,
            );
            let show_xml =
                render_tvshow_nfo_xml_preserving(&show_meta, show_meta.summary.as_deref(), None);
            match write_file_atomic(&show_nfo, show_xml.as_bytes()) {
                Ok(()) => outcome.written_paths.push(show_nfo),
                Err(msg) => outcome.warnings.push(msg),
            }
        }
    } else {
        let dedicated = dir_has_single_video(parent);
        if let Some((bytes, mime)) = poster
            && !bytes.is_empty()
        {
            let ext = image_ext_for_mime(mime);
            let target = if dedicated {
                parent.join(format!("poster.{ext}"))
            } else {
                parent.join(format!("{stem}-poster.{ext}"))
            };
            match write_file_atomic(&target, bytes) {
                Ok(()) => outcome.written_paths.push(target),
                Err(msg) => outcome.warnings.push(msg),
            }
        }
        if let Some((bytes, mime)) = backdrop
            && !bytes.is_empty()
        {
            let ext = image_ext_for_mime(mime);
            let target = if dedicated {
                parent.join(format!("fanart.{ext}"))
            } else {
                parent.join(format!("{stem}-fanart.{ext}"))
            };
            match write_file_atomic(&target, bytes) {
                Ok(()) => outcome.written_paths.push(target),
                Err(msg) => outcome.warnings.push(msg),
            }
        }
    }
    outcome
}

impl VideoIngestService {
    /// Pure-DB zero-disk-IO completeness audit of TV shows & standalone movies across video libraries.
    pub async fn audit_scrape_candidates(
        &self,
        library_id: Option<LibraryId>,
    ) -> DomainResult<Vec<ScrapeAuditItemDto>> {
        let libs = match library_id {
            Some(id) => self
                .libraries_repo()
                .find_by_id(id)
                .await?
                .into_iter()
                .filter(|l| l.media_kind == MediaKind::Video)
                .collect(),
            None => self.libraries_repo().list(Some(MediaKind::Video)).await?,
        };
        let lib_map: HashMap<LibraryId, Library> = libs.into_iter().map(|l| (l.id, l)).collect();
        let mut out = Vec::new();

        for show in self
            .catalog_repo()
            .query_shows(ShowScope::Filter(&ShowQueryFilter {
                library_id,
                ..Default::default()
            }))
            .await?
        {
            if !matches!(show.source, ShowSource::OnlineTracked { .. })
                && let Some(lib) = lib_map.get(&show.library_id)
            {
                out.push(show_to_audit_item(&show, lib));
            }
        }

        for (lid, lib) in &lib_map {
            for video in self
                .catalog_repo()
                .query_videos(VideoScope::Library(*lid))
                .await?
            {
                if video.show_id.is_none()
                    && !video.is_missing
                    && !matches!(video.source, VideoSource::OnlineTracked(_))
                {
                    out.push(movie_to_audit_item(&video, lib));
                }
            }
        }
        Ok(out)
    }

    pub async fn resolve_scrape_query(
        &self,
        entity_kind: ScrapeEntityKind,
        entity_id: Uuid,
    ) -> DomainResult<(Library, ScrapeQuery)> {
        match entity_kind {
            ScrapeEntityKind::VideoShow => {
                let show = self
                    .catalog_repo()
                    .query_shows(ShowScope::Id(ShowId(entity_id)))
                    .await?
                    .into_iter()
                    .next()
                    .ok_or_else(|| DomainError::NotFound("show not found".into()))?;
                let lib = self
                    .libraries_repo()
                    .find_by_id(show.library_id)
                    .await?
                    .ok_or_else(|| DomainError::NotFound("library not found".into()))?;
                let item = show_to_audit_item(&show, &lib);
                Ok((lib, item.suggested_query))
            }
            ScrapeEntityKind::VideoMovie | ScrapeEntityKind::VideoEpisode => {
                let video = self
                    .catalog_repo()
                    .query_videos(VideoScope::Id(VideoId(entity_id)))
                    .await?
                    .into_iter()
                    .next()
                    .ok_or_else(|| DomainError::NotFound("video not found".into()))?;
                let lib = self
                    .libraries_repo()
                    .find_by_id(video.library_id)
                    .await?
                    .ok_or_else(|| DomainError::NotFound("library not found".into()))?;
                let item = movie_to_audit_item(&video, &lib);
                Ok((lib, item.suggested_query))
            }
            _ => Err(DomainError::Validation(
                "unsupported entity_kind for video scraper".into(),
            )),
        }
    }

    /// Returns distinct season numbers present among local episodes of a TV show.
    pub async fn list_show_season_numbers(&self, show_id: Uuid) -> DomainResult<Vec<u32>> {
        let episodes = self
            .catalog_repo()
            .query_videos(VideoScope::ShowEpisodes(ShowId(show_id)))
            .await?;
        let mut seasons = BTreeSet::new();
        for ep in episodes {
            if !ep.is_missing && !matches!(ep.source, VideoSource::OnlineTracked(_)) {
                seasons.insert(ep.season_number.unwrap_or(1));
            }
        }
        Ok(seasons.into_iter().collect())
    }

    /// Applies batch-fetched season episode metadata (e.g. from a single TMDB `/tv/{id}/season/{n}` call)
    /// across all matching local episodes of a TV show, updating DB + optional episode `.nfo` & `-thumb`.
    #[allow(clippy::too_many_arguments)]
    pub async fn apply_season_episodes(
        &self,
        actor: &User,
        show_id: Uuid,
        episodes_meta: &[SeasonEpisodeMetadata],
        stills_by_ep: &HashMap<(u32, u32), (Vec<u8>, String)>,
        only_fill_missing: bool,
        write_sidecar_override: Option<bool>,
        locked_fields: &HashSet<String>,
    ) -> DomainResult<(usize, Vec<PathBuf>, Vec<String>)> {
        actor.ensure_admin()?;
        let show = self
            .catalog_repo()
            .query_shows(ShowScope::Id(ShowId(show_id)))
            .await?
            .into_iter()
            .next()
            .ok_or_else(|| DomainError::NotFound("show not found".into()))?;
        let lib = self
            .libraries_repo()
            .find_by_id(show.library_id)
            .await?
            .ok_or_else(|| DomainError::NotFound("library not found".into()))?;

        let by_se: HashMap<(u32, u32), &SeasonEpisodeMetadata> = episodes_meta
            .iter()
            .map(|e| ((e.season_number, e.episode_number), e))
            .collect();
        let local_eps = self
            .catalog_repo()
            .query_videos(VideoScope::ShowEpisodes(ShowId(show_id)))
            .await?;
        let policy = FillPolicy::new(only_fill_missing, locked_fields);
        let write_sidecar = write_sidecar_override.unwrap_or(lib.settings.write_sidecar_on_scrape);

        let mut updated_count = 0usize;
        let mut written_paths = Vec::new();
        let mut warnings = Vec::new();

        for ep in local_eps {
            if ep.is_missing || matches!(ep.source, VideoSource::OnlineTracked(_)) {
                continue;
            }
            let season = ep.season_number.unwrap_or(1);
            let Some(ep_num) = ep.episode_number else {
                continue;
            };
            let Some(ep_meta) = by_se.get(&(season, ep_num)) else {
                continue;
            };

            let title = policy.pick_str(
                "title",
                !ep.title.trim().is_empty(),
                ep_meta.title.as_deref(),
            );
            let summary = policy.pick_str(
                "summary",
                !ep.summary.trim().is_empty(),
                ep_meta.summary.as_deref(),
            );
            let year = policy
                .pick_opt(
                    "year",
                    ep.year.is_some(),
                    ep_meta
                        .air_date
                        .as_deref()
                        .and_then(|s| s.get(0..4))
                        .and_then(|y| y.parse::<i32>().ok()),
                )
                .map(Some);

            let _ = self
                .update_video_metadata(
                    actor,
                    ep.id,
                    VideoMetadataPatch {
                        title,
                        summary,
                        year,
                        ..Default::default()
                    },
                )
                .await?;

            let still = stills_by_ep.get(&(season, ep_num));
            let should_cover = policy.should_apply_cover(true, ep.poster_key.is_some());
            if should_cover
                && let Some((bytes, _)) = still
                && !bytes.is_empty()
            {
                let _ = self.upload_video_poster(actor, ep.id, bytes).await?;
            }

            if write_sidecar
                && let Ok(ep_path_str) = self.storage_port().resolve_video_fs_path(&lib, &ep).await
            {
                let refreshed = self
                    .catalog_repo()
                    .query_videos(VideoScope::Id(ep.id))
                    .await?
                    .into_iter()
                    .next()
                    .unwrap_or(ep);
                let scraped = ScrapedMetadata {
                    title: ep_meta.title.clone(),
                    summary: ep_meta.summary.clone(),
                    published_date: ep_meta.air_date.clone(),
                    rating: ep_meta.rating,
                    ..Default::default()
                };
                let still_clone = should_cover.then(|| still.cloned()).flatten();
                let path = PathBuf::from(ep_path_str);
                let (_, warn_opt, paths) = run_sidecar_write_blocking(move || {
                    write_video_nfo_blocking(
                        &path,
                        &refreshed,
                        &scraped,
                        None,
                        None,
                        still_clone.as_ref(),
                    )
                })
                .await;
                written_paths.extend(paths);
                if let Some(w) = warn_opt
                    && warnings.len() < 3
                {
                    warnings.push(w);
                }
            }
            updated_count += 1;
        }

        if updated_count > 0 {
            self.events_port().publish(SystemEvent::MediaChanged {
                media_kind: MediaKind::Video,
            });
        }
        Ok((updated_count, written_paths, warnings))
    }

    pub async fn apply_scraped_metadata(
        &self,
        actor: &User,
        req: DomainScrapeApplyInput,
    ) -> DomainResult<ScrapeApplyReport> {
        actor.ensure_admin()?;
        match req.entity_kind {
            ScrapeEntityKind::VideoShow => self.apply_scraped_show(req).await,
            ScrapeEntityKind::VideoMovie | ScrapeEntityKind::VideoEpisode => {
                self.apply_scraped_video(actor, req).await
            }
            _ => Err(DomainError::Validation(
                "unsupported entity_kind for video scraper".into(),
            )),
        }
    }

    async fn apply_scraped_show(
        &self,
        req: DomainScrapeApplyInput,
    ) -> DomainResult<ScrapeApplyReport> {
        let show_id = ShowId(req.entity_id);
        let mut show = self
            .catalog_repo()
            .query_shows(ShowScope::Id(show_id))
            .await?
            .into_iter()
            .next()
            .ok_or_else(|| DomainError::NotFound("show not found".into()))?;
        let lib = self
            .libraries_repo()
            .find_by_id(show.library_id)
            .await?
            .ok_or_else(|| DomainError::NotFound("library not found".into()))?;

        let meta = &req.metadata;
        let policy = FillPolicy::new(req.only_fill_missing, &req.locked_fields);

        let old_key = show.show_key.clone();
        let title_changed = show.apply_patch(ShowMetadataPatch {
            title: policy.pick_str(
                "title",
                !show.title.trim().is_empty(),
                meta.series_or_album.as_deref().or(meta.title.as_deref()),
            ),
            original_title: policy
                .pick_str(
                    "original_title",
                    show.original_title.is_some(),
                    meta.original_title.as_deref(),
                )
                .map(Some),
            summary: policy.pick_str(
                "summary",
                !show.summary.trim().is_empty(),
                meta.show_summary.as_deref().or(meta.summary.as_deref()),
            ),
            year: policy
                .pick_opt("year", show.year.is_some(), meta.year.filter(|&y| y > 0))
                .map(Some),
            rating: policy
                .pick_opt("rating", show.rating.is_some(), meta.rating.map(f64::from))
                .map(Some),
            studio: policy
                .pick_str(
                    "studio",
                    show.studio.is_some(),
                    meta.publisher_or_studio.as_deref(),
                )
                .map(Some),
            premiered: policy
                .pick_str(
                    "premiered",
                    show.premiered.is_some(),
                    meta.published_date.as_deref(),
                )
                .map(Some),
            content_rating: None,
            genres: policy.pick_vec("tags", !show.genres.is_empty(), &meta.genres),
            tags: policy.pick_vec("tags", !show.tags.is_empty(), &meta.tags),
        })?;
        if show.show_key != old_key
            && let Some(conflict) = self
                .catalog_repo()
                .query_shows(ShowScope::Key(&show.show_key))
                .await?
                .into_iter()
                .next()
            && conflict.id != show.id
        {
            return Err(DomainError::Conflict(format!(
                "同库中已存在同名剧集 '{}'",
                show.title
            )));
        }

        let mut cover_updated = false;
        let should_apply_cover =
            policy.should_apply_cover(req.apply_cover, show.poster_key.is_some());
        if should_apply_cover
            && let Some((ref bytes, _)) = req.cover_bytes
            && !bytes.is_empty()
        {
            let key = self.storage_port().save_poster_bytes(bytes).await?;
            show.poster_key = Some(key);
            show.updated_at = Timestamp::now();
            cover_updated = true;
        }

        self.catalog_repo()
            .save(VideoCatalogMutation::Show(&show))
            .await?;

        let episodes = self
            .catalog_repo()
            .query_videos(VideoScope::ShowEpisodes(show_id))
            .await?;
        if title_changed {
            let now = Timestamp::now();
            for mut ep in episodes.iter().cloned() {
                ep.show_title = Some(show.title.clone());
                ep.updated_at = now;
                self.catalog_repo()
                    .save(VideoCatalogMutation::Video(&ep))
                    .await?;
            }
        }

        let write_sidecar = req
            .write_sidecar
            .unwrap_or(lib.settings.write_sidecar_on_scrape);
        let (sidecar_written, sidecar_warning, written_paths) = if write_sidecar
            && let Some(first_ep) = episodes.first()
            && let Ok(ep_path_str) = self
                .storage_port()
                .resolve_video_fs_path(&lib, first_ep)
                .await
            && let Some(show_dir) = resolve_show_dir_from_episode(Path::new(&ep_path_str))
        {
            let show_clone = show.clone();
            let meta_clone = meta.clone();
            let poster_clone = should_apply_cover
                .then(|| req.cover_bytes.clone())
                .flatten();
            let backdrop_clone = req.backdrop_bytes.clone();
            run_sidecar_write_blocking(move || {
                write_show_nfo_blocking(
                    &show_dir,
                    &show_clone,
                    &meta_clone,
                    poster_clone.as_ref(),
                    backdrop_clone.as_ref(),
                )
            })
            .await
        } else {
            (false, None, Vec::new())
        };

        self.events_port().publish(SystemEvent::MediaChanged {
            media_kind: MediaKind::Video,
        });

        Ok(ScrapeApplyReport {
            media_kind: MediaKind::Video,
            entity_kind: ScrapeEntityKind::VideoShow,
            entity_id: show.id.0,
            title: show.title,
            db_updated: true,
            cover_updated,
            sidecar_written,
            sidecar_warning,
            written_paths,
        })
    }

    async fn apply_scraped_video(
        &self,
        actor: &User,
        req: DomainScrapeApplyInput,
    ) -> DomainResult<ScrapeApplyReport> {
        let video_id = VideoId(req.entity_id);
        let existing = self
            .catalog_repo()
            .query_videos(VideoScope::Id(video_id))
            .await?
            .into_iter()
            .next()
            .ok_or_else(|| DomainError::NotFound("video not found".into()))?;
        let lib = self
            .libraries_repo()
            .find_by_id(existing.library_id)
            .await?
            .ok_or_else(|| DomainError::NotFound("library not found".into()))?;

        let meta = &req.metadata;
        let policy = FillPolicy::new(req.only_fill_missing, &req.locked_fields);

        let _ = self
            .update_video_metadata(
                actor,
                video_id,
                VideoMetadataPatch {
                    title: policy.pick_str(
                        "title",
                        !existing.title.trim().is_empty(),
                        meta.title.as_deref(),
                    ),
                    original_title: policy
                        .pick_str(
                            "original_title",
                            existing.original_title.is_some(),
                            meta.original_title.as_deref(),
                        )
                        .map(Some),
                    summary: policy.pick_str(
                        "summary",
                        !existing.summary.trim().is_empty(),
                        meta.summary.as_deref(),
                    ),
                    year: policy
                        .pick_opt(
                            "year",
                            existing.year.is_some(),
                            meta.year.filter(|&y| y > 0),
                        )
                        .map(Some),
                    rating: policy
                        .pick_opt(
                            "rating",
                            existing.rating.is_some(),
                            meta.rating.map(f64::from),
                        )
                        .map(Some),
                    studio: policy
                        .pick_str(
                            "studio",
                            existing.studio.is_some(),
                            meta.publisher_or_studio.as_deref(),
                        )
                        .map(Some),
                    premiered: policy
                        .pick_str(
                            "premiered",
                            existing.premiered.is_some(),
                            meta.published_date.as_deref(),
                        )
                        .map(Some),
                    content_rating: None,
                    genres: policy.pick_vec("tags", !existing.genres.is_empty(), &meta.genres),
                    tags: policy.pick_vec("tags", !existing.tags.is_empty(), &meta.tags),
                    season_number: None,
                    episode_number: None,
                },
            )
            .await?;

        let mut cover_updated = false;
        let should_apply_cover =
            policy.should_apply_cover(req.apply_cover, existing.poster_key.is_some());
        let chosen_poster = if existing.show_id.is_some() {
            req.thumb_bytes.as_ref().or(req.cover_bytes.as_ref())
        } else {
            req.cover_bytes.as_ref()
        };
        if should_apply_cover
            && let Some((bytes, _)) = chosen_poster
            && !bytes.is_empty()
        {
            let _ = self.upload_video_poster(actor, video_id, bytes).await?;
            cover_updated = true;
        }

        let updated = self
            .catalog_repo()
            .query_videos(VideoScope::Id(video_id))
            .await?
            .into_iter()
            .next()
            .unwrap_or(existing);

        let write_sidecar = req
            .write_sidecar
            .unwrap_or(lib.settings.write_sidecar_on_scrape);
        let (sidecar_written, sidecar_warning, written_paths) = if write_sidecar
            && let Ok(video_path_str) = self
                .storage_port()
                .resolve_video_fs_path(&lib, &updated)
                .await
        {
            let video_path = PathBuf::from(video_path_str);
            let v_clone = updated.clone();
            let meta_clone = meta.clone();
            let poster_clone = should_apply_cover
                .then(|| req.cover_bytes.clone())
                .flatten();
            let backdrop_clone = req.backdrop_bytes.clone();
            let thumb_clone = should_apply_cover
                .then(|| req.thumb_bytes.clone())
                .flatten();
            run_sidecar_write_blocking(move || {
                write_video_nfo_blocking(
                    &video_path,
                    &v_clone,
                    &meta_clone,
                    poster_clone.as_ref(),
                    backdrop_clone.as_ref(),
                    thumb_clone.as_ref(),
                )
            })
            .await
        } else {
            (false, None, Vec::new())
        };

        Ok(ScrapeApplyReport {
            media_kind: MediaKind::Video,
            entity_kind: if updated.show_id.is_some() {
                ScrapeEntityKind::VideoEpisode
            } else {
                ScrapeEntityKind::VideoMovie
            },
            entity_id: updated.id.0,
            title: updated.title,
            db_updated: true,
            cover_updated,
            sidecar_written,
            sidecar_warning,
            written_paths,
        })
    }
}
