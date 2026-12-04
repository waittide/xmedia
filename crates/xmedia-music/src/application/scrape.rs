use std::collections::HashMap;
use std::path::{Path, PathBuf};

use bytes::Bytes;
use jiff::Timestamp;
use tokio::task::JoinSet;
use uuid::Uuid;
use xmedia_core::application::ports::{BinaryPayload, SystemEvent};
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::library::{Library, LibraryId, MediaKind};
use xmedia_core::domain::user::User;
use xmedia_formats::music::AudioMetaPatch;
use xmedia_formats::music::tags::{
    apply_audio_patch_and_cover_in_place, is_generic_music_folder, sidecar_lrc_path,
};
use xmedia_scraper::{
    DomainScrapeApplyInput, FillPolicy, ScrapeApplyReport, ScrapeAuditItemDto,
    ScrapeCompletenessDto, ScrapeEntityKind, ScrapeQuery, ScrapeTargetKind, SidecarWriteOutcome,
    image_ext_for_mime, run_sidecar_write_blocking, write_file_atomic,
};

use crate::application::ingest::MusicIngestService;
use crate::domain::catalog::{Album, AlbumId, Track, TrackId, TrackSource};
use crate::domain::repository::{AlbumScope, CatalogMutation, TrackScope};

const MAX_CONCURRENT_AUDIO_WRITES: usize = 4;

fn album_to_audit_item(album: &Album, lib: &Library) -> ScrapeAuditItemDto {
    let has_title = !album.title.trim().is_empty() && album.title != "Unknown Album";
    let has_creator =
        !album.album_artist_name.trim().is_empty() && album.album_artist_name != "Unknown Artist";
    let has_cover = album.cover_key.is_some();
    let has_year = album.year.is_some();
    let has_tags = album.genre.as_deref().is_some_and(|g| !g.trim().is_empty());
    let (completeness, missing_fields) = ScrapeCompletenessDto::evaluate(
        has_title,
        has_creator,
        true,
        has_cover,
        has_year,
        has_tags,
        true,
        false,
        true,
    );

    ScrapeAuditItemDto {
        media_kind: MediaKind::Music,
        entity_kind: ScrapeEntityKind::MusicAlbum,
        entity_id: album.id.0,
        library_id: lib.id.0,
        library_name: lib.name.clone(),
        title: album.title.clone(),
        subtitle: has_creator.then(|| album.album_artist_name.clone()),
        year: album.year,
        cover_url: album
            .cover_key
            .as_ref()
            .map(|k| format!("/api/v1/music/covers/{k}")),
        item_count: Some(album.track_count),
        suggested_query: ScrapeQuery {
            target: Some(ScrapeTargetKind::MusicAlbum),
            keyword: album.title.clone(),
            artist_or_author: has_creator.then(|| album.album_artist_name.clone()),
            album_or_series: Some(album.title.clone()),
            year: album.year,
            ..Default::default()
        },
        completeness,
        missing_fields,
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

/// Single-pass `lofty` tag + embedded cover writer + directory `cover.*` + `.lrc` sidecar.
/// Propagates every write error accurately instead of swallowing failures.
fn write_audio_tags_blocking(
    audio_path: &Path,
    patch: &AudioMetaPatch,
    cover: Option<&(Vec<u8>, String)>,
    write_dir_cover: bool,
    sidecar_lrc: Option<&str>,
) -> SidecarWriteOutcome {
    let mut outcome = SidecarWriteOutcome::default();
    if !audio_path.is_file() {
        outcome
            .warnings
            .push(format!("音频文件不可访问: '{}'", audio_path.display()));
        return outcome;
    }

    let cover_ref = cover
        .filter(|(b, _)| !b.is_empty())
        .map(|(b, m)| (b.as_slice(), m.as_str()));
    match apply_audio_patch_and_cover_in_place(audio_path, patch, cover_ref) {
        Ok(()) => outcome.written_paths.push(audio_path.to_path_buf()),
        Err(e) => outcome
            .warnings
            .push(format!("写入音频标签 '{}' 失败: {e}", audio_path.display())),
    }

    if write_dir_cover
        && let Some((bytes, mime)) = cover
        && !bytes.is_empty()
        && let Some(parent) = audio_path.parent()
        && let Some(dir_name) = parent.file_name().and_then(|s| s.to_str())
        && !is_generic_music_folder(dir_name)
    {
        let ext = image_ext_for_mime(mime);
        let dir_cover_path = parent.join(format!("cover.{ext}"));
        match write_file_atomic(&dir_cover_path, bytes) {
            Ok(()) => outcome.written_paths.push(dir_cover_path),
            Err(msg) => outcome.warnings.push(msg),
        }
    }

    if let Some(lrc) = sidecar_lrc
        && !lrc.trim().is_empty()
    {
        let lrc_path = sidecar_lrc_path(audio_path);
        match write_file_atomic(&lrc_path, lrc.as_bytes()) {
            Ok(()) => outcome.written_paths.push(lrc_path),
            Err(msg) => outcome.warnings.push(msg),
        }
    }
    outcome
}

impl MusicIngestService {
    /// Indexed pure-DB audit directly querying `music_albums` by `library_id` (skips scanning all tracks!).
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
        let mut out = Vec::new();
        for (lid, lib) in &lib_map {
            let albums = self
                .catalog_repo()
                .query_albums(AlbumScope::Library(*lid))
                .await?
                .items;
            for album in albums {
                if album.track_count == 0 || album.album_key.starts_with("online:") {
                    continue;
                }
                out.push(album_to_audit_item(&album, lib));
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
        let policy = FillPolicy::new(req.only_fill_missing, &req.locked_fields);
        let now = Timestamp::now();

        let should_apply_cover =
            policy.should_apply_cover(req.apply_cover, album.cover_key.is_some());
        let mut cover_updated = false;
        let mut saved_cover_key: Option<String> = None;
        if should_apply_cover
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
            saved_cover_key = Some(key);
            cover_updated = true;
        }

        let title_has_val = !album.title.trim().is_empty() && album.title != "Unknown Album";
        if let Some(t) = policy.pick_str(
            "title",
            title_has_val,
            meta.series_or_album.as_deref().or(meta.title.as_deref()),
        ) {
            album.title = t;
        }
        let artist_has_val = !album.album_artist_name.trim().is_empty()
            && album.album_artist_name != "Unknown Artist";
        if let Some(aname) = policy.pick_str(
            "creators",
            artist_has_val,
            meta.creators.first().map(String::as_str),
        ) {
            let artist = self
                .ensure_artist(&aname, true, false, saved_cover_key.as_deref())
                .await?;
            album.album_artist_id = artist.id;
            album.album_artist_name = artist.name;
        }
        if let Some(y) = policy.pick_opt("year", album.year.is_some(), meta.year.filter(|&y| y > 0))
        {
            album.year = Some(y);
        }
        let genre_incoming = meta
            .genres
            .first()
            .or_else(|| meta.tags.first())
            .map(String::as_str);
        if let Some(g) = policy.pick_str(
            "tags",
            album.genre.as_deref().is_some_and(|s| !s.trim().is_empty()),
            genre_incoming,
        ) {
            album.genre = Some(g);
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

        // Detect compilation / Various Artists albums so we never clobber distinct per-track artists/years.
        let is_compilation = album.is_compilation
            || album
                .album_artist_name
                .eq_ignore_ascii_case("Various Artists")
            || album.album_artist_name == "群星";

        let write_sidecar = req
            .write_sidecar
            .unwrap_or(lib.settings.write_sidecar_on_scrape);
        struct TrackWriteTask {
            path: PathBuf,
            patch: AudioMetaPatch,
            cover: Option<(Vec<u8>, String)>,
            write_dir_cover: bool,
        }
        let mut write_tasks: Vec<TrackWriteTask> = Vec::new();
        let mut dir_cover_scheduled = false;

        for mut track in tracks {
            if track.is_missing || matches!(track.source, TrackSource::OnlineTracked(_)) {
                continue;
            }
            track.album_title = album.title.clone();
            track.album_artist_id = album.album_artist_id;
            track.album_artist_name = album.album_artist_name.clone();
            if !is_compilation
                && (track.artist_name == "Unknown Artist" || track.artist_name.trim().is_empty())
                && album.album_artist_name != "Unknown Artist"
            {
                track.artist_id = album.album_artist_id;
                track.artist_name = album.album_artist_name.clone();
            }
            if let Some(y) = album.year
                && !policy.is_locked("year")
                && (track.year.is_none() || (!req.only_fill_missing && !is_compilation))
            {
                track.year = Some(y);
            }
            if let Some(ref g) = album.genre
                && !policy.is_locked("tags")
                && (track.genre.as_deref().is_none_or(|s| s.trim().is_empty())
                    || !req.only_fill_missing)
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
                let cover_clone = should_apply_cover
                    .then(|| req.cover_bytes.clone())
                    .flatten();
                let do_dir_cover = !dir_cover_scheduled && cover_clone.is_some();
                if do_dir_cover {
                    dir_cover_scheduled = true;
                }
                write_tasks.push(TrackWriteTask {
                    path: PathBuf::from(fs_path),
                    patch,
                    cover: cover_clone,
                    write_dir_cover: do_dir_cover,
                });
            }
        }

        // Execute audio tag/cover rewrites with bounded concurrency (4x speedup on multi-track FLAC albums).
        let mut combined = SidecarWriteOutcome::default();
        let mut iter = write_tasks.into_iter();
        let mut join_set = JoinSet::new();
        for _ in 0..MAX_CONCURRENT_AUDIO_WRITES {
            if let Some(t) = iter.next() {
                join_set.spawn_blocking(move || {
                    write_audio_tags_blocking(
                        &t.path,
                        &t.patch,
                        t.cover.as_ref(),
                        t.write_dir_cover,
                        None,
                    )
                });
            }
        }
        while let Some(res) = join_set.join_next().await {
            match res {
                Ok(out) => {
                    combined.written_paths.extend(out.written_paths);
                    for w in out.warnings {
                        if combined.warnings.len() < 3 {
                            combined.warnings.push(w);
                        }
                    }
                }
                Err(e) if combined.warnings.len() < 3 => {
                    combined.warnings.push(format!("音频标签写入任务异常: {e}"));
                }
                Err(_) => {}
            }
            if let Some(t) = iter.next() {
                join_set.spawn_blocking(move || {
                    write_audio_tags_blocking(
                        &t.path,
                        &t.patch,
                        t.cover.as_ref(),
                        t.write_dir_cover,
                        None,
                    )
                });
            }
        }

        let _ = self
            .catalog_repo()
            .save(CatalogMutation::RecomputeAggregates)
            .await;
        self.events_port().publish(SystemEvent::MediaChanged {
            media_kind: MediaKind::Music,
        });

        let (sidecar_written, sidecar_warning, written_paths) = combined.into_report_fields();
        Ok(ScrapeApplyReport {
            media_kind: MediaKind::Music,
            entity_kind: ScrapeEntityKind::MusicAlbum,
            entity_id: album.id.0,
            title: album.title,
            db_updated: true,
            cover_updated,
            sidecar_written,
            sidecar_warning,
            written_paths,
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
        let policy = FillPolicy::new(req.only_fill_missing, &req.locked_fields);
        let now = Timestamp::now();

        let should_apply_cover =
            policy.should_apply_cover(req.apply_cover, track.cover_key.is_some());
        let mut cover_updated = false;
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

        if let Some(t) = policy.pick_str(
            "title",
            !track.title.trim().is_empty(),
            meta.title.as_deref(),
        ) {
            track.title = t;
        }
        let artist_has_val =
            !track.artist_name.trim().is_empty() && track.artist_name != "Unknown Artist";
        if let Some(a) = policy.pick_str(
            "creators",
            artist_has_val,
            meta.creators.first().map(String::as_str),
        ) {
            let artist = self
                .ensure_artist(&a, false, true, track.cover_key.as_deref())
                .await?;
            track.artist_id = artist.id;
            track.artist_name = artist.name;
        }
        if let Some(y) = policy.pick_opt("year", track.year.is_some(), meta.year.filter(|&y| y > 0))
        {
            track.year = Some(y);
        }
        let genre_incoming = meta
            .genres
            .first()
            .or_else(|| meta.tags.first())
            .map(String::as_str);
        if let Some(g) = policy.pick_str(
            "tags",
            track.genre.as_deref().is_some_and(|s| !s.trim().is_empty()),
            genre_incoming,
        ) {
            track.genre = Some(g);
        }
        if let Some(n) = policy.pick_opt(
            "track_number",
            track.track_number.is_some(),
            meta.track_or_episode_number.filter(|&n| n > 0),
        ) {
            track.track_number = Some(n);
        }

        let lyrics_text = policy.pick_str(
            "lyrics",
            track.has_sidecar_lyrics,
            meta.synced_lyrics
                .as_deref()
                .or(meta.plain_lyrics.as_deref()),
        );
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
        let (sidecar_written, sidecar_warning, written_paths) = if write_sidecar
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
            let cover_clone = should_apply_cover
                .then(|| req.cover_bytes.clone())
                .flatten();
            let has_lrc = lyrics_text.is_some();
            let lrc_clone = lyrics_text.clone();
            let path_buf = PathBuf::from(fs_path);
            let res = run_sidecar_write_blocking(move || {
                write_audio_tags_blocking(
                    &path_buf,
                    &patch,
                    cover_clone.as_ref(),
                    false,
                    lrc_clone.as_deref(),
                )
            })
            .await;
            if res.0 && has_lrc && !track.has_sidecar_lyrics {
                track.has_sidecar_lyrics = true;
                let _ = self
                    .catalog_repo()
                    .save(CatalogMutation::Track(&track))
                    .await;
            }
            res
        } else {
            (false, None, Vec::new())
        };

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
            written_paths,
        })
    }
}
