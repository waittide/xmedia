pub(crate) mod models;
pub mod repositories;

use toasty::Db;
use toasty::schema::{Model, ModelSet};
use tracing::info;
use xmedia_core::domain::error::DomainResult;
use xmedia_core::infra::persistence::{
    SqlColumnSpec, ensure_sql_columns, ensure_sql_index, push_model_set, sql_table_exists,
};

use models::{
    VideoFavoriteModel, VideoItemModel, VideoProgressModel, VideoShelfModel, VideoShowModel,
};

pub async fn ensure_video_indexes(db: &mut Db) -> DomainResult<()> {
    for (idx, spec) in [
        ("idx_video_items_poster_key", "video_items (poster_key)"),
        ("idx_video_shows_poster_key", "video_shows (poster_key)"),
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

pub fn register_video_models(set: &mut ModelSet) {
    <VideoShowModel as Model>::register(set);
    <VideoItemModel as Model>::register(set);
    <VideoProgressModel as Model>::register(set);
    <VideoFavoriteModel as Model>::register(set);
    <VideoShelfModel as Model>::register(set);
}

const VIDEO_SHOWS_LEGACY_COLUMNS: &[SqlColumnSpec] = &[
    SqlColumnSpec::new(
        "source_kind",
        "TEXT NOT NULL DEFAULT 'local'",
        "TEXT NOT NULL DEFAULT 'local'",
        "VARCHAR(64) NOT NULL DEFAULT 'local'",
    ),
    SqlColumnSpec::uuid_nullable("online_source_id"),
    SqlColumnSpec::text_nullable("online_item_id"),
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

pub async fn ensure_video_schema(db: &mut Db, database_url: &str) -> DomainResult<()> {
    if !sql_table_exists(db, "video_items").await {
        info!("initializing video database schema via toasty");
        let mut set = ModelSet::new();
        register_video_models(&mut set);
        push_model_set(database_url, "video database", set).await?;
        if sql_table_exists(db, "video_items").await {
            ensure_video_indexes(db).await?;
        }
        return Ok(());
    }

    ensure_sql_columns(db, "video_items", VIDEO_ITEMS_LEGACY_COLUMNS).await?;

    let mut missing = ModelSet::new();
    let mut labels = Vec::new();
    if !sql_table_exists(db, "video_shows").await {
        <VideoShowModel as Model>::register(&mut missing);
        labels.push("video_shows");
    } else {
        ensure_sql_columns(db, "video_shows", VIDEO_SHOWS_LEGACY_COLUMNS).await?;
    }
    if !sql_table_exists(db, "video_watch_progress").await {
        <VideoProgressModel as Model>::register(&mut missing);
        labels.push("video_watch_progress");
    }
    if !sql_table_exists(db, "video_favorites").await {
        <VideoFavoriteModel as Model>::register(&mut missing);
        labels.push("video_favorites");
    }
    if !sql_table_exists(db, "video_shelves").await {
        <VideoShelfModel as Model>::register(&mut missing);
        labels.push("video_shelves");
    }
    if !labels.is_empty() {
        let joined = labels.join(", ");
        info!("migrating video tables ({joined}) via toasty");
        push_model_set(database_url, &joined, missing).await?;
    }
    ensure_video_indexes(db).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;
    use crate::domain::repository::{ShowScope, VideoCatalogRepository, VideoScope};
    use crate::infra::persistence::repositories::ToastyVideoCatalogRepository;

    #[tokio::test]
    async fn ensure_video_schema_creates_poster_indexes_and_lookup_queries_work() {
        let tmp = TempDir::new().unwrap();
        let db_url = format!("sqlite:{}", tmp.path().join("video_idx.db").display());
        let mut set = ModelSet::new();
        register_video_models(&mut set);
        let mut db = Db::builder().models(set).connect(&db_url).await.unwrap();
        ensure_video_schema(&mut db, &db_url).await.unwrap();
        ensure_video_schema(&mut db, &db_url).await.unwrap();

        let rows = toasty::sql::query(
            "SELECT name FROM sqlite_master WHERE type = 'index' AND name IN ('idx_video_items_poster_key', 'idx_video_shows_poster_key')",
        )
        .exec(&mut db)
        .await
        .unwrap();
        assert_eq!(rows.len(), 2);

        let repo = ToastyVideoCatalogRepository::new(db);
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
        let mut set = ModelSet::new();
        register_video_models(&mut set);
        let mut db = Db::builder().models(set).connect(&db_url).await.unwrap();

        ensure_video_schema(&mut db, &db_url).await.unwrap();
        toasty::sql::statement(r#"DROP TABLE "video_shows""#)
            .exec(&mut db)
            .await
            .unwrap();
        toasty::sql::statement(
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
        .exec(&mut db)
        .await
        .unwrap();

        ensure_video_schema(&mut db, &db_url).await.unwrap();
        ensure_video_schema(&mut db, &db_url).await.unwrap();

        assert!(VideoShowModel::all().limit(1).exec(&mut db).await.is_ok());
    }
}
