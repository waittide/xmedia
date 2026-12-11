use std::collections::HashSet;

use async_trait::async_trait;
use uuid::Uuid;
use xmedia_core::Db;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::library::LibraryId;
use xmedia_core::infra::persistence::sql::{
    SqlBuilder, SqlValue, row_fields, val_bool, val_i64, val_json, val_opt_f64, val_opt_string,
    val_string, val_timestamp, val_uuid,
};

use crate::domain::book::{
    Book, BookFormat, BookId, BookMetadata, BookQuery, BookSource, PagedResult,
};
use crate::domain::repository::{BookCollectionQuery, BookDeleteScope, BookRepository};

const BOOK_COLS: &str = "id, library_id, format, title, title_lower, source, file_size, \
    file_hash, cover_key, series, series_index, rating, metadata, is_missing, created_at, \
    updated_at";

#[derive(Clone)]
pub struct SqlxBookRepository {
    db: Db,
}

impl SqlxBookRepository {
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    fn row_to_domain(row: &SqlValue) -> DomainResult<Book> {
        let f = row_fields(row)?;
        if f.len() < 16 {
            return Err(DomainError::Persistence("short book_books row".into()));
        }
        let format: BookFormat = val_string(&f[2])?.parse().unwrap_or(BookFormat::Epub);
        let source: BookSource = val_json(&f[5])?;
        let file_size = u64::try_from(val_i64(&f[6])?.max(0)).unwrap_or(0);
        let file_hash = val_string(&f[7])?;
        let cover_key = val_opt_string(&f[8])?;
        let series = val_opt_string(&f[9])?;
        let series_index = val_opt_f64(&f[10])?;
        let rating = val_opt_f64(&f[11])?;
        let mut metadata: BookMetadata = val_json(&f[12])?;
        if metadata.series.is_none() {
            metadata.series = series;
        }
        if metadata.series_index.is_none() {
            metadata.series_index = series_index;
        }
        if metadata.rating.is_none() {
            metadata.rating = rating;
        }
        Ok(Book {
            id: BookId(val_uuid(&f[0])?),
            library_id: LibraryId(val_uuid(&f[1])?),
            format,
            source,
            file_size,
            file_hash,
            cover_key,
            metadata,
            is_missing: val_bool(&f[13])?,
            created_at: val_timestamp(&f[14])?,
            updated_at: val_timestamp(&f[15])?,
        })
    }
}

#[async_trait]
impl BookRepository for SqlxBookRepository {
    async fn query(&self, scope: BookCollectionQuery) -> DomainResult<Vec<Book>> {
        let mut b = SqlBuilder::new(&self.db);
        match scope {
            BookCollectionQuery::Id(id) => {
                let p_id = b.bind_uuid(id.0);
                let opt = b
                    .exec_optional_row(
                        format!("SELECT {BOOK_COLS} FROM book_books WHERE id = {p_id} LIMIT 1"),
                        &self.db,
                    )
                    .await?;
                opt.as_ref()
                    .map(Self::row_to_domain)
                    .transpose()
                    .map(|b| b.into_iter().collect())
            }
            BookCollectionQuery::Ids(ids) => {
                if ids.is_empty() {
                    return Ok(Vec::new());
                }
                let mut raw_ids: Vec<Uuid> = ids.into_iter().map(|id| id.0).collect();
                raw_ids.sort_unstable();
                raw_ids.dedup();
                let cond = if raw_ids.len() == 1 {
                    let p_id = b.bind_uuid(raw_ids[0]);
                    format!("id = {p_id}")
                } else {
                    b.bind_uuid_set("id", raw_ids.iter().copied(), raw_ids.len())
                };
                let rows = b
                    .exec_rows(
                        format!("SELECT {BOOK_COLS} FROM book_books WHERE {cond}"),
                        &self.db,
                    )
                    .await?;
                rows.iter().map(Self::row_to_domain).collect()
            }
            BookCollectionQuery::Library(library_id) => {
                let p_lib = b.bind_uuid(library_id.0);
                let rows = b
                    .exec_rows(
                        format!("SELECT {BOOK_COLS} FROM book_books WHERE library_id = {p_lib}"),
                        &self.db,
                    )
                    .await?;
                rows.iter().map(Self::row_to_domain).collect()
            }
        }
    }

    async fn list_all_ids(&self) -> DomainResult<Vec<BookId>> {
        let rows = self.db.exec_raw_query("SELECT id FROM book_books").await?;
        rows.iter()
            .map(|r| {
                let f = row_fields(r)?;
                let Some(val) = f.first() else {
                    return Err(DomainError::Persistence("empty book_books id row".into()));
                };
                Ok(BookId(val_uuid(val)?))
            })
            .collect()
    }

    async fn search(&self, query: &BookQuery) -> DomainResult<PagedResult<Book>> {
        let fav_filter: Option<HashSet<BookId>> = if let Some(user_id) = query.favorite_for_user {
            let mut fb = SqlBuilder::new(&self.db);
            let p_uid = fb.bind_uuid(user_id.0);
            let rows = fb
                .exec_rows(
                    format!("SELECT book_id FROM book_favorites WHERE user_id = {p_uid}"),
                    &self.db,
                )
                .await?;
            let mut set = HashSet::with_capacity(rows.len());
            for row in &rows {
                let f = row_fields(row)?;
                if let Some(v) = f.first() {
                    set.insert(BookId(val_uuid(v)?));
                }
            }
            Some(set)
        } else {
            None
        };

        let shelf_filter: Option<HashSet<BookId>> = query
            .shelf_book_ids
            .as_ref()
            .map(|ids| ids.iter().copied().collect());

        let mut intersected: Option<HashSet<BookId>> = None;
        for set in [
            fav_filter.as_ref(),
            shelf_filter.as_ref(),
            query.allowed_book_ids.as_ref(),
        ]
        .into_iter()
        .flatten()
        {
            intersected = Some(match intersected {
                Some(prev) => prev.intersection(set).copied().collect(),
                None => set.clone(),
            });
        }
        let mut restricted_ids: Option<Vec<Uuid>> =
            intersected.map(|set| set.into_iter().map(|id| id.0).collect());
        if let Some(ref mut ids) = restricted_ids {
            if ids.is_empty() {
                return Ok(PagedResult {
                    items: Vec::new(),
                    total: 0,
                    page: query.page,
                    page_size: query.page_size,
                });
            }
            ids.sort_unstable();
            ids.dedup();
        }

        let effective_lib_ids: Vec<Uuid> = query.library_ids.iter().map(|l| l.0).collect();

        let mut b = SqlBuilder::new(&self.db);
        let mut conds: Vec<String> = Vec::new();

        if let Some(ids) = restricted_ids {
            if ids.len() == 1 {
                let p = b.bind_uuid(ids[0]);
                conds.push(format!("id = {p}"));
            } else {
                conds.push(b.bind_uuid_set("id", ids.iter().copied(), ids.len()));
            }
        }
        if effective_lib_ids.len() == 1 {
            let p = b.bind_uuid(effective_lib_ids[0]);
            conds.push(format!("library_id = {p}"));
        } else if effective_lib_ids.len() > 1 {
            conds.push(b.bind_uuid_set(
                "library_id",
                effective_lib_ids.iter().copied(),
                effective_lib_ids.len(),
            ));
        }

        if query.formats.len() == 1 {
            let p = b.bind_str(query.formats[0].to_string());
            conds.push(format!("format = {p}"));
        } else if query.formats.len() > 1 {
            let placeholders: Vec<String> = query
                .formats
                .iter()
                .map(|fmt| b.bind_str(fmt.to_string()))
                .collect();
            conds.push(format!("format IN ({})", placeholders.join(", ")));
        }

        if !query.include_missing {
            conds.push(b.not_missing("is_missing"));
        }

        let sql = if conds.is_empty() {
            format!("SELECT {BOOK_COLS} FROM book_books")
        } else {
            format!(
                "SELECT {BOOK_COLS} FROM book_books WHERE {}",
                conds.join(" AND ")
            )
        };

        let rows = b.exec_rows(sql, &self.db).await?;
        let candidates: Vec<Book> = rows
            .iter()
            .map(Self::row_to_domain)
            .collect::<DomainResult<Vec<_>>>()?;
        Ok(query.evaluate(candidates, fav_filter.as_ref()))
    }

    async fn save(&self, book: &Book) -> DomainResult<()> {
        let mut probe = SqlBuilder::new(&self.db);
        let pid = probe.bind_uuid(book.id.0);
        let exists = probe
            .exec_optional_row(
                format!("SELECT 1 FROM book_books WHERE id = {pid} LIMIT 1"),
                &self.db,
            )
            .await?
            .is_some();

        let size_i64 = i64::try_from(book.file_size).unwrap_or(i64::MAX);
        let title = book.metadata.title.clone();
        let title_lower = title.to_lowercase();

        let mut b = SqlBuilder::new(&self.db);
        if exists {
            let p_lib = b.bind_uuid(book.library_id.0);
            let p_fmt = b.bind_str(book.format.to_string());
            let p_title = b.bind_str(title);
            let p_title_lower = b.bind_str(title_lower);
            let p_source = b.bind_json(&book.source)?;
            let p_size = b.bind_i64(size_i64);
            let p_hash = b.bind_str(&book.file_hash);
            let p_cover = b.bind_opt_str(book.cover_key.as_deref());
            let p_series = b.bind_opt_str(book.metadata.series.as_deref());
            let p_series_idx = b.bind_opt_f64(book.metadata.series_index);
            let p_rating = b.bind_opt_f64(book.metadata.rating);
            let p_meta = b.bind_json(&book.metadata)?;
            let p_missing = b.bind_bool(book.is_missing);
            let p_updated = b.bind_timestamp(book.updated_at);
            let p_id = b.bind_uuid(book.id.0);
            let sql = format!(
                "UPDATE book_books SET library_id = {p_lib}, format = {p_fmt}, title = {p_title}, \
                 title_lower = {p_title_lower}, source = {p_source}, file_size = {p_size}, \
                 file_hash = {p_hash}, cover_key = {p_cover}, series = {p_series}, \
                 series_index = {p_series_idx}, rating = {p_rating}, metadata = {p_meta}, \
                 is_missing = {p_missing}, updated_at = {p_updated} WHERE id = {p_id}"
            );
            b.exec_stmt(sql, &self.db).await?;
        } else {
            let p_id = b.bind_uuid(book.id.0);
            let p_lib = b.bind_uuid(book.library_id.0);
            let p_fmt = b.bind_str(book.format.to_string());
            let p_title = b.bind_str(title);
            let p_title_lower = b.bind_str(title_lower);
            let p_source = b.bind_json(&book.source)?;
            let p_size = b.bind_i64(size_i64);
            let p_hash = b.bind_str(&book.file_hash);
            let p_cover = b.bind_opt_str(book.cover_key.as_deref());
            let p_series = b.bind_opt_str(book.metadata.series.as_deref());
            let p_series_idx = b.bind_opt_f64(book.metadata.series_index);
            let p_rating = b.bind_opt_f64(book.metadata.rating);
            let p_meta = b.bind_json(&book.metadata)?;
            let p_missing = b.bind_bool(book.is_missing);
            let p_created = b.bind_timestamp(book.created_at);
            let p_updated = b.bind_timestamp(book.updated_at);
            let sql = format!(
                "INSERT INTO book_books ({BOOK_COLS}) VALUES \
                 ({p_id}, {p_lib}, {p_fmt}, {p_title}, {p_title_lower}, {p_source}, {p_size}, \
                  {p_hash}, {p_cover}, {p_series}, {p_series_idx}, {p_rating}, {p_meta}, \
                  {p_missing}, {p_created}, {p_updated})"
            );
            b.exec_stmt(sql, &self.db).await?;
        }
        Ok(())
    }

    async fn delete_scope(&self, scope: BookDeleteScope) -> DomainResult<()> {
        let mut b = SqlBuilder::new(&self.db);
        match scope {
            BookDeleteScope::Id(id) => {
                let p_id = b.bind_uuid(id.0);
                b.exec_stmt(
                    format!("DELETE FROM book_books WHERE id = {p_id}"),
                    &self.db,
                )
                .await?;
            }
            BookDeleteScope::Library(library_id) => {
                let p_lib = b.bind_uuid(library_id.0);
                b.exec_stmt(
                    format!("DELETE FROM book_books WHERE library_id = {p_lib}"),
                    &self.db,
                )
                .await?;
            }
        }
        Ok(())
    }
}
