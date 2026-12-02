use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use xmedia_core::domain::library::MediaKind;
use xmedia_core::domain::online_item::{OnlineItemProgress, OnlineItemSourceKind};
use xmedia_core::domain::sync::normalize_sync_key_part;
use xmedia_formats::common::sha256_hex;

/// Builds a cross-instance stable key for a user plugin (`{media_kind}:id:{id}` or `{media_kind}:url:{url}`).
pub fn plugin_stable_key(media_kind: MediaKind, source_url: &str, raw_source: &str) -> String {
    if let Some(plugin_id) = extract_plugin_v2_id(raw_source) {
        return format!("{}:id:{}", media_kind.as_str(), plugin_id);
    }
    let norm_url = source_url.trim().trim_end_matches('/').to_ascii_lowercase();
    if !norm_url.is_empty() {
        return format!("{}:url:{}", media_kind.as_str(), norm_url);
    }
    let hash = &sha256_hex(raw_source.as_bytes())[..16];
    format!("{}:src:{hash}", media_kind.as_str())
}

/// Extracts `id: '...'` / `id: "..."` from Plugin v2 JS source (`definePlugin({ id: '...' })`).
fn extract_plugin_v2_id(raw_source: &str) -> Option<String> {
    let bytes = raw_source.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    while i + 2 < len {
        // Look for identifier boundary before `id`
        if bytes[i] == b'i' && bytes[i + 1] == b'd' {
            let prev_ok = i == 0
                || !(bytes[i - 1].is_ascii_alphanumeric()
                    || bytes[i - 1] == b'_'
                    || bytes[i - 1] == b'$');
            let mut j = i + 2;
            while j < len && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if prev_ok && j < len && bytes[j] == b':' {
                j += 1;
                while j < len && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < len && (bytes[j] == b'\'' || bytes[j] == b'"') {
                    let quote = bytes[j];
                    j += 1;
                    let start = j;
                    while j < len && bytes[j] != quote && bytes[j] != b'\n' && bytes[j] != b'\r' {
                        j += 1;
                    }
                    if j < len && bytes[j] == quote && j > start {
                        let candidate = raw_source[start..j].trim();
                        if !candidate.is_empty()
                            && candidate.len() <= 128
                            && candidate.chars().all(|c| {
                                c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':')
                            })
                        {
                            return Some(candidate.to_ascii_lowercase());
                        }
                    }
                }
            }
        }
        i += 1;
    }
    None
}

pub fn book_bookmark_sync_key(file_hash: &str, locator: &str) -> String {
    let hash = &sha256_hex(locator.as_bytes())[..16];
    format!("{file_hash}:{hash}")
}

pub fn comic_bookmark_sync_key(file_hash: &str, page_number: u32) -> String {
    format!("{file_hash}:{page_number}")
}

pub fn activity_sync_key(device_id: &str, media_kind: MediaKind, activity_date: &str) -> String {
    format!("{device_id}:{}:{activity_date}", media_kind.as_str())
}

pub fn parse_activity_sync_key(key: &str) -> Option<(&str, MediaKind, &str)> {
    let mut parts = key.rsplitn(3, ':');
    let date = parts.next()?;
    let kind_str = parts.next()?;
    let device_id = parts.next()?;
    if device_id.is_empty() || date.len() != 10 {
        return None;
    }
    let kind = MediaKind::parse(kind_str).ok()?;
    Some((device_id, kind, date))
}

pub fn online_item_sync_key(
    media_kind: MediaKind,
    source_kind: OnlineItemSourceKind,
    source_stable_key: &str,
    item_key: &str,
) -> String {
    let item_hash = &sha256_hex(item_key.as_bytes())[..20];
    let src_hash = &sha256_hex(source_stable_key.as_bytes())[..16];
    format!(
        "{}:{}:{src_hash}:{item_hash}",
        media_kind.as_str(),
        source_kind.as_str()
    )
}

pub fn music_album_sync_key(
    album_artist_name: &str,
    album_title: &str,
    is_compilation: bool,
) -> String {
    let artist = if is_compilation {
        "__compilation__".to_string()
    } else {
        normalize_sync_key_part(album_artist_name)
    };
    let title = normalize_sync_key_part(album_title);
    format!("{artist}::{title}")
}

// --- Core Payloads ---

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActivityDailyPayload {
    pub media_kind: MediaKind,
    pub activity_date: String,
    pub duration_secs: u64,
    pub active_sessions: u32,
    #[serde(default)]
    pub last_item_title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginSpecPayload {
    pub media_kind: MediaKind,
    pub name: String,
    pub source_url: String,
    pub group_name: String,
    pub enabled: bool,
    pub weight: i64,
    pub raw_source: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginAuthPayload {
    pub media_kind: MediaKind,
    /// Full plugin runtime state including auth tokens & serialized cookies.
    pub runtime_state: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OnlineItemPayload {
    pub media_kind: MediaKind,
    pub source_kind: OnlineItemSourceKind,
    /// For `Online` items this is the plugin's stable key; for `Remote` items it is the remote `source_id`.
    pub source_stable_key: String,
    pub item_key: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub cover_url: Option<String>,
    #[serde(default)]
    pub intro: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub extra: serde_json::Value,
    pub favorite: bool,
    #[serde(default)]
    pub favorited_at: Option<Timestamp>,
    #[serde(default)]
    pub progress: Option<OnlineItemProgress>,
    #[serde(default)]
    pub progress_at: Option<Timestamp>,
}

// --- Book Payloads ---

#[cfg(feature = "book")]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BookProgressPayload {
    pub file_hash: String,
    pub location: xmedia_book::domain::reading::ReadingLocation,
    pub last_read_at: Timestamp,
}

#[cfg(feature = "book")]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BookBookmarkPayload {
    pub file_hash: String,
    pub title: String,
    #[serde(default)]
    pub note: Option<String>,
    pub location: xmedia_book::domain::reading::ReadingLocation,
    pub created_at: Timestamp,
}

#[cfg(feature = "book")]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BookFavoritePayload {
    pub file_hash: String,
}

#[cfg(feature = "book")]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BookShelfPayload {
    pub name: String,
    pub is_favorite: bool,
    pub book_file_hashes: Vec<String>,
}

// --- Comic Payloads ---

#[cfg(feature = "comic")]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComicProgressPayload {
    pub file_hash: String,
    pub current_page: u32,
    pub total_pages: u32,
    pub is_completed: bool,
    pub updated_at: Timestamp,
}

#[cfg(feature = "comic")]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComicBookmarkPayload {
    pub file_hash: String,
    pub page_number: u32,
    pub title: String,
    pub created_at: Timestamp,
}

#[cfg(feature = "comic")]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComicFavoritePayload {
    pub series_title_key: String,
    pub created_at: Timestamp,
}

#[cfg(feature = "comic")]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComicSeriesPrefPayload {
    pub series_title_key: String,
    pub reader_mode: xmedia_core::domain::user::ComicReaderMode,
    pub fit_mode: xmedia_core::domain::user::ComicFitMode,
    pub offset_cover_page: bool,
    pub webtoon_width: u16,
    pub updated_at: Timestamp,
}

#[cfg(feature = "comic")]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComicShelfPayload {
    pub name: String,
    pub description: String,
    pub series_title_keys: Vec<String>,
}

// --- Video Payloads ---

#[cfg(feature = "video")]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VideoProgressPayload {
    pub file_hash: String,
    pub position_secs: f64,
    pub duration_secs: u32,
    pub completed: bool,
    #[serde(default)]
    pub selected_audio_stream: Option<u32>,
    #[serde(default)]
    pub selected_subtitle: Option<String>,
    pub updated_at: Timestamp,
}

#[cfg(feature = "video")]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VideoFavoritePayload {
    pub kind: xmedia_video::domain::watch::VideoFavoriteKind,
    /// `file_hash` when `kind == Video`, or `show.show_key` when `kind == Show`.
    pub target_key: String,
}

#[cfg(feature = "video")]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VideoShelfPayload {
    pub name: String,
    pub description: String,
    pub video_file_hashes: Vec<String>,
}

// --- Music Payloads ---

#[cfg(feature = "music")]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MusicBookmarkPayload {
    pub file_hash: String,
    pub position_ms: u64,
    #[serde(default)]
    pub comment: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[cfg(feature = "music")]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MusicQueuePayload {
    pub track_file_hashes: Vec<String>,
    #[serde(default)]
    pub current_file_hash: Option<String>,
    pub position_ms: u64,
    pub changed_by: String,
    pub updated_at: Timestamp,
}

#[cfg(feature = "music")]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MusicStarredPayload {
    pub kind: xmedia_music::domain::collection::StarTargetKind,
    /// `track.file_hash` | `artist::album` | normalized artist name.
    pub target_key: String,
    pub starred_at: Timestamp,
}

#[cfg(feature = "music")]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MusicRatingPayload {
    pub kind: xmedia_music::domain::collection::StarTargetKind,
    pub target_key: String,
    pub rating: u8,
    pub updated_at: Timestamp,
}

#[cfg(feature = "music")]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MusicPlayStatPayload {
    pub file_hash: String,
    pub play_count: u64,
    pub last_played_at: Timestamp,
}

#[cfg(feature = "music")]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MusicPlaylistPayload {
    pub name: String,
    #[serde(default)]
    pub comment: Option<String>,
    pub is_public: bool,
    pub track_file_hashes: Vec<String>,
}
