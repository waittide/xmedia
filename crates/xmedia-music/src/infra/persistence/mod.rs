pub mod repositories;

use xmedia_core::Db;
use xmedia_core::domain::error::DomainResult;
use xmedia_core::infra::persistence::{
    SqlColType, SqlTableCol, ensure_sql_index, ensure_sql_table,
};

pub async fn ensure_music_indexes(db: &Db) -> DomainResult<()> {
    for (idx, spec) in [
        ("idx_music_tracks_cover_key", "music_tracks (cover_key)"),
        ("idx_music_albums_cover_key", "music_albums (cover_key)"),
    ] {
        ensure_sql_index(db, idx, spec).await?;
    }
    Ok(())
}

pub async fn ensure_music_schema(db: &Db) -> DomainResult<()> {
    ensure_sql_table(
        db,
        "music_artists",
        &[
            SqlTableCol::pk("id", SqlColType::Uuid),
            SqlTableCol::not_null("name", SqlColType::Text),
            SqlTableCol::unique("name_lower", SqlColType::VarChar),
            SqlTableCol::not_null("is_album_artist", SqlColType::Bool),
            SqlTableCol::not_null("is_track_artist", SqlColType::Bool),
            SqlTableCol::not_null("album_count", SqlColType::BigInt),
            SqlTableCol::not_null("track_count", SqlColType::BigInt),
            SqlTableCol::nullable("cover_key", SqlColType::VarChar),
            SqlTableCol::not_null("created_at", SqlColType::Timestamp),
            SqlTableCol::not_null("updated_at", SqlColType::Timestamp),
        ],
        &[],
    )
    .await?;

    ensure_sql_table(
        db,
        "music_albums",
        &[
            SqlTableCol::pk("id", SqlColType::Uuid),
            SqlTableCol::not_null("library_id", SqlColType::Uuid),
            SqlTableCol::unique("album_key", SqlColType::VarChar),
            SqlTableCol::not_null("title", SqlColType::Text),
            SqlTableCol::not_null("album_artist_id", SqlColType::Uuid),
            SqlTableCol::not_null("album_artist_name", SqlColType::Text),
            SqlTableCol::nullable("year", SqlColType::BigInt),
            SqlTableCol::nullable("genre", SqlColType::Text),
            SqlTableCol::not_null("disc_count", SqlColType::BigInt),
            SqlTableCol::not_null("track_count", SqlColType::BigInt),
            SqlTableCol::not_null("duration_secs", SqlColType::BigInt),
            SqlTableCol::not_null("is_compilation", SqlColType::Bool),
            SqlTableCol::nullable("cover_key", SqlColType::VarChar),
            SqlTableCol::not_null("created_at", SqlColType::Timestamp),
            SqlTableCol::not_null("updated_at", SqlColType::Timestamp),
        ],
        &[
            ("idx_music_albums_library_id", "library_id"),
            ("idx_music_albums_album_artist_id", "album_artist_id"),
            ("idx_music_albums_cover_key", "cover_key"),
        ],
    )
    .await?;

    ensure_sql_table(
        db,
        "music_tracks",
        &[
            SqlTableCol::pk("id", SqlColType::Uuid),
            SqlTableCol::not_null("library_id", SqlColType::Uuid),
            SqlTableCol::not_null("album_id", SqlColType::Uuid),
            SqlTableCol::not_null("artist_id", SqlColType::Uuid),
            SqlTableCol::not_null("album_artist_id", SqlColType::Uuid),
            SqlTableCol::not_null("title", SqlColType::Text),
            SqlTableCol::not_null("artist_name", SqlColType::Text),
            SqlTableCol::not_null("album_artist_name", SqlColType::Text),
            SqlTableCol::not_null("album_title", SqlColType::Text),
            SqlTableCol::nullable("track_number", SqlColType::BigInt),
            SqlTableCol::nullable("disc_number", SqlColType::BigInt),
            SqlTableCol::nullable("year", SqlColType::BigInt),
            SqlTableCol::nullable("genre", SqlColType::Text),
            SqlTableCol::not_null("duration_secs", SqlColType::BigInt),
            SqlTableCol::nullable("bit_rate_kbps", SqlColType::BigInt),
            SqlTableCol::nullable("sample_rate_hz", SqlColType::BigInt),
            SqlTableCol::nullable("bit_depth", SqlColType::BigInt),
            SqlTableCol::nullable("channels", SqlColType::BigInt),
            SqlTableCol::not_null("format", SqlColType::VarChar),
            SqlTableCol::not_null("file_size", SqlColType::BigInt),
            SqlTableCol::not_null("file_hash", SqlColType::Text),
            SqlTableCol::not_null("replay_gain", SqlColType::Text),
            SqlTableCol::not_null("has_embedded_lyrics", SqlColType::Bool),
            SqlTableCol::not_null("has_sidecar_lyrics", SqlColType::Bool),
            SqlTableCol::not_null("is_compilation", SqlColType::Bool),
            SqlTableCol::nullable("cover_key", SqlColType::VarChar),
            SqlTableCol::not_null("source", SqlColType::Text),
            SqlTableCol::not_null("is_missing", SqlColType::Bool),
            SqlTableCol::not_null("created_at", SqlColType::Timestamp),
            SqlTableCol::not_null("updated_at", SqlColType::Timestamp),
        ],
        &[
            ("idx_music_tracks_library_id", "library_id"),
            ("idx_music_tracks_album_id", "album_id"),
            ("idx_music_tracks_artist_id", "artist_id"),
            ("idx_music_tracks_album_artist_id", "album_artist_id"),
            ("idx_music_tracks_format", "format"),
            ("idx_music_tracks_cover_key", "cover_key"),
            ("idx_music_tracks_is_missing", "is_missing"),
        ],
    )
    .await?;

    ensure_sql_table(
        db,
        "music_playlists",
        &[
            SqlTableCol::pk("id", SqlColType::Uuid),
            SqlTableCol::not_null("owner_id", SqlColType::Uuid),
            SqlTableCol::not_null("owner_username", SqlColType::Text),
            SqlTableCol::not_null("name", SqlColType::Text),
            SqlTableCol::nullable("comment", SqlColType::Text),
            SqlTableCol::not_null("is_public", SqlColType::Bool),
            SqlTableCol::not_null("track_ids", SqlColType::Text),
            SqlTableCol::not_null("created_at", SqlColType::Timestamp),
            SqlTableCol::not_null("updated_at", SqlColType::Timestamp),
        ],
        &[
            ("idx_music_playlists_owner_id", "owner_id"),
            ("idx_music_playlists_is_public", "is_public"),
        ],
    )
    .await?;

    ensure_sql_table(
        db,
        "music_starred_items",
        &[
            SqlTableCol::pk("star_key", SqlColType::VarChar),
            SqlTableCol::not_null("user_id", SqlColType::Uuid),
            SqlTableCol::not_null("kind", SqlColType::VarChar),
            SqlTableCol::not_null("target_id", SqlColType::Uuid),
            SqlTableCol::not_null("starred_at", SqlColType::Timestamp),
        ],
        &[
            ("idx_music_starred_items_user_id", "user_id"),
            ("idx_music_starred_items_target_id", "target_id"),
        ],
    )
    .await?;

    ensure_sql_table(
        db,
        "music_ratings",
        &[
            SqlTableCol::pk("rating_key", SqlColType::VarChar),
            SqlTableCol::not_null("user_id", SqlColType::Uuid),
            SqlTableCol::not_null("kind", SqlColType::VarChar),
            SqlTableCol::not_null("target_id", SqlColType::Uuid),
            SqlTableCol::not_null("rating", SqlColType::BigInt),
            SqlTableCol::not_null("updated_at", SqlColType::Timestamp),
        ],
        &[
            ("idx_music_ratings_user_id", "user_id"),
            ("idx_music_ratings_target_id", "target_id"),
        ],
    )
    .await?;

    ensure_sql_table(
        db,
        "music_play_stats",
        &[
            SqlTableCol::pk("stat_key", SqlColType::VarChar),
            SqlTableCol::not_null("user_id", SqlColType::Uuid),
            SqlTableCol::not_null("track_id", SqlColType::Uuid),
            SqlTableCol::not_null("album_id", SqlColType::Uuid),
            SqlTableCol::not_null("play_count", SqlColType::BigInt),
            SqlTableCol::not_null("last_played_at", SqlColType::Timestamp),
        ],
        &[
            ("idx_music_play_stats_user_id", "user_id"),
            ("idx_music_play_stats_track_id", "track_id"),
            ("idx_music_play_stats_album_id", "album_id"),
        ],
    )
    .await?;

    ensure_sql_table(
        db,
        "music_scrobbles",
        &[
            SqlTableCol::pk("id", SqlColType::Uuid),
            SqlTableCol::not_null("user_id", SqlColType::Uuid),
            SqlTableCol::not_null("track_id", SqlColType::Uuid),
            SqlTableCol::not_null("played_at", SqlColType::Timestamp),
        ],
        &[
            ("idx_music_scrobbles_user_id", "user_id"),
            ("idx_music_scrobbles_track_id", "track_id"),
        ],
    )
    .await?;

    ensure_sql_table(
        db,
        "music_play_queues",
        &[
            SqlTableCol::pk("user_id", SqlColType::Uuid),
            SqlTableCol::not_null("track_ids", SqlColType::Text),
            SqlTableCol::nullable("current_track_id", SqlColType::Uuid),
            SqlTableCol::not_null("position_ms", SqlColType::BigInt),
            SqlTableCol::not_null("changed_by", SqlColType::Text),
            SqlTableCol::not_null("updated_at", SqlColType::Timestamp),
        ],
        &[],
    )
    .await?;

    ensure_sql_table(
        db,
        "music_bookmarks",
        &[
            SqlTableCol::pk("bookmark_key", SqlColType::VarChar),
            SqlTableCol::not_null("user_id", SqlColType::Uuid),
            SqlTableCol::not_null("track_id", SqlColType::Uuid),
            SqlTableCol::not_null("position_ms", SqlColType::BigInt),
            SqlTableCol::nullable("comment", SqlColType::Text),
            SqlTableCol::not_null("created_at", SqlColType::Timestamp),
            SqlTableCol::not_null("updated_at", SqlColType::Timestamp),
        ],
        &[
            ("idx_music_bookmarks_user_id", "user_id"),
            ("idx_music_bookmarks_track_id", "track_id"),
        ],
    )
    .await?;

    ensure_sql_table(
        db,
        "music_track_tags",
        &[
            SqlTableCol::pk("composite_key", SqlColType::VarChar),
            SqlTableCol::not_null("track_id", SqlColType::Uuid),
            SqlTableCol::not_null("tag_lower", SqlColType::VarChar),
            SqlTableCol::not_null("tag", SqlColType::Text),
            SqlTableCol::not_null("created_at", SqlColType::Timestamp),
        ],
        &[
            ("idx_music_track_tags_track_id", "track_id"),
            ("idx_music_track_tags_tag_lower", "tag_lower"),
        ],
    )
    .await?;

    ensure_music_indexes(db).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;
    use crate::domain::repository::{AlbumScope, MusicCatalogRepository, TrackScope};
    use crate::infra::persistence::repositories::SqlxMusicCatalogRepository;

    #[tokio::test]
    async fn ensure_music_schema_creates_cover_indexes_and_lookup_queries_work() {
        let tmp = TempDir::new().unwrap();
        let db_url = format!("sqlite:{}", tmp.path().join("music_idx.db").display());
        let db = Db::connect(&db_url).await.unwrap();
        ensure_music_schema(&db).await.unwrap();
        ensure_music_schema(&db).await.unwrap();

        let rows = db
            .exec_raw_query(
                "SELECT name FROM sqlite_master WHERE type = 'index' AND name IN ('idx_music_tracks_cover_key', 'idx_music_albums_cover_key')",
            )
            .await
            .unwrap();
        assert_eq!(rows.len(), 2);

        let repo = SqlxMusicCatalogRepository::new(db);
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
