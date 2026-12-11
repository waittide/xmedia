pub mod repositories;
mod source_repository;

use tracing::info;
use xmedia_core::Db;
use xmedia_core::domain::error::DomainResult;
use xmedia_core::infra::persistence::{
    SqlColType, SqlColumnSpec, SqlTableCol, ensure_sql_columns, ensure_sql_index, ensure_sql_table,
    sql_table_exists,
};

pub async fn ensure_comic_indexes(db: &Db) -> DomainResult<()> {
    for (idx, spec) in [
        ("idx_comic_series_cover_path", "comic_series (cover_path)"),
        (
            "idx_comic_chapters_cover_path",
            "comic_chapters (cover_path)",
        ),
        (
            "idx_comic_series_online_source_id",
            "comic_series (online_source_id)",
        ),
        (
            "idx_comic_chapters_online_source_id",
            "comic_chapters (online_source_id)",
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

const COMIC_SERIES_LEGACY_COLUMNS: &[SqlColumnSpec] = &[
    SqlColumnSpec::new(
        "cover_is_custom",
        "INTEGER NOT NULL DEFAULT 0",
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
    SqlColumnSpec::varchar_nullable("online_comic_url"),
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
    SqlColumnSpec::varchar_nullable("online_chapter_url"),
    SqlColumnSpec::text_nullable("cached_archive_path"),
    SqlColumnSpec::text_nullable("online_meta"),
];

pub async fn ensure_comic_schema(db: &Db) -> DomainResult<()> {
    let series_existed = sql_table_exists(db, "comic_series").await;
    let chapters_existed = sql_table_exists(db, "comic_chapters").await;
    if !series_existed {
        info!("initializing comic database schema");
    }

    ensure_sql_table(
        db,
        "comic_series",
        &[
            SqlTableCol::pk("id", SqlColType::Uuid),
            SqlTableCol::not_null("library_id", SqlColType::Uuid),
            SqlTableCol::not_null("title", SqlColType::Text),
            SqlTableCol::not_null("sort_title", SqlColType::VarChar),
            SqlTableCol::not_null("alt_titles", SqlColType::Text),
            SqlTableCol::not_null("summary", SqlColType::Text),
            SqlTableCol::not_null("writers", SqlColType::Text),
            SqlTableCol::not_null("pencillers", SqlColType::Text),
            SqlTableCol::nullable("publisher", SqlColType::Text),
            SqlTableCol::not_null("status", SqlColType::VarChar),
            SqlTableCol::not_null("reading_direction", SqlColType::VarChar),
            SqlTableCol::nullable("age_rating", SqlColType::VarChar),
            SqlTableCol::not_null("genres", SqlColType::Text),
            SqlTableCol::not_null("tags", SqlColType::Text),
            SqlTableCol::nullable("language", SqlColType::VarChar),
            SqlTableCol::nullable("year", SqlColType::BigInt),
            SqlTableCol::nullable("cover_path", SqlColType::VarChar),
            SqlTableCol::not_null("cover_is_custom", SqlColType::Bool),
            SqlTableCol::not_null("chapter_count", SqlColType::BigInt),
            SqlTableCol::not_null("source_kind", SqlColType::VarChar),
            SqlTableCol::not_null("source_dir", SqlColType::Text),
            SqlTableCol::nullable("online_source_id", SqlColType::Uuid),
            SqlTableCol::nullable("online_comic_url", SqlColType::VarChar),
            SqlTableCol::nullable("online_meta", SqlColType::Text),
            SqlTableCol::not_null("metadata_locked", SqlColType::Bool),
            SqlTableCol::not_null("created_at", SqlColType::Timestamp),
            SqlTableCol::not_null("updated_at", SqlColType::Timestamp),
        ],
        &[("idx_comic_series_library_id", "library_id")],
    )
    .await?;

    ensure_sql_table(
        db,
        "comic_chapters",
        &[
            SqlTableCol::pk("id", SqlColType::Uuid),
            SqlTableCol::not_null("series_id", SqlColType::Uuid),
            SqlTableCol::not_null("library_id", SqlColType::Uuid),
            SqlTableCol::not_null("kind", SqlColType::VarChar),
            SqlTableCol::not_null("number", SqlColType::Double),
            SqlTableCol::nullable("volume_number", SqlColType::Double),
            SqlTableCol::not_null("title", SqlColType::Text),
            SqlTableCol::not_null("sort_key", SqlColType::VarChar),
            SqlTableCol::not_null("page_count", SqlColType::BigInt),
            SqlTableCol::not_null("source_kind", SqlColType::VarChar),
            SqlTableCol::not_null("source_path", SqlColType::Text),
            SqlTableCol::nullable("online_source_id", SqlColType::Uuid),
            SqlTableCol::nullable("online_chapter_url", SqlColType::VarChar),
            SqlTableCol::nullable("cached_archive_path", SqlColType::Text),
            SqlTableCol::nullable("online_meta", SqlColType::Text),
            SqlTableCol::not_null("file_size", SqlColType::BigInt),
            SqlTableCol::not_null("file_hash", SqlColType::VarChar),
            SqlTableCol::nullable("cover_path", SqlColType::VarChar),
            SqlTableCol::not_null("summary", SqlColType::Text),
            SqlTableCol::not_null("writers", SqlColType::Text),
            SqlTableCol::not_null("pencillers", SqlColType::Text),
            SqlTableCol::not_null("is_missing", SqlColType::Bool),
            SqlTableCol::not_null("created_at", SqlColType::Timestamp),
            SqlTableCol::not_null("updated_at", SqlColType::Timestamp),
        ],
        &[
            ("idx_comic_chapters_series_id", "series_id"),
            ("idx_comic_chapters_library_id", "library_id"),
        ],
    )
    .await?;

    ensure_sql_table(
        db,
        "comic_chapter_progresses",
        &[
            SqlTableCol::pk("composite_key", SqlColType::VarChar),
            SqlTableCol::not_null("user_id", SqlColType::Uuid),
            SqlTableCol::not_null("series_id", SqlColType::Uuid),
            SqlTableCol::not_null("chapter_id", SqlColType::Uuid),
            SqlTableCol::not_null("current_page", SqlColType::BigInt),
            SqlTableCol::not_null("total_pages", SqlColType::BigInt),
            SqlTableCol::not_null("is_completed", SqlColType::Bool),
            SqlTableCol::not_null("updated_at", SqlColType::Timestamp),
        ],
        &[
            ("idx_comic_chapter_progresses_user_id", "user_id"),
            ("idx_comic_chapter_progresses_series_id", "series_id"),
            ("idx_comic_chapter_progresses_chapter_id", "chapter_id"),
        ],
    )
    .await?;

    ensure_sql_table(
        db,
        "comic_series_reader_prefs",
        &[
            SqlTableCol::pk("composite_key", SqlColType::VarChar),
            SqlTableCol::not_null("user_id", SqlColType::Uuid),
            SqlTableCol::not_null("series_id", SqlColType::Uuid),
            SqlTableCol::not_null("pref", SqlColType::Text),
            SqlTableCol::not_null("updated_at", SqlColType::Timestamp),
        ],
        &[
            ("idx_comic_series_reader_prefs_user_id", "user_id"),
            ("idx_comic_series_reader_prefs_series_id", "series_id"),
        ],
    )
    .await?;

    ensure_sql_table(
        db,
        "comic_favorite_series",
        &[
            SqlTableCol::pk("composite_key", SqlColType::VarChar),
            SqlTableCol::not_null("user_id", SqlColType::Uuid),
            SqlTableCol::not_null("series_id", SqlColType::Uuid),
            SqlTableCol::not_null("created_at", SqlColType::Timestamp),
        ],
        &[
            ("idx_comic_favorite_series_user_id", "user_id"),
            ("idx_comic_favorite_series_series_id", "series_id"),
        ],
    )
    .await?;

    ensure_sql_table(
        db,
        "comic_shelves",
        &[
            SqlTableCol::pk("id", SqlColType::Uuid),
            SqlTableCol::not_null("user_id", SqlColType::Uuid),
            SqlTableCol::not_null("name", SqlColType::Text),
            SqlTableCol::not_null("description", SqlColType::Text),
            SqlTableCol::not_null("series_ids", SqlColType::Text),
            SqlTableCol::not_null("created_at", SqlColType::Timestamp),
            SqlTableCol::not_null("updated_at", SqlColType::Timestamp),
        ],
        &[("idx_comic_shelves_user_id", "user_id")],
    )
    .await?;

    ensure_sql_table(
        db,
        "comic_bookmarks",
        &[
            SqlTableCol::pk("id", SqlColType::Uuid),
            SqlTableCol::not_null("user_id", SqlColType::Uuid),
            SqlTableCol::not_null("series_id", SqlColType::Uuid),
            SqlTableCol::not_null("chapter_id", SqlColType::Uuid),
            SqlTableCol::not_null("page_number", SqlColType::BigInt),
            SqlTableCol::not_null("title", SqlColType::Text),
            SqlTableCol::not_null("created_at", SqlColType::Timestamp),
        ],
        &[
            ("idx_comic_bookmarks_user_id", "user_id"),
            ("idx_comic_bookmarks_series_id", "series_id"),
            ("idx_comic_bookmarks_chapter_id", "chapter_id"),
        ],
    )
    .await?;

    if series_existed {
        ensure_sql_columns(db, "comic_series", COMIC_SERIES_LEGACY_COLUMNS).await?;
    }
    if chapters_existed {
        ensure_sql_columns(db, "comic_chapters", COMIC_CHAPTERS_LEGACY_COLUMNS).await?;
    }

    ensure_comic_indexes(db).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;
    use uuid::Uuid;
    use xmedia_core::domain::library::LibraryId;

    use super::*;
    use crate::domain::id::SeriesId;
    use crate::domain::repository::{
        ChapterQuery, ChapterRepository, SeriesQuery, SeriesRepository,
    };
    use crate::domain::series::{ReadingDirection, Series, SeriesSource, SeriesStatus};
    use crate::infra::persistence::repositories::{SqlxChapterRepository, SqlxSeriesRepository};

    #[tokio::test]
    async fn ensure_comic_schema_creates_cover_indexes_and_lookup_queries_work() {
        let tmp = TempDir::new().unwrap();
        let db_url = format!("sqlite:{}", tmp.path().join("comic_idx.db").display());
        let db = Db::connect(&db_url).await.unwrap();
        ensure_comic_schema(&db).await.unwrap();
        // Idempotent second run on existing schema
        ensure_comic_schema(&db).await.unwrap();

        let rows = db
            .exec_raw_query(
                "SELECT name FROM sqlite_master WHERE type = 'index' AND name IN ('idx_comic_series_cover_path', 'idx_comic_chapters_cover_path')",
            )
            .await
            .unwrap();
        assert_eq!(rows.len(), 2);

        let now = jiff::Timestamp::now();
        let sid = Uuid::now_v7();
        let lib_id = Uuid::now_v7();
        let s_repo = SqlxSeriesRepository::new(db.clone());
        let c_repo = SqlxChapterRepository::new(db);

        s_repo
            .save(&Series {
                id: SeriesId(sid),
                library_id: LibraryId(lib_id),
                title: "Indexed Comic".into(),
                sort_title: "Indexed Comic".into(),
                alt_titles: vec![],
                summary: String::new(),
                writers: vec![],
                pencillers: vec![],
                publisher: None,
                status: SeriesStatus::Ongoing,
                reading_direction: ReadingDirection::Rtl,
                age_rating: None,
                genres: vec![],
                tags: vec![],
                language: None,
                year: None,
                cover_path: Some("cov_abc.webp".into()),
                cover_is_custom: false,
                chapter_count: 1,
                source: SeriesSource::Local {
                    source_dir: "/comics/indexed".into(),
                },
                metadata_locked: false,
                created_at: now,
                updated_at: now,
            })
            .await
            .unwrap();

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
        let db = Db::connect(&db_url).await.unwrap();

        db.exec_raw_stmt(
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
        .await
        .unwrap();

        db.exec_raw_stmt(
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
        .await
        .unwrap();

        ensure_comic_schema(&db).await.unwrap();
        ensure_comic_schema(&db).await.unwrap();

        let s_repo = SqlxSeriesRepository::new(db.clone());
        let c_repo = SqlxChapterRepository::new(db);
        assert!(s_repo.query(SeriesQuery::All).await.is_ok());
        assert!(
            c_repo
                .query(ChapterQuery::Library(LibraryId(Uuid::now_v7())))
                .await
                .is_ok()
        );
    }
}
