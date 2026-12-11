pub mod repositories;

use xmedia_core::domain::error::DomainResult;
use xmedia_core::infra::persistence::{
    Db, SqlColType, SqlColumnSpec, SqlTableCol, ensure_sql_columns, ensure_sql_index,
    ensure_sql_table, sql_table_exists,
};

pub async fn ensure_video_indexes(db: &Db) -> DomainResult<()> {
    for (idx, spec) in [
        ("idx_video_items_poster_key", "video_items (poster_key)"),
        ("idx_video_shows_poster_key", "video_shows (poster_key)"),
        (
            "idx_video_shows_online_source_id",
            "video_shows (online_source_id)",
        ),
        (
            "idx_video_shows_online_tracked",
            "video_shows (online_source_id, online_item_id)",
        ),
        (
            "idx_video_items_library_show",
            "video_items (library_id, show_id)",
        ),
        (
            "idx_video_items_show_missing",
            "video_items (show_id, is_missing)",
        ),
        (
            "idx_video_favorites_kind_target",
            "video_favorites (kind, target_id)",
        ),
    ] {
        ensure_sql_index(db, idx, spec).await?;
    }
    Ok(())
}

const VIDEO_SHOWS_LEGACY_COLUMNS: &[SqlColumnSpec] = &[
    SqlColumnSpec::new(
        "source_kind",
        "TEXT NOT NULL DEFAULT 'local'",
        "TEXT NOT NULL DEFAULT 'local'",
        "VARCHAR(64) NOT NULL DEFAULT 'local'",
    ),
    SqlColumnSpec::uuid_nullable("online_source_id"),
    SqlColumnSpec::varchar_nullable("online_item_id"),
    SqlColumnSpec::text_nullable("online_detail_url"),
    SqlColumnSpec::text_nullable("original_title"),
    SqlColumnSpec::real_nullable("rating"),
    SqlColumnSpec::text_nullable("studio"),
    SqlColumnSpec::text_nullable("premiered"),
    SqlColumnSpec::text_nullable("content_rating"),
];

const VIDEO_ITEMS_LEGACY_COLUMNS: &[SqlColumnSpec] = &[
    SqlColumnSpec::text_nullable("original_title"),
    SqlColumnSpec::real_nullable("rating"),
    SqlColumnSpec::text_nullable("studio"),
    SqlColumnSpec::text_nullable("premiered"),
    SqlColumnSpec::text_nullable("content_rating"),
];

pub async fn ensure_video_schema(db: &Db) -> DomainResult<()> {
    let shows_existed = sql_table_exists(db, "video_shows").await;
    let items_existed = sql_table_exists(db, "video_items").await;

    ensure_sql_table(
        db,
        "video_shows",
        &[
            SqlTableCol::pk("id", SqlColType::Uuid),
            SqlTableCol::not_null("library_id", SqlColType::Uuid),
            SqlTableCol::unique("show_key", SqlColType::VarChar),
            SqlTableCol::not_null("source_kind", SqlColType::VarChar),
            SqlTableCol::nullable("online_source_id", SqlColType::Uuid),
            SqlTableCol::nullable("online_item_id", SqlColType::VarChar),
            SqlTableCol::nullable("online_detail_url", SqlColType::Text),
            SqlTableCol::not_null("title", SqlColType::Text),
            SqlTableCol::nullable("original_title", SqlColType::Text),
            SqlTableCol::not_null("summary", SqlColType::Text),
            SqlTableCol::nullable("year", SqlColType::BigInt),
            SqlTableCol::nullable("rating", SqlColType::Double),
            SqlTableCol::nullable("studio", SqlColType::Text),
            SqlTableCol::nullable("premiered", SqlColType::Text),
            SqlTableCol::nullable("content_rating", SqlColType::Text),
            SqlTableCol::not_null("genres", SqlColType::Text),
            SqlTableCol::not_null("tags", SqlColType::Text),
            SqlTableCol::nullable("poster_key", SqlColType::VarChar),
            SqlTableCol::not_null("season_count", SqlColType::BigInt),
            SqlTableCol::not_null("episode_count", SqlColType::BigInt),
            SqlTableCol::not_null("created_at", SqlColType::Timestamp),
            SqlTableCol::not_null("updated_at", SqlColType::Timestamp),
        ],
        &[("idx_video_shows_library_id", "library_id")],
    )
    .await?;

    ensure_sql_table(
        db,
        "video_items",
        &[
            SqlTableCol::pk("id", SqlColType::Uuid),
            SqlTableCol::not_null("library_id", SqlColType::Uuid),
            SqlTableCol::nullable("show_id", SqlColType::Uuid),
            SqlTableCol::nullable("show_title", SqlColType::Text),
            SqlTableCol::nullable("season_number", SqlColType::BigInt),
            SqlTableCol::nullable("episode_number", SqlColType::BigInt),
            SqlTableCol::not_null("title", SqlColType::Text),
            SqlTableCol::nullable("original_title", SqlColType::Text),
            SqlTableCol::not_null("summary", SqlColType::Text),
            SqlTableCol::nullable("year", SqlColType::BigInt),
            SqlTableCol::nullable("rating", SqlColType::Double),
            SqlTableCol::nullable("studio", SqlColType::Text),
            SqlTableCol::nullable("premiered", SqlColType::Text),
            SqlTableCol::nullable("content_rating", SqlColType::Text),
            SqlTableCol::not_null("genres", SqlColType::Text),
            SqlTableCol::not_null("tags", SqlColType::Text),
            SqlTableCol::not_null("container", SqlColType::VarChar),
            SqlTableCol::not_null("file_size", SqlColType::BigInt),
            SqlTableCol::not_null("file_hash", SqlColType::VarChar),
            SqlTableCol::not_null("duration_secs", SqlColType::BigInt),
            SqlTableCol::nullable("bit_rate_kbps", SqlColType::BigInt),
            SqlTableCol::nullable("width", SqlColType::BigInt),
            SqlTableCol::nullable("height", SqlColType::BigInt),
            SqlTableCol::nullable("video_codec", SqlColType::VarChar),
            SqlTableCol::not_null("audio_streams", SqlColType::Text),
            SqlTableCol::not_null("subtitle_streams", SqlColType::Text),
            SqlTableCol::nullable("poster_key", SqlColType::VarChar),
            SqlTableCol::not_null("source", SqlColType::Text),
            SqlTableCol::not_null("is_missing", SqlColType::Bool),
            SqlTableCol::not_null("created_at", SqlColType::Timestamp),
            SqlTableCol::not_null("updated_at", SqlColType::Timestamp),
        ],
        &[
            ("idx_video_items_library_id", "library_id"),
            ("idx_video_items_show_id", "show_id"),
        ],
    )
    .await?;

    ensure_sql_table(
        db,
        "video_watch_progress",
        &[
            SqlTableCol::pk("progress_key", SqlColType::VarChar),
            SqlTableCol::not_null("user_id", SqlColType::Uuid),
            SqlTableCol::not_null("video_id", SqlColType::Uuid),
            SqlTableCol::not_null("position_ms", SqlColType::BigInt),
            SqlTableCol::not_null("duration_secs", SqlColType::BigInt),
            SqlTableCol::not_null("completed", SqlColType::Bool),
            SqlTableCol::nullable("selected_audio_stream", SqlColType::BigInt),
            SqlTableCol::nullable("selected_subtitle", SqlColType::Text),
            SqlTableCol::not_null("updated_at", SqlColType::Timestamp),
        ],
        &[
            ("idx_video_watch_progress_user_id", "user_id"),
            ("idx_video_watch_progress_video_id", "video_id"),
        ],
    )
    .await?;

    ensure_sql_table(
        db,
        "video_favorites",
        &[
            SqlTableCol::pk("fav_key", SqlColType::VarChar),
            SqlTableCol::not_null("user_id", SqlColType::Uuid),
            SqlTableCol::not_null("kind", SqlColType::VarChar),
            SqlTableCol::not_null("target_id", SqlColType::Uuid),
            SqlTableCol::not_null("created_at", SqlColType::Timestamp),
        ],
        &[("idx_video_favorites_user_id", "user_id")],
    )
    .await?;

    ensure_sql_table(
        db,
        "video_shelves",
        &[
            SqlTableCol::pk("id", SqlColType::Uuid),
            SqlTableCol::not_null("user_id", SqlColType::Uuid),
            SqlTableCol::not_null("name", SqlColType::Text),
            SqlTableCol::not_null("description", SqlColType::Text),
            SqlTableCol::not_null("video_ids", SqlColType::Text),
            SqlTableCol::not_null("created_at", SqlColType::Timestamp),
            SqlTableCol::not_null("updated_at", SqlColType::Timestamp),
        ],
        &[("idx_video_shelves_user_id", "user_id")],
    )
    .await?;

    if shows_existed {
        ensure_sql_columns(db, "video_shows", VIDEO_SHOWS_LEGACY_COLUMNS).await?;
    }
    if items_existed {
        ensure_sql_columns(db, "video_items", VIDEO_ITEMS_LEGACY_COLUMNS).await?;
    }
    ensure_video_indexes(db).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;
    use crate::domain::repository::{ShowScope, VideoCatalogRepository, VideoScope};
    use crate::domain::video::ShowQueryFilter;
    use crate::infra::persistence::repositories::SqlxVideoCatalogRepository;

    #[tokio::test]
    async fn ensure_video_schema_creates_poster_indexes_and_lookup_queries_work() {
        let tmp = TempDir::new().unwrap();
        let db_url = format!("sqlite:{}", tmp.path().join("video_idx.db").display());
        let db = Db::connect(&db_url).await.unwrap();
        ensure_video_schema(&db).await.unwrap();
        ensure_video_schema(&db).await.unwrap();

        let rows = db
            .exec_raw_query(
                "SELECT name FROM sqlite_master WHERE type = 'index' AND name IN ('idx_video_items_poster_key', 'idx_video_shows_poster_key')",
            )
            .await
            .unwrap();
        assert_eq!(rows.len(), 2);

        let repo = SqlxVideoCatalogRepository::new(db);
        assert!(
            repo.query_videos(VideoScope::PosterKey("missing.jpg"))
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            repo.query_shows(ShowScope::PosterKey("missing.jpg"))
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn ensure_video_schema_migrates_legacy_video_shows_missing_columns() {
        let tmp = TempDir::new().unwrap();
        let db_url = format!("sqlite:{}", tmp.path().join("legacy_video.db").display());
        let db = Db::connect(&db_url).await.unwrap();

        ensure_video_schema(&db).await.unwrap();
        db.exec_raw_stmt(r#"DROP TABLE "video_shows""#)
            .await
            .unwrap();
        db.exec_raw_stmt(
            r#"CREATE TABLE "video_shows" (
                "id" BLOB NOT NULL PRIMARY KEY,
                "library_id" BLOB NOT NULL,
                "show_key" TEXT NOT NULL UNIQUE,
                "title" TEXT NOT NULL,
                "summary" TEXT NOT NULL,
                "year" BIGINT,
                "genres" TEXT NOT NULL,
                "tags" TEXT NOT NULL,
                "poster_key" TEXT,
                "season_count" BIGINT NOT NULL,
                "episode_count" BIGINT NOT NULL,
                "created_at" TEXT NOT NULL,
                "updated_at" TEXT NOT NULL
            )"#,
        )
        .await
        .unwrap();

        ensure_video_schema(&db).await.unwrap();
        ensure_video_schema(&db).await.unwrap();

        let repo = SqlxVideoCatalogRepository::new(db);
        assert!(
            repo.query_shows(ShowScope::Filter(&ShowQueryFilter::default()))
                .await
                .is_ok()
        );
    }
}
