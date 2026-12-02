use std::collections::HashMap;

use xmedia_comic::domain::id::{ChapterId, ComicBookmarkId, ComicShelfId, SeriesId};
use xmedia_comic::domain::reading::{ChapterProgress, ComicBookmark, ComicShelf, SeriesReaderPref};
use xmedia_comic::domain::repository::{
    ChapterQuery, ComicProgressScope, ComicReadingDeleteScope, ComicReadingMutation, SeriesQuery,
};
use xmedia_core::domain::error::DomainResult;
use xmedia_core::domain::sync::{SyncRecord, SyncScope, normalize_sync_key_part};
use xmedia_core::domain::user::UserId;

use super::payloads::{
    ComicBookmarkPayload, ComicFavoritePayload, ComicProgressPayload, ComicSeriesPrefPayload,
    ComicShelfPayload, comic_bookmark_sync_key,
};
use super::{ApplyOutcome, SnapshotEntry, SyncService};

struct ComicIndex {
    chapter_to_hash: HashMap<ChapterId, String>,
    hash_to_chapter: HashMap<String, (ChapterId, SeriesId)>,
    series_to_key: HashMap<SeriesId, String>,
    key_to_series: HashMap<String, SeriesId>,
}

async fn load_comic_index(svc: &SyncService) -> DomainResult<ComicIndex> {
    let series_list = svc.comic_series_repo.query(SeriesQuery::All).await?;
    let mut series_to_key = HashMap::new();
    let mut key_to_series = HashMap::new();
    let mut series_ids = Vec::with_capacity(series_list.len());
    for s in series_list {
        let key = normalize_sync_key_part(&s.title);
        if !key.is_empty() {
            series_to_key.insert(s.id, key.clone());
            key_to_series.entry(key).or_insert(s.id);
        }
        series_ids.push(s.id);
    }

    let mut chapter_to_hash = HashMap::new();
    let mut hash_to_chapter = HashMap::new();
    if !series_ids.is_empty() {
        let chapters = svc
            .comic_chapter_repo
            .query(ChapterQuery::SeriesIds(series_ids))
            .await?;
        for ch in chapters {
            if ch.file_hash.trim().is_empty() {
                continue;
            }
            chapter_to_hash.insert(ch.id, ch.file_hash.clone());
            hash_to_chapter
                .entry(ch.file_hash)
                .or_insert((ch.id, ch.series_id));
        }
    }

    Ok(ComicIndex {
        chapter_to_hash,
        hash_to_chapter,
        series_to_key,
        key_to_series,
    })
}

pub async fn collect_comic_entries(
    svc: &SyncService,
    user_id: UserId,
) -> DomainResult<Vec<SnapshotEntry>> {
    let idx = load_comic_index(svc).await?;
    let mut entries = Vec::new();

    // 1. Chapter reading progresses
    let progresses = svc
        .comic_reading_repo
        .query_progress(user_id, ComicProgressScope::All)
        .await?;
    for prog in progresses {
        let Some(hash) = idx.chapter_to_hash.get(&prog.chapter_id) else {
            continue;
        };
        let payload = ComicProgressPayload {
            file_hash: hash.clone(),
            current_page: prog.current_page,
            total_pages: prog.total_pages,
            is_completed: prog.is_completed,
            updated_at: prog.updated_at,
        };
        entries.push(SnapshotEntry {
            scope: SyncScope::ComicProgress,
            entity_key: hash.clone(),
            updated_at: prog.updated_at,
            payload: serde_json::to_value(payload).unwrap_or_default(),
        });
    }

    // 2. Bookmarks
    let bookmarks = svc.comic_reading_repo.list_bookmarks(user_id, None).await?;
    for bm in bookmarks {
        let Some(hash) = idx.chapter_to_hash.get(&bm.chapter_id) else {
            continue;
        };
        let key = comic_bookmark_sync_key(hash, bm.page_number);
        let payload = ComicBookmarkPayload {
            file_hash: hash.clone(),
            page_number: bm.page_number,
            title: bm.title,
            created_at: bm.created_at,
        };
        entries.push(SnapshotEntry {
            scope: SyncScope::ComicBookmark,
            entity_key: key,
            updated_at: bm.created_at,
            payload: serde_json::to_value(payload).unwrap_or_default(),
        });
    }

    // 3. Favorite series
    let favs = svc.comic_reading_repo.list_favorites(user_id).await?;
    for fav in favs {
        let Some(series_key) = idx.series_to_key.get(&fav.series_id) else {
            continue;
        };
        let payload = ComicFavoritePayload {
            series_title_key: series_key.clone(),
            created_at: fav.created_at,
        };
        entries.push(SnapshotEntry {
            scope: SyncScope::ComicFavorite,
            entity_key: series_key.clone(),
            updated_at: fav.created_at,
            payload: serde_json::to_value(payload).unwrap_or_default(),
        });
    }

    // 4. Series reader preferences
    for (&series_id, series_key) in &idx.series_to_key {
        if let Some(pref) = svc
            .comic_reading_repo
            .get_series_pref(user_id, series_id)
            .await?
        {
            let payload = ComicSeriesPrefPayload {
                series_title_key: series_key.clone(),
                reader_mode: pref.reader_mode,
                fit_mode: pref.fit_mode,
                offset_cover_page: pref.offset_cover_page,
                webtoon_width: pref.webtoon_width,
                updated_at: pref.updated_at,
            };
            entries.push(SnapshotEntry {
                scope: SyncScope::ComicSeriesPref,
                entity_key: series_key.clone(),
                updated_at: pref.updated_at,
                payload: serde_json::to_value(payload).unwrap_or_default(),
            });
        }
    }

    // 5. Shelves
    let shelves = svc
        .comic_reading_repo
        .query_shelves(Some(user_id), None)
        .await?;
    for shelf in shelves {
        let key = normalize_sync_key_part(&shelf.name);
        if key.is_empty() {
            continue;
        }
        let mut series_keys: Vec<String> = shelf
            .series_ids
            .iter()
            .filter_map(|id| idx.series_to_key.get(id).cloned())
            .collect();
        series_keys.sort();
        series_keys.dedup();
        let payload = ComicShelfPayload {
            name: shelf.name,
            description: shelf.description,
            series_title_keys: series_keys,
        };
        entries.push(SnapshotEntry {
            scope: SyncScope::ComicShelf,
            entity_key: key,
            updated_at: shelf.updated_at,
            payload: serde_json::to_value(payload).unwrap_or_default(),
        });
    }

    Ok(entries)
}

pub async fn apply_comic_record(
    svc: &SyncService,
    user_id: UserId,
    record: &SyncRecord,
) -> DomainResult<ApplyOutcome> {
    let idx = load_comic_index(svc).await?;
    match record.scope {
        SyncScope::ComicProgress => {
            if record.deleted {
                if let Some(&(chapter_id, _)) = idx.hash_to_chapter.get(&record.entity_key) {
                    svc.comic_reading_repo
                        .delete_scope(ComicReadingDeleteScope::ChapterProgress {
                            user_id,
                            chapter_id,
                        })
                        .await?;
                }
                return Ok(ApplyOutcome::Applied);
            }
            let Ok(p) = serde_json::from_value::<ComicProgressPayload>(record.payload.clone())
            else {
                return Ok(ApplyOutcome::Applied);
            };
            let Some(&(chapter_id, series_id)) = idx.hash_to_chapter.get(&p.file_hash) else {
                return Ok(ApplyOutcome::Deferred);
            };
            let prog = ChapterProgress {
                user_id,
                series_id,
                chapter_id,
                current_page: p.current_page,
                total_pages: p.total_pages.max(1),
                is_completed: p.is_completed,
                updated_at: record.updated_at,
            };
            svc.comic_reading_repo
                .save(ComicReadingMutation::Progress(&prog))
                .await?;
            Ok(ApplyOutcome::Applied)
        }
        SyncScope::ComicBookmark => {
            let mut parts = record.entity_key.rsplitn(2, ':');
            let page_str = parts.next().unwrap_or_default();
            let file_hash = parts.next().unwrap_or_default();
            let page_num = page_str.parse::<u32>().unwrap_or(1);
            let Some(&(chapter_id, series_id)) = idx.hash_to_chapter.get(file_hash) else {
                return Ok(if record.deleted {
                    ApplyOutcome::Applied
                } else {
                    ApplyOutcome::Deferred
                });
            };
            let existing = svc
                .comic_reading_repo
                .list_bookmarks(user_id, Some(chapter_id))
                .await?
                .into_iter()
                .find(|bm| bm.page_number == page_num);
            if record.deleted {
                if let Some(bm) = existing {
                    svc.comic_reading_repo
                        .delete_scope(ComicReadingDeleteScope::Bookmark {
                            user_id,
                            bookmark_id: bm.id,
                        })
                        .await?;
                }
                return Ok(ApplyOutcome::Applied);
            }
            let Ok(p) = serde_json::from_value::<ComicBookmarkPayload>(record.payload.clone())
            else {
                return Ok(ApplyOutcome::Applied);
            };
            let bm = ComicBookmark {
                id: existing.map(|e| e.id).unwrap_or_else(ComicBookmarkId::new),
                user_id,
                series_id,
                chapter_id,
                page_number: p.page_number.max(1),
                title: p.title,
                created_at: p.created_at,
            };
            svc.comic_reading_repo
                .save(ComicReadingMutation::Bookmark(&bm))
                .await?;
            Ok(ApplyOutcome::Applied)
        }
        SyncScope::ComicFavorite => {
            let Some(&series_id) = idx.key_to_series.get(&record.entity_key) else {
                return Ok(if record.deleted {
                    ApplyOutcome::Applied
                } else {
                    ApplyOutcome::Deferred
                });
            };
            svc.comic_reading_repo
                .save(ComicReadingMutation::Favorite {
                    user_id,
                    series_id,
                    favorite: !record.deleted,
                    now: record.updated_at,
                })
                .await?;
            Ok(ApplyOutcome::Applied)
        }
        SyncScope::ComicSeriesPref => {
            if record.deleted {
                return Ok(ApplyOutcome::Applied);
            }
            let Ok(p) = serde_json::from_value::<ComicSeriesPrefPayload>(record.payload.clone())
            else {
                return Ok(ApplyOutcome::Applied);
            };
            let Some(&series_id) = idx.key_to_series.get(&p.series_title_key) else {
                return Ok(ApplyOutcome::Deferred);
            };
            let pref = SeriesReaderPref {
                user_id,
                series_id,
                reader_mode: p.reader_mode,
                fit_mode: p.fit_mode,
                offset_cover_page: p.offset_cover_page,
                webtoon_width: p.webtoon_width,
                updated_at: record.updated_at,
            };
            svc.comic_reading_repo
                .save(ComicReadingMutation::SeriesPref(&pref))
                .await?;
            Ok(ApplyOutcome::Applied)
        }
        SyncScope::ComicShelf => {
            let existing = svc
                .comic_reading_repo
                .query_shelves(Some(user_id), None)
                .await?
                .into_iter()
                .find(|s| normalize_sync_key_part(&s.name) == record.entity_key);
            if record.deleted {
                if let Some(shelf) = existing {
                    svc.comic_reading_repo
                        .delete_scope(ComicReadingDeleteScope::Shelf(shelf.id))
                        .await?;
                }
                return Ok(ApplyOutcome::Applied);
            }
            let Ok(p) = serde_json::from_value::<ComicShelfPayload>(record.payload.clone()) else {
                return Ok(ApplyOutcome::Applied);
            };
            let series_ids: Vec<SeriesId> = p
                .series_title_keys
                .iter()
                .filter_map(|k| idx.key_to_series.get(k).copied())
                .collect();
            let all_resolved = series_ids.len() == p.series_title_keys.len();
            let shelf = ComicShelf {
                id: existing
                    .as_ref()
                    .map(|s| s.id)
                    .unwrap_or_else(ComicShelfId::new),
                user_id,
                name: p.name,
                description: p.description,
                series_ids,
                created_at: existing
                    .as_ref()
                    .map(|s| s.created_at)
                    .unwrap_or(record.updated_at),
                updated_at: record.updated_at,
            };
            svc.comic_reading_repo
                .save(ComicReadingMutation::Shelf(&shelf))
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
