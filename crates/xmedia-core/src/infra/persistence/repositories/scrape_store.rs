use std::sync::Arc;

use async_trait::async_trait;
use toasty::Db;
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::domain::error::{DomainError, DomainResult};
use crate::domain::library::{LibraryId, MediaKind};
use crate::domain::scrape_state::{
    MediaScrapeState, ScrapeReviewRecord, ScrapeStoreRepository, media_scrape_entity_key,
};

use super::super::models::{MediaScrapeStateModel, ScrapeReviewItemModel};

fn db_err(action: &str, err: impl std::fmt::Display) -> DomainError {
    DomainError::Persistence(format!("{action} failed: {err}"))
}

#[derive(Clone)]
pub struct ToastyScrapeStoreRepository {
    db: Db,
    take_lock: Arc<Mutex<()>>,
}

impl ToastyScrapeStoreRepository {
    pub fn new(db: Db) -> Self {
        Self {
            db,
            take_lock: Arc::new(Mutex::new(())),
        }
    }

    fn review_from_model(m: ScrapeReviewItemModel) -> DomainResult<ScrapeReviewRecord> {
        Ok(ScrapeReviewRecord {
            id: m.id,
            media_kind: MediaKind::parse(&m.media_kind)?,
            entity_kind: m.entity_kind,
            entity_id: m.entity_id,
            library_id: LibraryId(m.library_id),
            library_name: m.library_name,
            current_title: m.current_title,
            current_subtitle: m.current_subtitle,
            payload_json: m.payload_json,
            confidence_score: m.confidence_score as i32,
            confidence_tier: m.confidence_tier,
            write_sidecar_default: m.write_sidecar_default,
            created_at: m.created_at,
        })
    }

    fn state_from_model(m: MediaScrapeStateModel) -> DomainResult<MediaScrapeState> {
        Ok(MediaScrapeState {
            entity_key: m.entity_key,
            media_kind: MediaKind::parse(&m.media_kind)?,
            entity_kind: m.entity_kind,
            entity_id: m.entity_id,
            library_id: LibraryId(m.library_id),
            external_ids: m.external_ids.0,
            locked_fields: m.locked_fields.0,
            last_scraped_at: m.last_scraped_at,
            updated_at: m.updated_at,
        })
    }
}

#[async_trait]
impl ScrapeStoreRepository for ToastyScrapeStoreRepository {
    async fn list_reviews(&self, limit: usize) -> DomainResult<Vec<ScrapeReviewRecord>> {
        let mut db = self.db.clone();
        let rows = ScrapeReviewItemModel::all()
            .exec(&mut db)
            .await
            .map_err(|e| db_err("list scrape review items", e))?;
        let mut out = Vec::with_capacity(rows.len());
        for m in rows {
            out.push(Self::review_from_model(m)?);
        }
        out.sort_by_key(|a| std::cmp::Reverse(a.created_at));
        if limit > 0 && out.len() > limit {
            out.truncate(limit);
        }
        Ok(out)
    }

    async fn count_reviews(&self) -> DomainResult<usize> {
        let mut db = self.db.clone();
        let rows = ScrapeReviewItemModel::all()
            .exec(&mut db)
            .await
            .map_err(|e| db_err("count scrape review items", e))?;
        Ok(rows.len())
    }

    async fn find_review(&self, id: Uuid) -> DomainResult<Option<ScrapeReviewRecord>> {
        let mut db = self.db.clone();
        let opt = ScrapeReviewItemModel::filter_by_id(id)
            .first()
            .exec(&mut db)
            .await
            .map_err(|e| db_err("find scrape review item", e))?;
        opt.map(Self::review_from_model).transpose()
    }

    async fn take_review(&self, id: Uuid) -> DomainResult<Option<ScrapeReviewRecord>> {
        let _guard = self.take_lock.lock().await;
        let mut db = self.db.clone();
        let Some(model) = ScrapeReviewItemModel::filter_by_id(id)
            .first()
            .exec(&mut db)
            .await
            .map_err(|e| db_err("take scrape review item", e))?
        else {
            return Ok(None);
        };
        ScrapeReviewItemModel::filter_by_id(id)
            .delete()
            .exec(&mut db)
            .await
            .map_err(|e| db_err("delete taken scrape review item", e))?;
        Ok(Some(Self::review_from_model(model)?))
    }

    async fn upsert_review(&self, item: &ScrapeReviewRecord) -> DomainResult<()> {
        let mut db = self.db.clone();
        let entity_key = media_scrape_entity_key(&item.entity_kind, item.entity_id);
        let existing = ScrapeReviewItemModel::filter_by_entity_key(entity_key.clone())
            .exec(&mut db)
            .await
            .map_err(|e| db_err("lookup existing scrape review by entity", e))?;
        for old in existing {
            ScrapeReviewItemModel::filter_by_id(old.id)
                .delete()
                .exec(&mut db)
                .await
                .map_err(|e| db_err("delete superseded scrape review", e))?;
        }
        let mut create = ScrapeReviewItemModel::create()
            .id(item.id)
            .media_kind(item.media_kind.as_str().to_string())
            .entity_key(entity_key)
            .entity_kind(item.entity_kind.clone())
            .entity_id(item.entity_id)
            .library_id(item.library_id.0)
            .library_name(item.library_name.clone())
            .current_title(item.current_title.clone())
            .payload_json(item.payload_json.clone())
            .confidence_score(i64::from(item.confidence_score))
            .confidence_tier(item.confidence_tier.clone())
            .write_sidecar_default(item.write_sidecar_default)
            .created_at(item.created_at);
        if let Some(ref sub) = item.current_subtitle {
            create = create.current_subtitle(sub.clone());
        }
        create
            .exec(&mut db)
            .await
            .map_err(|e| db_err("insert scrape review item", e))?;
        Ok(())
    }

    async fn delete_review(&self, id: Uuid) -> DomainResult<bool> {
        let mut db = self.db.clone();
        let existed = ScrapeReviewItemModel::filter_by_id(id)
            .first()
            .exec(&mut db)
            .await
            .map_err(|e| db_err("check scrape review item", e))?
            .is_some();
        if existed {
            ScrapeReviewItemModel::filter_by_id(id)
                .delete()
                .exec(&mut db)
                .await
                .map_err(|e| db_err("delete scrape review item", e))?;
        }
        Ok(existed)
    }

    async fn delete_reviews_by_entity(
        &self,
        entity_kind: &str,
        entity_id: Uuid,
    ) -> DomainResult<usize> {
        let mut db = self.db.clone();
        let key = media_scrape_entity_key(entity_kind, entity_id);
        let rows = ScrapeReviewItemModel::filter_by_entity_key(key)
            .exec(&mut db)
            .await
            .map_err(|e| db_err("list scrape reviews by entity", e))?;
        let count = rows.len();
        for r in rows {
            ScrapeReviewItemModel::filter_by_id(r.id)
                .delete()
                .exec(&mut db)
                .await
                .map_err(|e| db_err("delete scrape review by entity", e))?;
        }
        Ok(count)
    }

    async fn delete_reviews_by_library(&self, library_id: LibraryId) -> DomainResult<usize> {
        let mut db = self.db.clone();
        let rows = ScrapeReviewItemModel::filter_by_library_id(library_id.0)
            .exec(&mut db)
            .await
            .map_err(|e| db_err("list scrape reviews by library", e))?;
        let count = rows.len();
        for r in rows {
            ScrapeReviewItemModel::filter_by_id(r.id)
                .delete()
                .exec(&mut db)
                .await
                .map_err(|e| db_err("delete scrape review by library", e))?;
        }
        Ok(count)
    }

    async fn get_state(
        &self,
        entity_kind: &str,
        entity_id: Uuid,
    ) -> DomainResult<Option<MediaScrapeState>> {
        let mut db = self.db.clone();
        let key = media_scrape_entity_key(entity_kind, entity_id);
        let opt = MediaScrapeStateModel::filter_by_entity_key(key)
            .first()
            .exec(&mut db)
            .await
            .map_err(|e| db_err("get media scrape state", e))?;
        opt.map(Self::state_from_model).transpose()
    }

    async fn upsert_state(&self, state: &MediaScrapeState) -> DomainResult<()> {
        let mut db = self.db.clone();
        let existing = MediaScrapeStateModel::filter_by_entity_key(state.entity_key.clone())
            .first()
            .exec(&mut db)
            .await
            .map_err(|e| db_err("check existing media scrape state", e))?;
        if existing.is_some() {
            let mut upd = MediaScrapeStateModel::filter_by_entity_key(state.entity_key.clone())
                .update()
                .external_ids(toasty::Json(state.external_ids.clone()))
                .locked_fields(toasty::Json(state.locked_fields.clone()))
                .updated_at(state.updated_at);
            if let Some(ts) = state.last_scraped_at {
                upd = upd.last_scraped_at(ts);
            }
            upd.exec(&mut db)
                .await
                .map_err(|e| db_err("update media scrape state", e))?;
        } else {
            let mut create = MediaScrapeStateModel::create()
                .entity_key(state.entity_key.clone())
                .media_kind(state.media_kind.as_str().to_string())
                .entity_kind(state.entity_kind.clone())
                .entity_id(state.entity_id)
                .library_id(state.library_id.0)
                .external_ids(toasty::Json(state.external_ids.clone()))
                .locked_fields(toasty::Json(state.locked_fields.clone()))
                .updated_at(state.updated_at);
            if let Some(ts) = state.last_scraped_at {
                create = create.last_scraped_at(ts);
            }
            create
                .exec(&mut db)
                .await
                .map_err(|e| db_err("insert media scrape state", e))?;
        }
        Ok(())
    }

    async fn delete_state(&self, entity_kind: &str, entity_id: Uuid) -> DomainResult<()> {
        let mut db = self.db.clone();
        let key = media_scrape_entity_key(entity_kind, entity_id);
        MediaScrapeStateModel::filter_by_entity_key(key)
            .delete()
            .exec(&mut db)
            .await
            .map_err(|e| db_err("delete media scrape state", e))?;
        Ok(())
    }

    async fn delete_states_by_library(&self, library_id: LibraryId) -> DomainResult<usize> {
        let mut db = self.db.clone();
        let rows = MediaScrapeStateModel::filter_by_library_id(library_id.0)
            .exec(&mut db)
            .await
            .map_err(|e| db_err("list media scrape states by library", e))?;
        let count = rows.len();
        for r in rows {
            MediaScrapeStateModel::filter_by_entity_key(r.entity_key)
                .delete()
                .exec(&mut db)
                .await
                .map_err(|e| db_err("delete media scrape state by library", e))?;
        }
        Ok(count)
    }
}
