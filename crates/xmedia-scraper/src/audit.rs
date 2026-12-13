use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use uuid::Uuid;
use xmedia_core::domain::library::MediaKind;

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

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "book" => Some(Self::Book),
            "comic_series" => Some(Self::ComicSeries),
            "music_album" => Some(Self::MusicAlbum),
            "music_track" => Some(Self::MusicTrack),
            "video_movie" => Some(Self::VideoMovie),
            "video_show" => Some(Self::VideoShow),
            "video_episode" => Some(Self::VideoEpisode),
            _ => None,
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

impl ScrapeCompletenessDto {
    /// Unified completeness & missing-fields evaluator shared by all 4 domains.
    #[allow(clippy::too_many_arguments)]
    pub fn evaluate(
        has_title: bool,
        has_creator: bool,
        has_summary: bool,
        has_cover: bool,
        has_year: bool,
        has_tags: bool,
        require_creator: bool,
        require_summary: bool,
        require_year: bool,
    ) -> (Self, Vec<String>) {
        let mut missing = Vec::with_capacity(5);
        if !has_cover {
            missing.push("cover".into());
        }
        if require_summary && !has_summary {
            missing.push("summary".into());
        }
        if require_creator && !has_creator {
            missing.push("creator".into());
        }
        if !has_year {
            missing.push("year".into());
        }
        if !has_tags {
            missing.push("tags".into());
        }
        let is_complete = has_title
            && has_cover
            && (!require_creator || has_creator)
            && (!require_summary || has_summary)
            && (!require_year || has_year);
        (
            Self {
                has_title,
                has_creator: if require_creator { has_creator } else { true },
                has_summary: if require_summary { has_summary } else { true },
                has_cover,
                has_year,
                has_tags,
                is_complete,
            },
            missing,
        )
    }
}

/// Unified field-merge policy honoring `only_fill_missing` AND per-entity `locked_fields`.
pub struct FillPolicy<'a> {
    pub only_fill_missing: bool,
    pub locked_fields: &'a HashSet<String>,
}

impl<'a> FillPolicy<'a> {
    pub fn new(only_fill_missing: bool, locked_fields: &'a HashSet<String>) -> Self {
        Self {
            only_fill_missing,
            locked_fields,
        }
    }

    pub fn is_locked(&self, field: &str) -> bool {
        self.locked_fields.contains(field)
    }

    /// Picks a replacement string when `field` is not locked and (overwrite or current is empty).
    pub fn pick_str(
        &self,
        field: &str,
        current_non_empty: bool,
        incoming: Option<&str>,
    ) -> Option<String> {
        if self.is_locked(field) || (self.only_fill_missing && current_non_empty) {
            return None;
        }
        incoming
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    }

    /// Picks a replacement `Vec<String>` when `field` is not locked and (overwrite or current is empty).
    pub fn pick_vec(
        &self,
        field: &str,
        current_non_empty: bool,
        incoming: &[String],
    ) -> Option<Vec<String>> {
        if self.is_locked(field) || (self.only_fill_missing && current_non_empty) {
            return None;
        }
        let cleaned: Vec<String> = incoming
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        (!cleaned.is_empty()).then_some(cleaned)
    }

    /// Picks a scalar `Option<T>` when `field` is not locked and (overwrite or current is `None`).
    pub fn pick_opt<T>(
        &self,
        field: &str,
        current_present: bool,
        incoming: Option<T>,
    ) -> Option<T> {
        if self.is_locked(field) || (self.only_fill_missing && current_present) {
            return None;
        }
        incoming
    }

    /// Whether cover/poster artwork may be updated under the current policy.
    pub fn should_apply_cover(&self, apply_cover: bool, has_existing_cover: bool) -> bool {
        apply_cover && !self.is_locked("cover") && !(self.only_fill_missing && has_existing_cover)
    }
}

/// Zero-disk-IO catalog entity surfaced in the global Scrape Center audit list.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScrapeAuditItemDto {
    pub media_kind: MediaKind,
    pub entity_kind: ScrapeEntityKind,
    pub entity_id: Uuid,
    pub library_id: Uuid,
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

/// Metadata for one episode fetched in a single season-level batch API call (e.g. TMDB `/tv/{id}/season/{n}`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SeasonEpisodeMetadata {
    pub season_number: u32,
    pub episode_number: u32,
    pub title: Option<String>,
    pub summary: Option<String>,
    pub air_date: Option<String>,
    pub rating: Option<f32>,
    pub still_url: Option<String>,
    pub external_id: Option<String>,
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
    /// User-locked field names that scraping must never overwrite (e.g. `title`, `summary`, `cover`, `tags`, `creators`, `year`).
    pub locked_fields: HashSet<String>,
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
    /// Internal list of filesystem paths written during sidecar/tag write-back so the realtime watcher
    /// can suppress self-triggered re-scans.
    #[serde(skip)]
    pub written_paths: Vec<PathBuf>,
}

/// Maps an image MIME type to a canonical file extension for sidecar artwork files.
pub fn image_ext_for_mime(mime: &str) -> &'static str {
    match mime.trim().to_ascii_lowercase().as_str() {
        "image/png" => "png",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "image/avif" => "avif",
        _ => "jpg",
    }
}

/// Atomically writes `bytes` to `target` via a sibling temp file and rename.
/// Returns `Err(message)` cleanly on read-only NAS mounts without leaving partial files.
pub fn write_file_atomic(target: &Path, bytes: &[u8]) -> Result<(), String> {
    write_file_atomic_mode(target, bytes, false)
}

/// Atomically writes `bytes` to `target`; when `restrict_0600` is true, enforces `0600` permissions
/// on Unix before renaming into place (used for sensitive credentials/config files).
pub fn write_file_atomic_mode(
    target: &Path,
    bytes: &[u8],
    restrict_0600: bool,
) -> Result<(), String> {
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
    let tmp = parent.join(format!(".{file_name}.{}.{seq}.tmp", std::process::id()));
    if let Err(e) = std::fs::write(&tmp, bytes) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!(
            "目录不可写或磁盘错误（已降级为仅写入数据库）'{}': {e}",
            target.display()
        ));
    }
    #[cfg(not(unix))]
    let _ = restrict_0600;
    #[cfg(unix)]
    if restrict_0600 {
        use std::os::unix::fs::PermissionsExt;
        if let Err(e) = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600)) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("设置文件权限失败 '{}': {e}", target.display()));
        }
    }
    if let Err(e) = std::fs::rename(&tmp, target) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!(
            "旁车文件原子替换失败（已降级为仅写入数据库）'{}': {e}",
            target.display()
        ));
    }
    Ok(())
}

/// Outcome of a blocking sidecar/tag write-back task executed on `spawn_blocking`.
#[derive(Debug, Default)]
pub struct SidecarWriteOutcome {
    pub written_paths: Vec<PathBuf>,
    pub warnings: Vec<String>,
}

impl SidecarWriteOutcome {
    pub fn into_report_fields(self) -> (bool, Option<String>, Vec<PathBuf>) {
        let sidecar_written = !self.written_paths.is_empty();
        let sidecar_warning = (!self.warnings.is_empty()).then(|| self.warnings.join("; "));
        (sidecar_written, sidecar_warning, self.written_paths)
    }
}

/// Runs a blocking sidecar write closure on Tokio's blocking pool and normalizes panics into warnings.
pub async fn run_sidecar_write_blocking<F>(f: F) -> (bool, Option<String>, Vec<PathBuf>)
where
    F: FnOnce() -> SidecarWriteOutcome + Send + 'static,
{
    match tokio::task::spawn_blocking(f).await {
        Ok(outcome) => outcome.into_report_fields(),
        Err(e) => (false, Some(format!("旁车写入任务异常: {e}")), Vec::new()),
    }
}
