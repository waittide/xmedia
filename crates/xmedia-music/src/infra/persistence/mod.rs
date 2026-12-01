pub(crate) mod models;
pub mod repositories;

use toasty::Db;
use toasty::schema::{Model, ModelSet};
use tracing::info;
use xmedia_core::domain::error::DomainResult;
use xmedia_core::infra::persistence::{ensure_sql_index, push_model_set, sql_table_exists};

use models::{
    MusicAlbumModel, MusicArtistModel, MusicBookmarkModel, MusicPlayQueueModel, MusicPlayStatModel,
    MusicPlaylistModel, MusicRatingModel, MusicScrobbleModel, MusicStarredModel, MusicTrackModel,
    MusicTrackTagModel,
};

pub async fn ensure_music_indexes(db: &mut Db) -> DomainResult<()> {
    for (idx, spec) in [
        ("idx_music_tracks_cover_key", "music_tracks (cover_key)"),
        ("idx_music_albums_cover_key", "music_albums (cover_key)"),
    ] {
        ensure_sql_index(db, idx, spec).await?;
    }
    Ok(())
}

pub fn register_music_models(set: &mut ModelSet) {
    <MusicArtistModel as Model>::register(set);
    <MusicAlbumModel as Model>::register(set);
    <MusicTrackModel as Model>::register(set);
    <MusicPlaylistModel as Model>::register(set);
    <MusicStarredModel as Model>::register(set);
    <MusicRatingModel as Model>::register(set);
    <MusicPlayStatModel as Model>::register(set);
    <MusicScrobbleModel as Model>::register(set);
    <MusicPlayQueueModel as Model>::register(set);
    <MusicBookmarkModel as Model>::register(set);
    <MusicTrackTagModel as Model>::register(set);
}

pub async fn ensure_music_schema(db: &mut Db, database_url: &str) -> DomainResult<()> {
    if !sql_table_exists(db, "music_tracks").await {
        info!("initializing music database schema via toasty");
        let mut set = ModelSet::new();
        register_music_models(&mut set);
        push_model_set(database_url, "music database", set).await?;
        if sql_table_exists(db, "music_tracks").await {
            ensure_music_indexes(db).await?;
        }
        return Ok(());
    }

    let mut missing = ModelSet::new();
    let mut labels = Vec::new();
    if !sql_table_exists(db, "music_artists").await {
        <MusicArtistModel as Model>::register(&mut missing);
        labels.push("music_artists");
    }
    if !sql_table_exists(db, "music_albums").await {
        <MusicAlbumModel as Model>::register(&mut missing);
        labels.push("music_albums");
    }
    if !sql_table_exists(db, "music_playlists").await {
        <MusicPlaylistModel as Model>::register(&mut missing);
        labels.push("music_playlists");
    }
    if !sql_table_exists(db, "music_starred_items").await {
        <MusicStarredModel as Model>::register(&mut missing);
        labels.push("music_starred_items");
    }
    if !sql_table_exists(db, "music_ratings").await {
        <MusicRatingModel as Model>::register(&mut missing);
        labels.push("music_ratings");
    }
    if !sql_table_exists(db, "music_play_stats").await {
        <MusicPlayStatModel as Model>::register(&mut missing);
        labels.push("music_play_stats");
    }
    if !sql_table_exists(db, "music_scrobbles").await {
        <MusicScrobbleModel as Model>::register(&mut missing);
        labels.push("music_scrobbles");
    }
    if !sql_table_exists(db, "music_play_queues").await {
        <MusicPlayQueueModel as Model>::register(&mut missing);
        labels.push("music_play_queues");
    }
    if !sql_table_exists(db, "music_bookmarks").await {
        <MusicBookmarkModel as Model>::register(&mut missing);
        labels.push("music_bookmarks");
    }
    if !sql_table_exists(db, "music_track_tags").await {
        <MusicTrackTagModel as Model>::register(&mut missing);
        labels.push("music_track_tags");
    }
    if !labels.is_empty() {
        let joined = labels.join(", ");
        info!("migrating music tables ({joined}) via toasty");
        push_model_set(database_url, &joined, missing).await?;
    }
    ensure_music_indexes(db).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;
    use crate::domain::repository::{AlbumScope, MusicCatalogRepository, TrackScope};
    use crate::infra::persistence::repositories::ToastyMusicCatalogRepository;

    #[tokio::test]
    async fn ensure_music_schema_creates_cover_indexes_and_lookup_queries_work() {
        let tmp = TempDir::new().unwrap();
        let db_url = format!("sqlite:{}", tmp.path().join("music_idx.db").display());
        let mut set = ModelSet::new();
        register_music_models(&mut set);
        let mut db = Db::builder().models(set).connect(&db_url).await.unwrap();
        ensure_music_schema(&mut db, &db_url).await.unwrap();
        ensure_music_schema(&mut db, &db_url).await.unwrap();

        let rows = toasty::sql::query(
            "SELECT name FROM sqlite_master WHERE type = 'index' AND name IN ('idx_music_tracks_cover_key', 'idx_music_albums_cover_key')",
        )
        .exec(&mut db)
        .await
        .unwrap();
        assert_eq!(rows.len(), 2);

        let repo = ToastyMusicCatalogRepository::new(db);
        assert!(
            repo.query_tracks(TrackScope::CoverKey("missing.jpg"))
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            repo.query_albums(AlbumScope::CoverKey("missing.jpg"))
                .await
                .unwrap()
                .items
                .is_empty()
        );
    }
}
