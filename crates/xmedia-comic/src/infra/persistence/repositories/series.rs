use async_trait::async_trait;
use xmedia_core::Db;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::library::LibraryId;
use xmedia_core::infra::persistence::sql::{
    SqlBuilder, SqlValue, row_fields, val_bool, val_i64, val_json, val_opt_i64, val_opt_json,
    val_opt_string, val_opt_uuid, val_string, val_timestamp, val_uuid,
};

use crate::domain::id::SeriesId;
use crate::domain::repository::{SeriesQuery, SeriesRepository};
use crate::domain::series::{OnlineTrackedSeriesMeta, Series, SeriesSource};

use super::db_err;

const SERIES_COLS: &str = "id, library_id, title, sort_title, alt_titles, summary, writers, \
    pencillers, publisher, status, reading_direction, age_rating, genres, tags, language, year, \
    cover_path, cover_is_custom, chapter_count, source_kind, source_dir, online_source_id, \
    online_comic_url, online_meta, metadata_locked, created_at, updated_at";

#[derive(Clone)]
pub struct SqlxSeriesRepository {
    db: Db,
}

impl SqlxSeriesRepository {
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    fn row_to_domain(row: &SqlValue) -> DomainResult<Series> {
        let f = row_fields(row)?;
        if f.len() < 27 {
            return Err(DomainError::Persistence("short comic_series row".into()));
        }

        let source_kind = val_string(&f[19])?;
        let source_dir = val_string(&f[20])?;
        let online_source_id = val_opt_uuid(&f[21])?;
        let online_comic_url = val_opt_string(&f[22])?;
        let online_meta: Option<OnlineTrackedSeriesMeta> = val_opt_json(&f[23])?;

        let source = if source_kind == "online_tracked" {
            let meta = online_meta
                .or_else(|| {
                    Some(OnlineTrackedSeriesMeta {
                        source_id: online_source_id?,
                        comic_url: online_comic_url?,
                        toc_url: String::new(),
                    })
                })
                .unwrap_or(OnlineTrackedSeriesMeta {
                    source_id: uuid::Uuid::nil(),
                    comic_url: String::new(),
                    toc_url: String::new(),
                });
            SeriesSource::OnlineTracked(meta)
        } else {
            SeriesSource::Local { source_dir }
        };

        Ok(Series {
            id: SeriesId(val_uuid(&f[0])?),
            library_id: LibraryId(val_uuid(&f[1])?),
            title: val_string(&f[2])?,
            sort_title: val_string(&f[3])?,
            alt_titles: val_json(&f[4])?,
            summary: val_string(&f[5])?,
            writers: val_json(&f[6])?,
            pencillers: val_json(&f[7])?,
            publisher: val_opt_string(&f[8])?,
            status: val_string(&f[9])?.parse().unwrap_or_default(),
            reading_direction: val_string(&f[10])?.parse().unwrap_or_default(),
            age_rating: val_opt_string(&f[11])?,
            genres: val_json(&f[12])?,
            tags: val_json(&f[13])?,
            language: val_opt_string(&f[14])?,
            year: val_opt_i64(&f[15])?.and_then(|y| i32::try_from(y).ok()),
            cover_path: val_opt_string(&f[16])?,
            cover_is_custom: val_bool(&f[17])?,
            chapter_count: u32::try_from(val_i64(&f[18])?.max(0)).unwrap_or(0),
            source,
            metadata_locked: val_bool(&f[24])?,
            created_at: val_timestamp(&f[25])?,
            updated_at: val_timestamp(&f[26])?,
        })
    }
}

#[async_trait]
impl SeriesRepository for SqlxSeriesRepository {
    async fn query(&self, scope: SeriesQuery) -> DomainResult<Vec<Series>> {
        let mut b = SqlBuilder::new(&self.db);
        let sql = match scope {
            SeriesQuery::Id(id) => {
                let p = b.bind_uuid(id.0);
                format!("SELECT {SERIES_COLS} FROM comic_series WHERE id = {p} LIMIT 1")
            }
            SeriesQuery::LocalDir {
                library_id,
                source_dir,
            } => {
                let p_lib = b.bind_uuid(library_id.0);
                let p_kind = b.bind_str("local");
                let p_dir = b.bind_str(source_dir);
                format!(
                    "SELECT {SERIES_COLS} FROM comic_series \
                     WHERE library_id = {p_lib} AND source_kind = {p_kind} AND source_dir = {p_dir} \
                     LIMIT 1"
                )
            }
            SeriesQuery::OnlineTracked {
                source_id,
                comic_url,
            } => {
                let p_src = b.bind_uuid(source_id);
                let p_url = b.bind_str(comic_url);
                format!(
                    "SELECT {SERIES_COLS} FROM comic_series \
                     WHERE online_source_id = {p_src} AND online_comic_url = {p_url} LIMIT 1"
                )
            }
            SeriesQuery::CoverKey(cover_key) => {
                let clean = cover_key.trim();
                if clean.is_empty() {
                    return Ok(Vec::new());
                }
                let p = b.bind_str(clean);
                format!("SELECT {SERIES_COLS} FROM comic_series WHERE cover_path = {p}")
            }
            SeriesQuery::Library(library_id) => {
                let p = b.bind_uuid(library_id.0);
                format!("SELECT {SERIES_COLS} FROM comic_series WHERE library_id = {p}")
            }
            SeriesQuery::All => format!("SELECT {SERIES_COLS} FROM comic_series"),
        };

        let rows = b.exec_rows(sql, &self.db).await.map_err(db_err)?;
        rows.iter().map(Self::row_to_domain).collect()
    }

    async fn save(&self, s: &Series) -> DomainResult<()> {
        let mut probe = SqlBuilder::new(&self.db);
        let pid = probe.bind_uuid(s.id.0);
        let exists = probe
            .exec_optional_row(
                format!("SELECT 1 FROM comic_series WHERE id = {pid} LIMIT 1"),
                &self.db,
            )
            .await
            .map_err(db_err)?
            .is_some();

        let year_i64 = s.year.map(i64::from);
        let ch_count = i64::from(s.chapter_count);
        let (source_kind, source_dir, online_source_id, online_comic_url, online_meta) = match &s
            .source
        {
            SeriesSource::Local { source_dir } => ("local", source_dir.as_str(), None, None, None),
            SeriesSource::OnlineTracked(meta) => (
                "online_tracked",
                "",
                Some(meta.source_id),
                Some(meta.comic_url.as_str()),
                Some(meta),
            ),
        };

        let mut b = SqlBuilder::new(&self.db);
        if exists {
            let p_lib = b.bind_uuid(s.library_id.0);
            let p_title = b.bind_str(&s.title);
            let p_sort = b.bind_str(&s.sort_title);
            let p_alt = b.bind_json(&s.alt_titles)?;
            let p_summary = b.bind_str(&s.summary);
            let p_writers = b.bind_json(&s.writers)?;
            let p_pencillers = b.bind_json(&s.pencillers)?;
            let p_publisher = b.bind_opt_str(s.publisher.as_deref());
            let p_status = b.bind_str(s.status.to_string());
            let p_dir = b.bind_str(s.reading_direction.to_string());
            let p_age = b.bind_opt_str(s.age_rating.as_deref());
            let p_genres = b.bind_json(&s.genres)?;
            let p_tags = b.bind_json(&s.tags)?;
            let p_lang = b.bind_opt_str(s.language.as_deref());
            let p_year = b.bind_opt_i64(year_i64);
            let p_cover = b.bind_opt_str(s.cover_path.as_deref());
            let p_cover_custom = b.bind_bool(s.cover_is_custom);
            let p_ch_count = b.bind_i64(ch_count);
            let p_src_kind = b.bind_str(source_kind);
            let p_src_dir = b.bind_str(source_dir);
            let p_online_src = b.bind_opt_uuid(online_source_id);
            let p_online_url = b.bind_opt_str(online_comic_url);
            let p_online_meta = b.bind_opt_json(online_meta)?;
            let p_locked = b.bind_bool(s.metadata_locked);
            let p_updated = b.bind_timestamp(s.updated_at);
            let p_id = b.bind_uuid(s.id.0);

            let sql = format!(
                "UPDATE comic_series SET library_id = {p_lib}, title = {p_title}, \
                 sort_title = {p_sort}, alt_titles = {p_alt}, summary = {p_summary}, \
                 writers = {p_writers}, pencillers = {p_pencillers}, publisher = {p_publisher}, \
                 status = {p_status}, reading_direction = {p_dir}, age_rating = {p_age}, \
                 genres = {p_genres}, tags = {p_tags}, language = {p_lang}, year = {p_year}, \
                 cover_path = {p_cover}, cover_is_custom = {p_cover_custom}, \
                 chapter_count = {p_ch_count}, source_kind = {p_src_kind}, \
                 source_dir = {p_src_dir}, online_source_id = {p_online_src}, \
                 online_comic_url = {p_online_url}, online_meta = {p_online_meta}, \
                 metadata_locked = {p_locked}, updated_at = {p_updated} WHERE id = {p_id}"
            );
            b.exec_stmt(sql, &self.db).await.map_err(db_err)?;
        } else {
            let p_id = b.bind_uuid(s.id.0);
            let p_lib = b.bind_uuid(s.library_id.0);
            let p_title = b.bind_str(&s.title);
            let p_sort = b.bind_str(&s.sort_title);
            let p_alt = b.bind_json(&s.alt_titles)?;
            let p_summary = b.bind_str(&s.summary);
            let p_writers = b.bind_json(&s.writers)?;
            let p_pencillers = b.bind_json(&s.pencillers)?;
            let p_publisher = b.bind_opt_str(s.publisher.as_deref());
            let p_status = b.bind_str(s.status.to_string());
            let p_dir = b.bind_str(s.reading_direction.to_string());
            let p_age = b.bind_opt_str(s.age_rating.as_deref());
            let p_genres = b.bind_json(&s.genres)?;
            let p_tags = b.bind_json(&s.tags)?;
            let p_lang = b.bind_opt_str(s.language.as_deref());
            let p_year = b.bind_opt_i64(year_i64);
            let p_cover = b.bind_opt_str(s.cover_path.as_deref());
            let p_cover_custom = b.bind_bool(s.cover_is_custom);
            let p_ch_count = b.bind_i64(ch_count);
            let p_src_kind = b.bind_str(source_kind);
            let p_src_dir = b.bind_str(source_dir);
            let p_online_src = b.bind_opt_uuid(online_source_id);
            let p_online_url = b.bind_opt_str(online_comic_url);
            let p_online_meta = b.bind_opt_json(online_meta)?;
            let p_locked = b.bind_bool(s.metadata_locked);
            let p_created = b.bind_timestamp(s.created_at);
            let p_updated = b.bind_timestamp(s.updated_at);

            let sql = format!(
                "INSERT INTO comic_series ({SERIES_COLS}) VALUES \
                 ({p_id}, {p_lib}, {p_title}, {p_sort}, {p_alt}, {p_summary}, {p_writers}, \
                  {p_pencillers}, {p_publisher}, {p_status}, {p_dir}, {p_age}, {p_genres}, \
                  {p_tags}, {p_lang}, {p_year}, {p_cover}, {p_cover_custom}, {p_ch_count}, \
                  {p_src_kind}, {p_src_dir}, {p_online_src}, {p_online_url}, {p_online_meta}, \
                  {p_locked}, {p_created}, {p_updated})"
            );
            b.exec_stmt(sql, &self.db).await.map_err(db_err)?;
        }
        Ok(())
    }

    async fn delete(&self, id: SeriesId) -> DomainResult<()> {
        let mut b = SqlBuilder::new(&self.db);
        let p = b.bind_uuid(id.0);
        b.exec_stmt(format!("DELETE FROM comic_series WHERE id = {p}"), &self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }
}
