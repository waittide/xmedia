//! Run against disposable databases only. SQLite runs as part of cargo test.
#![cfg(feature = "music")]

use jiff::Timestamp;
use std::collections::HashSet;
use uuid::Uuid;
use xmedia_core::domain::library::{LibraryId, MediaKind};
use xmedia_core::domain::scrape_state::{
    MediaScrapeState, ScrapeStoreRepository, media_scrape_entity_key,
};
use xmedia_core::infra::persistence::{
    Db, ensure_core_schema, repositories::SqlxScrapeStoreRepository,
};
use xmedia_music::domain::catalog::{
    Album, AlbumListQuery, AlbumSpec, ArtistId, AudioFormat, Track, TrackId, TrackSource,
};
use xmedia_music::domain::repository::{AlbumScope, CatalogMutation, MusicCatalogRepository};
use xmedia_music::infra::persistence::repositories::SqlxMusicCatalogRepository;

#[tokio::test]
async fn sqlite() {
    check_backend("sqlite::memory:").await;
}

#[cfg(feature = "db-postgres")]
#[tokio::test]
#[ignore = "requires disposable PostgreSQL"]
async fn postgres() {
    check_backend(&std::env::var("XMEDIA_TEST_POSTGRES_URL").unwrap()).await;
}

#[cfg(feature = "db-mysql")]
#[tokio::test]
#[ignore = "requires disposable MySQL"]
async fn mysql() {
    check_backend(&std::env::var("XMEDIA_TEST_MYSQL_URL").unwrap()).await;
}

async fn check_backend(url: &str) {
    let db = Db::connect(url).await.unwrap();
    for _ in 0..2 {
        ensure_core_schema(&db).await.unwrap();
        xmedia_music::ensure_music_schema(&db).await.unwrap();
        #[cfg(feature = "book")]
        xmedia_book::ensure_book_schema(&db).await.unwrap();
        #[cfg(feature = "comic")]
        xmedia_comic::ensure_comic_schema(&db).await.unwrap();
        #[cfg(feature = "video")]
        xmedia_video::ensure_video_schema(&db).await.unwrap();
    }
    let library_id = LibraryId::new();
    let artist_id = ArtistId::new();
    let now: Timestamp = "2025-01-01T00:00:00Z".parse().unwrap();
    let repo = SqlxMusicCatalogRepository::new(db.clone());
    let (album, _) = Album::reconcile(
        None,
        AlbumSpec {
            library_id,
            raw_title: "专辑",
            album_artist_id: artist_id,
            album_artist_name: "Artist",
            year: Some(2025),
            genre: None,
            is_compilation: false,
            cover_hint: None,
        },
        now,
    );
    repo.save(CatalogMutation::Album(&album)).await.unwrap();
    let mut allowed = HashSet::new();
    for duration_secs in [60, 125, 999] {
        let id = TrackId::new();
        let track = Track {
            id,
            library_id,
            album_id: album.id,
            artist_id,
            album_artist_id: artist_id,
            title: format!("Track {duration_secs}"),
            artist_name: "Artist".into(),
            album_artist_name: album.album_artist_name.clone(),
            album_title: album.title.clone(),
            track_number: None,
            disc_number: None,
            year: None,
            genre: None,
            duration_secs,
            bit_rate_kbps: None,
            sample_rate_hz: None,
            bit_depth: None,
            channels: None,
            format: AudioFormat::Mp3,
            file_size: 1234,
            file_hash: id.0.to_string(),
            replay_gain: Default::default(),
            has_embedded_lyrics: false,
            has_sidecar_lyrics: false,
            is_compilation: false,
            cover_key: None,
            source: TrackSource::Managed {
                storage_key: id.0.to_string(),
                sidecar_lrc_key: None,
            },
            is_missing: false,
            created_at: now,
            updated_at: now,
        };
        repo.save(CatalogMutation::Track(&track)).await.unwrap();
        if duration_secs != 999 {
            allowed.insert(id);
        }
    }
    let ids = [album.id];
    let query = AlbumListQuery::default();
    for scope in [
        AlbumScope::BoundPaged {
            allowed: &allowed,
            query: &query,
            starred: &[],
            play_stats: &[],
        },
        AlbumScope::BoundByIds {
            allowed: &allowed,
            album_ids: &ids,
            library_id: Some(library_id),
        },
        AlbumScope::BoundByArtist {
            allowed: &allowed,
            artist_id,
        },
    ] {
        let page = repo.query_albums(scope).await.unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.items[0].duration_secs, 185);
        assert_eq!(page.items[0].track_count, 2);
    }
    let store = SqlxScrapeStoreRepository::new(db.clone());
    let entity_id = Uuid::now_v7();
    let mut state = MediaScrapeState {
        entity_key: media_scrape_entity_key("music_album", entity_id),
        entity_kind: "music_album".into(),
        entity_id,
        media_kind: MediaKind::Music,
        library_id,
        external_ids: Default::default(),
        locked_fields: vec![],
        last_scraped_at: Some(now),
        updated_at: now,
    };
    store.upsert_state(&state).await.unwrap();
    state.updated_at = "2025-02-02T00:00:00Z".parse().unwrap();
    state.locked_fields.push("title".into());
    store.upsert_state(&state).await.unwrap();
    let got = store
        .get_state("music_album", entity_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(got.last_scraped_at, Some(now));
    assert_eq!(got.updated_at, state.updated_at);
    assert_eq!(got.locked_fields, state.locked_fields);
    db.close().await;
}
