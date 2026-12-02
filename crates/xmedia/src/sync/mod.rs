#[cfg(feature = "book")]
mod book_sync;
#[cfg(feature = "comic")]
mod comic_sync;
mod core_sync;
#[cfg(feature = "music")]
mod music_sync;
pub mod payloads;
#[cfg(feature = "video")]
mod video_sync;

#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use jiff::{SignedDuration, Timestamp};
use tokio::sync::Mutex;
use uuid::Uuid;
use xmedia_core::application::ports::{RealtimeEventPort, SystemEvent};
use xmedia_core::domain::activity::UserActivityRepository;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::library::MediaKind;
use xmedia_core::domain::repository::{
    OnlineLibraryItemRepository, SyncRecordRepository, UserPluginRepository, UserRepository,
};
use xmedia_core::domain::sync::{
    MAX_SYNC_PUSH_BATCH, SYNC_PROTOCOL_VERSION, SyncApplyStats, SyncChangeDto, SyncExchangeRequest,
    SyncExchangeResponse, SyncInfoDto, SyncRecord, SyncScope, clamp_client_timestamp,
    incoming_wins,
};
use xmedia_core::domain::user::{User, UserId};

use payloads::parse_activity_sync_key;

#[derive(Debug, Clone)]
pub(crate) struct SnapshotEntry {
    pub scope: SyncScope,
    pub entity_key: String,
    pub updated_at: Timestamp,
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ApplyOutcome {
    Applied,
    Deferred,
}

pub struct SyncService {
    pub(crate) host_id: String,
    pub(crate) users: Arc<dyn UserRepository>,
    pub(crate) activity: Arc<dyn UserActivityRepository>,
    pub(crate) online_items: Arc<dyn OnlineLibraryItemRepository>,
    pub(crate) plugins: Arc<dyn UserPluginRepository>,
    pub(crate) sync_records: Arc<dyn SyncRecordRepository>,
    pub(crate) events: Arc<dyn RealtimeEventPort>,
    #[cfg(feature = "book")]
    pub(crate) book_repo: Arc<dyn xmedia_book::domain::repository::BookRepository>,
    #[cfg(feature = "book")]
    pub(crate) book_reading_repo: Arc<dyn xmedia_book::domain::repository::BookReadingRepository>,
    #[cfg(feature = "comic")]
    pub(crate) comic_series_repo: Arc<dyn xmedia_comic::domain::repository::SeriesRepository>,
    #[cfg(feature = "comic")]
    pub(crate) comic_chapter_repo: Arc<dyn xmedia_comic::domain::repository::ChapterRepository>,
    #[cfg(feature = "comic")]
    pub(crate) comic_reading_repo:
        Arc<dyn xmedia_comic::domain::repository::ComicReadingRepository>,
    #[cfg(feature = "music")]
    pub(crate) music_catalog_repo:
        Arc<dyn xmedia_music::domain::repository::MusicCatalogRepository>,
    #[cfg(feature = "music")]
    pub(crate) music_collection_repo:
        Arc<dyn xmedia_music::domain::repository::MusicCollectionRepository>,
    #[cfg(feature = "video")]
    pub(crate) video_catalog_repo:
        Arc<dyn xmedia_video::domain::repository::VideoCatalogRepository>,
    #[cfg(feature = "video")]
    pub(crate) video_watch_repo: Arc<dyn xmedia_video::domain::repository::VideoWatchRepository>,
    /// Serializes snapshot capture, LWW merge, and `seq` assignment so concurrent sync calls
    /// never race on monotonic cursors.
    sync_lock: Mutex<()>,
}

pub struct SyncServiceDeps {
    pub host_id: String,
    pub users: Arc<dyn UserRepository>,
    pub activity: Arc<dyn UserActivityRepository>,
    pub online_items: Arc<dyn OnlineLibraryItemRepository>,
    pub plugins: Arc<dyn UserPluginRepository>,
    pub sync_records: Arc<dyn SyncRecordRepository>,
    pub events: Arc<dyn RealtimeEventPort>,
    #[cfg(feature = "book")]
    pub book_repo: Arc<dyn xmedia_book::domain::repository::BookRepository>,
    #[cfg(feature = "book")]
    pub book_reading_repo: Arc<dyn xmedia_book::domain::repository::BookReadingRepository>,
    #[cfg(feature = "comic")]
    pub comic_series_repo: Arc<dyn xmedia_comic::domain::repository::SeriesRepository>,
    #[cfg(feature = "comic")]
    pub comic_chapter_repo: Arc<dyn xmedia_comic::domain::repository::ChapterRepository>,
    #[cfg(feature = "comic")]
    pub comic_reading_repo: Arc<dyn xmedia_comic::domain::repository::ComicReadingRepository>,
    #[cfg(feature = "music")]
    pub music_catalog_repo: Arc<dyn xmedia_music::domain::repository::MusicCatalogRepository>,
    #[cfg(feature = "music")]
    pub music_collection_repo: Arc<dyn xmedia_music::domain::repository::MusicCollectionRepository>,
    #[cfg(feature = "video")]
    pub video_catalog_repo: Arc<dyn xmedia_video::domain::repository::VideoCatalogRepository>,
    #[cfg(feature = "video")]
    pub video_watch_repo: Arc<dyn xmedia_video::domain::repository::VideoWatchRepository>,
}

impl SyncService {
    pub fn new(deps: SyncServiceDeps) -> Self {
        Self {
            host_id: deps.host_id,
            users: deps.users,
            activity: deps.activity,
            online_items: deps.online_items,
            plugins: deps.plugins,
            sync_records: deps.sync_records,
            events: deps.events,
            #[cfg(feature = "book")]
            book_repo: deps.book_repo,
            #[cfg(feature = "book")]
            book_reading_repo: deps.book_reading_repo,
            #[cfg(feature = "comic")]
            comic_series_repo: deps.comic_series_repo,
            #[cfg(feature = "comic")]
            comic_chapter_repo: deps.comic_chapter_repo,
            #[cfg(feature = "comic")]
            comic_reading_repo: deps.comic_reading_repo,
            #[cfg(feature = "music")]
            music_catalog_repo: deps.music_catalog_repo,
            #[cfg(feature = "music")]
            music_collection_repo: deps.music_collection_repo,
            #[cfg(feature = "video")]
            video_catalog_repo: deps.video_catalog_repo,
            #[cfg(feature = "video")]
            video_watch_repo: deps.video_watch_repo,
            sync_lock: Mutex::new(()),
        }
    }

    pub fn host_id(&self) -> &str {
        &self.host_id
    }

    pub async fn sync_info(&self, user: &User) -> DomainResult<SyncInfoDto> {
        let _guard = self.sync_lock.lock().await;
        let server_device = format!("server:{}", self.host_id);
        let _ = self
            .capture_local_snapshot_locked(user.id, &server_device)
            .await?;
        let latest_seq = self.sync_records.max_seq(user.id).await?;
        Ok(SyncInfoDto {
            protocol_version: SYNC_PROTOCOL_VERSION,
            host_id: self.host_id.clone(),
            server_time: Timestamp::now(),
            latest_seq,
            user_id: user.id.0,
            username: user.username.clone(),
        })
    }

    /// Server-side bidirectional delta exchange endpoint (`POST /api/v1/sync/exchange`).
    pub async fn exchange_as_server(
        &self,
        user: &User,
        req: SyncExchangeRequest,
    ) -> DomainResult<SyncExchangeResponse> {
        let client_device = req.device_id.trim().to_string();
        if client_device.is_empty() || client_device.len() > 128 {
            return Err(DomainError::Validation(
                "device_id must be between 1 and 128 characters".into(),
            ));
        }
        if req.changes.len() > MAX_SYNC_PUSH_BATCH {
            return Err(DomainError::Validation(format!(
                "sync push batch exceeds limit of {MAX_SYNC_PUSH_BATCH} records"
            )));
        }

        let _guard = self.sync_lock.lock().await;
        let server_now = Timestamp::now();
        let server_device = format!("server:{}", self.host_id);

        // 1. Capture any recent direct server mutations (web UI / OPDS / Subsonic / Jellyfin)
        //    into the sync journal before merging incoming client changes.
        let _ = self
            .capture_local_snapshot_locked(user.id, &server_device)
            .await?;

        // 2. Clamp abnormal client timestamps and apply LWW merge.
        let mut normalized_changes = Vec::with_capacity(req.changes.len());
        let mut exact_echo_skip: HashSet<(SyncScope, String)> = HashSet::new();
        for mut ch in req.changes {
            if ch.entity_key.trim().is_empty() || ch.entity_key.len() > 512 {
                continue;
            }
            if ch.device_id.trim().is_empty() {
                ch.device_id = client_device.clone();
            }
            let clamped = clamp_client_timestamp(ch.updated_at, server_now);
            let was_clamped = clamped != ch.updated_at;
            ch.updated_at = clamped;
            if !was_clamped {
                exact_echo_skip.insert((ch.scope, ch.entity_key.clone()));
            }
            normalized_changes.push(ch);
        }

        let (push_stats, accepted_keys, touched_domains) = self
            .apply_incoming_locked(user.id, normalized_changes)
            .await?;

        // 3. Gather all records newer than `req.since_seq` to return to the client.
        //    Skip records that were just accepted verbatim from this client (not clamped)
        //    so we don't echo back its own unchanged push; keep server-won conflicts!
        let since = req.since_seq.max(0);
        let all_since = self.sync_records.list_since_seq(user.id, since).await?;
        let mut outbound = Vec::with_capacity(all_since.len());
        for rec in all_since {
            let key = (rec.scope, rec.entity_key.clone());
            if accepted_keys.contains(&key) && exact_echo_skip.contains(&key) {
                continue;
            }
            outbound.push(rec.to_change_dto());
        }

        let next_seq = self.sync_records.max_seq(user.id).await?;
        drop(_guard);

        self.broadcast_touched_domains(&touched_domains);

        Ok(SyncExchangeResponse {
            protocol_version: SYNC_PROTOCOL_VERSION,
            host_id: self.host_id.clone(),
            server_time: Timestamp::now(),
            next_seq,
            push_stats,
            changes: outbound,
        })
    }

    /// Client-side step 1: capture local changes into the local journal and collect all entries
    /// modified since `since_local_seq` to push to the remote server.
    pub async fn prepare_client_push(
        &self,
        user_id: UserId,
        local_device_id: &str,
        since_local_seq: i64,
    ) -> DomainResult<(Vec<SyncChangeDto>, i64)> {
        let _guard = self.sync_lock.lock().await;
        let _ = self
            .capture_local_snapshot_locked(user_id, local_device_id)
            .await?;
        let since = since_local_seq.max(0);
        let records = self.sync_records.list_since_seq(user_id, since).await?;
        let max_seq = self.sync_records.max_seq(user_id).await?;
        let changes: Vec<SyncChangeDto> = if since == 0 {
            records.into_iter().map(|r| r.to_change_dto()).collect()
        } else {
            records
                .into_iter()
                .filter(|r| r.device_id == local_device_id)
                .map(|r| r.to_change_dto())
                .collect()
        };
        Ok((changes, max_seq))
    }

    /// Client-side step 2: apply remote changes returned by the server into the local database,
    /// returning both apply stats and the updated local journal cursor.
    pub async fn apply_client_pull(
        &self,
        user_id: UserId,
        changes: Vec<SyncChangeDto>,
    ) -> DomainResult<(SyncApplyStats, i64)> {
        let _guard = self.sync_lock.lock().await;
        let (stats, _accepted, touched_domains) =
            self.apply_incoming_locked(user_id, changes).await?;
        let local_max_seq = self.sync_records.max_seq(user_id).await?;
        drop(_guard);

        self.broadcast_touched_domains(&touched_domains);
        Ok((stats, local_max_seq))
    }

    /// Re-attempts applying deferred sync records (records received before their media file was
    /// imported/scanned locally). Safe to call after any scan or remote import.
    pub async fn reapply_deferred(&self, user_id: UserId) -> DomainResult<usize> {
        let _guard = self.sync_lock.lock().await;
        let mut deferred = self.sync_records.list_deferred(user_id).await?;
        if deferred.is_empty() {
            return Ok(0);
        }
        deferred.sort_by_key(|r| scope_apply_priority(r.scope));
        let mut newly_applied = 0usize;
        let mut touched_domains = HashSet::new();
        for mut rec in deferred {
            match self.apply_single_record(user_id, &rec).await? {
                ApplyOutcome::Applied => {
                    rec.applied_locally = true;
                    self.sync_records.save(&rec).await?;
                    newly_applied += 1;
                    if let Some(kind) = scope_media_kind(rec.scope) {
                        touched_domains.insert(kind);
                    }
                }
                ApplyOutcome::Deferred => {}
            }
        }
        drop(_guard);

        self.broadcast_touched_domains(&touched_domains);
        Ok(newly_applied)
    }

    fn broadcast_touched_domains(&self, domains: &HashSet<MediaKind>) {
        for &kind in domains {
            self.events
                .publish(SystemEvent::MediaChanged { media_kind: kind });
        }
    }

    async fn capture_local_snapshot_locked(
        &self,
        user_id: UserId,
        local_device_id: &str,
    ) -> DomainResult<usize> {
        let existing_vec = self.sync_records.list_by_user(user_id).await?;
        let mut next_seq = existing_vec.iter().map(|r| r.seq).max().unwrap_or(0);
        let mut existing_map: HashMap<(SyncScope, String), SyncRecord> = existing_vec
            .iter()
            .cloned()
            .map(|r| ((r.scope, r.entity_key.clone()), r))
            .collect();

        let mut entries =
            core_sync::collect_core_entries(self, user_id, local_device_id, &existing_vec).await?;
        #[cfg(feature = "book")]
        entries.extend(book_sync::collect_book_entries(self, user_id).await?);
        #[cfg(feature = "comic")]
        entries.extend(comic_sync::collect_comic_entries(self, user_id).await?);
        #[cfg(feature = "video")]
        entries.extend(video_sync::collect_video_entries(self, user_id).await?);
        #[cfg(feature = "music")]
        entries.extend(music_sync::collect_music_entries(self, user_id).await?);

        let now = Timestamp::now();
        let mut seen_keys: HashSet<(SyncScope, String)> = HashSet::with_capacity(entries.len());
        let mut changed = 0usize;

        for entry in entries {
            let key = (entry.scope, entry.entity_key.clone());
            seen_keys.insert(key.clone());
            if let Some(prev) = existing_map.get(&key) {
                if !prev.deleted && prev.payload == entry.payload {
                    continue;
                }
                next_seq += 1;
                // Ensure any new local mutation gets a strictly newer timestamp than the previous
                // journal state so local edits/re-creations reliably win LWW.
                let min_next_ts = prev
                    .updated_at
                    .checked_add(SignedDuration::from_millis(1))
                    .unwrap_or(now);
                let effective_ts = entry.updated_at.max(now).max(min_next_ts);
                let updated = SyncRecord {
                    id: prev.id,
                    user_id,
                    scope: entry.scope,
                    entity_key: entry.entity_key,
                    seq: next_seq,
                    updated_at: effective_ts,
                    deleted: false,
                    device_id: local_device_id.to_string(),
                    payload: entry.payload,
                    applied_locally: true,
                };
                self.sync_records.save(&updated).await?;
                existing_map.insert(key, updated);
                changed += 1;
            } else {
                next_seq += 1;
                let created = SyncRecord {
                    id: Uuid::now_v7(),
                    user_id,
                    scope: entry.scope,
                    entity_key: entry.entity_key,
                    seq: next_seq,
                    updated_at: entry.updated_at,
                    deleted: false,
                    device_id: local_device_id.to_string(),
                    payload: entry.payload,
                    applied_locally: true,
                };
                self.sync_records.save(&created).await?;
                existing_map.insert(key, created);
                changed += 1;
            }
        }

        // Tombstone any previously locally-applied active records that disappeared from the tables.
        let active_missing: Vec<SyncRecord> = existing_map
            .values()
            .filter(|rec| {
                if rec.deleted || !rec.applied_locally {
                    return false;
                }
                if seen_keys.contains(&(rec.scope, rec.entity_key.clone())) {
                    return false;
                }
                // Never tombstone another device's activity bucket or preferences.
                if rec.scope == SyncScope::UserPref {
                    return false;
                }
                if rec.scope == SyncScope::ActivityDaily {
                    let is_mine = parse_activity_sync_key(&rec.entity_key)
                        .is_some_and(|(dev, _, _)| dev == local_device_id);
                    if !is_mine {
                        return false;
                    }
                }
                scope_enabled_in_build(rec.scope)
            })
            .cloned()
            .collect();

        for prev in active_missing {
            next_seq += 1;
            let min_next_ts = prev
                .updated_at
                .checked_add(SignedDuration::from_millis(1))
                .unwrap_or(now);
            let tombstone = SyncRecord {
                id: prev.id,
                user_id,
                scope: prev.scope,
                entity_key: prev.entity_key,
                seq: next_seq,
                updated_at: now.max(min_next_ts),
                deleted: true,
                device_id: local_device_id.to_string(),
                payload: serde_json::Value::Null,
                applied_locally: true,
            };
            self.sync_records.save(&tombstone).await?;
            changed += 1;
        }

        Ok(changed)
    }

    async fn apply_incoming_locked(
        &self,
        user_id: UserId,
        mut incoming: Vec<SyncChangeDto>,
    ) -> DomainResult<(
        SyncApplyStats,
        HashSet<(SyncScope, String)>,
        HashSet<MediaKind>,
    )> {
        let mut stats = SyncApplyStats::default();
        let mut accepted_keys = HashSet::new();
        let mut touched_domains = HashSet::new();
        if incoming.is_empty() {
            return Ok((stats, accepted_keys, touched_domains));
        }

        // Apply dependencies first: PluginSpec -> PluginAuth -> OnlineItem -> domain records.
        incoming.sort_by_key(|c| scope_apply_priority(c.scope));

        let existing_vec = self.sync_records.list_by_user(user_id).await?;
        let mut next_seq = existing_vec.iter().map(|r| r.seq).max().unwrap_or(0);
        let mut existing_map: HashMap<(SyncScope, String), SyncRecord> = existing_vec
            .into_iter()
            .map(|r| ((r.scope, r.entity_key.clone()), r))
            .collect();

        let mut touched_activity_buckets: Vec<(MediaKind, String)> = Vec::new();

        for ch in incoming {
            let key = (ch.scope, ch.entity_key.clone());
            if let Some(local) = existing_map.get(&key) {
                // Skip exact identical state
                if local.deleted == ch.deleted
                    && local.updated_at == ch.updated_at
                    && (local.deleted || local.payload == ch.payload)
                {
                    continue;
                }
                if !incoming_wins(
                    ch.updated_at,
                    ch.deleted,
                    &ch.device_id,
                    local.updated_at,
                    local.deleted,
                    &local.device_id,
                ) {
                    stats.skipped_stale += 1;
                    continue;
                }
            }

            next_seq += 1;
            let id = existing_map
                .get(&key)
                .map(|r| r.id)
                .unwrap_or_else(Uuid::now_v7);
            let mut rec = SyncRecord {
                id,
                user_id,
                scope: ch.scope,
                entity_key: ch.entity_key,
                seq: next_seq,
                updated_at: ch.updated_at,
                deleted: ch.deleted,
                device_id: ch.device_id,
                payload: if ch.deleted {
                    serde_json::Value::Null
                } else {
                    ch.payload
                },
                applied_locally: true,
            };

            let outcome = self.apply_single_record(user_id, &rec).await?;
            match outcome {
                ApplyOutcome::Applied => {
                    rec.applied_locally = true;
                    stats.accepted += 1;
                }
                ApplyOutcome::Deferred => {
                    rec.applied_locally = false;
                    stats.accepted += 1;
                    stats.deferred += 1;
                }
            }

            if rec.scope == SyncScope::ActivityDaily
                && let Some((_, kind, date)) = parse_activity_sync_key(&rec.entity_key)
            {
                let bucket = (kind, date.to_string());
                if !touched_activity_buckets.contains(&bucket) {
                    touched_activity_buckets.push(bucket);
                }
                touched_domains.insert(kind);
            } else if let Some(kind) = scope_media_kind(rec.scope) {
                touched_domains.insert(kind);
            } else if matches!(
                rec.scope,
                SyncScope::UserPref
                    | SyncScope::OnlineItem
                    | SyncScope::PluginSpec
                    | SyncScope::PluginAuth
            ) {
                touched_domains.insert(MediaKind::Book);
                touched_domains.insert(MediaKind::Comic);
                touched_domains.insert(MediaKind::Music);
                touched_domains.insert(MediaKind::Video);
            }

            self.sync_records.save(&rec).await?;
            existing_map.insert(key.clone(), rec);
            accepted_keys.insert(key);
        }

        if !touched_activity_buckets.is_empty() {
            let all_now: Vec<SyncRecord> = existing_map.into_values().collect();
            core_sync::recompute_daily_activities(
                self,
                user_id,
                &all_now,
                &touched_activity_buckets,
            )
            .await?;
        }

        Ok((stats, accepted_keys, touched_domains))
    }

    async fn apply_single_record(
        &self,
        user_id: UserId,
        record: &SyncRecord,
    ) -> DomainResult<ApplyOutcome> {
        match record.scope {
            SyncScope::UserPref
            | SyncScope::ActivityDaily
            | SyncScope::PluginSpec
            | SyncScope::PluginAuth
            | SyncScope::OnlineItem => core_sync::apply_core_record(self, user_id, record).await,

            #[cfg(feature = "book")]
            SyncScope::BookProgress
            | SyncScope::BookBookmark
            | SyncScope::BookFavorite
            | SyncScope::BookShelf => book_sync::apply_book_record(self, user_id, record).await,

            #[cfg(feature = "comic")]
            SyncScope::ComicProgress
            | SyncScope::ComicBookmark
            | SyncScope::ComicFavorite
            | SyncScope::ComicSeriesPref
            | SyncScope::ComicShelf => comic_sync::apply_comic_record(self, user_id, record).await,

            #[cfg(feature = "video")]
            SyncScope::VideoProgress | SyncScope::VideoFavorite | SyncScope::VideoShelf => {
                video_sync::apply_video_record(self, user_id, record).await
            }

            #[cfg(feature = "music")]
            SyncScope::MusicBookmark
            | SyncScope::MusicQueue
            | SyncScope::MusicStarred
            | SyncScope::MusicRating
            | SyncScope::MusicPlayStat
            | SyncScope::MusicPlaylist => {
                music_sync::apply_music_record(self, user_id, record).await
            }

            #[allow(unreachable_patterns)]
            _ => Ok(ApplyOutcome::Deferred),
        }
    }
}

fn scope_apply_priority(scope: SyncScope) -> u8 {
    match scope {
        SyncScope::UserPref => 0,
        SyncScope::PluginSpec => 1,
        SyncScope::PluginAuth => 2,
        SyncScope::OnlineItem => 3,
        SyncScope::ActivityDaily => 4,
        _ => 5,
    }
}

fn scope_media_kind(scope: SyncScope) -> Option<MediaKind> {
    match scope {
        SyncScope::BookProgress
        | SyncScope::BookBookmark
        | SyncScope::BookFavorite
        | SyncScope::BookShelf => Some(MediaKind::Book),
        SyncScope::ComicProgress
        | SyncScope::ComicBookmark
        | SyncScope::ComicFavorite
        | SyncScope::ComicSeriesPref
        | SyncScope::ComicShelf => Some(MediaKind::Comic),
        SyncScope::VideoProgress | SyncScope::VideoFavorite | SyncScope::VideoShelf => {
            Some(MediaKind::Video)
        }
        SyncScope::MusicBookmark
        | SyncScope::MusicQueue
        | SyncScope::MusicStarred
        | SyncScope::MusicRating
        | SyncScope::MusicPlayStat
        | SyncScope::MusicPlaylist => Some(MediaKind::Music),
        _ => None,
    }
}

fn scope_enabled_in_build(scope: SyncScope) -> bool {
    match scope {
        SyncScope::BookProgress
        | SyncScope::BookBookmark
        | SyncScope::BookFavorite
        | SyncScope::BookShelf => cfg!(feature = "book"),
        SyncScope::ComicProgress
        | SyncScope::ComicBookmark
        | SyncScope::ComicFavorite
        | SyncScope::ComicSeriesPref
        | SyncScope::ComicShelf => cfg!(feature = "comic"),
        SyncScope::VideoProgress | SyncScope::VideoFavorite | SyncScope::VideoShelf => {
            cfg!(feature = "video")
        }
        SyncScope::MusicBookmark
        | SyncScope::MusicQueue
        | SyncScope::MusicStarred
        | SyncScope::MusicRating
        | SyncScope::MusicPlayStat
        | SyncScope::MusicPlaylist => cfg!(feature = "music"),
        _ => true,
    }
}
