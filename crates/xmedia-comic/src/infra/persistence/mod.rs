pub(crate) mod models;
pub mod repositories;
mod source_repository;

use toasty::Db;
use toasty::schema::{Model, ModelSet};
use tracing::info;
use xmedia_core::domain::error::DomainResult;
use xmedia_core::infra::persistence::{
    SqlColumnSpec, ensure_sql_columns, ensure_sql_index, push_model_set, sql_table_exists,
};

use models::{
    ComicBookmarkModel, ComicChapterModel, ComicChapterProgressModel, ComicFavoriteSeriesModel,
    ComicSeriesModel, ComicSeriesReaderPrefModel, ComicShelfModel,
};

pub async fn ensure_comic_indexes(db: &mut Db) -> DomainResult<()> {
    for (idx, spec) in [
        ("idx_comic_series_cover_path", "comic_series (cover_path)"),
        (
            "idx_comic_chapters_cover_path",
            "comic_chapters (cover_path)",
        ),
        (
            "idx_comic_series_online_lookup",
            "comic_series (online_source_id, online_comic_url)",
        ),
        (
            "idx_comic_chapters_online_lookup",
            "comic_chapters (series_id, online_chapter_url)",
        ),
        (
            "idx_comic_series_library_title",
            "comic_series (library_id, sort_title)",
        ),
    ] {
        ensure_sql_index(db, idx, spec).await?;
    }
    Ok(())
}

pub fn register_comic_models(set: &mut ModelSet) {
    <ComicSeriesModel as Model>::register(set);
    <ComicChapterModel as Model>::register(set);
    <ComicChapterProgressModel as Model>::register(set);
    <ComicSeriesReaderPrefModel as Model>::register(set);
    <ComicFavoriteSeriesModel as Model>::register(set);
    <ComicShelfModel as Model>::register(set);
    <ComicBookmarkModel as Model>::register(set);
}

const COMIC_SERIES_LEGACY_COLUMNS: &[SqlColumnSpec] = &[
    SqlColumnSpec::new(
        "cover_is_custom",
        "BOOLEAN NOT NULL DEFAULT 0",
        "BOOLEAN NOT NULL DEFAULT FALSE",
        "TINYINT(1) NOT NULL DEFAULT 0",
    ),
    SqlColumnSpec::new(
        "source_kind",
        "TEXT NOT NULL DEFAULT 'local'",
        "TEXT NOT NULL DEFAULT 'local'",
        "VARCHAR(64) NOT NULL DEFAULT 'local'",
    ),
    SqlColumnSpec::uuid_nullable("online_source_id"),
    SqlColumnSpec::text_nullable("online_comic_url"),
    SqlColumnSpec::text_nullable("online_meta"),
];

const COMIC_CHAPTERS_LEGACY_COLUMNS: &[SqlColumnSpec] = &[
    SqlColumnSpec::new(
        "source_kind",
        "TEXT NOT NULL DEFAULT 'local'",
        "TEXT NOT NULL DEFAULT 'local'",
        "VARCHAR(64) NOT NULL DEFAULT 'local'",
    ),
    SqlColumnSpec::uuid_nullable("online_source_id"),
    SqlColumnSpec::text_nullable("online_chapter_url"),
    SqlColumnSpec::text_nullable("cached_archive_path"),
    SqlColumnSpec::text_nullable("online_meta"),
];

pub async fn ensure_comic_schema(db: &mut Db, database_url: &str) -> DomainResult<()> {
    if !sql_table_exists(db, "comic_series").await {
        info!("initializing comic database schema via toasty");
        let mut set = ModelSet::new();
        register_comic_models(&mut set);
        push_model_set(database_url, "comic database", set).await?;
        if sql_table_exists(db, "comic_series").await {
            ensure_comic_indexes(db).await?;
        }
        return Ok(());
    }

    ensure_sql_columns(db, "comic_series", COMIC_SERIES_LEGACY_COLUMNS).await?;

    let mut missing = ModelSet::new();
    let mut labels = Vec::new();
    if !sql_table_exists(db, "comic_chapters").await {
        <ComicChapterModel as Model>::register(&mut missing);
        labels.push("comic_chapters");
    } else {
        ensure_sql_columns(db, "comic_chapters", COMIC_CHAPTERS_LEGACY_COLUMNS).await?;
    }
    if !sql_table_exists(db, "comic_chapter_progresses").await {
        <ComicChapterProgressModel as Model>::register(&mut missing);
        labels.push("comic_chapter_progresses");
    }
    if !sql_table_exists(db, "comic_series_reader_prefs").await {
        <ComicSeriesReaderPrefModel as Model>::register(&mut missing);
        labels.push("comic_series_reader_prefs");
    }
    if !sql_table_exists(db, "comic_favorite_series").await {
        <ComicFavoriteSeriesModel as Model>::register(&mut missing);
        labels.push("comic_favorite_series");
    }
    if !sql_table_exists(db, "comic_shelves").await {
        <ComicShelfModel as Model>::register(&mut missing);
        labels.push("comic_shelves");
    }
    if !sql_table_exists(db, "comic_bookmarks").await {
        <ComicBookmarkModel as Model>::register(&mut missing);
        labels.push("comic_bookmarks");
    }
    if !labels.is_empty() {
        let joined = labels.join(", ");
        info!("migrating comic tables ({joined}) via toasty");
        push_model_set(database_url, &joined, missing).await?;
    }
    ensure_comic_indexes(db).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;
    use uuid::Uuid;

    use super::*;
    use crate::domain::repository::{
        ChapterQuery, ChapterRepository, SeriesQuery, SeriesRepository,
    };
    use crate::infra::persistence::repositories::{
        ToastyChapterRepository, ToastySeriesRepository,
    };

    #[tokio::test]
    async fn ensure_comic_schema_creates_cover_indexes_and_lookup_queries_work() {
        let tmp = TempDir::new().unwrap();
        let db_url = format!("sqlite:{}", tmp.path().join("comic_idx.db").display());
        let mut set = ModelSet::new();
        register_comic_models(&mut set);
        let mut db = Db::builder().models(set).connect(&db_url).await.unwrap();
        ensure_comic_schema(&mut db, &db_url).await.unwrap();
        // Idempotent second run on existing schema
        ensure_comic_schema(&mut db, &db_url).await.unwrap();

        let rows = toasty::sql::query(
            "SELECT name FROM sqlite_master WHERE type = 'index' AND name IN ('idx_comic_series_cover_path', 'idx_comic_chapters_cover_path')",
        )
        .exec(&mut db)
        .await
        .unwrap();
        assert_eq!(rows.len(), 2);

        let now = jiff::Timestamp::now();
        let sid = Uuid::now_v7();
        let lib_id = Uuid::now_v7();
        toasty::create!(ComicSeriesModel {
            id: sid,
            library_id: lib_id,
            title: "Indexed Comic",
            sort_title: "Indexed Comic",
            alt_titles: toasty::Json(vec![]),
            summary: "",
            writers: toasty::Json(vec![]),
            pencillers: toasty::Json(vec![]),
            publisher: None,
            status: "ongoing",
            reading_direction: "rtl",
            age_rating: None,
            genres: toasty::Json(vec![]),
            tags: toasty::Json(vec![]),
            language: None,
            year: None,
            cover_path: Some("cov_abc.webp".into()),
            cover_is_custom: false,
            chapter_count: 1,
            source_kind: "local",
            source_dir: "/comics/indexed",
            online_source_id: None,
            online_comic_url: None,
            online_meta: None,
            metadata_locked: false,
            created_at: now,
            updated_at: now,
        })
        .exec(&mut db)
        .await
        .unwrap();

        let s_repo = ToastySeriesRepository::new(db.clone());
        let c_repo = ToastyChapterRepository::new(db);
        let found = s_repo
            .query(SeriesQuery::CoverKey("cov_abc.webp".into()))
            .await
            .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id.0, sid);
        assert!(
            s_repo
                .query(SeriesQuery::CoverKey("other.webp".into()))
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            c_repo
                .query(ChapterQuery::CoverKey("cov_abc.webp".into()))
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn ensure_comic_schema_migrates_legacy_series_and_chapters_missing_columns() {
        let tmp = TempDir::new().unwrap();
        let db_url = format!("sqlite:{}", tmp.path().join("legacy_comic.db").display());
        let mut set = ModelSet::new();
        register_comic_models(&mut set);
        let mut db = Db::builder().models(set).connect(&db_url).await.unwrap();

        toasty::sql::statement(
            r#"CREATE TABLE "comic_series" (
                "id" BLOB NOT NULL PRIMARY KEY,
                "library_id" BLOB NOT NULL,
                "title" TEXT NOT NULL,
                "sort_title" TEXT NOT NULL,
                "alt_titles" TEXT NOT NULL,
                "summary" TEXT NOT NULL,
                "writers" TEXT NOT NULL,
                "pencillers" TEXT NOT NULL,
                "publisher" TEXT,
                "status" TEXT NOT NULL,
                "reading_direction" TEXT NOT NULL,
                "age_rating" TEXT,
                "genres" TEXT NOT NULL,
                "tags" TEXT NOT NULL,
                "language" TEXT,
                "year" BIGINT,
                "cover_path" TEXT,
                "chapter_count" BIGINT NOT NULL,
                "source_dir" TEXT NOT NULL,
                "metadata_locked" BOOLEAN NOT NULL,
                "created_at" TEXT NOT NULL,
                "updated_at" TEXT NOT NULL
            )"#,
        )
        .exec(&mut db)
        .await
        .unwrap();

        toasty::sql::statement(
            r#"CREATE TABLE "comic_chapters" (
                "id" BLOB NOT NULL PRIMARY KEY,
                "series_id" BLOB NOT NULL,
                "library_id" BLOB NOT NULL,
                "kind" TEXT NOT NULL,
                "number" REAL NOT NULL,
                "volume_number" REAL,
                "title" TEXT NOT NULL,
                "sort_key" TEXT NOT NULL,
                "page_count" BIGINT NOT NULL,
                "source_path" TEXT NOT NULL,
                "file_size" BIGINT NOT NULL,
                "file_hash" TEXT NOT NULL,
                "cover_path" TEXT,
                "summary" TEXT NOT NULL,
                "writers" TEXT NOT NULL,
                "pencillers" TEXT NOT NULL,
                "is_missing" BOOLEAN NOT NULL,
                "created_at" TEXT NOT NULL,
                "updated_at" TEXT NOT NULL
            )"#,
        )
        .exec(&mut db)
        .await
        .unwrap();

        ensure_comic_schema(&mut db, &db_url).await.unwrap();
        ensure_comic_schema(&mut db, &db_url).await.unwrap();

        assert!(ComicSeriesModel::all().limit(1).exec(&mut db).await.is_ok());
        assert!(
            ComicChapterModel::all()
                .limit(1)
                .exec(&mut db)
                .await
                .is_ok()
        );
    }
}
