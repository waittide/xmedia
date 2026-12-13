use std::sync::Arc;

use async_trait::async_trait;
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::domain::error::{DomainError, DomainResult};
use crate::domain::library::{LibraryId, MediaKind};
use crate::domain::scrape_state::{
    MediaScrapeState, ScrapeReviewRecord, ScrapeStoreRepository, ScraperPluginRecord,
    media_scrape_entity_key,
};

use super::super::sql::{
    Db, SqlBuilder, SqlValue, row_fields, val_bool, val_i64, val_json, val_opt_string,
    val_opt_timestamp, val_string, val_timestamp, val_uuid,
};

const REVIEW_COLS: &str = "id, media_kind, entity_key, entity_kind, entity_id, library_id, \
    library_name, current_title, current_subtitle, payload_json, confidence_score, \
    confidence_tier, write_sidecar_default, created_at";

const STATE_COLS: &str = "entity_key, media_kind, entity_kind, entity_id, library_id, \
    external_ids, locked_fields, last_scraped_at, updated_at";

const PLUGIN_COLS: &str = "id, script, version, source_repo, sha256, updated_at";

fn db_err(action: &str, err: impl std::fmt::Display) -> DomainError {
    DomainError::Persistence(format!("{action} failed: {err}"))
}

#[derive(Clone)]
pub struct SqlxScrapeStoreRepository {
    db: Db,
    take_lock: Arc<Mutex<()>>,
}

impl SqlxScrapeStoreRepository {
    pub fn new(db: Db) -> Self {
        Self {
            db,
            take_lock: Arc::new(Mutex::new(())),
        }
    }

    fn review_from_row(row: &SqlValue) -> DomainResult<ScrapeReviewRecord> {
        let f = row_fields(row)?;
        if f.len() < 14 {
            return Err(DomainError::Persistence(
                "short scrape_review_items row".into(),
            ));
        }
        Ok(ScrapeReviewRecord {
            id: val_uuid(&f[0])?,
            media_kind: MediaKind::parse(&val_string(&f[1])?)?,
            entity_kind: val_string(&f[3])?,
            entity_id: val_uuid(&f[4])?,
            library_id: LibraryId(val_uuid(&f[5])?),
            library_name: val_string(&f[6])?,
            current_title: val_string(&f[7])?,
            current_subtitle: val_opt_string(&f[8])?,
            payload_json: val_string(&f[9])?,
            confidence_score: val_i64(&f[10])? as i32,
            confidence_tier: val_string(&f[11])?,
            write_sidecar_default: val_bool(&f[12])?,
            created_at: val_timestamp(&f[13])?,
        })
    }

    fn state_from_row(row: &SqlValue) -> DomainResult<MediaScrapeState> {
        let f = row_fields(row)?;
        if f.len() < 9 {
            return Err(DomainError::Persistence(
                "short media_scrape_states row".into(),
            ));
        }
        Ok(MediaScrapeState {
            entity_key: val_string(&f[0])?,
            media_kind: MediaKind::parse(&val_string(&f[1])?)?,
            entity_kind: val_string(&f[2])?,
            entity_id: val_uuid(&f[3])?,
            library_id: LibraryId(val_uuid(&f[4])?),
            external_ids: val_json(&f[5])?,
            locked_fields: val_json(&f[6])?,
            last_scraped_at: val_opt_timestamp(&f[7])?,
            updated_at: val_timestamp(&f[8])?,
        })
    }

    fn plugin_from_row(row: &SqlValue) -> DomainResult<ScraperPluginRecord> {
        let f = row_fields(row)?;
        if f.len() < 6 {
            return Err(DomainError::Persistence("short scraper_plugins row".into()));
        }
        Ok(ScraperPluginRecord {
            id: val_string(&f[0])?,
            script: val_string(&f[1])?,
            version: val_string(&f[2])?,
            source_repo: val_opt_string(&f[3])?,
            sha256: val_string(&f[4])?,
            updated_at: val_timestamp(&f[5])?,
        })
    }
}

#[async_trait]
impl ScrapeStoreRepository for SqlxScrapeStoreRepository {
    async fn list_reviews(&self, limit: usize) -> DomainResult<Vec<ScrapeReviewRecord>> {
        let b = SqlBuilder::new(&self.db);
        let rows = b
            .exec_rows(
                format!("SELECT {REVIEW_COLS} FROM scrape_review_items"),
                &self.db,
            )
            .await
            .map_err(|e| db_err("list scrape review items", e))?;
        let mut out = Vec::with_capacity(rows.len());
        for row in &rows {
            out.push(Self::review_from_row(row)?);
        }
        out.sort_by_key(|a| std::cmp::Reverse(a.created_at));
        if limit > 0 && out.len() > limit {
            out.truncate(limit);
        }
        Ok(out)
    }

    async fn count_reviews(&self) -> DomainResult<usize> {
        let b = SqlBuilder::new(&self.db);
        let n = b
            .query_scalar_i64("SELECT COUNT(*) FROM scrape_review_items".into(), &self.db)
            .await
            .map_err(|e| db_err("count scrape review items", e))?;
        Ok(usize::try_from(n.max(0)).unwrap_or(0))
    }

    async fn find_review(&self, id: Uuid) -> DomainResult<Option<ScrapeReviewRecord>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_id = b.bind_uuid(id);
        let opt = b
            .exec_optional_row(
                format!("SELECT {REVIEW_COLS} FROM scrape_review_items WHERE id = {p_id} LIMIT 1"),
                &self.db,
            )
            .await
            .map_err(|e| db_err("find scrape review item", e))?;
        opt.as_ref().map(Self::review_from_row).transpose()
    }

    async fn take_review(&self, id: Uuid) -> DomainResult<Option<ScrapeReviewRecord>> {
        let _guard = self.take_lock.lock().await;
        let Some(record) = self.find_review(id).await? else {
            return Ok(None);
        };
        let mut b = SqlBuilder::new(&self.db);
        let p_id = b.bind_uuid(id);
        b.exec_stmt(
            format!("DELETE FROM scrape_review_items WHERE id = {p_id}"),
            &self.db,
        )
        .await
        .map_err(|e| db_err("delete taken scrape review item", e))?;
        Ok(Some(record))
    }

    async fn upsert_review(&self, item: &ScrapeReviewRecord) -> DomainResult<()> {
        let entity_key = media_scrape_entity_key(&item.entity_kind, item.entity_id);
        let mut del = SqlBuilder::new(&self.db);
        let p_ek = del.bind_str(&entity_key);
        del.exec_stmt(
            format!("DELETE FROM scrape_review_items WHERE entity_key = {p_ek}"),
            &self.db,
        )
        .await
        .map_err(|e| db_err("delete superseded scrape review", e))?;

        let mut b = SqlBuilder::new(&self.db);
        let p_id = b.bind_uuid(item.id);
        let p_mk = b.bind_str(item.media_kind.as_str());
        let p_ek = b.bind_str(&entity_key);
        let p_ekind = b.bind_str(&item.entity_kind);
        let p_eid = b.bind_uuid(item.entity_id);
        let p_lid = b.bind_uuid(item.library_id.0);
        let p_lname = b.bind_str(&item.library_name);
        let p_title = b.bind_str(&item.current_title);
        let p_sub = b.bind_opt_str(item.current_subtitle.as_deref());
        let p_pay = b.bind_str(&item.payload_json);
        let p_score = b.bind_i64(i64::from(item.confidence_score));
        let p_tier = b.bind_str(&item.confidence_tier);
        let p_sidecar = b.bind_bool(item.write_sidecar_default);
        let p_cre = b.bind_timestamp(item.created_at);
        b.exec_stmt(
            format!(
                "INSERT INTO scrape_review_items ({REVIEW_COLS}) VALUES \
                 ({p_id}, {p_mk}, {p_ek}, {p_ekind}, {p_eid}, {p_lid}, {p_lname}, {p_title}, \
                  {p_sub}, {p_pay}, {p_score}, {p_tier}, {p_sidecar}, {p_cre})"
            ),
            &self.db,
        )
        .await
        .map_err(|e| db_err("insert scrape review item", e))?;
        Ok(())
    }

    async fn delete_review(&self, id: Uuid) -> DomainResult<bool> {
        let mut b = SqlBuilder::new(&self.db);
        let p_id = b.bind_uuid(id);
        let affected = b
            .exec_affected(
                format!("DELETE FROM scrape_review_items WHERE id = {p_id}"),
                &self.db,
            )
            .await
            .map_err(|e| db_err("delete scrape review item", e))?;
        Ok(affected > 0)
    }

    async fn delete_reviews_by_entity(
        &self,
        entity_kind: &str,
        entity_id: Uuid,
    ) -> DomainResult<usize> {
        let key = media_scrape_entity_key(entity_kind, entity_id);
        let mut b = SqlBuilder::new(&self.db);
        let p_key = b.bind_str(key);
        let affected = b
            .exec_affected(
                format!("DELETE FROM scrape_review_items WHERE entity_key = {p_key}"),
                &self.db,
            )
            .await
            .map_err(|e| db_err("delete scrape review by entity", e))?;
        Ok(affected as usize)
    }

    async fn delete_reviews_by_library(&self, library_id: LibraryId) -> DomainResult<usize> {
        let mut b = SqlBuilder::new(&self.db);
        let p_lid = b.bind_uuid(library_id.0);
        let affected = b
            .exec_affected(
                format!("DELETE FROM scrape_review_items WHERE library_id = {p_lid}"),
                &self.db,
            )
            .await
            .map_err(|e| db_err("delete scrape review by library", e))?;
        Ok(affected as usize)
    }

    async fn get_state(
        &self,
        entity_kind: &str,
        entity_id: Uuid,
    ) -> DomainResult<Option<MediaScrapeState>> {
        let key = media_scrape_entity_key(entity_kind, entity_id);
        let mut b = SqlBuilder::new(&self.db);
        let p_key = b.bind_str(key);
        let opt = b
            .exec_optional_row(
                format!("SELECT {STATE_COLS} FROM media_scrape_states WHERE entity_key = {p_key} LIMIT 1"),
                &self.db,
            )
            .await
            .map_err(|e| db_err("get media scrape state", e))?;
        opt.as_ref().map(Self::state_from_row).transpose()
    }

    async fn upsert_state(&self, state: &MediaScrapeState) -> DomainResult<()> {
        let mut probe = SqlBuilder::new(&self.db);
        let p_key = probe.bind_str(&state.entity_key);
        let exists = probe
            .exec_optional_row(
                format!("SELECT 1 FROM media_scrape_states WHERE entity_key = {p_key} LIMIT 1"),
                &self.db,
            )
            .await
            .map_err(|e| db_err("check existing media scrape state", e))?
            .is_some();

        let mut b = SqlBuilder::new(&self.db);
        if exists {
            let p_eids = b.bind_json(&state.external_ids)?;
            let p_locked = b.bind_json(&state.locked_fields)?;
            if let Some(ts) = state.last_scraped_at {
                let p_last = b.bind_timestamp(ts);
                let p_upd = b.bind_timestamp(state.updated_at);
                let p_key = b.bind_str(&state.entity_key);
                b.exec_stmt(
                    format!(
                        "UPDATE media_scrape_states SET external_ids = {p_eids}, \
                         locked_fields = {p_locked}, last_scraped_at = {p_last}, \
                         updated_at = {p_upd} WHERE entity_key = {p_key}"
                    ),
                    &self.db,
                )
                .await
                .map_err(|e| db_err("update media scrape state", e))?;
            } else {
                let p_upd = b.bind_timestamp(state.updated_at);
                let p_key = b.bind_str(&state.entity_key);
                b.exec_stmt(
                    format!(
                        "UPDATE media_scrape_states SET external_ids = {p_eids}, \
                         locked_fields = {p_locked}, updated_at = {p_upd} \
                         WHERE entity_key = {p_key}"
                    ),
                    &self.db,
                )
                .await
                .map_err(|e| db_err("update media scrape state", e))?;
            }
        } else {
            let p_key = b.bind_str(&state.entity_key);
            let p_mk = b.bind_str(state.media_kind.as_str());
            let p_ekind = b.bind_str(&state.entity_kind);
            let p_eid = b.bind_uuid(state.entity_id);
            let p_lid = b.bind_uuid(state.library_id.0);
            let p_eids = b.bind_json(&state.external_ids)?;
            let p_locked = b.bind_json(&state.locked_fields)?;
            let p_last = b.bind_opt_timestamp(state.last_scraped_at);
            let p_upd = b.bind_timestamp(state.updated_at);
            b.exec_stmt(
                format!(
                    "INSERT INTO media_scrape_states ({STATE_COLS}) VALUES \
                     ({p_key}, {p_mk}, {p_ekind}, {p_eid}, {p_lid}, {p_eids}, \
                      {p_locked}, {p_last}, {p_upd})"
                ),
                &self.db,
            )
            .await
            .map_err(|e| db_err("insert media scrape state", e))?;
        }
        Ok(())
    }

    async fn delete_state(&self, entity_kind: &str, entity_id: Uuid) -> DomainResult<()> {
        let key = media_scrape_entity_key(entity_kind, entity_id);
        let mut b = SqlBuilder::new(&self.db);
        let p_key = b.bind_str(key);
        b.exec_stmt(
            format!("DELETE FROM media_scrape_states WHERE entity_key = {p_key}"),
            &self.db,
        )
        .await
        .map_err(|e| db_err("delete media scrape state", e))?;
        Ok(())
    }

    async fn delete_states_by_library(&self, library_id: LibraryId) -> DomainResult<usize> {
        let mut b = SqlBuilder::new(&self.db);
        let p_lid = b.bind_uuid(library_id.0);
        let affected = b
            .exec_affected(
                format!("DELETE FROM media_scrape_states WHERE library_id = {p_lid}"),
                &self.db,
            )
            .await
            .map_err(|e| db_err("delete media scrape state by library", e))?;
        Ok(affected as usize)
    }

    async fn list_scraper_plugins(&self) -> DomainResult<Vec<ScraperPluginRecord>> {
        let b = SqlBuilder::new(&self.db);
        let rows = b
            .exec_rows(
                format!("SELECT {PLUGIN_COLS} FROM scraper_plugins"),
                &self.db,
            )
            .await
            .map_err(|e| db_err("list scraper plugins", e))?;
        let mut out = Vec::with_capacity(rows.len());
        for row in &rows {
            out.push(Self::plugin_from_row(row)?);
        }
        out.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(out)
    }

    async fn get_scraper_plugin(&self, id: &str) -> DomainResult<Option<ScraperPluginRecord>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_id = b.bind_str(id);
        let opt = b
            .exec_optional_row(
                format!("SELECT {PLUGIN_COLS} FROM scraper_plugins WHERE id = {p_id} LIMIT 1"),
                &self.db,
            )
            .await
            .map_err(|e| db_err("get scraper plugin", e))?;
        opt.as_ref().map(Self::plugin_from_row).transpose()
    }

    async fn save_scraper_plugin(
        &self,
        record: &ScraperPluginRecord,
        previous_sha256: Option<&str>,
    ) -> DomainResult<()> {
        let mut b = SqlBuilder::new(&self.db);
        if let Some(previous) = previous_sha256 {
            let p_script = b.bind_str(&record.script);
            let p_ver = b.bind_str(&record.version);
            let p_repo = b.bind_opt_str(record.source_repo.as_deref());
            let p_sha = b.bind_str(&record.sha256);
            let p_upd = b.bind_timestamp(record.updated_at);
            let p_id = b.bind_str(&record.id);
            let p_previous = b.bind_str(previous);
            let affected = b
                .exec_affected(
                    format!(
                        "UPDATE scraper_plugins SET script = {p_script}, version = {p_ver}, \
                     source_repo = {p_repo}, sha256 = {p_sha}, updated_at = {p_upd} \
                     WHERE id = {p_id} AND sha256 = {p_previous}"
                    ),
                    &self.db,
                )
                .await
                .map_err(|e| db_err("update scraper plugin", e))?;
            if affected == 0 {
                return Err(DomainError::Conflict(
                    "scraper plugin changed during update".into(),
                ));
            }
        } else {
            let p_id = b.bind_str(&record.id);
            let p_script = b.bind_str(&record.script);
            let p_ver = b.bind_str(&record.version);
            let p_repo = b.bind_opt_str(record.source_repo.as_deref());
            let p_sha = b.bind_str(&record.sha256);
            let p_upd = b.bind_timestamp(record.updated_at);
            b.exec_stmt(
                format!(
                    "INSERT INTO scraper_plugins ({PLUGIN_COLS}) VALUES \
                     ({p_id}, {p_script}, {p_ver}, {p_repo}, {p_sha}, {p_upd})"
                ),
                &self.db,
            )
            .await
            .map_err(|e| db_err("insert scraper plugin", e))?;
        }
        Ok(())
    }

    async fn delete_scraper_plugin(&self, id: &str) -> DomainResult<bool> {
        let mut b = SqlBuilder::new(&self.db);
        let p_id = b.bind_str(id);
        let affected = b
            .exec_affected(
                format!("DELETE FROM scraper_plugins WHERE id = {p_id}"),
                &self.db,
            )
            .await
            .map_err(|e| db_err("delete scraper plugin", e))?;
        Ok(affected > 0)
    }
}

#[cfg(test)]
mod tests {
    use jiff::Timestamp;

    use super::*;
    use crate::infra::persistence::ensure_core_schema;

    #[tokio::test]
    async fn scraper_plugins_crud_roundtrip() {
        let db = Db::connect("sqlite::memory:").await.unwrap();
        ensure_core_schema(&db).await.unwrap();
        let repo = SqlxScrapeStoreRepository::new(db);

        assert!(repo.list_scraper_plugins().await.unwrap().is_empty());
        assert!(repo.get_scraper_plugin("custom_a").await.unwrap().is_none());
        assert!(!repo.delete_scraper_plugin("custom_a").await.unwrap());

        let t1 = Timestamp::now();
        let rec1 = ScraperPluginRecord {
            id: "custom_b".into(),
            script: "export default defineScraper({ id: 'custom_b' });".into(),
            version: "1.0.0".into(),
            source_repo: Some("https://example.test/index.min.json".into()),
            sha256: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
            updated_at: t1,
        };
        let rec2 = ScraperPluginRecord {
            id: "custom_a".into(),
            script: "export default defineScraper({ id: 'custom_a' });".into(),
            version: "0.9.0".into(),
            source_repo: None,
            sha256: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into(),
            updated_at: t1,
        };
        repo.save_scraper_plugin(&rec1, None).await.unwrap();
        repo.save_scraper_plugin(&rec2, None).await.unwrap();

        let listed = repo.list_scraper_plugins().await.unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].id, "custom_a");
        assert_eq!(listed[1].id, "custom_b");
        assert_eq!(listed[0].source_repo, None);
        assert_eq!(
            listed[1].source_repo.as_deref(),
            Some("https://example.test/index.min.json")
        );

        let updated = ScraperPluginRecord {
            id: "custom_b".into(),
            script: "export default defineScraper({ id: 'custom_b', version: '1.1.0' });".into(),
            version: "1.1.0".into(),
            source_repo: None,
            sha256: "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc".into(),
            updated_at: Timestamp::now(),
        };
        repo.save_scraper_plugin(&updated, Some(&rec1.sha256))
            .await
            .unwrap();
        assert!(matches!(
            repo.save_scraper_plugin(&rec1, Some(&rec1.sha256)).await,
            Err(DomainError::Conflict(_))
        ));
        let fetched = repo.get_scraper_plugin("custom_b").await.unwrap().unwrap();
        assert_eq!(fetched.version, "1.1.0");
        assert_eq!(fetched.source_repo, None);
        assert_eq!(fetched.sha256, updated.sha256);

        assert!(repo.delete_scraper_plugin("custom_b").await.unwrap());
        assert!(!repo.delete_scraper_plugin("custom_b").await.unwrap());
        assert!(repo.get_scraper_plugin("custom_b").await.unwrap().is_none());
        assert_eq!(repo.list_scraper_plugins().await.unwrap().len(), 1);
    }
}
