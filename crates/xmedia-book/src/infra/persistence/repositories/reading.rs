use async_trait::async_trait;
use jiff::Timestamp;
use uuid::Uuid;
use xmedia_core::Db;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::user::UserId;
use xmedia_core::infra::persistence::sql::{
    SqlBuilder, SqlValue, prune_json_uuid_shelf_column, row_fields, val_bool, val_json,
    val_opt_string, val_string, val_timestamp, val_uuid,
};

use crate::domain::book::BookId;
use crate::domain::reading::{
    Bookmark, BookmarkId, ReadingLocation, ReadingProgress, Shelf, ShelfId,
};
use crate::domain::repository::{
    BookReadingRepository, ProgressScope, ReadingDeleteScope, ReadingMutation,
};

const PROGRESS_COLS: &str = "progress_key, user_id, book_id, location, last_read_at";
const BOOKMARK_COLS: &str = "id, user_id, book_id, title, note, location, created_at";
const FAVORITE_COLS: &str = "fav_key, user_id, book_id, created_at";
const SHELF_COLS: &str = "id, user_id, name, is_favorite, book_ids, created_at, updated_at";

#[derive(Clone)]
pub struct SqlxBookReadingRepository {
    db: Db,
}

impl SqlxBookReadingRepository {
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    fn pair_key(user_id: UserId, book_id: BookId) -> String {
        format!("{}:{}", user_id.0, book_id.0)
    }

    fn row_to_progress(row: &SqlValue) -> DomainResult<ReadingProgress> {
        let f = row_fields(row)?;
        if f.len() < 5 {
            return Err(DomainError::Persistence(
                "short book_reading_progresses row".into(),
            ));
        }
        let location: ReadingLocation = val_json(&f[3])?;
        Ok(ReadingProgress {
            user_id: UserId(val_uuid(&f[1])?),
            book_id: BookId(val_uuid(&f[2])?),
            location,
            last_read_at: val_timestamp(&f[4])?,
        })
    }

    fn row_to_bookmark(row: &SqlValue) -> DomainResult<Bookmark> {
        let f = row_fields(row)?;
        if f.len() < 7 {
            return Err(DomainError::Persistence("short book_bookmarks row".into()));
        }
        let location: ReadingLocation = val_json(&f[5])?;
        Ok(Bookmark {
            id: BookmarkId(val_uuid(&f[0])?),
            user_id: UserId(val_uuid(&f[1])?),
            book_id: BookId(val_uuid(&f[2])?),
            title: val_string(&f[3])?,
            note: val_opt_string(&f[4])?,
            location,
            created_at: val_timestamp(&f[6])?,
        })
    }

    fn row_to_shelf(row: &SqlValue) -> DomainResult<Shelf> {
        let f = row_fields(row)?;
        if f.len() < 7 {
            return Err(DomainError::Persistence("short book_shelves row".into()));
        }
        let raw_ids: Vec<Uuid> = val_json(&f[4])?;
        Ok(Shelf {
            id: ShelfId(val_uuid(&f[0])?),
            user_id: UserId(val_uuid(&f[1])?),
            name: val_string(&f[2])?,
            is_favorite: val_bool(&f[3])?,
            book_ids: raw_ids.into_iter().map(BookId).collect(),
            created_at: val_timestamp(&f[5])?,
            updated_at: val_timestamp(&f[6])?,
        })
    }

    async fn save_progress(&self, progress: &ReadingProgress) -> DomainResult<()> {
        let key = Self::pair_key(progress.user_id, progress.book_id);
        let mut probe = SqlBuilder::new(&self.db);
        let p_key = probe.bind_str(&key);
        let exists = probe
            .exec_optional_row(
                format!(
                    "SELECT 1 FROM book_reading_progresses WHERE progress_key = {p_key} LIMIT 1"
                ),
                &self.db,
            )
            .await?
            .is_some();

        let mut b = SqlBuilder::new(&self.db);
        if exists {
            let p_loc = b.bind_json(&progress.location)?;
            let p_last = b.bind_timestamp(progress.last_read_at);
            let p_key = b.bind_str(key);
            b.exec_stmt(
                format!(
                    "UPDATE book_reading_progresses SET location = {p_loc}, \
                     last_read_at = {p_last} WHERE progress_key = {p_key}"
                ),
                &self.db,
            )
            .await?;
        } else {
            let p_key = b.bind_str(key);
            let p_uid = b.bind_uuid(progress.user_id.0);
            let p_bid = b.bind_uuid(progress.book_id.0);
            let p_loc = b.bind_json(&progress.location)?;
            let p_last = b.bind_timestamp(progress.last_read_at);
            b.exec_stmt(
                format!(
                    "INSERT INTO book_reading_progresses ({PROGRESS_COLS}) VALUES \
                     ({p_key}, {p_uid}, {p_bid}, {p_loc}, {p_last})"
                ),
                &self.db,
            )
            .await?;
        }
        Ok(())
    }

    async fn save_bookmark(&self, bookmark: &Bookmark) -> DomainResult<()> {
        let mut b = SqlBuilder::new(&self.db);
        let p_id = b.bind_uuid(bookmark.id.0);
        let p_uid = b.bind_uuid(bookmark.user_id.0);
        let p_bid = b.bind_uuid(bookmark.book_id.0);
        let p_title = b.bind_str(&bookmark.title);
        let p_note = b.bind_opt_str(bookmark.note.as_deref());
        let p_loc = b.bind_json(&bookmark.location)?;
        let p_created = b.bind_timestamp(bookmark.created_at);
        b.exec_stmt(
            format!(
                "INSERT INTO book_bookmarks ({BOOKMARK_COLS}) VALUES \
                 ({p_id}, {p_uid}, {p_bid}, {p_title}, {p_note}, {p_loc}, {p_created})"
            ),
            &self.db,
        )
        .await
    }

    async fn set_favorite(
        &self,
        user_id: UserId,
        book_id: BookId,
        favorite: bool,
    ) -> DomainResult<()> {
        let key = Self::pair_key(user_id, book_id);
        let mut probe = SqlBuilder::new(&self.db);
        let p_key = probe.bind_str(&key);
        let exists = probe
            .exec_optional_row(
                format!("SELECT 1 FROM book_favorites WHERE fav_key = {p_key} LIMIT 1"),
                &self.db,
            )
            .await?
            .is_some();

        match (favorite, exists) {
            (true, false) => {
                let mut b = SqlBuilder::new(&self.db);
                let p_key = b.bind_str(key);
                let p_uid = b.bind_uuid(user_id.0);
                let p_bid = b.bind_uuid(book_id.0);
                let p_created = b.bind_timestamp(Timestamp::now());
                b.exec_stmt(
                    format!(
                        "INSERT INTO book_favorites ({FAVORITE_COLS}) VALUES \
                         ({p_key}, {p_uid}, {p_bid}, {p_created})"
                    ),
                    &self.db,
                )
                .await?;
            }
            (false, true) => {
                let mut b = SqlBuilder::new(&self.db);
                let p_key = b.bind_str(key);
                b.exec_stmt(
                    format!("DELETE FROM book_favorites WHERE fav_key = {p_key}"),
                    &self.db,
                )
                .await?;
            }
            _ => {}
        }
        Ok(())
    }

    async fn save_shelf(&self, shelf: &Shelf) -> DomainResult<()> {
        let raw_ids: Vec<Uuid> = shelf.book_ids.iter().map(|id| id.0).collect();
        let mut probe = SqlBuilder::new(&self.db);
        let p_id = probe.bind_uuid(shelf.id.0);
        let exists = probe
            .exec_optional_row(
                format!("SELECT 1 FROM book_shelves WHERE id = {p_id} LIMIT 1"),
                &self.db,
            )
            .await?
            .is_some();

        let mut b = SqlBuilder::new(&self.db);
        if exists {
            let p_name = b.bind_str(&shelf.name);
            let p_fav = b.bind_bool(shelf.is_favorite);
            let p_ids = b.bind_json(&raw_ids)?;
            let p_updated = b.bind_timestamp(shelf.updated_at);
            let p_id = b.bind_uuid(shelf.id.0);
            b.exec_stmt(
                format!(
                    "UPDATE book_shelves SET name = {p_name}, is_favorite = {p_fav}, \
                     book_ids = {p_ids}, updated_at = {p_updated} WHERE id = {p_id}"
                ),
                &self.db,
            )
            .await?;
        } else {
            let p_id = b.bind_uuid(shelf.id.0);
            let p_uid = b.bind_uuid(shelf.user_id.0);
            let p_name = b.bind_str(&shelf.name);
            let p_fav = b.bind_bool(shelf.is_favorite);
            let p_ids = b.bind_json(&raw_ids)?;
            let p_created = b.bind_timestamp(shelf.created_at);
            let p_updated = b.bind_timestamp(shelf.updated_at);
            b.exec_stmt(
                format!(
                    "INSERT INTO book_shelves ({SHELF_COLS}) VALUES \
                     ({p_id}, {p_uid}, {p_name}, {p_fav}, {p_ids}, {p_created}, {p_updated})"
                ),
                &self.db,
            )
            .await?;
        }
        Ok(())
    }

    async fn delete_books_batch(&self, book_ids: &[BookId]) -> DomainResult<()> {
        if book_ids.is_empty() {
            return Ok(());
        }
        let mut raw_ids: Vec<Uuid> = book_ids.iter().map(|b| b.0).collect();
        raw_ids.sort_unstable();
        raw_ids.dedup();

        for table in [
            "book_reading_progresses",
            "book_bookmarks",
            "book_favorites",
        ] {
            let mut b = SqlBuilder::new(&self.db);
            let cond = if raw_ids.len() == 1 {
                let p = b.bind_uuid(raw_ids[0]);
                format!("book_id = {p}")
            } else {
                b.bind_uuid_set("book_id", raw_ids.iter().copied(), raw_ids.len())
            };
            b.exec_stmt(format!("DELETE FROM {table} WHERE {cond}"), &self.db)
                .await?;
        }

        prune_json_uuid_shelf_column(&self.db, "book_shelves", "book_ids", &raw_ids).await?;
        Ok(())
    }
}

#[async_trait]
impl BookReadingRepository for SqlxBookReadingRepository {
    async fn query_progress(
        &self,
        user_id: UserId,
        scope: ProgressScope,
    ) -> DomainResult<Vec<ReadingProgress>> {
        let mut b = SqlBuilder::new(&self.db);
        match scope {
            ProgressScope::Book(book_id) => {
                let key = Self::pair_key(user_id, book_id);
                let p_key = b.bind_str(key);
                let opt = b
                    .exec_optional_row(
                        format!(
                            "SELECT {PROGRESS_COLS} FROM book_reading_progresses \
                             WHERE progress_key = {p_key} LIMIT 1"
                        ),
                        &self.db,
                    )
                    .await?;
                opt.as_ref()
                    .map(Self::row_to_progress)
                    .transpose()
                    .map(|p| p.into_iter().collect())
            }
            ProgressScope::Recent(limit) => {
                let p_uid = b.bind_uuid(user_id.0);
                let rows = b
                    .exec_rows(
                        format!(
                            "SELECT {PROGRESS_COLS} FROM book_reading_progresses \
                             WHERE user_id = {p_uid}"
                        ),
                        &self.db,
                    )
                    .await?;
                let mut items: Vec<ReadingProgress> = rows
                    .iter()
                    .map(Self::row_to_progress)
                    .collect::<DomainResult<Vec<_>>>()?;
                items.sort_by_key(|a| std::cmp::Reverse(a.last_read_at));
                items.truncate(limit as usize);
                Ok(items)
            }
        }
    }

    async fn list_bookmarks(
        &self,
        user_id: UserId,
        book_id: Option<BookId>,
    ) -> DomainResult<Vec<Bookmark>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_uid = b.bind_uuid(user_id.0);
        let sql = if let Some(bid) = book_id {
            let p_bid = b.bind_uuid(bid.0);
            format!(
                "SELECT {BOOKMARK_COLS} FROM book_bookmarks \
                 WHERE user_id = {p_uid} AND book_id = {p_bid}"
            )
        } else {
            format!("SELECT {BOOKMARK_COLS} FROM book_bookmarks WHERE user_id = {p_uid}")
        };
        let rows = b.exec_rows(sql, &self.db).await?;
        let mut items: Vec<Bookmark> = rows
            .iter()
            .map(Self::row_to_bookmark)
            .collect::<DomainResult<Vec<_>>>()?;
        items.sort_by_key(|a| std::cmp::Reverse(a.created_at));
        Ok(items)
    }

    async fn list_favorite_book_ids(&self, user_id: UserId) -> DomainResult<Vec<BookId>> {
        let mut b = SqlBuilder::new(&self.db);
        let p_uid = b.bind_uuid(user_id.0);
        let rows = b
            .exec_rows(
                format!("SELECT book_id, created_at FROM book_favorites WHERE user_id = {p_uid}"),
                &self.db,
            )
            .await?;
        let mut pairs: Vec<(BookId, Timestamp)> = Vec::with_capacity(rows.len());
        for row in &rows {
            let f = row_fields(row)?;
            if f.len() < 2 {
                return Err(DomainError::Persistence("short book_favorites row".into()));
            }
            pairs.push((BookId(val_uuid(&f[0])?), val_timestamp(&f[1])?));
        }
        pairs.sort_by_key(|a| std::cmp::Reverse(a.1));
        Ok(pairs.into_iter().map(|(id, _)| id).collect())
    }

    async fn query_shelves(
        &self,
        user_id: UserId,
        shelf_id: Option<ShelfId>,
    ) -> DomainResult<Vec<Shelf>> {
        let mut b = SqlBuilder::new(&self.db);
        match shelf_id {
            Some(sid) => {
                let p_sid = b.bind_uuid(sid.0);
                let p_uid = b.bind_uuid(user_id.0);
                let opt = b
                    .exec_optional_row(
                        format!(
                            "SELECT {SHELF_COLS} FROM book_shelves \
                             WHERE id = {p_sid} AND user_id = {p_uid} LIMIT 1"
                        ),
                        &self.db,
                    )
                    .await?;
                opt.as_ref()
                    .map(Self::row_to_shelf)
                    .transpose()
                    .map(|s| s.into_iter().collect())
            }
            None => {
                let p_uid = b.bind_uuid(user_id.0);
                let rows = b
                    .exec_rows(
                        format!("SELECT {SHELF_COLS} FROM book_shelves WHERE user_id = {p_uid}"),
                        &self.db,
                    )
                    .await?;
                let mut items: Vec<Shelf> = rows
                    .iter()
                    .map(Self::row_to_shelf)
                    .collect::<DomainResult<Vec<_>>>()?;
                items.sort_by_key(|a| a.created_at);
                Ok(items)
            }
        }
    }

    async fn save(&self, mutation: ReadingMutation<'_>) -> DomainResult<()> {
        match mutation {
            ReadingMutation::Progress(p) => self.save_progress(p).await,
            ReadingMutation::Bookmark(b) => self.save_bookmark(b).await,
            ReadingMutation::Shelf(s) => self.save_shelf(s).await,
            ReadingMutation::Favorite {
                user_id,
                book_id,
                favorite,
            } => self.set_favorite(user_id, book_id, favorite).await,
        }
    }

    async fn delete_scope(&self, scope: ReadingDeleteScope) -> DomainResult<()> {
        match scope {
            ReadingDeleteScope::Bookmark {
                user_id,
                bookmark_id,
            } => {
                let mut b = SqlBuilder::new(&self.db);
                let p_id = b.bind_uuid(bookmark_id.0);
                let p_uid = b.bind_uuid(user_id.0);
                b.exec_stmt(
                    format!("DELETE FROM book_bookmarks WHERE id = {p_id} AND user_id = {p_uid}"),
                    &self.db,
                )
                .await?;
                Ok(())
            }
            ReadingDeleteScope::Shelf { user_id, shelf_id } => {
                let mut b = SqlBuilder::new(&self.db);
                let p_id = b.bind_uuid(shelf_id.0);
                let p_uid = b.bind_uuid(user_id.0);
                b.exec_stmt(
                    format!("DELETE FROM book_shelves WHERE id = {p_id} AND user_id = {p_uid}"),
                    &self.db,
                )
                .await?;
                Ok(())
            }
            ReadingDeleteScope::Book(book_id) => self.delete_books_batch(&[book_id]).await,
            ReadingDeleteScope::Books(book_ids) => self.delete_books_batch(&book_ids).await,
            ReadingDeleteScope::User(user_id) => {
                for table in [
                    "book_reading_progresses",
                    "book_bookmarks",
                    "book_favorites",
                    "book_shelves",
                ] {
                    let mut b = SqlBuilder::new(&self.db);
                    let p_uid = b.bind_uuid(user_id.0);
                    b.exec_stmt(
                        format!("DELETE FROM {table} WHERE user_id = {p_uid}"),
                        &self.db,
                    )
                    .await?;
                }
                Ok(())
            }
            ReadingDeleteScope::UserBook { user_id, book_id } => {
                for table in [
                    "book_reading_progresses",
                    "book_bookmarks",
                    "book_favorites",
                ] {
                    let mut b = SqlBuilder::new(&self.db);
                    let p_uid = b.bind_uuid(user_id.0);
                    let p_bid = b.bind_uuid(book_id.0);
                    b.exec_stmt(
                        format!(
                            "DELETE FROM {table} WHERE user_id = {p_uid} AND book_id = {p_bid}"
                        ),
                        &self.db,
                    )
                    .await?;
                }

                let mut qb = SqlBuilder::new(&self.db);
                let p_uid = qb.bind_uuid(user_id.0);
                let rows = qb
                    .exec_rows(
                        format!("SELECT id, book_ids FROM book_shelves WHERE user_id = {p_uid}"),
                        &self.db,
                    )
                    .await?;
                let now = Timestamp::now();
                for row in &rows {
                    let f = row_fields(row)?;
                    if f.len() < 2 {
                        continue;
                    }
                    let shelf_id = val_uuid(&f[0])?;
                    let ids: Vec<Uuid> = val_json(&f[1])?;
                    if ids.contains(&book_id.0) {
                        let filtered: Vec<Uuid> =
                            ids.into_iter().filter(|&id| id != book_id.0).collect();
                        let mut ub = SqlBuilder::new(&self.db);
                        let p_ids = ub.bind_json(&filtered)?;
                        let p_ts = ub.bind_timestamp(now);
                        let p_sid = ub.bind_uuid(shelf_id);
                        ub.exec_stmt(
                            format!(
                                "UPDATE book_shelves SET book_ids = {p_ids}, \
                                 updated_at = {p_ts} WHERE id = {p_sid}"
                            ),
                            &self.db,
                        )
                        .await?;
                    }
                }
                Ok(())
            }
        }
    }
}
