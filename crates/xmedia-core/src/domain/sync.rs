use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::error::{DomainError, DomainResult};
use crate::domain::library::MediaKind;
use crate::domain::user::UserId;

pub const SYNC_PROTOCOL_VERSION: u32 = 1;
/// Maximum future clock skew allowed from a client before clamping to server time.
pub const MAX_FUTURE_CLOCK_SKEW_SECS: i64 = 300;
/// Maximum records accepted in a single exchange push batch to guard memory.
pub const MAX_SYNC_PUSH_BATCH: usize = 5_000;
/// Maximum media items accepted in a single preflight hash-check batch.
pub const MAX_SYNC_MEDIA_CHECK_BATCH: usize = 200;
/// Logical entity scopes synchronized between standalone clients and xmedia-server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncScope {
    UserPref,
    ActivityDaily,
    OnlineItem,
    PluginSpec,
    PluginAuth,
    BookProgress,
    BookBookmark,
    BookFavorite,
    BookShelf,
    ComicProgress,
    ComicBookmark,
    ComicFavorite,
    ComicSeriesPref,
    ComicShelf,
    VideoProgress,
    VideoFavorite,
    VideoShelf,
    MusicBookmark,
    MusicQueue,
    MusicStarred,
    MusicRating,
    MusicPlayStat,
    MusicPlaylist,
}

impl SyncScope {
    pub const ALL: &'static [SyncScope] = &[
        Self::UserPref,
        Self::ActivityDaily,
        Self::OnlineItem,
        Self::PluginSpec,
        Self::PluginAuth,
        Self::BookProgress,
        Self::BookBookmark,
        Self::BookFavorite,
        Self::BookShelf,
        Self::ComicProgress,
        Self::ComicBookmark,
        Self::ComicFavorite,
        Self::ComicSeriesPref,
        Self::ComicShelf,
        Self::VideoProgress,
        Self::VideoFavorite,
        Self::VideoShelf,
        Self::MusicBookmark,
        Self::MusicQueue,
        Self::MusicStarred,
        Self::MusicRating,
        Self::MusicPlayStat,
        Self::MusicPlaylist,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UserPref => "user_pref",
            Self::ActivityDaily => "activity_daily",
            Self::OnlineItem => "online_item",
            Self::PluginSpec => "plugin_spec",
            Self::PluginAuth => "plugin_auth",
            Self::BookProgress => "book_progress",
            Self::BookBookmark => "book_bookmark",
            Self::BookFavorite => "book_favorite",
            Self::BookShelf => "book_shelf",
            Self::ComicProgress => "comic_progress",
            Self::ComicBookmark => "comic_bookmark",
            Self::ComicFavorite => "comic_favorite",
            Self::ComicSeriesPref => "comic_series_pref",
            Self::ComicShelf => "comic_shelf",
            Self::VideoProgress => "video_progress",
            Self::VideoFavorite => "video_favorite",
            Self::VideoShelf => "video_shelf",
            Self::MusicBookmark => "music_bookmark",
            Self::MusicQueue => "music_queue",
            Self::MusicStarred => "music_starred",
            Self::MusicRating => "music_rating",
            Self::MusicPlayStat => "music_play_stat",
            Self::MusicPlaylist => "music_playlist",
        }
    }

    pub fn parse(raw: &str) -> DomainResult<Self> {
        match raw.trim() {
            "user_pref" => Ok(Self::UserPref),
            "activity_daily" => Ok(Self::ActivityDaily),
            "online_item" => Ok(Self::OnlineItem),
            "plugin_spec" => Ok(Self::PluginSpec),
            "plugin_auth" => Ok(Self::PluginAuth),
            "book_progress" => Ok(Self::BookProgress),
            "book_bookmark" => Ok(Self::BookBookmark),
            "book_favorite" => Ok(Self::BookFavorite),
            "book_shelf" => Ok(Self::BookShelf),
            "comic_progress" => Ok(Self::ComicProgress),
            "comic_bookmark" => Ok(Self::ComicBookmark),
            "comic_favorite" => Ok(Self::ComicFavorite),
            "comic_series_pref" => Ok(Self::ComicSeriesPref),
            "comic_shelf" => Ok(Self::ComicShelf),
            "video_progress" => Ok(Self::VideoProgress),
            "video_favorite" => Ok(Self::VideoFavorite),
            "video_shelf" => Ok(Self::VideoShelf),
            "music_bookmark" => Ok(Self::MusicBookmark),
            "music_queue" => Ok(Self::MusicQueue),
            "music_starred" => Ok(Self::MusicStarred),
            "music_rating" => Ok(Self::MusicRating),
            "music_play_stat" => Ok(Self::MusicPlayStat),
            "music_playlist" => Ok(Self::MusicPlaylist),
            other => Err(DomainError::Validation(format!(
                "unknown sync scope: {other}"
            ))),
        }
    }
}

/// Persisted journal entry representing the latest known state (or tombstone) of one
/// cross-instance logical record for a user.
#[derive(Debug, Clone, PartialEq)]
pub struct SyncRecord {
    pub id: Uuid,
    pub user_id: UserId,
    pub scope: SyncScope,
    pub entity_key: String,
    pub seq: i64,
    pub updated_at: Timestamp,
    pub deleted: bool,
    pub device_id: String,
    pub payload: serde_json::Value,
    /// `false` when the record arrived from a peer for a media file not yet imported locally.
    pub applied_locally: bool,
}

impl SyncRecord {
    pub fn to_change_dto(&self) -> SyncChangeDto {
        SyncChangeDto {
            scope: self.scope,
            entity_key: self.entity_key.clone(),
            updated_at: self.updated_at,
            deleted: self.deleted,
            device_id: self.device_id.clone(),
            payload: if self.deleted {
                serde_json::Value::Null
            } else {
                self.payload.clone()
            },
        }
    }
}

/// Wire format for a single change exchanged between client and server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyncChangeDto {
    pub scope: SyncScope,
    pub entity_key: String,
    pub updated_at: Timestamp,
    #[serde(default)]
    pub deleted: bool,
    #[serde(default)]
    pub device_id: String,
    #[serde(default)]
    pub payload: serde_json::Value,
}

/// Server metadata returned by `GET /api/v1/sync/info`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncInfoDto {
    pub protocol_version: u32,
    pub host_id: String,
    pub server_time: Timestamp,
    pub latest_seq: i64,
    pub user_id: Uuid,
    pub username: String,
    /// Whether the authenticated user is permitted to push/upload local media files to this server.
    #[serde(default)]
    pub can_upload_media: bool,
}
/// Request body for `POST /api/v1/sync/exchange`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SyncExchangeRequest {
    pub device_id: String,
    #[serde(default)]
    pub since_seq: i64,
    #[serde(default)]
    pub changes: Vec<SyncChangeDto>,
}

/// Summary counters of how incoming changes were processed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncApplyStats {
    pub accepted: usize,
    pub skipped_stale: usize,
    pub deferred: usize,
}

/// Response body for `POST /api/v1/sync/exchange`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncExchangeResponse {
    pub protocol_version: u32,
    pub host_id: String,
    pub server_time: Timestamp,
    pub next_seq: i64,
    pub push_stats: SyncApplyStats,
    pub changes: Vec<SyncChangeDto>,
    /// Refreshed server-side capability flag so clients reflect role changes without re-binding.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub can_upload_media: Option<bool>,
}

fn default_bind_existing() -> bool {
    true
}

/// One local media file candidate for `POST /api/v1/sync/media/check`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncMediaCheckItem {
    /// One or more content hashes for the same file (e.g. DB `file_hash` + `fast_content_fingerprint`),
    /// enabling deduplication across both managed uploads and local-mount libraries.
    pub hashes: Vec<String>,
}

/// Request body for `POST /api/v1/sync/media/check`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncMediaCheckRequest {
    pub media_kind: MediaKind,
    #[serde(default)]
    pub items: Vec<SyncMediaCheckItem>,
    /// When `true` (default), bind matched pool items to the calling admin and reapply deferred sync records.
    #[serde(default = "default_bind_existing")]
    pub bind_existing: bool,
}

/// Matched entry returned by `POST /api/v1/sync/media/check`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncMediaCheckMatch {
    /// Zero-based index into `SyncMediaCheckRequest::items`.
    pub index: usize,
    pub matched_hash: String,
    pub item_id: Uuid,
    pub binding_id: Uuid,
    pub newly_bound: bool,
}

/// Response body for `POST /api/v1/sync/media/check`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncMediaCheckResponse {
    pub media_kind: MediaKind,
    pub matches: Vec<SyncMediaCheckMatch>,
    pub reapplied_deferred: usize,
}
/// Clamps abnormally future client timestamps so a misconfigured clock cannot permanently
/// win every Last-Write-Wins conflict.
pub fn clamp_client_timestamp(incoming: Timestamp, server_now: Timestamp) -> Timestamp {
    let max_allowed = server_now
        .checked_add(SignedDuration::from_secs(MAX_FUTURE_CLOCK_SKEW_SECS))
        .unwrap_or(server_now);
    if incoming > max_allowed {
        server_now
    } else {
        incoming
    }
}

/// Strict Last-Write-Wins tie-breaker:
/// - newer `updated_at` always wins;
/// - on identical timestamps, a deletion tombstone breaks ties conservatively, and otherwise
///   lexicographically greater `device_id` gives deterministic convergence across peers.
pub fn incoming_wins(
    incoming_at: Timestamp,
    incoming_deleted: bool,
    incoming_device: &str,
    local_at: Timestamp,
    local_deleted: bool,
    local_device: &str,
) -> bool {
    if incoming_at != local_at {
        return incoming_at > local_at;
    }
    if incoming_deleted != local_deleted {
        return incoming_deleted;
    }
    incoming_device > local_device
}

pub fn normalize_sync_key_part(raw: &str) -> String {
    raw.trim()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_roundtrip_all() {
        for &scope in SyncScope::ALL {
            assert_eq!(SyncScope::parse(scope.as_str()).unwrap(), scope);
        }
    }

    #[test]
    fn clamp_future_timestamp_prevents_clock_hijack() {
        let now: Timestamp = "2026-12-02T12:00:00Z".parse().unwrap();
        let near_future: Timestamp = "2026-12-02T12:03:00Z".parse().unwrap();
        let far_future: Timestamp = "2027-01-01T00:00:00Z".parse().unwrap();
        let past: Timestamp = "2026-12-01T00:00:00Z".parse().unwrap();

        assert_eq!(clamp_client_timestamp(near_future, now), near_future);
        assert_eq!(clamp_client_timestamp(far_future, now), now);
        assert_eq!(clamp_client_timestamp(past, now), past);
    }

    #[test]
    fn lww_prefers_newer_timestamp_and_breaks_ties_deterministically() {
        let t1: Timestamp = "2026-12-02T10:00:00Z".parse().unwrap();
        let t2: Timestamp = "2026-12-02T11:00:00Z".parse().unwrap();

        assert!(incoming_wins(t2, false, "dev-a", t1, false, "dev-b"));
        assert!(!incoming_wins(t1, false, "dev-b", t2, false, "dev-a"));
        assert!(incoming_wins(t1, true, "dev-a", t1, false, "dev-z"));
        assert!(!incoming_wins(t1, false, "dev-z", t1, true, "dev-a"));
        assert!(incoming_wins(t1, false, "dev-b", t1, false, "dev-a"));
        assert!(!incoming_wins(t1, false, "dev-a", t1, false, "dev-b"));
    }
}
