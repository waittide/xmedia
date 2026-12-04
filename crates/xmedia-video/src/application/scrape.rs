use std::collections::HashMap;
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
    DomainScrapeApplyInput, ScrapeApplyReport, ScrapeAuditItemDto, ScrapeCompletenessDto,
    ScrapeEntityKind, ScrapeQuery, ScrapeTargetKind, ScrapedMetadata, image_ext_for_mime,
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

fn show_to_audit_item(show: &VideoShow, lib: &Library) -> ScrapeAuditItemDto {
    let has_title = !show.title.trim().is_empty();
    let has_summary = !show.summary.trim().is_empty();
    let has_cover = show.poster_key.is_some();
    let has_year = show.year.is_some();
    let has_tags = !show.genres.is_empty() || !show.tags.is_empty();

    let mut missing = Vec::new();
    if !has_cover {
        missing.push("cover".into());
    }
    if !has_summary {
        missing.push("summary".into());
    }
    if !has_year {
        missing.push("year".into());
    }
    if !has_tags {
        missing.push("tags".into());
    }
    let is_complete = has_title && has_summary && has_cover && has_year;

    let suggested_query = ScrapeQuery {
        target: Some(ScrapeTargetKind::TvShow),
        keyword: show.title.clone(),
        year: show.year,
        ..Default::default()
    };

    ScrapeAuditItemDto {
        media_kind: MediaKind::Video,
        entity_kind: ScrapeEntityKind::VideoShow,
        entity_id: show.id.0,
        library_id: lib.id,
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
        suggested_query,
        completeness: ScrapeCompletenessDto {
            has_title,
            has_creator: true,
            has_summary,
            has_cover,
            has_year,
            has_tags,
            is_complete,
        },
        missing_fields: missing,
        write_sidecar_default: lib.settings.write_sidecar_on_scrape,
        updated_at: show.updated_at.to_string(),
    }
}

fn movie_to_audit_item(video: &VideoItem, lib: &Library) -> ScrapeAuditItemDto {
    let is_episode = video.show_id.is_some();
    let has_title = !video.title.trim().is_empty();
    let has_summary = !video.summary.trim().is_empty();
    let has_cover = video.poster_key.is_some();
    let has_year = video.year.is_some();
    let has_tags = !video.genres.is_empty() || !video.tags.is_empty();

    let mut missing = Vec::new();
    if !has_cover {
        missing.push("cover".into());
    }
    if !has_summary {
        missing.push("summary".into());
    }
    if !has_year {
        missing.push("year".into());
    }
    if !has_tags {
        missing.push("tags".into());
    }
    let is_complete = has_title && has_summary && has_cover && has_year;

    let suggested_query = ScrapeQuery {
        target: Some(if is_episode {
            ScrapeTargetKind::TvShow
        } else {
            ScrapeTargetKind::Movie
        }),
        keyword: if is_episode {
            video
                .show_title
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| video.title.clone())
        } else {
            video.title.clone()
        },
        year: video.year,
        season: video.season_number,
        episode: video.episode_number,
        ..Default::default()
    };

    ScrapeAuditItemDto {
        media_kind: MediaKind::Video,
        entity_kind: if is_episode {
            ScrapeEntityKind::VideoEpisode
        } else {
            ScrapeEntityKind::VideoMovie
        },
        entity_id: video.id.0,
        library_id: lib.id,
        library_name: lib.name.clone(),
        title: video.title.clone(),
        subtitle: video.show_title.clone(),
        year: video.year,
        cover_url: video
            .poster_key
            .as_ref()
            .map(|_| format!("/api/v1/video/videos/{}/poster", video.id.0)),
        item_count: None,
        suggested_query,
        completeness: ScrapeCompletenessDto {
            has_title,
            has_creator: true,
            has_summary,
            has_cover,
            has_year,
            has_tags,
            is_complete,
        },
        missing_fields: missing,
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
) -> Result<(), String> {
    let nfo_path = show_dir.join("tvshow.nfo");
    let existing = std::fs::read(&nfo_path).ok();
    let nfo_meta = VideoNfoMeta {
        root_kind: NfoRootKind::TvShow,
        is_episode: false,
        title: Some(show.title.clone()),
        original_title: meta.original_title.clone(),
        show_title: Some(show.title.clone()),
        year: show.year,
        premiered: meta.published_date.clone(),
        summary: (!show.summary.trim().is_empty()).then(|| show.summary.clone()),
        genres: show.genres.clone(),
        tags: show.tags.clone(),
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
    };
    let xml = render_tvshow_nfo_xml_preserving(
        &nfo_meta,
        nfo_meta.summary.as_deref(),
        existing.as_deref(),
    );
    write_file_atomic(&nfo_path, xml.as_bytes())?;

    if let Some((bytes, mime)) = poster
        && !bytes.is_empty()
    {
        let ext = image_ext_for_mime(mime);
        write_file_atomic(&show_dir.join(format!("poster.{ext}")), bytes)?;
    }
    if let Some((bytes, mime)) = backdrop
        && !bytes.is_empty()
    {
        let ext = image_ext_for_mime(mime);
        write_file_atomic(&show_dir.join(format!("fanart.{ext}")), bytes)?;
    }
    Ok(())
}

fn write_video_nfo_blocking(
    video_path: &Path,
    video: &VideoItem,
    meta: &ScrapedMetadata,
    poster: Option<&(Vec<u8>, String)>,
    backdrop: Option<&(Vec<u8>, String)>,
    thumb: Option<&(Vec<u8>, String)>,
) -> Result<(), String> {
    let is_episode = video.show_id.is_some();
    let nfo_path = find_existing_nfo(video_path, is_episode)
        .unwrap_or_else(|| video_path.with_extension("nfo"));
    let existing = std::fs::read(&nfo_path).ok();
    let nfo_meta = VideoNfoMeta {
        root_kind: if is_episode {
            NfoRootKind::EpisodeDetails
        } else {
            NfoRootKind::Movie
        },
        is_episode,
        title: Some(video.title.clone()),
        original_title: meta.original_title.clone(),
        show_title: video.show_title.clone(),
        season_number: video.season_number,
        episode_number: video.episode_number,
        year: video.year,
        premiered: meta.published_date.clone(),
        summary: (!video.summary.trim().is_empty()).then(|| video.summary.clone()),
        genres: video.genres.clone(),
        tags: video.tags.clone(),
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
    };
    let xml = render_video_nfo_xml_preserving(&nfo_meta, existing.as_deref());
    write_file_atomic(&nfo_path, xml.as_bytes())?;

    let parent = video_path.parent().unwrap_or_else(|| Path::new("."));
    let stem = video_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("video");

    if is_episode {
        if let Some((bytes, mime)) = thumb.or(poster)
            && !bytes.is_empty()
        {
            let ext = image_ext_for_mime(mime);
            write_file_atomic(&parent.join(format!("{stem}-thumb.{ext}")), bytes)?;
        }
        // Also ensure parent tvshow.nfo exists if missing and we have show info
        if find_show_nfo_for_episode(video_path).is_none()
            && let Some(show_dir) = resolve_show_dir_from_episode(video_path)
            && let Some(ref show_title) = video.show_title
        {
            let show_nfo = show_dir.join("tvshow.nfo");
            let show_meta = VideoNfoMeta {
                root_kind: NfoRootKind::TvShow,
                title: Some(show_title.clone()),
                show_title: Some(show_title.clone()),
                summary: meta.show_summary.clone(),
                year: video.year,
                genres: video.genres.clone(),
                unique_ids: build_unique_ids(meta),
                ..Default::default()
            };
            let show_xml =
                render_tvshow_nfo_xml_preserving(&show_meta, show_meta.summary.as_deref(), None);
            let _ = write_file_atomic(&show_nfo, show_xml.as_bytes());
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
            write_file_atomic(&target, bytes)?;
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
            write_file_atomic(&target, bytes)?;
        }
    }
    Ok(())
}

impl VideoIngestService {
    /// Pure-DB completeness audit of TV shows (series-first) and standalone movies.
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

        let shows = self
            .catalog_repo()
            .query_shows(ShowScope::Filter(&ShowQueryFilter {
                library_id,
                ..Default::default()
            }))
            .await?;
        for show in shows {
            if matches!(show.source, ShowSource::OnlineTracked { .. }) {
                continue;
            }
            if let Some(lib) = lib_map.get(&show.library_id) {
                out.push(show_to_audit_item(&show, lib));
            }
        }

        for (lid, lib) in &lib_map {
            let videos = self
                .catalog_repo()
                .query_videos(VideoScope::Library(*lid))
                .await?;
            for video in videos {
                if video.show_id.is_some()
                    || video.is_missing
                    || matches!(video.source, VideoSource::OnlineTracked(_))
                {
                    continue;
                }
                out.push(movie_to_audit_item(&video, lib));
            }
        }
        out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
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
        let fill = req.only_fill_missing;

        let new_title = if fill && !show.title.trim().is_empty() {
            None
        } else {
            meta.series_or_album
                .as_deref()
                .or(meta.title.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        let new_summary = if fill && !show.summary.trim().is_empty() {
            None
        } else {
            meta.show_summary
                .as_deref()
                .or(meta.summary.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        let new_year = if fill && show.year.is_some() {
            None
        } else {
            meta.year.filter(|&y| y > 0).map(Some)
        };
        let new_genres = if fill && !show.genres.is_empty() {
            None
        } else if !meta.genres.is_empty() {
            Some(meta.genres.clone())
        } else {
            None
        };
        let new_tags = if fill && !show.tags.is_empty() {
            None
        } else if !meta.tags.is_empty() {
            Some(meta.tags.clone())
        } else {
            None
        };

        let old_key = show.show_key.clone();
        let title_changed = show.apply_patch(ShowMetadataPatch {
            title: new_title,
            summary: new_summary,
            year: new_year,
            genres: new_genres,
            tags: new_tags,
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
        let should_apply_cover = req.apply_cover && !(fill && show.poster_key.is_some());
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
        let mut sidecar_written = false;
        let mut sidecar_warning = None;

        if write_sidecar
            && let Some(first_ep) = episodes.first()
            && let Ok(ep_path_str) = self
                .storage_port()
                .resolve_video_fs_path(&lib, first_ep)
                .await
            && let Some(show_dir) = resolve_show_dir_from_episode(Path::new(&ep_path_str))
        {
            let show_clone = show.clone();
            let meta_clone = meta.clone();
            let poster_clone = if should_apply_cover {
                req.cover_bytes.clone()
            } else {
                None
            };
            let backdrop_clone = req.backdrop_bytes.clone();
            match tokio::task::spawn_blocking(move || {
                write_show_nfo_blocking(
                    &show_dir,
                    &show_clone,
                    &meta_clone,
                    poster_clone.as_ref(),
                    backdrop_clone.as_ref(),
                )
            })
            .await
            {
                Ok(Ok(())) => sidecar_written = true,
                Ok(Err(msg)) => sidecar_warning = Some(msg),
                Err(e) => sidecar_warning = Some(format!("剧集 NFO 写入异常: {e}")),
            }
        }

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
        let fill = req.only_fill_missing;

        let title = if fill && !existing.title.trim().is_empty() {
            None
        } else {
            meta.title
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        let summary = if fill && !existing.summary.trim().is_empty() {
            None
        } else {
            meta.summary
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        let year = if fill && existing.year.is_some() {
            None
        } else {
            meta.year.filter(|&y| y > 0).map(Some)
        };
        let genres = if fill && !existing.genres.is_empty() {
            None
        } else if !meta.genres.is_empty() {
            Some(meta.genres.clone())
        } else {
            None
        };
        let tags = if fill && !existing.tags.is_empty() {
            None
        } else if !meta.tags.is_empty() {
            Some(meta.tags.clone())
        } else {
            None
        };

        let _ = self
            .update_video_metadata(
                actor,
                video_id,
                VideoMetadataPatch {
                    title,
                    summary,
                    year,
                    genres,
                    tags,
                    season_number: None,
                    episode_number: None,
                },
            )
            .await?;

        let mut cover_updated = false;
        let should_apply_cover = req.apply_cover && !(fill && existing.poster_key.is_some());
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
        let mut sidecar_written = false;
        let mut sidecar_warning = None;

        if write_sidecar
            && let Ok(video_path_str) = self
                .storage_port()
                .resolve_video_fs_path(&lib, &updated)
                .await
        {
            let video_path = PathBuf::from(video_path_str);
            let v_clone = updated.clone();
            let meta_clone = meta.clone();
            let poster_clone = if should_apply_cover {
                req.cover_bytes.clone()
            } else {
                None
            };
            let backdrop_clone = req.backdrop_bytes.clone();
            let thumb_clone = if should_apply_cover {
                req.thumb_bytes.clone()
            } else {
                None
            };
            match tokio::task::spawn_blocking(move || {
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
            {
                Ok(Ok(())) => sidecar_written = true,
                Ok(Err(msg)) => sidecar_warning = Some(msg),
                Err(e) => sidecar_warning = Some(format!("视频 NFO 写入异常: {e}")),
            }
        }

        self.events_port().publish(SystemEvent::MediaChanged {
            media_kind: MediaKind::Video,
        });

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
        })
    }
}
