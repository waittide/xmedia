use async_trait::async_trait;
use uuid::Uuid;
use xmedia_core::Db;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::library::LibraryId;
use xmedia_core::infra::persistence::sql::{
    SqlBuilder, SqlValue, row_fields, val_bool, val_f64, val_i64, val_json, val_opt_f64,
    val_opt_json, val_opt_string, val_opt_uuid, val_string, val_timestamp, val_uuid,
};

use crate::domain::chapter::{Chapter, ChapterSource, ChapterSourceKind, OnlineTrackedChapterMeta};
use crate::domain::id::{ChapterId, SeriesId};
use crate::domain::repository::{ChapterDeleteScope, ChapterQuery, ChapterRepository};

use super::db_err;

const CHAPTER_COLS: &str = "id, series_id, library_id, kind, number, volume_number, title, \
    sort_key, page_count, source_kind, source_path, online_source_id, online_chapter_url, \
    cached_archive_path, online_meta, file_size, file_hash, cover_path, summary, writers, \
    pencillers, is_missing, created_at, updated_at";

#[derive(Clone)]
pub struct SqlxChapterRepository {
    db: Db,
}

impl SqlxChapterRepository {
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    fn row_to_domain(row: &SqlValue) -> DomainResult<Chapter> {
        let f = row_fields(row)?;
        if f.len() < 24 {
            return Err(DomainError::Persistence("short comic_chapters row".into()));
        }

        let source_kind = val_string(&f[9])?;
        let source_path = val_string(&f[10])?;
        let online_source_id = val_opt_uuid(&f[11])?;
        let online_chapter_url = val_opt_string(&f[12])?;
        let cached_archive_path = val_opt_string(&f[13])?;
        let online_meta: Option<OnlineTrackedChapterMeta> = val_opt_json(&f[14])?;

        let source = match source_kind.parse::<ChapterSourceKind>().unwrap_or_default() {
            ChapterSourceKind::OnlineTracked => {
                let mut meta = online_meta.unwrap_or_else(|| OnlineTrackedChapterMeta {
                    source_id: online_source_id.unwrap_or_else(Uuid::nil),
                    comic_url: String::new(),
                    toc_url: String::new(),
                    chapter_url: online_chapter_url.unwrap_or_default(),
                    cached_archive_path: None,
                });
                meta.cached_archive_path = cached_archive_path;
                ChapterSource::OnlineTracked(meta)
            }
            ChapterSourceKind::ImageDirectory => ChapterSource::ImageFolder { path: source_path },
            ChapterSourceKind::ArchiveFile => ChapterSource::Archive { path: source_path },
        };

        Ok(Chapter {
            id: ChapterId(val_uuid(&f[0])?),
            series_id: SeriesId(val_uuid(&f[1])?),
            library_id: LibraryId(val_uuid(&f[2])?),
            kind: val_string(&f[3])?.parse().unwrap_or_default(),
            number: val_f64(&f[4])?,
            volume_number: val_opt_f64(&f[5])?,
            title: val_string(&f[6])?,
            sort_key: val_string(&f[7])?,
            page_count: u32::try_from(val_i64(&f[8])?.max(0)).unwrap_or(0),
            source,
            file_size: u64::try_from(val_i64(&f[15])?.max(0)).unwrap_or(0),
            file_hash: val_string(&f[16])?,
            cover_path: val_opt_string(&f[17])?,
            summary: val_string(&f[18])?,
            writers: val_json(&f[19])?,
            pencillers: val_json(&f[20])?,
            is_missing: val_bool(&f[21])?,
            created_at: val_timestamp(&f[22])?,
            updated_at: val_timestamp(&f[23])?,
        })
    }
}

#[async_trait]
impl ChapterRepository for SqlxChapterRepository {
    async fn query(&self, scope: ChapterQuery) -> DomainResult<Vec<Chapter>> {
        let mut b = SqlBuilder::new(&self.db);
        let sql = match scope {
            ChapterQuery::Id(id) => {
                let p = b.bind_uuid(id.0);
                format!("SELECT {CHAPTER_COLS} FROM comic_chapters WHERE id = {p} LIMIT 1")
            }
            ChapterQuery::Ids(ids) => {
                if ids.is_empty() {
                    return Ok(Vec::new());
                }
                let cond = b.bind_uuid_set("id", ids.iter().map(|i| i.0), ids.len());
                format!("SELECT {CHAPTER_COLS} FROM comic_chapters WHERE {cond}")
            }
            ChapterQuery::CoverKey(cover_key) => {
                let clean = cover_key.trim();
                if clean.is_empty() {
                    return Ok(Vec::new());
                }
                let p = b.bind_str(clean);
                format!("SELECT {CHAPTER_COLS} FROM comic_chapters WHERE cover_path = {p}")
            }
            ChapterQuery::Series(series_id) => {
                let p = b.bind_uuid(series_id.0);
                format!("SELECT {CHAPTER_COLS} FROM comic_chapters WHERE series_id = {p}")
            }
            ChapterQuery::SeriesIds(series_ids) => {
                if series_ids.is_empty() {
                    return Ok(Vec::new());
                }
                let cond = b.bind_uuid_set(
                    "series_id",
                    series_ids.iter().map(|s| s.0),
                    series_ids.len(),
                );
                format!("SELECT {CHAPTER_COLS} FROM comic_chapters WHERE {cond}")
            }
            ChapterQuery::Library(library_id) => {
                let p = b.bind_uuid(library_id.0);
                format!("SELECT {CHAPTER_COLS} FROM comic_chapters WHERE library_id = {p}")
            }
        };

        let rows = b.exec_rows(sql, &self.db).await.map_err(db_err)?;
        rows.iter().map(Self::row_to_domain).collect()
    }

    async fn save(&self, c: &Chapter) -> DomainResult<()> {
        let mut probe = SqlBuilder::new(&self.db);
        let pid = probe.bind_uuid(c.id.0);
        let exists = probe
            .exec_optional_row(
                format!("SELECT 1 FROM comic_chapters WHERE id = {pid} LIMIT 1"),
                &self.db,
            )
            .await
            .map_err(db_err)?
            .is_some();

        let page_count = i64::from(c.page_count);
        let file_size = i64::try_from(c.file_size).unwrap_or(i64::MAX);
        let (
            source_kind,
            source_path,
            online_source_id,
            online_chapter_url,
            cached_archive_path,
            online_meta,
        ) = match &c.source {
            ChapterSource::Archive { path } => (
                ChapterSourceKind::ArchiveFile.to_string(),
                path.as_str(),
                None,
                None,
                None,
                None,
            ),
            ChapterSource::ImageFolder { path } => (
                ChapterSourceKind::ImageDirectory.to_string(),
                path.as_str(),
                None,
                None,
                None,
                None,
            ),
            ChapterSource::OnlineTracked(meta) => (
                ChapterSourceKind::OnlineTracked.to_string(),
                "",
                Some(meta.source_id),
                Some(meta.chapter_url.as_str()),
                meta.cached_archive_path.as_deref(),
                Some(meta),
            ),
        };

        let mut b = SqlBuilder::new(&self.db);
        if exists {
            let p_series = b.bind_uuid(c.series_id.0);
            let p_lib = b.bind_uuid(c.library_id.0);
            let p_kind = b.bind_str(c.kind.to_string());
            let p_num = b.bind_f64(c.number);
            let p_vol = b.bind_opt_f64(c.volume_number);
            let p_title = b.bind_str(&c.title);
            let p_sort = b.bind_str(&c.sort_key);
            let p_pages = b.bind_i64(page_count);
            let p_src_kind = b.bind_str(source_kind);
            let p_src_path = b.bind_str(source_path);
            let p_online_src = b.bind_opt_uuid(online_source_id);
            let p_online_url = b.bind_opt_str(online_chapter_url);
            let p_cached = b.bind_opt_str(cached_archive_path);
            let p_online_meta = b.bind_opt_json(online_meta)?;
            let p_size = b.bind_i64(file_size);
            let p_hash = b.bind_str(&c.file_hash);
            let p_cover = b.bind_opt_str(c.cover_path.as_deref());
            let p_summary = b.bind_str(&c.summary);
            let p_writers = b.bind_json(&c.writers)?;
            let p_pencillers = b.bind_json(&c.pencillers)?;
            let p_missing = b.bind_bool(c.is_missing);
            let p_updated = b.bind_timestamp(c.updated_at);
            let p_id = b.bind_uuid(c.id.0);

            let sql = format!(
                "UPDATE comic_chapters SET series_id = {p_series}, library_id = {p_lib}, \
                 kind = {p_kind}, number = {p_num}, volume_number = {p_vol}, title = {p_title}, \
                 sort_key = {p_sort}, page_count = {p_pages}, source_kind = {p_src_kind}, \
                 source_path = {p_src_path}, online_source_id = {p_online_src}, \
                 online_chapter_url = {p_online_url}, cached_archive_path = {p_cached}, \
                 online_meta = {p_online_meta}, file_size = {p_size}, file_hash = {p_hash}, \
                 cover_path = {p_cover}, summary = {p_summary}, writers = {p_writers}, \
                 pencillers = {p_pencillers}, is_missing = {p_missing}, updated_at = {p_updated} \
                 WHERE id = {p_id}"
            );
            b.exec_stmt(sql, &self.db).await.map_err(db_err)?;
        } else {
            let p_id = b.bind_uuid(c.id.0);
            let p_series = b.bind_uuid(c.series_id.0);
            let p_lib = b.bind_uuid(c.library_id.0);
            let p_kind = b.bind_str(c.kind.to_string());
            let p_num = b.bind_f64(c.number);
            let p_vol = b.bind_opt_f64(c.volume_number);
            let p_title = b.bind_str(&c.title);
            let p_sort = b.bind_str(&c.sort_key);
            let p_pages = b.bind_i64(page_count);
            let p_src_kind = b.bind_str(source_kind);
            let p_src_path = b.bind_str(source_path);
            let p_online_src = b.bind_opt_uuid(online_source_id);
            let p_online_url = b.bind_opt_str(online_chapter_url);
            let p_cached = b.bind_opt_str(cached_archive_path);
            let p_online_meta = b.bind_opt_json(online_meta)?;
            let p_size = b.bind_i64(file_size);
            let p_hash = b.bind_str(&c.file_hash);
            let p_cover = b.bind_opt_str(c.cover_path.as_deref());
            let p_summary = b.bind_str(&c.summary);
            let p_writers = b.bind_json(&c.writers)?;
            let p_pencillers = b.bind_json(&c.pencillers)?;
            let p_missing = b.bind_bool(c.is_missing);
            let p_created = b.bind_timestamp(c.created_at);
            let p_updated = b.bind_timestamp(c.updated_at);

            let sql = format!(
                "INSERT INTO comic_chapters ({CHAPTER_COLS}) VALUES \
                 ({p_id}, {p_series}, {p_lib}, {p_kind}, {p_num}, {p_vol}, {p_title}, {p_sort}, \
                  {p_pages}, {p_src_kind}, {p_src_path}, {p_online_src}, {p_online_url}, \
                  {p_cached}, {p_online_meta}, {p_size}, {p_hash}, {p_cover}, {p_summary}, \
                  {p_writers}, {p_pencillers}, {p_missing}, {p_created}, {p_updated})"
            );
            b.exec_stmt(sql, &self.db).await.map_err(db_err)?;
        }
        Ok(())
    }

    async fn delete_scope(&self, scope: ChapterDeleteScope) -> DomainResult<()> {
        let mut b = SqlBuilder::new(&self.db);
        let sql = match scope {
            ChapterDeleteScope::Id(id) => {
                let p = b.bind_uuid(id.0);
                format!("DELETE FROM comic_chapters WHERE id = {p}")
            }
            ChapterDeleteScope::Series(series_id) => {
                let p = b.bind_uuid(series_id.0);
                format!("DELETE FROM comic_chapters WHERE series_id = {p}")
            }
        };
        b.exec_stmt(sql, &self.db).await.map_err(db_err)?;
        Ok(())
    }
}
