use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use uuid::Uuid;
use xmedia_core::domain::library::{LibraryId, MediaKind};

use crate::types::{ScrapeQuery, ScrapeTargetKind, ScrapedMetadata};

static SIDECAR_TMP_SEQ: AtomicU64 = AtomicU64::new(1);

/// Concrete library entity kind addressable by the unified server scraper.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScrapeEntityKind {
    Book,
    ComicSeries,
    MusicAlbum,
    MusicTrack,
    VideoMovie,
    VideoShow,
    VideoEpisode,
}

impl ScrapeEntityKind {
    pub fn media_kind(self) -> MediaKind {
        match self {
            Self::Book => MediaKind::Book,
            Self::ComicSeries => MediaKind::Comic,
            Self::MusicAlbum | Self::MusicTrack => MediaKind::Music,
            Self::VideoMovie | Self::VideoShow | Self::VideoEpisode => MediaKind::Video,
        }
    }

    pub fn default_target_kind(self) -> ScrapeTargetKind {
        match self {
            Self::Book => ScrapeTargetKind::Book,
            Self::ComicSeries => ScrapeTargetKind::Comic,
            Self::MusicAlbum => ScrapeTargetKind::MusicAlbum,
            Self::MusicTrack => ScrapeTargetKind::MusicTrack,
            Self::VideoMovie => ScrapeTargetKind::Movie,
            Self::VideoShow | Self::VideoEpisode => ScrapeTargetKind::TvShow,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Book => "book",
            Self::ComicSeries => "comic_series",
            Self::MusicAlbum => "music_album",
            Self::MusicTrack => "music_track",
            Self::VideoMovie => "video_movie",
            Self::VideoShow => "video_show",
            Self::VideoEpisode => "video_episode",
        }
    }
}

/// Per-item metadata completeness matrix (tMM-style zero-disk-IO health indicators).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScrapeCompletenessDto {
    pub has_title: bool,
    pub has_creator: bool,
    pub has_summary: bool,
    pub has_cover: bool,
    pub has_year: bool,
    pub has_tags: bool,
    pub is_complete: bool,
}

/// Zero-disk-IO catalog entity surfaced in the global Scrape Center audit list.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScrapeAuditItemDto {
    pub media_kind: MediaKind,
    pub entity_kind: ScrapeEntityKind,
    pub entity_id: Uuid,
    pub library_id: LibraryId,
    pub library_name: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub year: Option<i32>,
    pub cover_url: Option<String>,
    pub item_count: Option<u32>,
    pub suggested_query: ScrapeQuery,
    pub completeness: ScrapeCompletenessDto,
    pub missing_fields: Vec<String>,
    pub write_sidecar_default: bool,
    pub updated_at: String,
}

/// Input handed to a domain adapter to persist scraped metadata into DB + optional standard sidecar/tags.
#[derive(Debug, Clone)]
pub struct DomainScrapeApplyInput {
    pub entity_kind: ScrapeEntityKind,
    pub entity_id: Uuid,
    pub metadata: ScrapedMetadata,
    pub only_fill_missing: bool,
    pub apply_cover: bool,
    /// `None` inherits `library.settings.write_sidecar_on_scrape` (default true); `Some(v)` overrides.
    pub write_sidecar: Option<bool>,
    pub cover_bytes: Option<(Vec<u8>, String)>,
    pub backdrop_bytes: Option<(Vec<u8>, String)>,
    pub thumb_bytes: Option<(Vec<u8>, String)>,
}

/// Outcome returned after applying scraped metadata to a single library entity.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScrapeApplyReport {
    pub media_kind: MediaKind,
    pub entity_kind: ScrapeEntityKind,
    pub entity_id: Uuid,
    pub title: String,
    pub db_updated: bool,
    pub cover_updated: bool,
    pub sidecar_written: bool,
    pub sidecar_warning: Option<String>,
}

/// Maps an image MIME type to a canonical file extension for sidecar artwork files.
pub fn image_ext_for_mime(mime: &str) -> &'static str {
    match mime.trim().to_ascii_lowercase().as_str() {
        "image/png" => "png",
        "image/webp" => "webp",
        "image/gif" => "gif",
        _ => "jpg",
    }
}

/// Atomically writes `bytes` to `target` via a sibling temp file and rename.
/// Returns `Err(message)` cleanly on read-only NAS mounts without leaving partial files.
pub fn write_file_atomic(target: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = target
        .parent()
        .ok_or_else(|| format!("invalid sidecar path '{}'", target.display()))?;
    if !parent.exists() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("无法创建目录 '{}': {e}", parent.display()))?;
    }
    let file_name = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("sidecar");
    let seq = SIDECAR_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(
        ".{file_name}.xmedia-tmp-{}-{seq}",
        std::process::id()
    ));
    std::fs::write(&tmp, bytes).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("写入 '{}' 失败（目录可能为只读）: {e}", target.display())
    })?;
    if let Err(e) = std::fs::rename(&tmp, target) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("替换 '{}' 失败: {e}", target.display()));
    }
    Ok(())
}
