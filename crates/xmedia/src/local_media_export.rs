use std::collections::HashSet;
use std::path::{Path, PathBuf};

use uuid::Uuid;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::library::{LibraryKind, MediaKind};
use xmedia_core::infra::fingerprint::fast_content_fingerprint;
use xmedia_core::infra::stream::{sanitize_join, sha256_file_hex};

use crate::XMediaApp;

/// Selector identifying one local library item or collection to resolve for outbound push.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalMediaTarget {
    Book { book_id: Uuid },
    ComicSeries { series_id: Uuid },
    ComicChapter { chapter_id: Uuid },
    MusicTrack { track_id: Uuid },
    MusicAlbum { album_id: Uuid },
    Video { video_id: Uuid },
    VideoShow { show_id: Uuid },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalSidecarFile {
    pub path: PathBuf,
    pub upload_filename: String,
}

#[derive(Debug, Clone)]
pub struct ResolvedLocalMediaFile {
    pub media_kind: MediaKind,
    pub item_id: Uuid,
    /// Optional local grouping key (e.g. comic `series_id`) so pushed chapters share one remote series.
    pub group_key: Option<String>,
    pub title: String,
    pub path: PathBuf,
    pub upload_filename: String,
    /// Deduplicated candidate content hashes for server-side preflight matching.
    pub candidate_hashes: Vec<String>,
    pub file_size: u64,
    /// Optional comic series title hint sent alongside chapter archive uploads.
    pub series_title: Option<String>,
    /// Optional sidecar files uploaded in the same multipart request (`.lrc` lyrics, `.srt/.ass/.vtt` subtitles).
    pub sidecars: Vec<LocalSidecarFile>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedLocalMediaItem {
    pub item_id: Uuid,
    pub title: String,
    pub reason: String,
}

#[derive(Debug, Clone, Default)]
pub struct LocalMediaResolutionReport {
    pub files: Vec<ResolvedLocalMediaFile>,
    pub skipped: Vec<SkippedLocalMediaItem>,
}

fn sanitize_filename_stem(raw: &str, fallback: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\0' => '_',
            c if c.is_control() => '_',
            other => other,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    let truncated: String = trimmed.chars().take(120).collect();
    let final_stem = truncated.trim();
    if final_stem.is_empty() {
        fallback.to_string()
    } else {
        final_stem.to_string()
    }
}

fn push_unique_hash(hashes: &mut Vec<String>, raw: &str) {
    let norm = raw.trim().to_ascii_lowercase();
    if !norm.is_empty() && !hashes.iter().any(|h| h == &norm) {
        hashes.push(norm);
    }
}

async fn compute_candidate_hashes(
    path: &Path,
    db_file_hash: &str,
    include_sha256: bool,
) -> DomainResult<(u64, Vec<String>)> {
    let mut hashes = Vec::with_capacity(3);
    push_unique_hash(&mut hashes, db_file_hash);

    let fp_path = path.to_path_buf();
    let (file_size, fast_hash) =
        tokio::task::spawn_blocking(move || fast_content_fingerprint(&fp_path))
            .await
            .map_err(|e| DomainError::Storage(format!("fingerprint task failed: {e}")))??;
    push_unique_hash(&mut hashes, &fast_hash);

    if include_sha256 {
        // Music uses SHA-256 for managed uploads and BLAKE3 fast_content_fingerprint for local mounts.
        // Including SHA-256 ensures deduplication regardless of how the remote server stored the track.
        let sha_path = path.to_path_buf();
        if let Ok((_, sha_hash)) = sha256_file_hex(sha_path).await {
            push_unique_hash(&mut hashes, &sha_hash);
        }
    }

    Ok((file_size, hashes))
}

impl XMediaApp {
    /// Resolves local library targets into concrete, existing disk files ready to push to a
    /// remote sync server. Uncached online-tracked items, missing files, or non-archive comic
    /// image directories are reported in `skipped` rather than aborting the entire batch.
    pub async fn resolve_local_media_files(
        &self,
        targets: &[LocalMediaTarget],
    ) -> DomainResult<LocalMediaResolutionReport> {
        let mut report = LocalMediaResolutionReport::default();
        let mut seen_item_ids: HashSet<(MediaKind, Uuid)> = HashSet::new();

        for target in targets {
            match target {
                LocalMediaTarget::Book { book_id } => {
                    self.resolve_book_target(*book_id, &mut seen_item_ids, &mut report)
                        .await?;
                }
                LocalMediaTarget::ComicSeries { series_id } => {
                    self.resolve_comic_series_target(*series_id, &mut seen_item_ids, &mut report)
                        .await?;
                }
                LocalMediaTarget::ComicChapter { chapter_id } => {
                    self.resolve_comic_chapter_target(*chapter_id, &mut seen_item_ids, &mut report)
                        .await?;
                }
                LocalMediaTarget::MusicTrack { track_id } => {
                    self.resolve_music_track_target(*track_id, &mut seen_item_ids, &mut report)
                        .await?;
                }
                LocalMediaTarget::MusicAlbum { album_id } => {
                    self.resolve_music_album_target(*album_id, &mut seen_item_ids, &mut report)
                        .await?;
                }
                LocalMediaTarget::Video { video_id } => {
                    self.resolve_video_target(*video_id, &mut seen_item_ids, &mut report)
                        .await?;
                }
                LocalMediaTarget::VideoShow { show_id } => {
                    self.resolve_video_show_target(*show_id, &mut seen_item_ids, &mut report)
                        .await?;
                }
            }
        }

        Ok(report)
    }

    async fn resolve_book_target(
        &self,
        book_id: Uuid,
        seen: &mut HashSet<(MediaKind, Uuid)>,
        report: &mut LocalMediaResolutionReport,
    ) -> DomainResult<()> {
        #[cfg(not(feature = "book"))]
        {
            let _ = (book_id, seen, report);
            Err(DomainError::UnsupportedFormat(
                "book module is not enabled".into(),
            ))
        }
        #[cfg(feature = "book")]
        {
            use xmedia_book::domain::book::{BookId, BookSource};
            use xmedia_book::domain::repository::BookCollectionQuery;

            if !seen.insert((MediaKind::Book, book_id)) {
                return Ok(());
            }
            let Some(book) = self
                .sync
                .book_repo
                .query(BookCollectionQuery::Id(BookId(book_id)))
                .await?
                .into_iter()
                .next()
            else {
                report.skipped.push(SkippedLocalMediaItem {
                    item_id: book_id,
                    title: book_id.to_string(),
                    reason: "Book not found in local library".into(),
                });
                return Ok(());
            };
            let title = book.metadata.title.clone();
            if book.is_missing {
                report.skipped.push(SkippedLocalMediaItem {
                    item_id: book_id,
                    title,
                    reason: "Local book file is missing".into(),
                });
                return Ok(());
            }

            let library = self.libraries.get_library(book.library_id).await?;
            let path = match (&library.kind, &book.source) {
                (
                    _,
                    BookSource::ManagedUpload { storage_key }
                    | BookSource::OnlineTracked { storage_key, .. },
                ) => self
                    .media_root
                    .resolve_managed_file(MediaKind::Book, storage_key)?,
                (
                    LibraryKind::LocalMount { root_path },
                    BookSource::MountedFile { relative_path, .. },
                ) => sanitize_join(Path::new(root_path), relative_path)?,
                _ => {
                    report.skipped.push(SkippedLocalMediaItem {
                        item_id: book_id,
                        title,
                        reason: "Unsupported local book source".into(),
                    });
                    return Ok(());
                }
            };

            if !tokio::fs::metadata(&path)
                .await
                .map(|m| m.is_file())
                .unwrap_or(false)
            {
                report.skipped.push(SkippedLocalMediaItem {
                    item_id: book_id,
                    title,
                    reason: "Book file does not exist on disk".into(),
                });
                return Ok(());
            }

            let (file_size, candidate_hashes) =
                compute_candidate_hashes(&path, &book.file_hash, false).await?;
            let stem = sanitize_filename_stem(&title, &book_id.to_string());
            let upload_filename = format!("{stem}.{}", book.format.as_ref());

            report.files.push(ResolvedLocalMediaFile {
                media_kind: MediaKind::Book,
                item_id: book_id,
                group_key: None,
                title,
                path,
                upload_filename,
                candidate_hashes,
                file_size,
                series_title: None,
                sidecars: Vec::new(),
            });
            Ok(())
        }
    }

    async fn resolve_comic_series_target(
        &self,
        series_id: Uuid,
        seen: &mut HashSet<(MediaKind, Uuid)>,
        report: &mut LocalMediaResolutionReport,
    ) -> DomainResult<()> {
        #[cfg(not(feature = "comic"))]
        {
            let _ = (series_id, seen, report);
            Err(DomainError::UnsupportedFormat(
                "comic module is not enabled".into(),
            ))
        }
        #[cfg(feature = "comic")]
        {
            use xmedia_comic::domain::id::SeriesId;
            use xmedia_comic::domain::repository::{ChapterQuery, SeriesQuery};

            let Some(series) = self
                .sync
                .comic_series_repo
                .query(SeriesQuery::Id(SeriesId(series_id)))
                .await?
                .into_iter()
                .next()
            else {
                report.skipped.push(SkippedLocalMediaItem {
                    item_id: series_id,
                    title: series_id.to_string(),
                    reason: "Comic series not found in local library".into(),
                });
                return Ok(());
            };

            let mut chapters = self
                .sync
                .comic_chapter_repo
                .query(ChapterQuery::Series(series.id))
                .await?;
            chapters.sort_by(|a, b| a.sort_key.cmp(&b.sort_key));

            if chapters.is_empty() {
                report.skipped.push(SkippedLocalMediaItem {
                    item_id: series_id,
                    title: series.title,
                    reason: "Comic series has no chapters".into(),
                });
                return Ok(());
            }

            for ch in chapters {
                self.push_resolved_comic_chapter(&series.title, ch, seen, report)
                    .await?;
            }
            Ok(())
        }
    }

    async fn resolve_comic_chapter_target(
        &self,
        chapter_id: Uuid,
        seen: &mut HashSet<(MediaKind, Uuid)>,
        report: &mut LocalMediaResolutionReport,
    ) -> DomainResult<()> {
        #[cfg(not(feature = "comic"))]
        {
            let _ = (chapter_id, seen, report);
            Err(DomainError::UnsupportedFormat(
                "comic module is not enabled".into(),
            ))
        }
        #[cfg(feature = "comic")]
        {
            use xmedia_comic::domain::id::ChapterId;
            use xmedia_comic::domain::repository::{ChapterQuery, SeriesQuery};

            let Some(chapter) = self
                .sync
                .comic_chapter_repo
                .query(ChapterQuery::Id(ChapterId(chapter_id)))
                .await?
                .into_iter()
                .next()
            else {
                report.skipped.push(SkippedLocalMediaItem {
                    item_id: chapter_id,
                    title: chapter_id.to_string(),
                    reason: "Comic chapter not found in local library".into(),
                });
                return Ok(());
            };

            let series_title = self
                .sync
                .comic_series_repo
                .query(SeriesQuery::Id(chapter.series_id))
                .await?
                .into_iter()
                .next()
                .map(|s| s.title)
                .unwrap_or_else(|| chapter.title.clone());

            self.push_resolved_comic_chapter(&series_title, chapter, seen, report)
                .await
        }
    }

    #[cfg(feature = "comic")]
    async fn push_resolved_comic_chapter(
        &self,
        series_title: &str,
        ch: xmedia_comic::domain::chapter::Chapter,
        seen: &mut HashSet<(MediaKind, Uuid)>,
        report: &mut LocalMediaResolutionReport,
    ) -> DomainResult<()> {
        use xmedia_comic::domain::chapter::ChapterSourceKind;

        if !seen.insert((MediaKind::Comic, ch.id.0)) {
            return Ok(());
        }
        let display_title = if ch.title.trim().is_empty() {
            format!("{series_title} #{}", ch.number)
        } else {
            format!("{series_title} - {}", ch.title)
        };
        if ch.is_missing {
            report.skipped.push(SkippedLocalMediaItem {
                item_id: ch.id.0,
                title: display_title,
                reason: "Local comic chapter file is missing".into(),
            });
            return Ok(());
        }
        let Some((kind, local_path)) = ch.source.resolved_local() else {
            report.skipped.push(SkippedLocalMediaItem {
                item_id: ch.id.0,
                title: display_title,
                reason: "Online-tracked comic chapter is not cached locally yet".into(),
            });
            return Ok(());
        };
        if kind != ChapterSourceKind::ArchiveFile {
            report.skipped.push(SkippedLocalMediaItem {
                item_id: ch.id.0,
                title: display_title,
                reason: "Only archive-backed comic chapters (.cbz/.zip/.epub) can be pushed".into(),
            });
            return Ok(());
        }

        let path = PathBuf::from(local_path);
        if !tokio::fs::metadata(&path)
            .await
            .map(|m| m.is_file())
            .unwrap_or(false)
        {
            report.skipped.push(SkippedLocalMediaItem {
                item_id: ch.id.0,
                title: display_title,
                reason: "Comic archive file does not exist on disk".into(),
            });
            return Ok(());
        }

        let upload_filename = path
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|name| {
                Path::new(name)
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| {
                        matches!(e.to_ascii_lowercase().as_str(), "cbz" | "zip" | "epub")
                    })
            })
            .map(ToString::to_string)
            .unwrap_or_else(|| {
                let stem = sanitize_filename_stem(&display_title, &ch.id.0.to_string());
                format!("{stem}.cbz")
            });

        let (file_size, candidate_hashes) =
            compute_candidate_hashes(&path, &ch.file_hash, false).await?;

        report.files.push(ResolvedLocalMediaFile {
            media_kind: MediaKind::Comic,
            item_id: ch.id.0,
            group_key: Some(ch.series_id.0.to_string()),
            title: display_title,
            path,
            upload_filename,
            candidate_hashes,
            file_size,
            series_title: Some(series_title.to_string()),
            sidecars: Vec::new(),
        });
        Ok(())
    }

    async fn resolve_music_track_target(
        &self,
        track_id: Uuid,
        seen: &mut HashSet<(MediaKind, Uuid)>,
        report: &mut LocalMediaResolutionReport,
    ) -> DomainResult<()> {
        #[cfg(not(feature = "music"))]
        {
            let _ = (track_id, seen, report);
            Err(DomainError::UnsupportedFormat(
                "music module is not enabled".into(),
            ))
        }
        #[cfg(feature = "music")]
        {
            use xmedia_music::domain::catalog::TrackId;
            use xmedia_music::domain::repository::TrackScope;

            let Some(track) = self
                .sync
                .music_catalog_repo
                .query_tracks(TrackScope::Id(TrackId(track_id)))
                .await?
                .into_iter()
                .next()
            else {
                report.skipped.push(SkippedLocalMediaItem {
                    item_id: track_id,
                    title: track_id.to_string(),
                    reason: "Track not found in local library".into(),
                });
                return Ok(());
            };
            self.push_resolved_music_track(track, seen, report).await
        }
    }

    async fn resolve_music_album_target(
        &self,
        album_id: Uuid,
        seen: &mut HashSet<(MediaKind, Uuid)>,
        report: &mut LocalMediaResolutionReport,
    ) -> DomainResult<()> {
        #[cfg(not(feature = "music"))]
        {
            let _ = (album_id, seen, report);
            Err(DomainError::UnsupportedFormat(
                "music module is not enabled".into(),
            ))
        }
        #[cfg(feature = "music")]
        {
            use xmedia_music::domain::catalog::AlbumId;
            use xmedia_music::domain::repository::TrackScope;

            let mut tracks = self
                .sync
                .music_catalog_repo
                .query_tracks(TrackScope::Album {
                    album_id: AlbumId(album_id),
                    allowed: None,
                })
                .await?;
            if tracks.is_empty() {
                report.skipped.push(SkippedLocalMediaItem {
                    item_id: album_id,
                    title: album_id.to_string(),
                    reason: "Album has no tracks in local library".into(),
                });
                return Ok(());
            }
            tracks.sort_by_key(|t| (t.disc_number.unwrap_or(1), t.track_number.unwrap_or(0)));
            for track in tracks {
                self.push_resolved_music_track(track, seen, report).await?;
            }
            Ok(())
        }
    }

    #[cfg(feature = "music")]
    async fn push_resolved_music_track(
        &self,
        track: xmedia_music::domain::catalog::Track,
        seen: &mut HashSet<(MediaKind, Uuid)>,
        report: &mut LocalMediaResolutionReport,
    ) -> DomainResult<()> {
        use xmedia_music::domain::catalog::TrackSource;

        if !seen.insert((MediaKind::Music, track.id.0)) {
            return Ok(());
        }
        let title = track.title.clone();
        if track.is_missing {
            report.skipped.push(SkippedLocalMediaItem {
                item_id: track.id.0,
                title,
                reason: "Local audio file is missing".into(),
            });
            return Ok(());
        }

        let library = self.libraries.get_library(track.library_id).await?;
        let lyrics_dir = self
            .media_root
            .fallback_data_dir()
            .join("music")
            .join("lyrics");
        let (path, sidecar_lrc_path) = match (&library.kind, &track.source) {
            (
                LibraryKind::Managed,
                TrackSource::Managed {
                    storage_key,
                    sidecar_lrc_key,
                },
            ) => {
                let audio = self
                    .media_root
                    .resolve_managed_file(MediaKind::Music, storage_key)?;
                let lrc = sidecar_lrc_key
                    .as_deref()
                    .and_then(|k| sanitize_join(&lyrics_dir, k).ok());
                (audio, lrc)
            }
            (LibraryKind::Managed, TrackSource::OnlineTracked(info)) => {
                if !info.cached {
                    report.skipped.push(SkippedLocalMediaItem {
                        item_id: track.id.0,
                        title,
                        reason: "Online-tracked song is not cached locally yet".into(),
                    });
                    return Ok(());
                }
                let Some(ref storage_key) = info.storage_key else {
                    report.skipped.push(SkippedLocalMediaItem {
                        item_id: track.id.0,
                        title,
                        reason: "Online-tracked song has no cached file".into(),
                    });
                    return Ok(());
                };
                let audio = self
                    .media_root
                    .resolve_managed_file(MediaKind::Music, storage_key)?;
                let lrc = info
                    .sidecar_lrc_key
                    .as_deref()
                    .and_then(|k| sanitize_join(&lyrics_dir, k).ok());
                (audio, lrc)
            }
            (
                LibraryKind::LocalMount { root_path },
                TrackSource::LocalPath {
                    relative_path,
                    sidecar_lrc_path,
                    ..
                },
            ) => {
                let audio = sanitize_join(Path::new(root_path), relative_path)?;
                let lrc = sidecar_lrc_path
                    .as_deref()
                    .and_then(|rel| sanitize_join(Path::new(root_path), rel).ok());
                (audio, lrc)
            }
            _ => {
                report.skipped.push(SkippedLocalMediaItem {
                    item_id: track.id.0,
                    title,
                    reason: "Unsupported local track source".into(),
                });
                return Ok(());
            }
        };

        if !tokio::fs::metadata(&path)
            .await
            .map(|m| m.is_file())
            .unwrap_or(false)
        {
            report.skipped.push(SkippedLocalMediaItem {
                item_id: track.id.0,
                title,
                reason: "Audio file does not exist on disk".into(),
            });
            return Ok(());
        }

        let (file_size, candidate_hashes) =
            compute_candidate_hashes(&path, &track.file_hash, true).await?;
        let stem = sanitize_filename_stem(&title, &track.id.0.to_string());
        let upload_filename = format!("{stem}.{}", track.format.extension());

        let mut sidecars = Vec::new();
        if let Some(lrc_path) = sidecar_lrc_path
            && tokio::fs::metadata(&lrc_path)
                .await
                .map(|m| m.is_file())
                .unwrap_or(false)
        {
            sidecars.push(LocalSidecarFile {
                path: lrc_path,
                upload_filename: format!("{stem}.lrc"),
            });
        }

        report.files.push(ResolvedLocalMediaFile {
            media_kind: MediaKind::Music,
            item_id: track.id.0,
            group_key: None,
            title,
            path,
            upload_filename,
            candidate_hashes,
            file_size,
            series_title: None,
            sidecars,
        });
        Ok(())
    }

    async fn resolve_video_target(
        &self,
        video_id: Uuid,
        seen: &mut HashSet<(MediaKind, Uuid)>,
        report: &mut LocalMediaResolutionReport,
    ) -> DomainResult<()> {
        #[cfg(not(feature = "video"))]
        {
            let _ = (video_id, seen, report);
            Err(DomainError::UnsupportedFormat(
                "video module is not enabled".into(),
            ))
        }
        #[cfg(feature = "video")]
        {
            use xmedia_video::domain::id::VideoId;
            use xmedia_video::domain::repository::VideoScope;

            let Some(video) = self
                .sync
                .video_catalog_repo
                .query_videos(VideoScope::Id(VideoId(video_id)))
                .await?
                .into_iter()
                .next()
            else {
                report.skipped.push(SkippedLocalMediaItem {
                    item_id: video_id,
                    title: video_id.to_string(),
                    reason: "Video not found in local library".into(),
                });
                return Ok(());
            };
            self.push_resolved_video(video, seen, report).await
        }
    }

    async fn resolve_video_show_target(
        &self,
        show_id: Uuid,
        seen: &mut HashSet<(MediaKind, Uuid)>,
        report: &mut LocalMediaResolutionReport,
    ) -> DomainResult<()> {
        #[cfg(not(feature = "video"))]
        {
            let _ = (show_id, seen, report);
            Err(DomainError::UnsupportedFormat(
                "video module is not enabled".into(),
            ))
        }
        #[cfg(feature = "video")]
        {
            use xmedia_video::domain::id::ShowId;
            use xmedia_video::domain::repository::VideoScope;

            let mut episodes = self
                .sync
                .video_catalog_repo
                .query_videos(VideoScope::ShowEpisodes(ShowId(show_id)))
                .await?;
            if episodes.is_empty() {
                report.skipped.push(SkippedLocalMediaItem {
                    item_id: show_id,
                    title: show_id.to_string(),
                    reason: "Show has no episodes in local library".into(),
                });
                return Ok(());
            }
            episodes.sort_by_key(|v| (v.season_number.unwrap_or(1), v.episode_number.unwrap_or(0)));
            for ep in episodes {
                self.push_resolved_video(ep, seen, report).await?;
            }
            Ok(())
        }
    }

    #[cfg(feature = "video")]
    async fn push_resolved_video(
        &self,
        video: xmedia_video::domain::video::VideoItem,
        seen: &mut HashSet<(MediaKind, Uuid)>,
        report: &mut LocalMediaResolutionReport,
    ) -> DomainResult<()> {
        use xmedia_video::domain::video::VideoSource;

        if !seen.insert((MediaKind::Video, video.id.0)) {
            return Ok(());
        }
        let title = video.title.clone();
        if video.is_missing {
            report.skipped.push(SkippedLocalMediaItem {
                item_id: video.id.0,
                title,
                reason: "Local video file is missing".into(),
            });
            return Ok(());
        }

        let library = self.libraries.get_library(video.library_id).await?;
        let subtitles_dir = self
            .media_root
            .fallback_data_dir()
            .join("video")
            .join("subtitles");
        let (path, sidecar_sub_paths): (PathBuf, Vec<(PathBuf, String, Option<String>)>) =
            match (&library.kind, &video.source) {
                (
                    LibraryKind::Managed,
                    VideoSource::Managed {
                        storage_key,
                        sidecar_subtitles,
                    },
                ) => {
                    let vp = self
                        .media_root
                        .resolve_managed_file(MediaKind::Video, storage_key)?;
                    let subs = sidecar_subtitles
                        .iter()
                        .filter_map(|s| {
                            sanitize_join(&subtitles_dir, &s.path_or_key)
                                .ok()
                                .map(|p| (p, s.format.clone(), s.language.clone()))
                        })
                        .collect();
                    (vp, subs)
                }
                (LibraryKind::Managed, VideoSource::OnlineTracked(info)) => {
                    if !info.cached {
                        report.skipped.push(SkippedLocalMediaItem {
                            item_id: video.id.0,
                            title,
                            reason: "Online-tracked video is not cached locally yet".into(),
                        });
                        return Ok(());
                    }
                    let Some(ref storage_key) = info.storage_key else {
                        report.skipped.push(SkippedLocalMediaItem {
                            item_id: video.id.0,
                            title,
                            reason: "Online-tracked video has no cached file".into(),
                        });
                        return Ok(());
                    };
                    let vp = self
                        .media_root
                        .resolve_managed_file(MediaKind::Video, storage_key)?;
                    let subs = info
                        .sidecar_subtitles
                        .iter()
                        .filter_map(|s| {
                            sanitize_join(&subtitles_dir, &s.path_or_key)
                                .ok()
                                .map(|p| (p, s.format.clone(), s.language.clone()))
                        })
                        .collect();
                    (vp, subs)
                }
                (
                    LibraryKind::LocalMount { root_path },
                    VideoSource::LocalPath {
                        relative_path,
                        sidecar_subtitles,
                        ..
                    },
                ) => {
                    let vp = sanitize_join(Path::new(root_path), relative_path)?;
                    let subs = sidecar_subtitles
                        .iter()
                        .filter_map(|s| {
                            sanitize_join(Path::new(root_path), &s.path_or_key)
                                .ok()
                                .map(|p| (p, s.format.clone(), s.language.clone()))
                        })
                        .collect();
                    (vp, subs)
                }
                _ => {
                    report.skipped.push(SkippedLocalMediaItem {
                        item_id: video.id.0,
                        title,
                        reason: "Unsupported local video source".into(),
                    });
                    return Ok(());
                }
            };

        if !tokio::fs::metadata(&path)
            .await
            .map(|m| m.is_file())
            .unwrap_or(false)
        {
            report.skipped.push(SkippedLocalMediaItem {
                item_id: video.id.0,
                title,
                reason: "Video file does not exist on disk".into(),
            });
            return Ok(());
        }

        let (file_size, candidate_hashes) =
            compute_candidate_hashes(&path, &video.file_hash, false).await?;

        let raw_stem = if let (Some(show_title), Some(ep)) =
            (video.show_title.as_deref(), video.episode_number)
        {
            let season = video.season_number.unwrap_or(1);
            format!("{show_title} S{season:02}E{ep:02} - {title}")
        } else if let Some(year) = video.year {
            format!("{title} ({year})")
        } else {
            title.clone()
        };
        let stem = sanitize_filename_stem(&raw_stem, &video.id.0.to_string());
        let upload_filename = format!("{stem}.{}", video.container);

        let mut sidecars = Vec::new();
        for (idx, (sub_path, sub_ext, sub_lang)) in sidecar_sub_paths.into_iter().enumerate() {
            if tokio::fs::metadata(&sub_path)
                .await
                .map(|m| m.is_file())
                .unwrap_or(false)
            {
                let suffix = sub_lang
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|s| sanitize_filename_stem(s, &format!("s{idx}")))
                    .unwrap_or_else(|| format!("s{idx}"));
                let normalized_ext = match sub_ext
                    .trim()
                    .trim_start_matches('.')
                    .to_ascii_lowercase()
                    .as_str()
                {
                    "srt" => Some("srt"),
                    "ass" => Some("ass"),
                    "ssa" => Some("ssa"),
                    "vtt" | "webvtt" => Some("vtt"),
                    _ => None,
                };
                if let Some(clean_ext) = normalized_ext {
                    sidecars.push(LocalSidecarFile {
                        path: sub_path,
                        upload_filename: format!("{stem}.{suffix}.{clean_ext}"),
                    });
                }
            }
        }

        report.files.push(ResolvedLocalMediaFile {
            media_kind: MediaKind::Video,
            item_id: video.id.0,
            group_key: None,
            title,
            path,
            upload_filename,
            candidate_hashes,
            file_size,
            series_title: None,
            sidecars,
        });
        Ok(())
    }
}
