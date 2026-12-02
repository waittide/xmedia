use std::collections::HashMap;

use uuid::Uuid;
use xmedia_core::domain::error::DomainResult;
use xmedia_core::domain::repository::UserLookup;
use xmedia_core::domain::sync::{SyncRecord, SyncScope, normalize_sync_key_part};
use xmedia_core::domain::user::UserId;
use xmedia_music::domain::catalog::{AlbumId, ArtistId, TrackId, TrackQuery};
use xmedia_music::domain::collection::{
    AudioBookmark, PlayQueue, Playlist, PlaylistId, StarTargetKind, TrackPlayStat,
};
use xmedia_music::domain::repository::{
    AlbumScope, ArtistScope, CollectionMutation, CollectionPurgeScope, PlaylistQuery,
};

use super::payloads::{
    MusicBookmarkPayload, MusicPlayStatPayload, MusicPlaylistPayload, MusicQueuePayload,
    MusicRatingPayload, MusicStarredPayload, music_album_sync_key,
};
use super::{ApplyOutcome, SnapshotEntry, SyncService};

struct MusicIndex {
    track_to_hash: HashMap<TrackId, String>,
    hash_to_track: HashMap<String, (TrackId, AlbumId)>,
    album_to_key: HashMap<AlbumId, String>,
    key_to_album: HashMap<String, AlbumId>,
    artist_to_key: HashMap<ArtistId, String>,
    key_to_artist: HashMap<String, ArtistId>,
}

async fn load_music_index(svc: &SyncService) -> DomainResult<MusicIndex> {
    let track_query = TrackQuery {
        page: 1,
        page_size: u32::MAX / 2,
        ..TrackQuery::default()
    };
    let tracks_page = svc
        .music_catalog_repo
        .search_tracks(None, &track_query)
        .await?;

    let mut track_to_hash = HashMap::new();
    let mut hash_to_track = HashMap::new();
    let mut album_ids = Vec::new();
    let mut artist_ids = Vec::new();
    for t in tracks_page.items {
        if !t.file_hash.trim().is_empty() {
            track_to_hash.insert(t.id, t.file_hash.clone());
            hash_to_track
                .entry(t.file_hash)
                .or_insert((t.id, t.album_id));
        }
        album_ids.push(t.album_id);
        artist_ids.push(t.artist_id);
        artist_ids.push(t.album_artist_id);
    }
    album_ids.sort_by_key(|id| id.0);
    album_ids.dedup();
    artist_ids.sort_by_key(|id| id.0);
    artist_ids.dedup();

    let mut album_to_key = HashMap::new();
    let mut key_to_album = HashMap::new();
    if !album_ids.is_empty() {
        let albums = svc
            .music_catalog_repo
            .query_albums(AlbumScope::Ids(&album_ids))
            .await?;
        for alb in albums.items {
            let key = music_album_sync_key(&alb.album_artist_name, &alb.title, alb.is_compilation);
            album_to_key.insert(alb.id, key.clone());
            key_to_album.entry(key).or_insert(alb.id);
        }
    }

    let mut artist_to_key = HashMap::new();
    let mut key_to_artist = HashMap::new();
    if !artist_ids.is_empty() {
        let artists = svc
            .music_catalog_repo
            .query_artists(ArtistScope::Ids(&artist_ids))
            .await?;
        for art in artists.items {
            let key = normalize_sync_key_part(&art.name);
            if !key.is_empty() {
                artist_to_key.insert(art.id, key.clone());
                key_to_artist.entry(key).or_insert(art.id);
            }
        }
    }

    Ok(MusicIndex {
        track_to_hash,
        hash_to_track,
        album_to_key,
        key_to_album,
        artist_to_key,
        key_to_artist,
    })
}

fn target_to_key(idx: &MusicIndex, kind: StarTargetKind, target_id: Uuid) -> Option<String> {
    match kind {
        StarTargetKind::Track => idx.track_to_hash.get(&TrackId(target_id)).cloned(),
        StarTargetKind::Album => idx.album_to_key.get(&AlbumId(target_id)).cloned(),
        StarTargetKind::Artist => idx.artist_to_key.get(&ArtistId(target_id)).cloned(),
    }
}

fn key_to_target(idx: &MusicIndex, kind: StarTargetKind, key: &str) -> Option<Uuid> {
    match kind {
        StarTargetKind::Track => idx.hash_to_track.get(key).map(|(tid, _)| tid.0),
        StarTargetKind::Album => idx.key_to_album.get(key).map(|id| id.0),
        StarTargetKind::Artist => idx.key_to_artist.get(key).map(|id| id.0),
    }
}

pub async fn collect_music_entries(
    svc: &SyncService,
    user_id: UserId,
) -> DomainResult<Vec<SnapshotEntry>> {
    let idx = load_music_index(svc).await?;
    let mut entries = Vec::new();

    // 1. Audio bookmarks (podcast/audiobook resume points)
    let bookmarks = svc
        .music_collection_repo
        .query_bookmarks(user_id, None)
        .await?;
    for bm in bookmarks {
        let Some(hash) = idx.track_to_hash.get(&bm.track_id) else {
            continue;
        };
        let payload = MusicBookmarkPayload {
            file_hash: hash.clone(),
            position_ms: bm.position_ms,
            comment: bm.comment,
            created_at: bm.created_at,
            updated_at: bm.updated_at,
        };
        entries.push(SnapshotEntry {
            scope: SyncScope::MusicBookmark,
            entity_key: hash.clone(),
            updated_at: bm.updated_at,
            payload: serde_json::to_value(payload).unwrap_or_default(),
        });
    }

    // 2. Play queue
    if let Some(queue) = svc.music_collection_repo.get_play_queue(user_id).await? {
        let hashes: Vec<String> = queue
            .track_ids
            .iter()
            .filter_map(|id| idx.track_to_hash.get(id).cloned())
            .collect();
        let current_hash = queue
            .current_track_id
            .and_then(|id| idx.track_to_hash.get(&id).cloned());
        if !hashes.is_empty() || current_hash.is_some() {
            let payload = MusicQueuePayload {
                track_file_hashes: hashes,
                current_file_hash: current_hash,
                position_ms: queue.position_ms,
                changed_by: queue.changed_by,
                updated_at: queue.updated_at,
            };
            entries.push(SnapshotEntry {
                scope: SyncScope::MusicQueue,
                entity_key: "default".to_string(),
                updated_at: queue.updated_at,
                payload: serde_json::to_value(payload).unwrap_or_default(),
            });
        }
    }

    // 3. Engagement: starred, ratings, play stats
    let engagement = svc
        .music_collection_repo
        .load_engagement(user_id, None)
        .await?;
    for star in engagement.starred {
        let Some(target_key) = target_to_key(&idx, star.kind, star.target_id) else {
            continue;
        };
        let entity_key = format!("{}:{target_key}", star.kind.as_ref());
        let payload = MusicStarredPayload {
            kind: star.kind,
            target_key,
            starred_at: star.starred_at,
        };
        entries.push(SnapshotEntry {
            scope: SyncScope::MusicStarred,
            entity_key,
            updated_at: star.starred_at,
            payload: serde_json::to_value(payload).unwrap_or_default(),
        });
    }

    for rating in engagement.ratings {
        let Some(target_key) = target_to_key(&idx, rating.kind, rating.target_id) else {
            continue;
        };
        let entity_key = format!("{}:{target_key}", rating.kind.as_ref());
        let payload = MusicRatingPayload {
            kind: rating.kind,
            target_key,
            rating: rating.rating,
            updated_at: rating.updated_at,
        };
        entries.push(SnapshotEntry {
            scope: SyncScope::MusicRating,
            entity_key,
            updated_at: rating.updated_at,
            payload: serde_json::to_value(payload).unwrap_or_default(),
        });
    }

    for stat in engagement.play_stats {
        let Some(hash) = idx.track_to_hash.get(&stat.track_id) else {
            continue;
        };
        let payload = MusicPlayStatPayload {
            file_hash: hash.clone(),
            play_count: stat.play_count,
            last_played_at: stat.last_played_at,
        };
        entries.push(SnapshotEntry {
            scope: SyncScope::MusicPlayStat,
            entity_key: hash.clone(),
            updated_at: stat.last_played_at,
            payload: serde_json::to_value(payload).unwrap_or_default(),
        });
    }

    // 4. User-owned playlists
    let playlists = svc
        .music_collection_repo
        .query_playlists(PlaylistQuery::VisibleTo(user_id))
        .await?;
    for pl in playlists {
        if pl.owner_id != user_id {
            continue;
        }
        let key = normalize_sync_key_part(&pl.name);
        if key.is_empty() {
            continue;
        }
        let track_hashes: Vec<String> = pl
            .track_ids
            .iter()
            .filter_map(|id| idx.track_to_hash.get(id).cloned())
            .collect();
        let payload = MusicPlaylistPayload {
            name: pl.name,
            comment: pl.comment,
            is_public: pl.is_public,
            track_file_hashes: track_hashes,
        };
        entries.push(SnapshotEntry {
            scope: SyncScope::MusicPlaylist,
            entity_key: key,
            updated_at: pl.updated_at,
            payload: serde_json::to_value(payload).unwrap_or_default(),
        });
    }

    Ok(entries)
}

pub async fn apply_music_record(
    svc: &SyncService,
    user_id: UserId,
    record: &SyncRecord,
) -> DomainResult<ApplyOutcome> {
    let idx = load_music_index(svc).await?;
    match record.scope {
        SyncScope::MusicBookmark => {
            let Some(&(track_id, _)) = idx.hash_to_track.get(&record.entity_key) else {
                return Ok(if record.deleted {
                    ApplyOutcome::Applied
                } else {
                    ApplyOutcome::Deferred
                });
            };
            if record.deleted {
                svc.music_collection_repo
                    .purge(CollectionPurgeScope::Bookmark { user_id, track_id })
                    .await?;
                return Ok(ApplyOutcome::Applied);
            }
            let Ok(p) = serde_json::from_value::<MusicBookmarkPayload>(record.payload.clone())
            else {
                return Ok(ApplyOutcome::Applied);
            };
            let bm = AudioBookmark {
                user_id,
                track_id,
                position_ms: p.position_ms,
                comment: p.comment,
                created_at: p.created_at,
                updated_at: record.updated_at,
            };
            svc.music_collection_repo
                .save(CollectionMutation::Bookmark(&bm))
                .await?;
            Ok(ApplyOutcome::Applied)
        }
        SyncScope::MusicQueue => {
            if record.deleted {
                return Ok(ApplyOutcome::Applied);
            }
            let Ok(p) = serde_json::from_value::<MusicQueuePayload>(record.payload.clone()) else {
                return Ok(ApplyOutcome::Applied);
            };
            let track_ids: Vec<TrackId> = p
                .track_file_hashes
                .iter()
                .filter_map(|h| idx.hash_to_track.get(h).map(|(tid, _)| *tid))
                .collect();
            let current_track_id = p
                .current_file_hash
                .as_deref()
                .and_then(|h| idx.hash_to_track.get(h).map(|(tid, _)| *tid));
            if track_ids.is_empty() && !p.track_file_hashes.is_empty() {
                return Ok(ApplyOutcome::Deferred);
            }
            let all_resolved = track_ids.len() == p.track_file_hashes.len();
            let queue = PlayQueue {
                user_id,
                track_ids,
                current_track_id,
                position_ms: p.position_ms,
                changed_by: p.changed_by,
                updated_at: record.updated_at,
            };
            svc.music_collection_repo
                .save(CollectionMutation::PlayQueue(&queue))
                .await?;
            Ok(if all_resolved {
                ApplyOutcome::Applied
            } else {
                ApplyOutcome::Deferred
            })
        }
        SyncScope::MusicStarred => {
            let Some((kind_str, target_key)) = record.entity_key.split_once(':') else {
                return Ok(ApplyOutcome::Applied);
            };
            let Ok(kind) = kind_str.parse::<StarTargetKind>() else {
                return Ok(ApplyOutcome::Applied);
            };
            let Some(target_id) = key_to_target(&idx, kind, target_key) else {
                return Ok(if record.deleted {
                    ApplyOutcome::Applied
                } else {
                    ApplyOutcome::Deferred
                });
            };
            let starred_at = if record.deleted {
                None
            } else {
                Some(
                    serde_json::from_value::<MusicStarredPayload>(record.payload.clone())
                        .map(|p| p.starred_at)
                        .unwrap_or(record.updated_at),
                )
            };
            svc.music_collection_repo
                .save(CollectionMutation::Star {
                    user_id,
                    kind,
                    target_id,
                    starred_at,
                })
                .await?;
            Ok(ApplyOutcome::Applied)
        }
        SyncScope::MusicRating => {
            let Some((kind_str, target_key)) = record.entity_key.split_once(':') else {
                return Ok(ApplyOutcome::Applied);
            };
            let Ok(kind) = kind_str.parse::<StarTargetKind>() else {
                return Ok(ApplyOutcome::Applied);
            };
            let Some(target_id) = key_to_target(&idx, kind, target_key) else {
                return Ok(if record.deleted {
                    ApplyOutcome::Applied
                } else {
                    ApplyOutcome::Deferred
                });
            };
            let rating = if record.deleted {
                None
            } else {
                serde_json::from_value::<MusicRatingPayload>(record.payload.clone())
                    .ok()
                    .map(|p| p.rating.clamp(1, 5))
            };
            svc.music_collection_repo
                .save(CollectionMutation::Rating {
                    user_id,
                    kind,
                    target_id,
                    rating,
                })
                .await?;
            Ok(ApplyOutcome::Applied)
        }
        SyncScope::MusicPlayStat => {
            if record.deleted {
                return Ok(ApplyOutcome::Applied);
            }
            let Ok(p) = serde_json::from_value::<MusicPlayStatPayload>(record.payload.clone())
            else {
                return Ok(ApplyOutcome::Applied);
            };
            let Some(&(track_id, album_id)) = idx.hash_to_track.get(&p.file_hash) else {
                return Ok(ApplyOutcome::Deferred);
            };
            let current = svc
                .music_collection_repo
                .load_engagement(user_id, None)
                .await?
                .play_stats
                .into_iter()
                .find(|s| s.track_id == track_id);
            let merged_count = current
                .as_ref()
                .map(|c| c.play_count.max(p.play_count))
                .unwrap_or(p.play_count);
            let merged_played_at = current
                .as_ref()
                .map(|c| c.last_played_at.max(p.last_played_at))
                .unwrap_or(p.last_played_at);
            let stat = TrackPlayStat {
                user_id,
                track_id,
                album_id,
                play_count: merged_count,
                last_played_at: merged_played_at,
            };
            svc.music_collection_repo
                .save(CollectionMutation::PlayStat(&stat))
                .await?;
            Ok(ApplyOutcome::Applied)
        }
        SyncScope::MusicPlaylist => {
            let existing = svc
                .music_collection_repo
                .query_playlists(PlaylistQuery::VisibleTo(user_id))
                .await?
                .into_iter()
                .find(|pl| {
                    pl.owner_id == user_id && normalize_sync_key_part(&pl.name) == record.entity_key
                });
            if record.deleted {
                if let Some(pl) = existing {
                    svc.music_collection_repo
                        .purge(CollectionPurgeScope::Playlist(pl.id))
                        .await?;
                }
                return Ok(ApplyOutcome::Applied);
            }
            let Ok(p) = serde_json::from_value::<MusicPlaylistPayload>(record.payload.clone())
            else {
                return Ok(ApplyOutcome::Applied);
            };
            let track_ids: Vec<TrackId> = p
                .track_file_hashes
                .iter()
                .filter_map(|h| idx.hash_to_track.get(h).map(|(tid, _)| *tid))
                .collect();
            let all_resolved = track_ids.len() == p.track_file_hashes.len();
            let owner_username = existing
                .as_ref()
                .map(|e| e.owner_username.clone())
                .unwrap_or_else(|| "user".to_string());
            let owner_username = if existing.is_some() {
                owner_username
            } else {
                svc.users
                    .find(UserLookup::Id(user_id))
                    .await?
                    .map(|u| u.username)
                    .unwrap_or(owner_username)
            };
            let pl = Playlist {
                id: existing
                    .as_ref()
                    .map(|e| e.id)
                    .unwrap_or_else(PlaylistId::new),
                owner_id: user_id,
                owner_username,
                name: p.name,
                comment: p.comment,
                is_public: p.is_public,
                track_ids,
                created_at: existing
                    .as_ref()
                    .map(|e| e.created_at)
                    .unwrap_or(record.updated_at),
                updated_at: record.updated_at,
            };
            svc.music_collection_repo
                .save(CollectionMutation::Playlist(&pl))
                .await?;
            Ok(if all_resolved {
                ApplyOutcome::Applied
            } else {
                ApplyOutcome::Deferred
            })
        }
        _ => Ok(ApplyOutcome::Applied),
    }
}
