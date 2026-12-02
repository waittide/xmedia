use std::collections::HashMap;

use jiff::Timestamp;
use xmedia_book::domain::book::{BookId, BookQuery};
use xmedia_book::domain::reading::{Bookmark, BookmarkId, ReadingProgress, Shelf, ShelfId};
use xmedia_book::domain::repository::{ProgressScope, ReadingDeleteScope, ReadingMutation};
use xmedia_core::domain::error::DomainResult;
use xmedia_core::domain::sync::{SyncRecord, SyncScope, normalize_sync_key_part};
use xmedia_core::domain::user::UserId;

use super::payloads::{
    BookBookmarkPayload, BookFavoritePayload, BookProgressPayload, BookShelfPayload,
    book_bookmark_sync_key,
};
use super::{ApplyOutcome, SnapshotEntry, SyncService};

struct BookHashIndex {
    id_to_hash: HashMap<BookId, String>,
    hash_to_id: HashMap<String, BookId>,
}

async fn load_book_index(svc: &SyncService) -> DomainResult<BookHashIndex> {
    let mut id_to_hash = HashMap::new();
    let mut hash_to_id = HashMap::new();
    let query = BookQuery {
        page: 1,
        page_size: u32::MAX / 2,
        ..BookQuery::default()
    };
    let page = svc.book_repo.search(&query).await?;
    for book in page.items {
        if book.file_hash.trim().is_empty() {
            continue;
        }
        id_to_hash.insert(book.id, book.file_hash.clone());
        hash_to_id.entry(book.file_hash).or_insert(book.id);
    }
    Ok(BookHashIndex {
        id_to_hash,
        hash_to_id,
    })
}

pub async fn collect_book_entries(
    svc: &SyncService,
    user_id: UserId,
) -> DomainResult<Vec<SnapshotEntry>> {
    let idx = load_book_index(svc).await?;
    let mut entries = Vec::new();
    let now = Timestamp::now();

    // 1. Reading progress
    let progresses = svc
        .book_reading_repo
        .query_progress(user_id, ProgressScope::Recent(u32::MAX))
        .await?;
    for prog in progresses {
        let Some(hash) = idx.id_to_hash.get(&prog.book_id) else {
            continue;
        };
        let payload = BookProgressPayload {
            file_hash: hash.clone(),
            location: prog.location,
            last_read_at: prog.last_read_at,
        };
        entries.push(SnapshotEntry {
            scope: SyncScope::BookProgress,
            entity_key: hash.clone(),
            updated_at: prog.last_read_at,
            payload: serde_json::to_value(payload).unwrap_or_default(),
        });
    }

    // 2. Bookmarks
    let bookmarks = svc.book_reading_repo.list_bookmarks(user_id, None).await?;
    for bm in bookmarks {
        let Some(hash) = idx.id_to_hash.get(&bm.book_id) else {
            continue;
        };
        let key = book_bookmark_sync_key(hash, &bm.location.locator);
        let payload = BookBookmarkPayload {
            file_hash: hash.clone(),
            title: bm.title,
            note: bm.note,
            location: bm.location,
            created_at: bm.created_at,
        };
        entries.push(SnapshotEntry {
            scope: SyncScope::BookBookmark,
            entity_key: key,
            updated_at: bm.created_at,
            payload: serde_json::to_value(payload).unwrap_or_default(),
        });
    }

    // 3. Favorites
    let fav_ids = svc
        .book_reading_repo
        .list_favorite_book_ids(user_id)
        .await?;
    for book_id in fav_ids {
        let Some(hash) = idx.id_to_hash.get(&book_id) else {
            continue;
        };
        let payload = BookFavoritePayload {
            file_hash: hash.clone(),
        };
        entries.push(SnapshotEntry {
            scope: SyncScope::BookFavorite,
            entity_key: hash.clone(),
            updated_at: now,
            payload: serde_json::to_value(payload).unwrap_or_default(),
        });
    }

    // 4. Shelves
    let shelves = svc.book_reading_repo.query_shelves(user_id, None).await?;
    for shelf in shelves {
        let key = normalize_sync_key_part(&shelf.name);
        if key.is_empty() {
            continue;
        }
        let mut hashes: Vec<String> = shelf
            .book_ids
            .iter()
            .filter_map(|id| idx.id_to_hash.get(id).cloned())
            .collect();
        hashes.sort();
        hashes.dedup();
        let payload = BookShelfPayload {
            name: shelf.name,
            is_favorite: shelf.is_favorite,
            book_file_hashes: hashes,
        };
        entries.push(SnapshotEntry {
            scope: SyncScope::BookShelf,
            entity_key: key,
            updated_at: shelf.updated_at,
            payload: serde_json::to_value(payload).unwrap_or_default(),
        });
    }

    Ok(entries)
}

pub async fn apply_book_record(
    svc: &SyncService,
    user_id: UserId,
    record: &SyncRecord,
) -> DomainResult<ApplyOutcome> {
    let idx = load_book_index(svc).await?;
    match record.scope {
        SyncScope::BookProgress => {
            if record.deleted {
                return Ok(ApplyOutcome::Applied);
            }
            let Ok(p) = serde_json::from_value::<BookProgressPayload>(record.payload.clone())
            else {
                return Ok(ApplyOutcome::Applied);
            };
            let Some(&book_id) = idx.hash_to_id.get(&p.file_hash) else {
                return Ok(ApplyOutcome::Deferred);
            };
            let prog = ReadingProgress {
                user_id,
                book_id,
                location: p.location,
                last_read_at: record.updated_at,
            };
            svc.book_reading_repo
                .save(ReadingMutation::Progress(&prog))
                .await?;
            Ok(ApplyOutcome::Applied)
        }
        SyncScope::BookBookmark => {
            let file_hash = record
                .entity_key
                .split(':')
                .next()
                .unwrap_or_default()
                .to_string();
            let Some(&book_id) = idx.hash_to_id.get(&file_hash) else {
                return Ok(if record.deleted {
                    ApplyOutcome::Applied
                } else {
                    ApplyOutcome::Deferred
                });
            };
            let existing = svc
                .book_reading_repo
                .list_bookmarks(user_id, Some(book_id))
                .await?
                .into_iter()
                .find(|bm| {
                    book_bookmark_sync_key(&file_hash, &bm.location.locator) == record.entity_key
                });

            if record.deleted {
                if let Some(bm) = existing {
                    svc.book_reading_repo
                        .delete_scope(ReadingDeleteScope::Bookmark {
                            user_id,
                            bookmark_id: bm.id,
                        })
                        .await?;
                }
                return Ok(ApplyOutcome::Applied);
            }
            let Ok(p) = serde_json::from_value::<BookBookmarkPayload>(record.payload.clone())
            else {
                return Ok(ApplyOutcome::Applied);
            };
            let bm = Bookmark {
                id: existing.map(|e| e.id).unwrap_or_else(BookmarkId::new),
                user_id,
                book_id,
                title: p.title,
                note: p.note,
                location: p.location,
                created_at: p.created_at,
            };
            svc.book_reading_repo
                .save(ReadingMutation::Bookmark(&bm))
                .await?;
            Ok(ApplyOutcome::Applied)
        }
        SyncScope::BookFavorite => {
            let Some(&book_id) = idx.hash_to_id.get(&record.entity_key) else {
                return Ok(if record.deleted {
                    ApplyOutcome::Applied
                } else {
                    ApplyOutcome::Deferred
                });
            };
            svc.book_reading_repo
                .save(ReadingMutation::Favorite {
                    user_id,
                    book_id,
                    favorite: !record.deleted,
                })
                .await?;
            Ok(ApplyOutcome::Applied)
        }
        SyncScope::BookShelf => {
            let existing = svc
                .book_reading_repo
                .query_shelves(user_id, None)
                .await?
                .into_iter()
                .find(|s| normalize_sync_key_part(&s.name) == record.entity_key);
            if record.deleted {
                if let Some(shelf) = existing {
                    svc.book_reading_repo
                        .delete_scope(ReadingDeleteScope::Shelf {
                            user_id,
                            shelf_id: shelf.id,
                        })
                        .await?;
                }
                return Ok(ApplyOutcome::Applied);
            }
            let Ok(p) = serde_json::from_value::<BookShelfPayload>(record.payload.clone()) else {
                return Ok(ApplyOutcome::Applied);
            };
            let book_ids: Vec<BookId> = p
                .book_file_hashes
                .iter()
                .filter_map(|h| idx.hash_to_id.get(h).copied())
                .collect();
            let all_resolved = book_ids.len() == p.book_file_hashes.len();
            let shelf = Shelf {
                id: existing.as_ref().map(|s| s.id).unwrap_or_else(ShelfId::new),
                user_id,
                name: p.name,
                is_favorite: p.is_favorite,
                book_ids,
                created_at: existing
                    .as_ref()
                    .map(|s| s.created_at)
                    .unwrap_or(record.updated_at),
                updated_at: record.updated_at,
            };
            svc.book_reading_repo
                .save(ReadingMutation::Shelf(&shelf))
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
