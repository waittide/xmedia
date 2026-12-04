use std::collections::HashMap;
use std::path::{Path, PathBuf};

use bytes::Bytes;
use jiff::Timestamp;
use uuid::Uuid;
use xmedia_core::application::ports::{BinaryPayload, SystemEvent};
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::library::{Library, LibraryId, MediaKind};
use xmedia_core::domain::user::User;
use xmedia_formats::music::AudioMetaPatch;
use xmedia_formats::music::tags::{
    apply_audio_patch_in_place, is_generic_music_folder, sidecar_lrc_path,
    write_embedded_cover_in_place,
};
use xmedia_scraper::{
    DomainScrapeApplyInput, ScrapeApplyReport, ScrapeAuditItemDto, ScrapeCompletenessDto,
    ScrapeEntityKind, ScrapeQuery, ScrapeTargetKind, image_ext_for_mime, write_file_atomic,
};

use crate::application::ingest::MusicIngestService;
use crate::domain::catalog::{Album, AlbumId, Track, TrackId, TrackSource};
use crate::domain::repository::{AlbumScope, CatalogMutation, TrackScope};

fn album_to_audit_item(album: &Album, lib: &Library) -> ScrapeAuditItemDto {
    let has_title = !album.title.trim().is_empty() && album.title != "Unknown Album";
    let has_creator =
        !album.album_artist_name.trim().is_empty() && album.album_artist_name != "Unknown Artist";
    let has_cover = album.cover_key.is_some();
    let has_year = album.year.is_some();
    let has_tags = album.genre.as_deref().is_some_and(|g| !g.trim().is_empty());

    let mut missing = Vec::new();
    if !has_cover {
        missing.push("cover".into());
    }
    if !has_creator {
        missing.push("creator".into());
    }
    if !has_year {
        missing.push("year".into());
    }
    if !has_tags {
        missing.push("tags".into());
    }
    let is_complete = has_title && has_creator && has_cover && has_year;

    let suggested_query = ScrapeQuery {
        target: Some(ScrapeTargetKind::MusicAlbum),
        keyword: album.title.clone(),
        artist_or_author: has_creator.then(|| album.album_artist_name.clone()),
        album_or_series: Some(album.title.clone()),
        year: album.year,
        ..Default::default()
    };

    ScrapeAuditItemDto {
        media_kind: MediaKind::Music,
        entity_kind: ScrapeEntityKind::MusicAlbum,
        entity_id: album.id.0,
        library_id: lib.id,
        library_name: lib.name.clone(),
        title: album.title.clone(),
        subtitle: has_creator.then(|| album.album_artist_name.clone()),
        year: album.year,
        cover_url: album
            .cover_key
            .as_ref()
            .map(|k| format!("/api/v1/music/covers/{k}")),
        item_count: Some(album.track_count),
        suggested_query,
        completeness: ScrapeCompletenessDto {
            has_title,
            has_creator,
            has_summary: true,
            has_cover,
            has_year,
            has_tags,
            is_complete,
        },
        missing_fields: missing,
        write_sidecar_default: lib.settings.write_sidecar_on_scrape,
        updated_at: album.updated_at.to_string(),
    }
}

fn track_to_query(track: &Track) -> ScrapeQuery {
    let artist = (!track.artist_name.trim().is_empty() && track.artist_name != "Unknown Artist")
        .then(|| track.artist_name.clone());
    let album = (!track.album_title.trim().is_empty() && track.album_title != "Unknown Album")
        .then(|| track.album_title.clone());
    ScrapeQuery {
        target: Some(ScrapeTargetKind::MusicTrack),
        keyword: track.title.clone(),
        artist_or_author: artist,
        album_or_series: album,
        year: track.year,
        duration_secs: (track.duration_secs > 0).then_some(track.duration_secs),
        ..Default::default()
    }
}

fn write_audio_tags_blocking(
    audio_path: &Path,
    patch: &AudioMetaPatch,
    cover: Option<&(Vec<u8>, String)>,
    write_dir_cover: bool,
    sidecar_lrc: Option<&str>,
) -> Result<(), String> {
    if !audio_path.is_file() {
        return Err(format!("音频文件不可访问: '{}'", audio_path.display()));
    }
    apply_audio_patch_in_place(audio_path, patch)
        .map_err(|e| format!("写入音频标签 '{}' 失败: {e}", audio_path.display()))?;

    if let Some((bytes, mime)) = cover
        && !bytes.is_empty()
    {
        write_embedded_cover_in_place(audio_path, bytes, mime)
            .map_err(|e| format!("写入音频内嵌封面 '{}' 失败: {e}", audio_path.display()))?;
        if write_dir_cover
            && let Some(parent) = audio_path.parent()
            && let Some(dir_name) = parent.file_name().and_then(|s| s.to_str())
            && !is_generic_music_folder(dir_name)
        {
            let ext = image_ext_for_mime(mime);
            let _ = write_file_atomic(&parent.join(format!("cover.{ext}")), bytes);
        }
    }

    if let Some(lrc) = sidecar_lrc
        && !lrc.trim().is_empty()
    {
        let lrc_path = sidecar_lrc_path(audio_path);
        write_file_atomic(&lrc_path, lrc.as_bytes())?;
    }
    Ok(())
}

impl MusicIngestService {
    /// Cluster-first pure-DB audit of music albums across all (or one) music libraries.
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
                .filter(|l| l.media_kind == MediaKind::Music)
                .collect(),
            None => self.libraries_repo().list(Some(MediaKind::Music)).await?,
        };
        let lib_map: HashMap<LibraryId, Library> = libs.into_iter().map(|l| (l.id, l)).collect();
        let mut album_ids_by_lib: HashMap<LibraryId, Vec<AlbumId>> = HashMap::new();
        for lid in lib_map.keys().copied() {
            let tracks = self
                .catalog_repo()
                .query_tracks(TrackScope::Library(lid))
                .await?;
            let mut seen = std::collections::HashSet::new();
            for tr in tracks {
                if tr.is_missing || matches!(tr.source, TrackSource::OnlineTracked(_)) {
                    continue;
                }
                if seen.insert(tr.album_id) {
                    album_ids_by_lib.entry(lid).or_default().push(tr.album_id);
                }
            }
        }

        let mut out = Vec::new();
        for (lid, album_ids) in album_ids_by_lib {
            if album_ids.is_empty() {
                continue;
            }
            let Some(lib) = lib_map.get(&lid) else {
                continue;
            };
            let albums = self
                .catalog_repo()
                .query_albums(AlbumScope::Ids(&album_ids))
                .await?
                .items;
            for album in albums {
                if album.track_count == 0 {
                    continue;
                }
                out.push(album_to_audit_item(&album, lib));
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
            ScrapeEntityKind::MusicAlbum => {
                let album = self
                    .catalog_repo()
                    .query_albums(AlbumScope::Id(AlbumId(entity_id)))
                    .await?
                    .items
                    .into_iter()
                    .next()
                    .ok_or_else(|| DomainError::NotFound("album not found".into()))?;
                let lib = self
                    .libraries_repo()
                    .find_by_id(album.library_id)
                    .await?
                    .ok_or_else(|| DomainError::NotFound("library not found".into()))?;
                let item = album_to_audit_item(&album, &lib);
                Ok((lib, item.suggested_query))
            }
            ScrapeEntityKind::MusicTrack => {
                let track = self
                    .catalog_repo()
                    .query_tracks(TrackScope::Id(TrackId(entity_id)))
                    .await?
                    .into_iter()
                    .next()
                    .ok_or_else(|| DomainError::NotFound("track not found".into()))?;
                let lib = self
                    .libraries_repo()
                    .find_by_id(track.library_id)
                    .await?
                    .ok_or_else(|| DomainError::NotFound("library not found".into()))?;
                Ok((lib, track_to_query(&track)))
            }
            _ => Err(DomainError::Validation(
                "unsupported entity_kind for music scraper".into(),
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
            ScrapeEntityKind::MusicAlbum => self.apply_scraped_album(req).await,
            ScrapeEntityKind::MusicTrack => self.apply_scraped_track(req).await,
            _ => Err(DomainError::Validation(
                "unsupported entity_kind for music scraper".into(),
            )),
        }
    }

    async fn apply_scraped_album(
        &self,
        req: DomainScrapeApplyInput,
    ) -> DomainResult<ScrapeApplyReport> {
        let album_id = AlbumId(req.entity_id);
        let mut album = self
            .catalog_repo()
            .query_albums(AlbumScope::Id(album_id))
            .await?
            .items
            .into_iter()
            .next()
            .ok_or_else(|| DomainError::NotFound("album not found".into()))?;
        let lib = self
            .libraries_repo()
            .find_by_id(album.library_id)
            .await?
            .ok_or_else(|| DomainError::NotFound("library not found".into()))?;

        let meta = &req.metadata;
        let fill = req.only_fill_missing;
        let now = Timestamp::now();

        let mut cover_updated = false;
        let should_apply_cover = req.apply_cover && !(fill && album.cover_key.is_some());
        let saved_cover_key = if should_apply_cover
            && let Some((ref bytes, ref mime)) = req.cover_bytes
            && !bytes.is_empty()
        {
            let key = self
                .storage_port()
                .save_cover(
                    &format!("album-{}", album.id.0),
                    &BinaryPayload {
                        bytes: bytes.clone(),
                        mime_type: mime.clone(),
                    },
                )
                .await?;
            cover_updated = true;
            Some(key)
        } else {
            None
        };

        let new_album_title = meta
            .series_or_album
            .as_deref()
            .or(meta.title.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        if let Some(ref t) = new_album_title
            && (!fill || album.title.trim().is_empty() || album.title == "Unknown Album")
        {
            album.title = t.clone();
        }

        let new_artist_name = meta
            .creators
            .first()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if let Some(ref aname) = new_artist_name
            && (!fill
                || album.album_artist_name.trim().is_empty()
                || album.album_artist_name == "Unknown Artist")
        {
            let artist = self
                .ensure_artist(aname, true, false, saved_cover_key.as_deref())
                .await?;
            album.album_artist_id = artist.id;
            album.album_artist_name = artist.name;
        }

        if let Some(y) = meta.year.filter(|&y| y > 0)
            && (!fill || album.year.is_none())
        {
            album.year = Some(y);
        }
        let new_genre = meta
            .genres
            .first()
            .or_else(|| meta.tags.first())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if let Some(ref g) = new_genre
            && (!fill || album.genre.as_deref().is_none_or(|s| s.trim().is_empty()))
        {
            album.genre = Some(g.clone());
        }
        if let Some(ref ck) = saved_cover_key {
            album.cover_key = Some(ck.clone());
        }
        album.updated_at = now;
        self.catalog_repo()
            .save(CatalogMutation::Album(&album))
            .await?;

        let tracks = self
            .catalog_repo()
            .query_tracks(TrackScope::Album {
                album_id,
                allowed: None,
            })
            .await?;
        let write_sidecar = req
            .write_sidecar
            .unwrap_or(lib.settings.write_sidecar_on_scrape);
        let mut sidecar_written = false;
        let mut sidecar_warnings: Vec<String> = Vec::new();
        let mut wrote_dir_cover = false;

        for mut track in tracks {
            if track.is_missing || matches!(track.source, TrackSource::OnlineTracked(_)) {
                continue;
            }
            track.album_title = album.title.clone();
            track.album_artist_id = album.album_artist_id;
            track.album_artist_name = album.album_artist_name.clone();
            if track.artist_name == "Unknown Artist" && album.album_artist_name != "Unknown Artist"
            {
                track.artist_id = album.album_artist_id;
                track.artist_name = album.album_artist_name.clone();
            }
            if let Some(y) = album.year
                && (!fill || track.year.is_none())
            {
                track.year = Some(y);
            }
            if let Some(ref g) = album.genre
                && (!fill || track.genre.as_deref().is_none_or(|s| s.trim().is_empty()))
            {
                track.genre = Some(g.clone());
            }
            if let Some(ref ck) = saved_cover_key {
                track.cover_key = Some(ck.clone());
            }
            track.updated_at = now;
            self.catalog_repo()
                .save(CatalogMutation::Track(&track))
                .await?;

            if write_sidecar
                && let Ok(fs_path) = self
                    .storage_port()
                    .resolve_audio_fs_path(&lib, &track)
                    .await
            {
                let patch = AudioMetaPatch {
                    album: Some(track.album_title.clone()),
                    album_artist: Some(track.album_artist_name.clone()),
                    year: track.year,
                    genre: track.genre.clone(),
                    ..Default::default()
                };
                let cover_clone = if should_apply_cover {
                    req.cover_bytes.clone()
                } else {
                    None
                };
                let do_dir_cover = !wrote_dir_cover && cover_clone.is_some();
                let path_buf = PathBuf::from(fs_path);
                match tokio::task::spawn_blocking(move || {
                    write_audio_tags_blocking(
                        &path_buf,
                        &patch,
                        cover_clone.as_ref(),
                        do_dir_cover,
                        None,
                    )
                })
                .await
                {
                    Ok(Ok(())) => {
                        sidecar_written = true;
                        if do_dir_cover {
                            wrote_dir_cover = true;
                        }
                    }
                    Ok(Err(msg)) => {
                        if sidecar_warnings.len() < 3 {
                            sidecar_warnings.push(msg);
                        }
                    }
                    Err(e) => {
                        if sidecar_warnings.len() < 3 {
                            sidecar_warnings.push(format!("音频标签写入任务异常: {e}"));
                        }
                    }
                }
            }
        }

        let _ = self
            .catalog_repo()
            .save(CatalogMutation::RecomputeAggregates)
            .await;
        self.events_port().publish(SystemEvent::MediaChanged {
            media_kind: MediaKind::Music,
        });

        Ok(ScrapeApplyReport {
            media_kind: MediaKind::Music,
            entity_kind: ScrapeEntityKind::MusicAlbum,
            entity_id: album.id.0,
            title: album.title,
            db_updated: true,
            cover_updated,
            sidecar_written,
            sidecar_warning: (!sidecar_warnings.is_empty()).then(|| sidecar_warnings.join("；")),
        })
    }

    async fn apply_scraped_track(
        &self,
        req: DomainScrapeApplyInput,
    ) -> DomainResult<ScrapeApplyReport> {
        let track_id = TrackId(req.entity_id);
        let mut track = self
            .catalog_repo()
            .query_tracks(TrackScope::Id(track_id))
            .await?
            .into_iter()
            .next()
            .ok_or_else(|| DomainError::NotFound("track not found".into()))?;
        let lib = self
            .libraries_repo()
            .find_by_id(track.library_id)
            .await?
            .ok_or_else(|| DomainError::NotFound("library not found".into()))?;

        let meta = &req.metadata;
        let fill = req.only_fill_missing;
        let now = Timestamp::now();

        let mut cover_updated = false;
        let should_apply_cover = req.apply_cover && !(fill && track.cover_key.is_some());
        if should_apply_cover
            && let Some((ref bytes, ref mime)) = req.cover_bytes
            && !bytes.is_empty()
        {
            let key = self
                .storage_port()
                .save_cover(
                    &format!("track-{}", track.id.0),
                    &BinaryPayload {
                        bytes: bytes.clone(),
                        mime_type: mime.clone(),
                    },
                )
                .await?;
            track.cover_key = Some(key);
            cover_updated = true;
        }

        if let Some(t) = meta
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            && (!fill || track.title.trim().is_empty())
        {
            track.title = t.to_string();
        }
        if let Some(a) = meta
            .creators
            .first()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            && (!fill
                || track.artist_name.trim().is_empty()
                || track.artist_name == "Unknown Artist")
        {
            let artist = self
                .ensure_artist(a, false, true, track.cover_key.as_deref())
                .await?;
            track.artist_id = artist.id;
            track.artist_name = artist.name;
        }
        if let Some(y) = meta.year.filter(|&y| y > 0)
            && (!fill || track.year.is_none())
        {
            track.year = Some(y);
        }
        if let Some(g) = meta
            .genres
            .first()
            .or_else(|| meta.tags.first())
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            && (!fill || track.genre.as_deref().is_none_or(|s| s.trim().is_empty()))
        {
            track.genre = Some(g.to_string());
        }
        if let Some(n) = meta.track_or_episode_number.filter(|&n| n > 0)
            && (!fill || track.track_number.is_none())
        {
            track.track_number = Some(n);
        }

        let lyrics_text = meta
            .synced_lyrics
            .as_deref()
            .or(meta.plain_lyrics.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);

        if let Some(ref lrc) = lyrics_text
            && matches!(track.source, TrackSource::Managed { .. })
            && let Ok(key) = self
                .storage_port()
                .save_managed_sidecar_lrc(track.id, Bytes::from(lrc.clone().into_bytes()))
                .await
        {
            track.attach_sidecar_lrc(key, now);
        }

        track.updated_at = now;
        self.catalog_repo()
            .save(CatalogMutation::Track(&track))
            .await?;
        let _ = self
            .catalog_repo()
            .save(CatalogMutation::RecomputeAggregates)
            .await;

        let write_sidecar = req
            .write_sidecar
            .unwrap_or(lib.settings.write_sidecar_on_scrape);
        let mut sidecar_written = false;
        let mut sidecar_warning = None;

        if write_sidecar
            && let Ok(fs_path) = self
                .storage_port()
                .resolve_audio_fs_path(&lib, &track)
                .await
        {
            let patch = AudioMetaPatch {
                title: Some(track.title.clone()),
                artist: Some(track.artist_name.clone()),
                album: Some(track.album_title.clone()),
                album_artist: Some(track.album_artist_name.clone()),
                track_number: track.track_number,
                disc_number: track.disc_number,
                year: track.year,
                genre: track.genre.clone(),
                embedded_lyrics: lyrics_text.clone(),
                ..Default::default()
            };
            let cover_clone = if should_apply_cover {
                req.cover_bytes.clone()
            } else {
                None
            };
            let has_lrc = lyrics_text.is_some();
            let lrc_clone = lyrics_text.clone();
            let path_buf = PathBuf::from(fs_path);
            match tokio::task::spawn_blocking(move || {
                write_audio_tags_blocking(
                    &path_buf,
                    &patch,
                    cover_clone.as_ref(),
                    false,
                    lrc_clone.as_deref(),
                )
            })
            .await
            {
                Ok(Ok(())) => {
                    sidecar_written = true;
                    if has_lrc && !track.has_sidecar_lyrics {
                        track.has_sidecar_lyrics = true;
                        let _ = self
                            .catalog_repo()
                            .save(CatalogMutation::Track(&track))
                            .await;
                    }
                }
                Ok(Err(msg)) => sidecar_warning = Some(msg),
                Err(e) => sidecar_warning = Some(format!("音频标签写入任务异常: {e}")),
            }
        }

        self.events_port().publish(SystemEvent::MediaChanged {
            media_kind: MediaKind::Music,
        });

        Ok(ScrapeApplyReport {
            media_kind: MediaKind::Music,
            entity_kind: ScrapeEntityKind::MusicTrack,
            entity_id: track.id.0,
            title: track.title,
            db_updated: true,
            cover_updated,
            sidecar_written,
            sidecar_warning,
        })
    }
}
