use async_trait::async_trait;
use jiff::Timestamp;
use uuid::Uuid;
use xmedia_core::Db;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::user::UserId;
use xmedia_core::infra::persistence::sql::{
    SqlBuilder, SqlValue, prune_json_uuid_shelf_column, row_fields, val_bool, val_i64, val_json,
    val_string, val_timestamp, val_uuid,
};

use crate::domain::id::{ChapterId, ComicBookmarkId, ComicShelfId, SeriesId};
use crate::domain::reading::{
    ChapterProgress, ComicBookmark, ComicShelf, FavoriteSeries, SeriesReaderPref,
};
use crate::domain::repository::{
    ComicProgressScope, ComicReadingDeleteScope, ComicReadingMutation, ComicReadingRepository,
};

use super::db_err;

const PROGRESS_COLS: &str =
    "user_id, series_id, chapter_id, current_page, total_pages, is_completed, updated_at";
const SHELF_COLS: &str = "id, user_id, name, description, series_ids, created_at, updated_at";
const BOOKMARK_COLS: &str = "id, user_id, series_id, chapter_id, page_number, title, created_at";

#[derive(Clone)]
pub struct SqlxComicReadingRepository {
    db: Db,
}

impl SqlxComicReadingRepository {
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    fn ch_key(user_id: UserId, chapter_id: ChapterId) -> String {
        format!("{}:{}", user_id.0, chapter_id.0)
    }

    fn series_key(user_id: UserId, series_id: SeriesId) -> String {
        format!("{}:{}", user_id.0, series_id.0)
    }

    fn progress_from_row(row: &SqlValue) -> DomainResult<ChapterProgress> {
        let f = row_fields(row)?;
        if f.len() < 7 {
            return Err(DomainError::Persistence(
                "short comic_chapter_progresses row".into(),
            ));
        }
        Ok(ChapterProgress {
            user_id: UserId(val_uuid(&f[0])?),
            series_id: SeriesId(val_uuid(&f[1])?),
            chapter_id: ChapterId(val_uuid(&f[2])?),
            current_page: u32::try_from(val_i64(&f[3])?.max(0)).unwrap_or(1),
            total_pages: u32::try_from(val_i64(&f[4])?.max(1)).unwrap_or(1),
            is_completed: val_bool(&f[5])?,
            updated_at: val_timestamp(&f[6])?,
        })
    }

    fn shelf_from_row(row: &SqlValue) -> DomainResult<ComicShelf> {
        let f = row_fields(row)?;
        if f.len() < 7 {
            return Err(DomainError::Persistence("short comic_shelves row".into()));
        }
        let raw_ids: Vec<Uuid> = val_json(&f[4])?;
        Ok(ComicShelf {
            id: ComicShelfId(val_uuid(&f[0])?),
            user_id: UserId(val_uuid(&f[1])?),
            name: val_string(&f[2])?,
            description: val_string(&f[3])?,
            series_ids: raw_ids.into_iter().map(SeriesId).collect(),
            created_at: val_timestamp(&f[5])?,
            updated_at: val_timestamp(&f[6])?,
        })
    }

    fn bookmark_from_row(row: &SqlValue) -> DomainResult<ComicBookmark> {
        let f = row_fields(row)?;
        if f.len() < 7 {
            return Err(DomainError::Persistence("short comic_bookmarks row".into()));
        }
        Ok(ComicBookmark {
            id: ComicBookmarkId(val_uuid(&f[0])?),
            user_id: UserId(val_uuid(&f[1])?),
            series_id: SeriesId(val_uuid(&f[2])?),
            chapter_id: ChapterId(val_uuid(&f[3])?),
            page_number: u32::try_from(val_i64(&f[4])?.max(1)).unwrap_or(1),
            title: val_string(&f[5])?,
            created_at: val_timestamp(&f[6])?,
        })
    }

    fn favorite_from_row(row: &SqlValue) -> DomainResult<FavoriteSeries> {
        let f = row_fields(row)?;
        if f.len() < 3 {
            return Err(DomainError::Persistence(
                "short comic_favorite_series row".into(),
            ));
        }
        Ok(FavoriteSeries {
            user_id: UserId(val_uuid(&f[0])?),
            series_id: SeriesId(val_uuid(&f[1])?),
            created_at: val_timestamp(&f[2])?,
        })
    }
}

#[async_trait]
impl ComicReadingRepository for SqlxComicReadingRepository {
    async fn query_progress(
        &self,
        user_id: UserId,
        scope: ComicProgressScope,
    ) -> DomainResult<Vec<ChapterProgress>> {
        let mut b = SqlBuilder::new(&self.db);
        let sql = match scope {
            ComicProgressScope::Chapter(chapter_id) => {
                let key = Self::ch_key(user_id, chapter_id);
                let p = b.bind_str(key);
                format!(
                    "SELECT {PROGRESS_COLS} FROM comic_chapter_progresses \
                     WHERE composite_key = {p} LIMIT 1"
                )
            }
            ComicProgressScope::Series(series_id) => {
                let p_uid = b.bind_uuid(user_id.0);
                let p_sid = b.bind_uuid(series_id.0);
                format!(
                    "SELECT {PROGRESS_COLS} FROM comic_chapter_progresses \
                     WHERE user_id = {p_uid} AND series_id = {p_sid}"
                )
            }
            ComicProgressScope::All => {
                let p_uid = b.bind_uuid(user_id.0);
                format!(
                    "SELECT {PROGRESS_COLS} FROM comic_chapter_progresses WHERE user_id = {p_uid}"
                )
            }
        };

        let rows = b.exec_rows(sql, &self.db).await.map_err(db_err)?;
        rows.iter().map(Self::progress_from_row).collect()
    }

    async fn get_series_pref(
        &self,
        user_id: UserId,
        series_id: SeriesId,
    ) -> DomainResult<Option<SeriesReaderPref>> {
        let mut b = SqlBuilder::new(&self.db);
        let key = Self::series_key(user_id, series_id);
        let p = b.bind_str(key);
        let opt = b
            .exec_optional_row(
                format!(
                    "SELECT pref FROM comic_series_reader_prefs WHERE composite_key = {p} LIMIT 1"
                ),
                &self.db,
            )
            .await
            .map_err(db_err)?;
        match opt {
            Some(row) => {
                let f = row_fields(&row)?;
                if f.is_empty() {
                    return Err(DomainError::Persistence(
                        "short comic_series_reader_prefs row".into(),
                    ));
                }
                Ok(Some(val_json(&f[0])?))
            }
            None => Ok(None),
        }
    }

    async fn list_favorites(&self, user_id: UserId) -> DomainResult<Vec<FavoriteSeries>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_uid = b.bind_uuid(user_id.0);
        let rows = b
            .exec_rows(
                format!(
                    "SELECT user_id, series_id, created_at FROM comic_favorite_series \
                     WHERE user_id = {p_uid}"
                ),
                &self.db,
            )
            .await
            .map_err(db_err)?;
        let mut items: Vec<FavoriteSeries> = rows
            .iter()
            .map(Self::favorite_from_row)
            .collect::<DomainResult<_>>()?;
        items.sort_by_key(|a| std::cmp::Reverse(a.created_at));
        Ok(items)
    }

    async fn query_shelves(
        &self,
        user_id: Option<UserId>,
        shelf_id: Option<ComicShelfId>,
    ) -> DomainResult<Vec<ComicShelf>> {
        let mut b = SqlBuilder::new(&self.db);
        let sql = match (user_id, shelf_id) {
            (Some(uid), Some(sid)) => {
                let p_sid = b.bind_uuid(sid.0);
                let p_uid = b.bind_uuid(uid.0);
                format!(
                    "SELECT {SHELF_COLS} FROM comic_shelves \
                     WHERE id = {p_sid} AND user_id = {p_uid} LIMIT 1"
                )
            }
            (None, Some(sid)) => {
                let p_sid = b.bind_uuid(sid.0);
                format!("SELECT {SHELF_COLS} FROM comic_shelves WHERE id = {p_sid} LIMIT 1")
            }
            (Some(uid), None) => {
                let p_uid = b.bind_uuid(uid.0);
                format!("SELECT {SHELF_COLS} FROM comic_shelves WHERE user_id = {p_uid}")
            }
            (None, None) => format!("SELECT {SHELF_COLS} FROM comic_shelves"),
        };

        let rows = b.exec_rows(sql, &self.db).await.map_err(db_err)?;
        let mut shelves: Vec<ComicShelf> = rows
            .iter()
            .map(Self::shelf_from_row)
            .collect::<DomainResult<_>>()?;
        shelves.sort_by_key(|a| a.created_at);
        Ok(shelves)
    }

    async fn list_bookmarks(
        &self,
        user_id: UserId,
        chapter_id: Option<ChapterId>,
    ) -> DomainResult<Vec<ComicBookmark>> {
        let mut b = SqlBuilder::new(&self.db);
        match chapter_id {
            Some(cid) => {
                let p_uid = b.bind_uuid(user_id.0);
                let p_cid = b.bind_uuid(cid.0);
                let rows = b
                    .exec_rows(
                        format!(
                            "SELECT {BOOKMARK_COLS} FROM comic_bookmarks \
                             WHERE user_id = {p_uid} AND chapter_id = {p_cid}"
                        ),
                        &self.db,
                    )
                    .await
                    .map_err(db_err)?;
                let mut items: Vec<ComicBookmark> = rows
                    .iter()
                    .map(Self::bookmark_from_row)
                    .collect::<DomainResult<_>>()?;
                items.sort_by_key(|a| a.page_number);
                Ok(items)
            }
            None => {
                let p_uid = b.bind_uuid(user_id.0);
                let rows = b
                    .exec_rows(
                        format!(
                            "SELECT {BOOKMARK_COLS} FROM comic_bookmarks WHERE user_id = {p_uid}"
                        ),
                        &self.db,
                    )
                    .await
                    .map_err(db_err)?;
                let mut items: Vec<ComicBookmark> = rows
                    .iter()
                    .map(Self::bookmark_from_row)
                    .collect::<DomainResult<_>>()?;
                items.sort_by_key(|a| std::cmp::Reverse(a.created_at));
                Ok(items)
            }
        }
    }

    async fn save(&self, mutation: ComicReadingMutation<'_>) -> DomainResult<()> {
        match mutation {
            ComicReadingMutation::Progress(p) => {
                let key = Self::ch_key(p.user_id, p.chapter_id);
                let mut probe = SqlBuilder::new(&self.db);
                let pk = probe.bind_str(&key);
                let exists = probe
                    .exec_optional_row(
                        format!(
                            "SELECT 1 FROM comic_chapter_progresses \
                             WHERE composite_key = {pk} LIMIT 1"
                        ),
                        &self.db,
                    )
                    .await
                    .map_err(db_err)?
                    .is_some();

                let mut b = SqlBuilder::new(&self.db);
                if exists {
                    let p_cur = b.bind_i64(i64::from(p.current_page));
                    let p_tot = b.bind_i64(i64::from(p.total_pages));
                    let p_done = b.bind_bool(p.is_completed);
                    let p_ts = b.bind_timestamp(p.updated_at);
                    let p_key = b.bind_str(key);
                    let sql = format!(
                        "UPDATE comic_chapter_progresses SET current_page = {p_cur}, \
                         total_pages = {p_tot}, is_completed = {p_done}, updated_at = {p_ts} \
                         WHERE composite_key = {p_key}"
                    );
                    b.exec_stmt(sql, &self.db).await.map_err(db_err)?;
                } else {
                    let p_key = b.bind_str(key);
                    let p_uid = b.bind_uuid(p.user_id.0);
                    let p_sid = b.bind_uuid(p.series_id.0);
                    let p_cid = b.bind_uuid(p.chapter_id.0);
                    let p_cur = b.bind_i64(i64::from(p.current_page));
                    let p_tot = b.bind_i64(i64::from(p.total_pages));
                    let p_done = b.bind_bool(p.is_completed);
                    let p_ts = b.bind_timestamp(p.updated_at);
                    let sql = format!(
                        "INSERT INTO comic_chapter_progresses \
                         (composite_key, {PROGRESS_COLS}) VALUES \
                         ({p_key}, {p_uid}, {p_sid}, {p_cid}, {p_cur}, {p_tot}, {p_done}, {p_ts})"
                    );
                    b.exec_stmt(sql, &self.db).await.map_err(db_err)?;
                }
            }
            ComicReadingMutation::SeriesPref(pref) => {
                let key = Self::series_key(pref.user_id, pref.series_id);
                let mut probe = SqlBuilder::new(&self.db);
                let pk = probe.bind_str(&key);
                let exists = probe
                    .exec_optional_row(
                        format!(
                            "SELECT 1 FROM comic_series_reader_prefs \
                             WHERE composite_key = {pk} LIMIT 1"
                        ),
                        &self.db,
                    )
                    .await
                    .map_err(db_err)?
                    .is_some();

                let mut b = SqlBuilder::new(&self.db);
                if exists {
                    let p_pref = b.bind_json(pref)?;
                    let p_ts = b.bind_timestamp(pref.updated_at);
                    let p_key = b.bind_str(key);
                    let sql = format!(
                        "UPDATE comic_series_reader_prefs SET pref = {p_pref}, updated_at = {p_ts} \
                         WHERE composite_key = {p_key}"
                    );
                    b.exec_stmt(sql, &self.db).await.map_err(db_err)?;
                } else {
                    let p_key = b.bind_str(key);
                    let p_uid = b.bind_uuid(pref.user_id.0);
                    let p_sid = b.bind_uuid(pref.series_id.0);
                    let p_pref = b.bind_json(pref)?;
                    let p_ts = b.bind_timestamp(pref.updated_at);
                    let sql = format!(
                        "INSERT INTO comic_series_reader_prefs \
                         (composite_key, user_id, series_id, pref, updated_at) VALUES \
                         ({p_key}, {p_uid}, {p_sid}, {p_pref}, {p_ts})"
                    );
                    b.exec_stmt(sql, &self.db).await.map_err(db_err)?;
                }
            }
            ComicReadingMutation::Favorite {
                user_id,
                series_id,
                favorite,
                now,
            } => {
                let key = Self::series_key(user_id, series_id);
                if favorite {
                    let mut probe = SqlBuilder::new(&self.db);
                    let pk = probe.bind_str(&key);
                    let exists = probe
                        .exec_optional_row(
                            format!(
                                "SELECT 1 FROM comic_favorite_series \
                                 WHERE composite_key = {pk} LIMIT 1"
                            ),
                            &self.db,
                        )
                        .await
                        .map_err(db_err)?
                        .is_some();
                    if !exists {
                        let mut b = SqlBuilder::new(&self.db);
                        let p_key = b.bind_str(key);
                        let p_uid = b.bind_uuid(user_id.0);
                        let p_sid = b.bind_uuid(series_id.0);
                        let p_ts = b.bind_timestamp(now);
                        let sql = format!(
                            "INSERT INTO comic_favorite_series \
                             (composite_key, user_id, series_id, created_at) VALUES \
                             ({p_key}, {p_uid}, {p_sid}, {p_ts})"
                        );
                        b.exec_stmt(sql, &self.db).await.map_err(db_err)?;
                    }
                } else {
                    let mut b = SqlBuilder::new(&self.db);
                    let p_key = b.bind_str(key);
                    b.exec_stmt(
                        format!("DELETE FROM comic_favorite_series WHERE composite_key = {p_key}"),
                        &self.db,
                    )
                    .await
                    .map_err(db_err)?;
                }
            }
            ComicReadingMutation::Shelf(shelf) => {
                let mut probe = SqlBuilder::new(&self.db);
                let pid = probe.bind_uuid(shelf.id.0);
                let exists = probe
                    .exec_optional_row(
                        format!("SELECT 1 FROM comic_shelves WHERE id = {pid} LIMIT 1"),
                        &self.db,
                    )
                    .await
                    .map_err(db_err)?
                    .is_some();

                let raw_ids: Vec<Uuid> = shelf.series_ids.iter().map(|s| s.0).collect();
                let mut b = SqlBuilder::new(&self.db);
                if exists {
                    let p_name = b.bind_str(&shelf.name);
                    let p_desc = b.bind_str(&shelf.description);
                    let p_ids = b.bind_json(&raw_ids)?;
                    let p_updated = b.bind_timestamp(shelf.updated_at);
                    let p_id = b.bind_uuid(shelf.id.0);
                    let sql = format!(
                        "UPDATE comic_shelves SET name = {p_name}, description = {p_desc}, \
                         series_ids = {p_ids}, updated_at = {p_updated} WHERE id = {p_id}"
                    );
                    b.exec_stmt(sql, &self.db).await.map_err(db_err)?;
                } else {
                    let p_id = b.bind_uuid(shelf.id.0);
                    let p_uid = b.bind_uuid(shelf.user_id.0);
                    let p_name = b.bind_str(&shelf.name);
                    let p_desc = b.bind_str(&shelf.description);
                    let p_ids = b.bind_json(&raw_ids)?;
                    let p_created = b.bind_timestamp(shelf.created_at);
                    let p_updated = b.bind_timestamp(shelf.updated_at);
                    let sql = format!(
                        "INSERT INTO comic_shelves ({SHELF_COLS}) VALUES \
                         ({p_id}, {p_uid}, {p_name}, {p_desc}, {p_ids}, {p_created}, {p_updated})"
                    );
                    b.exec_stmt(sql, &self.db).await.map_err(db_err)?;
                }
            }
            ComicReadingMutation::Bookmark(bookmark) => {
                let mut b = SqlBuilder::new(&self.db);
                let p_id = b.bind_uuid(bookmark.id.0);
                let p_uid = b.bind_uuid(bookmark.user_id.0);
                let p_sid = b.bind_uuid(bookmark.series_id.0);
                let p_cid = b.bind_uuid(bookmark.chapter_id.0);
                let p_page = b.bind_i64(i64::from(bookmark.page_number));
                let p_title = b.bind_str(&bookmark.title);
                let p_created = b.bind_timestamp(bookmark.created_at);
                let sql = format!(
                    "INSERT INTO comic_bookmarks ({BOOKMARK_COLS}) VALUES \
                     ({p_id}, {p_uid}, {p_sid}, {p_cid}, {p_page}, {p_title}, {p_created})"
                );
                b.exec_stmt(sql, &self.db).await.map_err(db_err)?;
            }
        }
        Ok(())
    }

    async fn delete_scope(&self, scope: ComicReadingDeleteScope) -> DomainResult<()> {
        match scope {
            ComicReadingDeleteScope::ChapterProgress {
                user_id,
                chapter_id,
            } => {
                let mut b = SqlBuilder::new(&self.db);
                let p = b.bind_str(Self::ch_key(user_id, chapter_id));
                b.exec_stmt(
                    format!("DELETE FROM comic_chapter_progresses WHERE composite_key = {p}"),
                    &self.db,
                )
                .await
                .map_err(db_err)?;
            }
            ComicReadingDeleteScope::Chapter(chapter_id) => {
                let mut b1 = SqlBuilder::new(&self.db);
                let p1 = b1.bind_uuid(chapter_id.0);
                b1.exec_stmt(
                    format!("DELETE FROM comic_chapter_progresses WHERE chapter_id = {p1}"),
                    &self.db,
                )
                .await
                .map_err(db_err)?;

                let mut b2 = SqlBuilder::new(&self.db);
                let p2 = b2.bind_uuid(chapter_id.0);
                b2.exec_stmt(
                    format!("DELETE FROM comic_bookmarks WHERE chapter_id = {p2}"),
                    &self.db,
                )
                .await
                .map_err(db_err)?;
            }
            ComicReadingDeleteScope::Series(series_id) => {
                for table in [
                    "comic_chapter_progresses",
                    "comic_series_reader_prefs",
                    "comic_favorite_series",
                    "comic_bookmarks",
                ] {
                    let mut b = SqlBuilder::new(&self.db);
                    let p = b.bind_uuid(series_id.0);
                    b.exec_stmt(
                        format!("DELETE FROM {table} WHERE series_id = {p}"),
                        &self.db,
                    )
                    .await
                    .map_err(db_err)?;
                }
                prune_json_uuid_shelf_column(
                    &self.db,
                    "comic_shelves",
                    "series_ids",
                    &[series_id.0],
                )
                .await?;
            }
            ComicReadingDeleteScope::User(user_id) => {
                for table in [
                    "comic_chapter_progresses",
                    "comic_series_reader_prefs",
                    "comic_favorite_series",
                    "comic_shelves",
                    "comic_bookmarks",
                ] {
                    let mut b = SqlBuilder::new(&self.db);
                    let p = b.bind_uuid(user_id.0);
                    b.exec_stmt(format!("DELETE FROM {table} WHERE user_id = {p}"), &self.db)
                        .await
                        .map_err(db_err)?;
                }
            }
            ComicReadingDeleteScope::UserSeries { user_id, series_id } => {
                let mut b1 = SqlBuilder::new(&self.db);
                let p_uid = b1.bind_uuid(user_id.0);
                let p_sid = b1.bind_uuid(series_id.0);
                b1.exec_stmt(
                    format!(
                        "DELETE FROM comic_chapter_progresses \
                         WHERE user_id = {p_uid} AND series_id = {p_sid}"
                    ),
                    &self.db,
                )
                .await
                .map_err(db_err)?;

                let pref_key = Self::series_key(user_id, series_id);
                for table in ["comic_series_reader_prefs", "comic_favorite_series"] {
                    let mut b = SqlBuilder::new(&self.db);
                    let pk = b.bind_str(&pref_key);
                    b.exec_stmt(
                        format!("DELETE FROM {table} WHERE composite_key = {pk}"),
                        &self.db,
                    )
                    .await
                    .map_err(db_err)?;
                }

                let mut b2 = SqlBuilder::new(&self.db);
                let p_uid = b2.bind_uuid(user_id.0);
                let p_sid = b2.bind_uuid(series_id.0);
                b2.exec_stmt(
                    format!(
                        "DELETE FROM comic_bookmarks WHERE user_id = {p_uid} AND series_id = {p_sid}"
                    ),
                    &self.db,
                )
                .await
                .map_err(db_err)?;

                let mut qb = SqlBuilder::new(&self.db);
                let p_uid = qb.bind_uuid(user_id.0);
                let rows = qb
                    .exec_rows(
                        format!("SELECT id, series_ids FROM comic_shelves WHERE user_id = {p_uid}"),
                        &self.db,
                    )
                    .await
                    .map_err(db_err)?;
                let now = Timestamp::now();
                for row in rows {
                    let f = row_fields(&row)?;
                    if f.len() < 2 {
                        continue;
                    }
                    let shelf_id = val_uuid(&f[0])?;
                    let ids: Vec<Uuid> = val_json(&f[1])?;
                    if !ids.contains(&series_id.0) {
                        continue;
                    }
                    let filtered: Vec<Uuid> =
                        ids.into_iter().filter(|&id| id != series_id.0).collect();
                    let mut ub = SqlBuilder::new(&self.db);
                    let p_ids = ub.bind_json(&filtered)?;
                    let p_ts = ub.bind_timestamp(now);
                    let p_id = ub.bind_uuid(shelf_id);
                    ub.exec_stmt(
                        format!(
                            "UPDATE comic_shelves SET series_ids = {p_ids}, updated_at = {p_ts} \
                             WHERE id = {p_id}"
                        ),
                        &self.db,
                    )
                    .await
                    .map_err(db_err)?;
                }
            }
            ComicReadingDeleteScope::Shelf(id) => {
                let mut b = SqlBuilder::new(&self.db);
                let p = b.bind_uuid(id.0);
                b.exec_stmt(
                    format!("DELETE FROM comic_shelves WHERE id = {p}"),
                    &self.db,
                )
                .await
                .map_err(db_err)?;
            }
            ComicReadingDeleteScope::Bookmark {
                user_id,
                bookmark_id,
            } => {
                let mut b = SqlBuilder::new(&self.db);
                let p_id = b.bind_uuid(bookmark_id.0);
                let p_uid = b.bind_uuid(user_id.0);
                b.exec_stmt(
                    format!("DELETE FROM comic_bookmarks WHERE id = {p_id} AND user_id = {p_uid}"),
                    &self.db,
                )
                .await
                .map_err(db_err)?;
            }
        }
        Ok(())
    }
}
