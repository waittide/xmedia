use std::collections::HashMap;

use xmedia_core::domain::error::DomainResult;
use xmedia_core::domain::sync::{SyncRecord, SyncScope, normalize_sync_key_part};
use xmedia_core::domain::user::UserId;
use xmedia_video::domain::id::{ShowId, VideoId, VideoShelfId};
use xmedia_video::domain::repository::{
    ProgressScope, ShowScope, VideoScope, VideoShelfScope, VideoWatchMutation, VideoWatchPurge,
};
use xmedia_video::domain::video::{ShowQueryFilter, VideoQueryFilter};
use xmedia_video::domain::watch::{VideoFavoriteKind, VideoShelf, WatchProgress};

use super::payloads::{VideoFavoritePayload, VideoProgressPayload, VideoShelfPayload};
use super::{ApplyOutcome, SnapshotEntry, SyncService};

struct VideoIndex {
    video_to_hash: HashMap<VideoId, String>,
    hash_to_video: HashMap<String, VideoId>,
    show_to_key: HashMap<ShowId, String>,
    key_to_show: HashMap<String, ShowId>,
}

async fn load_video_index(svc: &SyncService) -> DomainResult<VideoIndex> {
    let videos = svc
        .video_catalog_repo
        .query_videos(VideoScope::Filter(&VideoQueryFilter::default()))
        .await?;
    let shows = svc
        .video_catalog_repo
        .query_shows(ShowScope::Filter(&ShowQueryFilter::default()))
        .await?;

    let mut video_to_hash = HashMap::new();
    let mut hash_to_video = HashMap::new();
    for v in videos {
        if v.file_hash.trim().is_empty() {
            continue;
        }
        video_to_hash.insert(v.id, v.file_hash.clone());
        hash_to_video.entry(v.file_hash).or_insert(v.id);
    }

    let mut show_to_key = HashMap::new();
    let mut key_to_show = HashMap::new();
    for s in shows {
        let key = normalize_sync_key_part(&s.show_key);
        if key.is_empty() {
            continue;
        }
        show_to_key.insert(s.id, key.clone());
        key_to_show.entry(key).or_insert(s.id);
    }

    Ok(VideoIndex {
        video_to_hash,
        hash_to_video,
        show_to_key,
        key_to_show,
    })
}

pub async fn collect_video_entries(
    svc: &SyncService,
    user_id: UserId,
) -> DomainResult<Vec<SnapshotEntry>> {
    let idx = load_video_index(svc).await?;
    let mut entries = Vec::new();

    // 1. Watch progresses
    let progresses = svc
        .video_watch_repo
        .query_progress(ProgressScope::User(user_id))
        .await?;
    for prog in progresses {
        let Some(hash) = idx.video_to_hash.get(&prog.video_id) else {
            continue;
        };
        let payload = VideoProgressPayload {
            file_hash: hash.clone(),
            position_secs: prog.position_secs,
            duration_secs: prog.duration_secs,
            completed: prog.completed,
            selected_audio_stream: prog.selected_audio_stream,
            selected_subtitle: prog.selected_subtitle,
            updated_at: prog.updated_at,
        };
        entries.push(SnapshotEntry {
            scope: SyncScope::VideoProgress,
            entity_key: hash.clone(),
            updated_at: prog.updated_at,
            payload: serde_json::to_value(payload).unwrap_or_default(),
        });
    }

    // 2. Favorites (videos + shows)
    let favs = svc.video_watch_repo.list_favorites(user_id, None).await?;
    for fav in favs {
        let target_key = match fav.kind {
            VideoFavoriteKind::Video => idx.video_to_hash.get(&VideoId(fav.target_id)).cloned(),
            VideoFavoriteKind::Show => idx.show_to_key.get(&ShowId(fav.target_id)).cloned(),
        };
        let Some(target_key) = target_key else {
            continue;
        };
        let entity_key = format!("{}:{target_key}", fav.kind.as_ref());
        let payload = VideoFavoritePayload {
            kind: fav.kind,
            target_key,
        };
        entries.push(SnapshotEntry {
            scope: SyncScope::VideoFavorite,
            entity_key,
            updated_at: fav.created_at,
            payload: serde_json::to_value(payload).unwrap_or_default(),
        });
    }

    // 3. Video shelves
    let shelves = svc
        .video_watch_repo
        .query_shelves(VideoShelfScope::User(user_id))
        .await?;
    for shelf in shelves {
        let key = normalize_sync_key_part(&shelf.name);
        if key.is_empty() {
            continue;
        }
        let mut hashes: Vec<String> = shelf
            .video_ids
            .iter()
            .filter_map(|id| idx.video_to_hash.get(id).cloned())
            .collect();
        hashes.sort();
        hashes.dedup();
        let payload = VideoShelfPayload {
            name: shelf.name,
            description: shelf.description,
            video_file_hashes: hashes,
        };
        entries.push(SnapshotEntry {
            scope: SyncScope::VideoShelf,
            entity_key: key,
            updated_at: shelf.updated_at,
            payload: serde_json::to_value(payload).unwrap_or_default(),
        });
    }

    Ok(entries)
}

pub async fn apply_video_record(
    svc: &SyncService,
    user_id: UserId,
    record: &SyncRecord,
) -> DomainResult<ApplyOutcome> {
    let idx = load_video_index(svc).await?;
    match record.scope {
        SyncScope::VideoProgress => {
            if record.deleted {
                return Ok(ApplyOutcome::Applied);
            }
            let Ok(p) = serde_json::from_value::<VideoProgressPayload>(record.payload.clone())
            else {
                return Ok(ApplyOutcome::Applied);
            };
            let Some(&video_id) = idx.hash_to_video.get(&p.file_hash) else {
                return Ok(ApplyOutcome::Deferred);
            };
            let prog = WatchProgress {
                user_id,
                video_id,
                position_secs: p.position_secs,
                duration_secs: p.duration_secs,
                completed: p.completed,
                selected_audio_stream: p.selected_audio_stream,
                selected_subtitle: p.selected_subtitle,
                updated_at: record.updated_at,
            };
            svc.video_watch_repo
                .save(VideoWatchMutation::Progress(&prog))
                .await?;
            Ok(ApplyOutcome::Applied)
        }
        SyncScope::VideoFavorite => {
            let Some((kind_str, target_key)) = record.entity_key.split_once(':') else {
                return Ok(ApplyOutcome::Applied);
            };
            let Ok(kind) = kind_str.parse::<VideoFavoriteKind>() else {
                return Ok(ApplyOutcome::Applied);
            };
            let target_id = match kind {
                VideoFavoriteKind::Video => idx.hash_to_video.get(target_key).map(|id| id.0),
                VideoFavoriteKind::Show => idx.key_to_show.get(target_key).map(|id| id.0),
            };
            let Some(target_id) = target_id else {
                return Ok(if record.deleted {
                    ApplyOutcome::Applied
                } else {
                    ApplyOutcome::Deferred
                });
            };
            if record.deleted {
                svc.video_watch_repo
                    .save(VideoWatchMutation::UnsetFavorite {
                        user_id,
                        kind,
                        target_id,
                    })
                    .await?;
            } else {
                svc.video_watch_repo
                    .save(VideoWatchMutation::SetFavorite {
                        user_id,
                        kind,
                        target_id,
                    })
                    .await?;
            }
            Ok(ApplyOutcome::Applied)
        }
        SyncScope::VideoShelf => {
            let existing = svc
                .video_watch_repo
                .query_shelves(VideoShelfScope::User(user_id))
                .await?
                .into_iter()
                .find(|s| normalize_sync_key_part(&s.name) == record.entity_key);
            if record.deleted {
                if let Some(shelf) = existing {
                    svc.video_watch_repo
                        .purge(VideoWatchPurge::Shelf(shelf.id))
                        .await?;
                }
                return Ok(ApplyOutcome::Applied);
            }
            let Ok(p) = serde_json::from_value::<VideoShelfPayload>(record.payload.clone()) else {
                return Ok(ApplyOutcome::Applied);
            };
            let video_ids: Vec<VideoId> = p
                .video_file_hashes
                .iter()
                .filter_map(|h| idx.hash_to_video.get(h).copied())
                .collect();
            let all_resolved = video_ids.len() == p.video_file_hashes.len();
            let shelf = VideoShelf {
                id: existing
                    .as_ref()
                    .map(|s| s.id)
                    .unwrap_or_else(VideoShelfId::new),
                user_id,
                name: p.name,
                description: p.description,
                video_ids,
                created_at: existing
                    .as_ref()
                    .map(|s| s.created_at)
                    .unwrap_or(record.updated_at),
                updated_at: record.updated_at,
            };
            svc.video_watch_repo
                .save(VideoWatchMutation::Shelf(&shelf))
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
