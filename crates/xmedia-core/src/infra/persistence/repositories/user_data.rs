use std::collections::HashSet;
use std::path::PathBuf;

use async_trait::async_trait;
use jiff::Timestamp;
use uuid::Uuid;

use crate::domain::activity::{UserActivityDaily, UserActivityRepository};
use crate::domain::error::{DomainError, DomainResult};
use crate::domain::library::MediaKind;
use crate::domain::online_item::{OnlineItemProgress, OnlineItemSourceKind, OnlineLibraryItem};
use crate::domain::repository::{
    BindingCountQuery, BindingDeleteScope, OnlineItemDeleteScope, OnlineLibraryItemRepository,
    SyncRecordRepository, UserMediaBindingRepository, UserPluginRepository, UserPluginRow,
};
use crate::domain::sync::{SyncRecord, SyncScope};
use crate::domain::user::UserId;

use super::super::sql::{
    Db, SqlBuilder, SqlValue, row_fields, val_bool, val_i64, val_json, val_opt_bool,
    val_opt_string, val_opt_timestamp, val_string, val_timestamp, val_uuid,
};

const ONLINE_ITEM_COLS: &str = "id, user_id, media_kind, source_kind, source_id, item_key, \
    title, subtitle, cover_url, intro, kind, extra, favorite, favorited_at, progress, \
    progress_at, created_at, updated_at";

const ACTIVITY_COLS: &str = "id, user_id, media_kind, activity_date, duration_secs, \
    active_sessions, last_item_title, updated_at";

const PLUGIN_COLS: &str = "id, user_id, media_kind, name, source_url, group_name, enabled, \
    weight, raw_source, runtime_state, last_test_ok, last_test_msg, created_at, updated_at";

const SYNC_COLS: &str = "id, user_id, scope, entity_key, seq, updated_at, deleted, device_id, \
    payload, applied_locally";

#[derive(Clone)]
pub struct SqlxOnlineLibraryItemRepository {
    db: Db,
}

impl SqlxOnlineLibraryItemRepository {
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    fn row_to_domain(row: &SqlValue) -> DomainResult<OnlineLibraryItem> {
        let f = row_fields(row)?;
        if f.len() < 18 {
            return Err(DomainError::Persistence(
                "short online_library_items row".into(),
            ));
        }
        let extra: serde_json::Value = val_json(&f[11])?;
        let progress: Option<OnlineItemProgress> = val_json(&f[14])?;
        Ok(OnlineLibraryItem {
            id: val_uuid(&f[0])?,
            user_id: UserId(val_uuid(&f[1])?),
            media_kind: MediaKind::parse(&val_string(&f[2])?)?,
            source_kind: OnlineItemSourceKind::parse(&val_string(&f[3])?)?,
            source_id: val_string(&f[4])?,
            item_key: val_string(&f[5])?,
            title: val_string(&f[6])?,
            subtitle: val_opt_string(&f[7])?,
            cover_url: val_opt_string(&f[8])?,
            intro: val_opt_string(&f[9])?,
            kind: val_opt_string(&f[10])?,
            extra,
            favorite: val_bool(&f[12])?,
            favorited_at: val_opt_timestamp(&f[13])?,
            progress,
            progress_at: val_opt_timestamp(&f[15])?,
            created_at: val_timestamp(&f[16])?,
            updated_at: val_timestamp(&f[17])?,
        })
    }
}

fn online_item_err(action: &str, e: impl std::fmt::Display) -> DomainError {
    DomainError::Persistence(format!("{action} online library item failed: {e}"))
}

#[async_trait]
impl OnlineLibraryItemRepository for SqlxOnlineLibraryItemRepository {
    async fn list_by_user(
        &self,
        user_id: UserId,
        media_kind: MediaKind,
    ) -> DomainResult<Vec<OnlineLibraryItem>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_uid = b.bind_uuid(user_id.0);
        let p_kind = b.bind_str(media_kind.as_str());
        let rows = b
            .exec_rows(
                format!(
                    "SELECT {ONLINE_ITEM_COLS} FROM online_library_items \
                     WHERE user_id = {p_uid} AND media_kind = {p_kind}"
                ),
                &self.db,
            )
            .await
            .map_err(|e| online_item_err("list", e))?;
        rows.iter().map(Self::row_to_domain).collect()
    }

    async fn find_by_id(&self, id: Uuid) -> DomainResult<Option<OnlineLibraryItem>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_id = b.bind_uuid(id);
        let opt = b
            .exec_optional_row(
                format!(
                    "SELECT {ONLINE_ITEM_COLS} FROM online_library_items WHERE id = {p_id} LIMIT 1"
                ),
                &self.db,
            )
            .await
            .map_err(|e| online_item_err("find", e))?;
        opt.as_ref().map(Self::row_to_domain).transpose()
    }

    async fn save(&self, item: &OnlineLibraryItem) -> DomainResult<()> {
        let mut probe = SqlBuilder::new(&self.db);
        let pid = probe.bind_uuid(item.id);
        let exists = probe
            .exec_optional_row(
                format!("SELECT 1 FROM online_library_items WHERE id = {pid} LIMIT 1"),
                &self.db,
            )
            .await
            .map_err(|e| online_item_err("load", e))?
            .is_some();

        let mut b = SqlBuilder::new(&self.db);
        if exists {
            let p_title = b.bind_str(&item.title);
            let p_sub = b.bind_opt_str(item.subtitle.as_deref());
            let p_cov = b.bind_opt_str(item.cover_url.as_deref());
            let p_intro = b.bind_opt_str(item.intro.as_deref());
            let p_kind = b.bind_opt_str(item.kind.as_deref());
            let p_extra = b.bind_json(&item.extra)?;
            let p_fav = b.bind_bool(item.favorite);
            let p_fav_at = b.bind_opt_timestamp(item.favorited_at);
            let p_prog = b.bind_json(&item.progress)?;
            let p_prog_at = b.bind_opt_timestamp(item.progress_at);
            let p_updated = b.bind_timestamp(item.updated_at);
            let p_id = b.bind_uuid(item.id);
            let sql = format!(
                "UPDATE online_library_items SET title = {p_title}, subtitle = {p_sub}, \
                 cover_url = {p_cov}, intro = {p_intro}, kind = {p_kind}, extra = {p_extra}, \
                 favorite = {p_fav}, favorited_at = {p_fav_at}, progress = {p_prog}, \
                 progress_at = {p_prog_at}, updated_at = {p_updated} WHERE id = {p_id}"
            );
            b.exec_stmt(sql, &self.db)
                .await
                .map_err(|e| online_item_err("update", e))?;
        } else {
            let p_id = b.bind_uuid(item.id);
            let p_uid = b.bind_uuid(item.user_id.0);
            let p_mk = b.bind_str(item.media_kind.as_str());
            let p_sk = b.bind_str(item.source_kind.as_str());
            let p_sid = b.bind_str(&item.source_id);
            let p_ikey = b.bind_str(&item.item_key);
            let p_title = b.bind_str(&item.title);
            let p_sub = b.bind_opt_str(item.subtitle.as_deref());
            let p_cov = b.bind_opt_str(item.cover_url.as_deref());
            let p_intro = b.bind_opt_str(item.intro.as_deref());
            let p_kind = b.bind_opt_str(item.kind.as_deref());
            let p_extra = b.bind_json(&item.extra)?;
            let p_fav = b.bind_bool(item.favorite);
            let p_fav_at = b.bind_opt_timestamp(item.favorited_at);
            let p_prog = b.bind_json(&item.progress)?;
            let p_prog_at = b.bind_opt_timestamp(item.progress_at);
            let p_created = b.bind_timestamp(item.created_at);
            let p_updated = b.bind_timestamp(item.updated_at);
            let sql = format!(
                "INSERT INTO online_library_items ({ONLINE_ITEM_COLS}) VALUES \
                 ({p_id}, {p_uid}, {p_mk}, {p_sk}, {p_sid}, {p_ikey}, {p_title}, {p_sub}, \
                  {p_cov}, {p_intro}, {p_kind}, {p_extra}, {p_fav}, {p_fav_at}, {p_prog}, \
                  {p_prog_at}, {p_created}, {p_updated})"
            );
            b.exec_stmt(sql, &self.db)
                .await
                .map_err(|e| online_item_err("create", e))?;
        }
        Ok(())
    }

    async fn delete_scope(&self, scope: OnlineItemDeleteScope) -> DomainResult<()> {
        let mut b = SqlBuilder::new(&self.db);
        match scope {
            OnlineItemDeleteScope::Id(id) => {
                let p_id = b.bind_uuid(id);
                b.exec_stmt(
                    format!("DELETE FROM online_library_items WHERE id = {p_id}"),
                    &self.db,
                )
                .await
                .map_err(|e| online_item_err("delete", e))?;
            }
            OnlineItemDeleteScope::User(user_id) => {
                let p_uid = b.bind_uuid(user_id.0);
                b.exec_stmt(
                    format!("DELETE FROM online_library_items WHERE user_id = {p_uid}"),
                    &self.db,
                )
                .await
                .map_err(|e| online_item_err("purge", e))?;
            }
        }
        Ok(())
    }
}

#[derive(Clone)]
pub struct SqlxUserActivityRepository {
    db: Db,
}

impl SqlxUserActivityRepository {
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    fn row_to_domain(row: &SqlValue) -> DomainResult<UserActivityDaily> {
        let f = row_fields(row)?;
        if f.len() < 8 {
            return Err(DomainError::Persistence(
                "short user_activity_daily row".into(),
            ));
        }
        Ok(UserActivityDaily {
            id: val_uuid(&f[0])?,
            user_id: UserId(val_uuid(&f[1])?),
            media_kind: MediaKind::parse(&val_string(&f[2])?)?,
            activity_date: val_string(&f[3])?,
            duration_secs: u64::try_from(val_i64(&f[4])?.max(0)).unwrap_or(0),
            active_sessions: u32::try_from(val_i64(&f[5])?.max(0)).unwrap_or(0),
            last_item_title: val_opt_string(&f[6])?,
            updated_at: val_timestamp(&f[7])?,
        })
    }
}

fn activity_err(action: &str, e: impl std::fmt::Display) -> DomainError {
    DomainError::Persistence(format!("{action} user activity failed: {e}"))
}

#[async_trait]
impl UserActivityRepository for SqlxUserActivityRepository {
    async fn list_by_user_and_domain(
        &self,
        user_id: UserId,
        media_kind: MediaKind,
    ) -> DomainResult<Vec<UserActivityDaily>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_uid = b.bind_uuid(user_id.0);
        let p_kind = b.bind_str(media_kind.as_str());
        let rows = b
            .exec_rows(
                format!(
                    "SELECT {ACTIVITY_COLS} FROM user_activity_daily \
                     WHERE user_id = {p_uid} AND media_kind = {p_kind}"
                ),
                &self.db,
            )
            .await
            .map_err(|e| activity_err("list", e))?;
        rows.iter().map(Self::row_to_domain).collect()
    }

    async fn find_by_key(
        &self,
        user_id: UserId,
        media_kind: MediaKind,
        activity_date: &str,
    ) -> DomainResult<Option<UserActivityDaily>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_uid = b.bind_uuid(user_id.0);
        let p_kind = b.bind_str(media_kind.as_str());
        let p_date = b.bind_str(activity_date);
        let opt = b
            .exec_optional_row(
                format!(
                    "SELECT {ACTIVITY_COLS} FROM user_activity_daily \
                     WHERE user_id = {p_uid} AND media_kind = {p_kind} AND activity_date = {p_date} LIMIT 1"
                ),
                &self.db,
            )
            .await
            .map_err(|e| activity_err("find", e))?;
        opt.as_ref().map(Self::row_to_domain).transpose()
    }

    async fn save(&self, record: &UserActivityDaily) -> DomainResult<()> {
        let duration_i64 = i64::try_from(record.duration_secs).unwrap_or(i64::MAX);
        let sessions_i64 = i64::from(record.active_sessions);

        let mut probe = SqlBuilder::new(&self.db);
        let pid = probe.bind_uuid(record.id);
        let exists = probe
            .exec_optional_row(
                format!("SELECT 1 FROM user_activity_daily WHERE id = {pid} LIMIT 1"),
                &self.db,
            )
            .await
            .map_err(|e| activity_err("probe", e))?
            .is_some();

        let mut b = SqlBuilder::new(&self.db);
        if exists {
            let p_dur = b.bind_i64(duration_i64);
            let p_sess = b.bind_i64(sessions_i64);
            let p_title = b.bind_opt_str(record.last_item_title.as_deref());
            let p_updated = b.bind_timestamp(record.updated_at);
            let p_id = b.bind_uuid(record.id);
            b.exec_stmt(
                format!(
                    "UPDATE user_activity_daily SET duration_secs = {p_dur}, \
                     active_sessions = {p_sess}, last_item_title = {p_title}, \
                     updated_at = {p_updated} WHERE id = {p_id}"
                ),
                &self.db,
            )
            .await
            .map_err(|e| activity_err("update", e))?;
        } else {
            let p_id = b.bind_uuid(record.id);
            let p_uid = b.bind_uuid(record.user_id.0);
            let p_mk = b.bind_str(record.media_kind.as_str());
            let p_date = b.bind_str(&record.activity_date);
            let p_dur = b.bind_i64(duration_i64);
            let p_sess = b.bind_i64(sessions_i64);
            let p_title = b.bind_opt_str(record.last_item_title.as_deref());
            let p_updated = b.bind_timestamp(record.updated_at);
            b.exec_stmt(
                format!(
                    "INSERT INTO user_activity_daily ({ACTIVITY_COLS}) VALUES \
                     ({p_id}, {p_uid}, {p_mk}, {p_date}, {p_dur}, {p_sess}, {p_title}, {p_updated})"
                ),
                &self.db,
            )
            .await
            .map_err(|e| activity_err("create", e))?;
        }
        Ok(())
    }

    async fn delete_by_user(&self, user_id: UserId) -> DomainResult<()> {
        let mut b = SqlBuilder::new(&self.db);
        let p_uid = b.bind_uuid(user_id.0);
        b.exec_stmt(
            format!("DELETE FROM user_activity_daily WHERE user_id = {p_uid}"),
            &self.db,
        )
        .await
        .map_err(|e| activity_err("purge", e))?;
        Ok(())
    }
}

#[derive(Clone)]
pub struct SqlxUserMediaBindingRepository {
    db: Db,
}

impl SqlxUserMediaBindingRepository {
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    async fn count_user_items(&self, user_id: UserId, media_kind: MediaKind) -> DomainResult<u64> {
        let mut qb = SqlBuilder::new(&self.db);
        let p1 = qb.bind_uuid(user_id.0);
        let p2 = qb.bind_str(media_kind.as_str());
        let n = qb
            .query_scalar_i64(
                format!(
                    "SELECT COUNT(DISTINCT item_id) FROM user_media_bindings \
                     WHERE user_id = {p1} AND media_kind = {p2}"
                ),
                &self.db,
            )
            .await
            .map_err(|e| binding_err("count user items", e))?;
        Ok(u64::try_from(n.max(0)).unwrap_or(0))
    }

    async fn count_item_users(&self, media_kind: MediaKind, item_id: Uuid) -> DomainResult<u64> {
        let mut qb = SqlBuilder::new(&self.db);
        let p1 = qb.bind_str(media_kind.as_str());
        let p2 = qb.bind_uuid(item_id);
        let n = qb
            .query_scalar_i64(
                format!(
                    "SELECT COUNT(DISTINCT user_id) FROM user_media_bindings \
                     WHERE media_kind = {p1} AND item_id = {p2}"
                ),
                &self.db,
            )
            .await
            .map_err(|e| binding_err("count item users", e))?;
        Ok(u64::try_from(n.max(0)).unwrap_or(0))
    }
}

fn binding_err(action: &str, err: impl std::fmt::Display) -> DomainError {
    DomainError::Persistence(format!("{action} user media binding failed: {err}"))
}

#[async_trait]
impl UserMediaBindingRepository for SqlxUserMediaBindingRepository {
    async fn list_bound_item_ids(
        &self,
        user_id: UserId,
        media_kind: MediaKind,
    ) -> DomainResult<HashSet<Uuid>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_uid = b.bind_uuid(user_id.0);
        let p_mk = b.bind_str(media_kind.as_str());
        let rows = b
            .exec_rows(
                format!(
                    "SELECT item_id FROM user_media_bindings \
                     WHERE user_id = {p_uid} AND media_kind = {p_mk}"
                ),
                &self.db,
            )
            .await
            .map_err(|e| binding_err("list", e))?;
        let mut out = HashSet::with_capacity(rows.len());
        for row in &rows {
            let f = row_fields(row)?;
            if let Some(first) = f.first() {
                out.insert(val_uuid(first)?);
            }
        }
        Ok(out)
    }

    async fn is_bound(
        &self,
        user_id: UserId,
        media_kind: MediaKind,
        item_id: Uuid,
    ) -> DomainResult<bool> {
        let mut b = SqlBuilder::new(&self.db);
        let p_uid = b.bind_uuid(user_id.0);
        let p_mk = b.bind_str(media_kind.as_str());
        let p_iid = b.bind_uuid(item_id);
        let opt = b
            .exec_optional_row(
                format!(
                    "SELECT 1 FROM user_media_bindings \
                     WHERE user_id = {p_uid} AND media_kind = {p_mk} AND item_id = {p_iid} LIMIT 1"
                ),
                &self.db,
            )
            .await
            .map_err(|e| binding_err("check", e))?;
        Ok(opt.is_some())
    }

    async fn count(&self, query: BindingCountQuery) -> DomainResult<u64> {
        match query {
            BindingCountQuery::UserItems {
                user_id,
                media_kind,
            } => self.count_user_items(user_id, media_kind).await,
            BindingCountQuery::ItemUsers {
                media_kind,
                item_id,
            } => self.count_item_users(media_kind, item_id).await,
        }
    }

    async fn insert_batch(
        &self,
        user_id: UserId,
        media_kind: MediaKind,
        item_ids: &[Uuid],
        created_at: Timestamp,
    ) -> DomainResult<usize> {
        if item_ids.is_empty() {
            return Ok(0);
        }
        let existing = self.list_bound_item_ids(user_id, media_kind).await?;
        let mut seen = HashSet::with_capacity(item_ids.len());
        let to_insert: Vec<Uuid> = item_ids
            .iter()
            .copied()
            .filter(|id| seen.insert(*id) && !existing.contains(id))
            .collect();
        if to_insert.is_empty() {
            return Ok(0);
        }
        let wanted = media_kind.as_str();
        let mut stmts = Vec::with_capacity(to_insert.len());
        for item_id in &to_insert {
            let mut b = SqlBuilder::new(&self.db);
            let p_id = b.bind_uuid(Uuid::now_v7());
            let p_uid = b.bind_uuid(user_id.0);
            let p_mk = b.bind_str(wanted);
            let p_iid = b.bind_uuid(*item_id);
            let p_ts = b.bind_timestamp(created_at);
            let sql = format!(
                "INSERT INTO user_media_bindings (id, user_id, media_kind, item_id, created_at) \
                 VALUES ({p_id}, {p_uid}, {p_mk}, {p_iid}, {p_ts})"
            );
            stmts.push((sql, b.into_params()));
        }
        self.db
            .exec_batch_in_tx(stmts)
            .await
            .map_err(|e| binding_err("batch insert", e))?;
        Ok(to_insert.len())
    }

    async fn delete_scope(&self, scope: BindingDeleteScope) -> DomainResult<Vec<Uuid>> {
        match scope {
            BindingDeleteScope::One {
                user_id,
                media_kind,
                item_id,
            } => {
                let mut b = SqlBuilder::new(&self.db);
                let p_uid = b.bind_uuid(user_id.0);
                let p_mk = b.bind_str(media_kind.as_str());
                let p_iid = b.bind_uuid(item_id);
                let affected = b
                    .exec_affected(
                        format!(
                            "DELETE FROM user_media_bindings \
                             WHERE user_id = {p_uid} AND media_kind = {p_mk} AND item_id = {p_iid}"
                        ),
                        &self.db,
                    )
                    .await
                    .map_err(|e| binding_err("delete", e))?;
                Ok(if affected > 0 {
                    vec![item_id]
                } else {
                    Vec::new()
                })
            }
            BindingDeleteScope::Item {
                media_kind,
                item_id,
            } => {
                let mut b = SqlBuilder::new(&self.db);
                let p_mk = b.bind_str(media_kind.as_str());
                let p_iid = b.bind_uuid(item_id);
                b.exec_stmt(
                    format!(
                        "DELETE FROM user_media_bindings \
                         WHERE media_kind = {p_mk} AND item_id = {p_iid}"
                    ),
                    &self.db,
                )
                .await
                .map_err(|e| binding_err("delete item", e))?;
                Ok(Vec::new())
            }
            BindingDeleteScope::UserMedia {
                user_id,
                media_kind,
            } => {
                let mut qb = SqlBuilder::new(&self.db);
                let p_uid = qb.bind_uuid(user_id.0);
                let p_mk = qb.bind_str(media_kind.as_str());
                let rows = qb
                    .exec_rows(
                        format!(
                            "SELECT item_id FROM user_media_bindings \
                             WHERE user_id = {p_uid} AND media_kind = {p_mk}"
                        ),
                        &self.db,
                    )
                    .await
                    .map_err(|e| binding_err("list user", e))?;
                let mut unbound_ids = Vec::with_capacity(rows.len());
                for row in &rows {
                    let f = row_fields(row)?;
                    if let Some(first) = f.first() {
                        unbound_ids.push(val_uuid(first)?);
                    }
                }
                if !unbound_ids.is_empty() {
                    let mut db_b = SqlBuilder::new(&self.db);
                    let p_uid = db_b.bind_uuid(user_id.0);
                    let p_mk = db_b.bind_str(media_kind.as_str());
                    db_b.exec_stmt(
                        format!(
                            "DELETE FROM user_media_bindings \
                             WHERE user_id = {p_uid} AND media_kind = {p_mk}"
                        ),
                        &self.db,
                    )
                    .await
                    .map_err(|e| binding_err("purge user", e))?;
                }
                Ok(unbound_ids)
            }
            BindingDeleteScope::User(user_id) => {
                let mut b = SqlBuilder::new(&self.db);
                let p_uid = b.bind_uuid(user_id.0);
                b.exec_stmt(
                    format!("DELETE FROM user_media_bindings WHERE user_id = {p_uid}"),
                    &self.db,
                )
                .await
                .map_err(|e| binding_err("purge user all", e))?;
                Ok(Vec::new())
            }
        }
    }
}

fn plugin_err(action: &str, e: impl std::fmt::Display) -> DomainError {
    DomainError::Persistence(format!("{action} user plugin failed: {e}"))
}

#[derive(Clone)]
pub struct SqlxUserPluginRepository {
    db: Db,
    book_cache_dir: Option<PathBuf>,
}

impl SqlxUserPluginRepository {
    pub fn new(db: Db) -> Self {
        Self {
            db,
            book_cache_dir: None,
        }
    }

    pub fn with_book_cache_dir(db: Db, book_cache_dir: PathBuf) -> Self {
        Self {
            db,
            book_cache_dir: Some(book_cache_dir),
        }
    }

    fn row_to_domain(row: &SqlValue) -> DomainResult<UserPluginRow> {
        let f = row_fields(row)?;
        if f.len() < 14 {
            return Err(DomainError::Persistence("short user_plugins row".into()));
        }
        Ok(UserPluginRow {
            id: val_uuid(&f[0])?,
            user_id: val_uuid(&f[1])?,
            media_kind: MediaKind::parse(&val_string(&f[2])?)?,
            name: val_string(&f[3])?,
            source_url: val_string(&f[4])?,
            group_name: val_string(&f[5])?,
            enabled: val_bool(&f[6])?,
            weight: val_i64(&f[7])?,
            raw_source: val_string(&f[8])?,
            runtime_state: val_json(&f[9])?,
            last_test_ok: val_opt_bool(&f[10])?,
            last_test_msg: val_opt_string(&f[11])?,
            created_at: val_timestamp(&f[12])?,
            updated_at: val_timestamp(&f[13])?,
        })
    }

    async fn cleanup_book_cache(&self, id: Uuid) {
        if let Some(ref cache_dir) = self.book_cache_dir {
            let src_cache = cache_dir.join(id.to_string());
            if let Err(err) = tokio::fs::remove_dir_all(&src_cache).await
                && err.kind() != std::io::ErrorKind::NotFound
            {
                tracing::warn!(plugin_id = %id, error = %err, "failed to remove plugin book cache dir");
            }
        }
    }
}

#[async_trait]
impl UserPluginRepository for SqlxUserPluginRepository {
    async fn list_by_user(
        &self,
        user_id: UserId,
        media_kind: Option<MediaKind>,
    ) -> DomainResult<Vec<UserPluginRow>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_uid = b.bind_uuid(user_id.0);
        let sql = match media_kind {
            Some(k) => {
                let p_mk = b.bind_str(k.as_str());
                format!(
                    "SELECT {PLUGIN_COLS} FROM user_plugins \
                     WHERE user_id = {p_uid} AND media_kind = {p_mk}"
                )
            }
            None => format!("SELECT {PLUGIN_COLS} FROM user_plugins WHERE user_id = {p_uid}"),
        };
        let rows = b
            .exec_rows(sql, &self.db)
            .await
            .map_err(|e| plugin_err("list by user", e))?;
        rows.iter().map(Self::row_to_domain).collect()
    }

    async fn list_all(&self, media_kind: Option<MediaKind>) -> DomainResult<Vec<UserPluginRow>> {
        let mut b = SqlBuilder::new(&self.db);
        let rows = match media_kind {
            Some(k) => {
                let p_mk = b.bind_str(k.as_str());
                b.exec_rows(
                    format!("SELECT {PLUGIN_COLS} FROM user_plugins WHERE media_kind = {p_mk}"),
                    &self.db,
                )
                .await
                .map_err(|e| plugin_err("list by media_kind", e))?
            }
            None => b
                .exec_rows(format!("SELECT {PLUGIN_COLS} FROM user_plugins"), &self.db)
                .await
                .map_err(|e| plugin_err("list all", e))?,
        };
        rows.iter().map(Self::row_to_domain).collect()
    }

    async fn find_by_id(&self, id: Uuid) -> DomainResult<Option<UserPluginRow>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_id = b.bind_uuid(id);
        let opt = b
            .exec_optional_row(
                format!("SELECT {PLUGIN_COLS} FROM user_plugins WHERE id = {p_id} LIMIT 1"),
                &self.db,
            )
            .await
            .map_err(|e| plugin_err("find by id", e))?;
        opt.as_ref().map(Self::row_to_domain).transpose()
    }

    async fn save(&self, row: &UserPluginRow) -> DomainResult<()> {
        let mut probe = SqlBuilder::new(&self.db);
        let pid = probe.bind_uuid(row.id);
        let exists = probe
            .exec_optional_row(
                format!("SELECT 1 FROM user_plugins WHERE id = {pid} LIMIT 1"),
                &self.db,
            )
            .await
            .map_err(|e| plugin_err("probe", e))?
            .is_some();

        let mut b = SqlBuilder::new(&self.db);
        if exists {
            let p_uid = b.bind_uuid(row.user_id);
            let p_mk = b.bind_str(row.media_kind.as_str());
            let p_name = b.bind_str(&row.name);
            let p_url = b.bind_str(&row.source_url);
            let p_grp = b.bind_str(&row.group_name);
            let p_en = b.bind_bool(row.enabled);
            let p_wt = b.bind_i64(row.weight);
            let p_raw = b.bind_str(&row.raw_source);
            let p_rt = b.bind_json(&row.runtime_state)?;
            let p_ok = b.bind_opt_bool(row.last_test_ok);
            let p_msg = b.bind_opt_str(row.last_test_msg.as_deref());
            let p_upd = b.bind_timestamp(row.updated_at);
            let p_id = b.bind_uuid(row.id);
            let sql = format!(
                "UPDATE user_plugins SET user_id = {p_uid}, media_kind = {p_mk}, name = {p_name}, \
                 source_url = {p_url}, group_name = {p_grp}, enabled = {p_en}, weight = {p_wt}, \
                 raw_source = {p_raw}, runtime_state = {p_rt}, last_test_ok = {p_ok}, \
                 last_test_msg = {p_msg}, updated_at = {p_upd} WHERE id = {p_id}"
            );
            b.exec_stmt(sql, &self.db)
                .await
                .map_err(|e| plugin_err("update", e))?;
        } else {
            let p_id = b.bind_uuid(row.id);
            let p_uid = b.bind_uuid(row.user_id);
            let p_mk = b.bind_str(row.media_kind.as_str());
            let p_name = b.bind_str(&row.name);
            let p_url = b.bind_str(&row.source_url);
            let p_grp = b.bind_str(&row.group_name);
            let p_en = b.bind_bool(row.enabled);
            let p_wt = b.bind_i64(row.weight);
            let p_raw = b.bind_str(&row.raw_source);
            let p_rt = b.bind_json(&row.runtime_state)?;
            let p_ok = b.bind_opt_bool(row.last_test_ok);
            let p_msg = b.bind_opt_str(row.last_test_msg.as_deref());
            let p_cre = b.bind_timestamp(row.created_at);
            let p_upd = b.bind_timestamp(row.updated_at);
            let sql = format!(
                "INSERT INTO user_plugins ({PLUGIN_COLS}) VALUES \
                 ({p_id}, {p_uid}, {p_mk}, {p_name}, {p_url}, {p_grp}, {p_en}, {p_wt}, \
                  {p_raw}, {p_rt}, {p_ok}, {p_msg}, {p_cre}, {p_upd})"
            );
            b.exec_stmt(sql, &self.db)
                .await
                .map_err(|e| plugin_err("insert", e))?;
        }
        Ok(())
    }

    async fn delete(&self, id: Uuid) -> DomainResult<()> {
        let mut b = SqlBuilder::new(&self.db);
        let p_id = b.bind_uuid(id);
        b.exec_stmt(
            format!("DELETE FROM user_plugins WHERE id = {p_id}"),
            &self.db,
        )
        .await
        .map_err(|e| plugin_err("delete", e))?;
        self.cleanup_book_cache(id).await;
        Ok(())
    }

    async fn purge_user(&self, user_id: UserId) -> DomainResult<usize> {
        let mut qb = SqlBuilder::new(&self.db);
        let p_uid = qb.bind_uuid(user_id.0);
        let rows = qb
            .exec_rows(
                format!("SELECT id, media_kind FROM user_plugins WHERE user_id = {p_uid}"),
                &self.db,
            )
            .await
            .map_err(|e| plugin_err("list purge", e))?;
        let count = rows.len();
        let mut book_ids = Vec::new();
        for row in &rows {
            let f = row_fields(row)?;
            if f.len() >= 2 && val_string(&f[1])? == MediaKind::Book.as_str() {
                book_ids.push(val_uuid(&f[0])?);
            }
        }
        if count > 0 {
            let mut db_b = SqlBuilder::new(&self.db);
            let p_uid = db_b.bind_uuid(user_id.0);
            db_b.exec_stmt(
                format!("DELETE FROM user_plugins WHERE user_id = {p_uid}"),
                &self.db,
            )
            .await
            .map_err(|e| plugin_err("purge user", e))?;
        }
        for id in book_ids {
            self.cleanup_book_cache(id).await;
        }
        Ok(count)
    }
}

#[derive(Clone)]
pub struct SqlxSyncRecordRepository {
    db: Db,
}

impl SqlxSyncRecordRepository {
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    fn row_to_domain(row: &SqlValue) -> DomainResult<SyncRecord> {
        let f = row_fields(row)?;
        if f.len() < 10 {
            return Err(DomainError::Persistence("short sync_records row".into()));
        }
        Ok(SyncRecord {
            id: val_uuid(&f[0])?,
            user_id: UserId(val_uuid(&f[1])?),
            scope: SyncScope::parse(&val_string(&f[2])?)?,
            entity_key: val_string(&f[3])?,
            seq: val_i64(&f[4])?,
            updated_at: val_timestamp(&f[5])?,
            deleted: val_bool(&f[6])?,
            device_id: val_string(&f[7])?,
            payload: val_json(&f[8])?,
            applied_locally: val_bool(&f[9])?,
        })
    }
}

fn sync_err(action: &str, e: impl std::fmt::Display) -> DomainError {
    DomainError::Persistence(format!("{action} sync record failed: {e}"))
}

#[async_trait]
impl SyncRecordRepository for SqlxSyncRecordRepository {
    async fn list_by_user(&self, user_id: UserId) -> DomainResult<Vec<SyncRecord>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_uid = b.bind_uuid(user_id.0);
        let rows = b
            .exec_rows(
                format!(
                    "SELECT {SYNC_COLS} FROM sync_records WHERE user_id = {p_uid} ORDER BY seq ASC"
                ),
                &self.db,
            )
            .await
            .map_err(|e| sync_err("list", e))?;
        rows.iter().map(Self::row_to_domain).collect()
    }

    async fn list_since_seq(
        &self,
        user_id: UserId,
        since_seq: i64,
    ) -> DomainResult<Vec<SyncRecord>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_uid = b.bind_uuid(user_id.0);
        let p_seq = b.bind_i64(since_seq);
        let rows = b
            .exec_rows(
                format!(
                    "SELECT {SYNC_COLS} FROM sync_records \
                     WHERE user_id = {p_uid} AND seq > {p_seq} ORDER BY seq ASC"
                ),
                &self.db,
            )
            .await
            .map_err(|e| sync_err("list since seq", e))?;
        rows.iter().map(Self::row_to_domain).collect()
    }

    async fn list_deferred(&self, user_id: UserId) -> DomainResult<Vec<SyncRecord>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_uid = b.bind_uuid(user_id.0);
        let p_false1 = b.bind_bool(false);
        let p_false2 = b.bind_bool(false);
        let rows = b
            .exec_rows(
                format!(
                    "SELECT {SYNC_COLS} FROM sync_records \
                     WHERE user_id = {p_uid} AND applied_locally = {p_false1} AND deleted = {p_false2} \
                     ORDER BY seq ASC"
                ),
                &self.db,
            )
            .await
            .map_err(|e| sync_err("list deferred", e))?;
        rows.iter().map(Self::row_to_domain).collect()
    }

    async fn find_by_key(
        &self,
        user_id: UserId,
        scope: SyncScope,
        entity_key: &str,
    ) -> DomainResult<Option<SyncRecord>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_uid = b.bind_uuid(user_id.0);
        let p_scope = b.bind_str(scope.as_str());
        let p_key = b.bind_str(entity_key);
        let opt = b
            .exec_optional_row(
                format!(
                    "SELECT {SYNC_COLS} FROM sync_records \
                     WHERE user_id = {p_uid} AND scope = {p_scope} AND entity_key = {p_key} LIMIT 1"
                ),
                &self.db,
            )
            .await
            .map_err(|e| sync_err("find by key", e))?;
        opt.as_ref().map(Self::row_to_domain).transpose()
    }

    async fn max_seq(&self, user_id: UserId) -> DomainResult<i64> {
        let mut b = SqlBuilder::new(&self.db);
        let p_uid = b.bind_uuid(user_id.0);
        b.query_scalar_i64(
            format!("SELECT COALESCE(MAX(seq), 0) FROM sync_records WHERE user_id = {p_uid}"),
            &self.db,
        )
        .await
        .map_err(|e| sync_err("max seq", e))
    }

    async fn save(&self, record: &SyncRecord) -> DomainResult<()> {
        let mut probe = SqlBuilder::new(&self.db);
        let pid = probe.bind_uuid(record.id);
        let exists = probe
            .exec_optional_row(
                format!("SELECT 1 FROM sync_records WHERE id = {pid} LIMIT 1"),
                &self.db,
            )
            .await
            .map_err(|e| sync_err("probe", e))?
            .is_some();

        let mut b = SqlBuilder::new(&self.db);
        if exists {
            let p_seq = b.bind_i64(record.seq);
            let p_upd = b.bind_timestamp(record.updated_at);
            let p_del = b.bind_bool(record.deleted);
            let p_dev = b.bind_str(&record.device_id);
            let p_pay = b.bind_json(&record.payload)?;
            let p_app = b.bind_bool(record.applied_locally);
            let p_id = b.bind_uuid(record.id);
            b.exec_stmt(
                format!(
                    "UPDATE sync_records SET seq = {p_seq}, updated_at = {p_upd}, \
                     deleted = {p_del}, device_id = {p_dev}, payload = {p_pay}, \
                     applied_locally = {p_app} WHERE id = {p_id}"
                ),
                &self.db,
            )
            .await
            .map_err(|e| sync_err("update", e))?;
        } else {
            let p_id = b.bind_uuid(record.id);
            let p_uid = b.bind_uuid(record.user_id.0);
            let p_scope = b.bind_str(record.scope.as_str());
            let p_key = b.bind_str(&record.entity_key);
            let p_seq = b.bind_i64(record.seq);
            let p_upd = b.bind_timestamp(record.updated_at);
            let p_del = b.bind_bool(record.deleted);
            let p_dev = b.bind_str(&record.device_id);
            let p_pay = b.bind_json(&record.payload)?;
            let p_app = b.bind_bool(record.applied_locally);
            b.exec_stmt(
                format!(
                    "INSERT INTO sync_records ({SYNC_COLS}) VALUES \
                     ({p_id}, {p_uid}, {p_scope}, {p_key}, {p_seq}, {p_upd}, {p_del}, \
                      {p_dev}, {p_pay}, {p_app})"
                ),
                &self.db,
            )
            .await
            .map_err(|e| sync_err("insert", e))?;
        }
        Ok(())
    }

    async fn purge_user(&self, user_id: UserId) -> DomainResult<usize> {
        let mut b = SqlBuilder::new(&self.db);
        let p_uid = b.bind_uuid(user_id.0);
        let affected = b
            .exec_affected(
                format!("DELETE FROM sync_records WHERE user_id = {p_uid}"),
                &self.db,
            )
            .await
            .map_err(|e| sync_err("purge", e))?;
        Ok(affected as usize)
    }
}
