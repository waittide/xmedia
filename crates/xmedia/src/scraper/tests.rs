use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use axum::routing::get;
use serde_json::json;
use tempfile::TempDir;
use tokio::net::TcpListener;
use tower::ServiceExt;
use xmedia_core::application::ports::SystemEvent;
use xmedia_core::domain::error::DomainResult;
use xmedia_core::infra::events::BroadcastEventHub;
use xmedia_scraper::{
    ProviderCredentials, ProviderDescriptor, ScrapeCandidate, ScrapeQuery, ScrapeTargetKind,
    ScrapedMetadata, ScraperProviderPort, SeasonEpisodeMetadata,
};

use crate::{XMediaApp, XMediaConfig, XMediaInitOptions};

/// Minimal valid 1x1 PNG bytes.
const TINY_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];

fn make_minimal_wav(samples: u32) -> Vec<u8> {
    let sample_rate: u32 = 8000;
    let channels: u16 = 1;
    let bits: u16 = 16;
    let byte_rate = sample_rate * 2;
    let block_align: u16 = 2;
    let data_size = samples * 2;
    let riff_size = 36 + data_size;

    let mut buf = Vec::with_capacity((riff_size + 8) as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&riff_size.to_le_bytes());
    buf.extend_from_slice(b"WAVEfmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&channels.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&byte_rate.to_le_bytes());
    buf.extend_from_slice(&block_align.to_le_bytes());
    buf.extend_from_slice(&bits.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_size.to_le_bytes());
    buf.resize((riff_size + 8) as usize, 0);
    buf
}

fn write_minimal_cbz(path: &Path) {
    let file = std::fs::File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let opts =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("001.png", opts).unwrap();
    zip.write_all(TINY_PNG).unwrap();
    zip.finish().unwrap();
}

async fn spawn_artwork_server() -> (String, tokio::task::JoinHandle<()>) {
    let router = axum::Router::new().route(
        "/cover.png",
        get(|| async { ([(header::CONTENT_TYPE, "image/png")], TINY_PNG) }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    (format!("http://{addr}/cover.png"), handle)
}

struct MockUniversalProvider {
    id: &'static str,
    name: &'static str,
    cover_url: String,
}

#[async_trait]
impl ScraperProviderPort for MockUniversalProvider {
    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            id: self.id.into(),
            name: self.name.into(),
            description: "Deterministic mock provider for 4-domain scraper tests".into(),
            website: "https://example.test".into(),
            supported_targets: vec![
                ScrapeTargetKind::Book,
                ScrapeTargetKind::Comic,
                ScrapeTargetKind::MusicAlbum,
                ScrapeTargetKind::MusicTrack,
                ScrapeTargetKind::Movie,
                ScrapeTargetKind::TvShow,
            ],
            requires_api_key: false,
        }
    }

    async fn search(
        &self,
        query: &ScrapeQuery,
        _creds: &ProviderCredentials,
    ) -> DomainResult<Vec<ScrapeCandidate>> {
        let target = query.target.unwrap_or(ScrapeTargetKind::Book);
        let kw = query.keyword.trim();
        if kw.eq_ignore_ascii_case("Mystery Draft") {
            return Ok(vec![ScrapeCandidate {
                provider_id: self.id.into(),
                provider_name: self.name.into(),
                external_id: "ambiguous-1".into(),
                target,
                title: "Completely Different Chronicle".into(),
                subtitle: Some("Other Author".into()),
                year: Some(1999),
                summary: Some("Uncertain fuzzy candidate".into()),
                cover_url: Some(self.cover_url.clone()),
                synced_lyrics: None,
                plain_lyrics: None,
            }]);
        }
        Ok(vec![ScrapeCandidate {
            provider_id: self.id.into(),
            provider_name: self.name.into(),
            external_id: format!("exact:{kw}"),
            target,
            title: kw.to_string(),
            subtitle: Some("Matched Creator".into()),
            year: Some(2024),
            summary: Some(format!("Verified summary for {kw}.")),
            cover_url: Some(self.cover_url.clone()),
            synced_lyrics: None,
            plain_lyrics: None,
        }])
    }

    async fn fetch_detail(
        &self,
        external_id: &str,
        target: ScrapeTargetKind,
        _locale: &str,
        _creds: &ProviderCredentials,
    ) -> DomainResult<ScrapedMetadata> {
        let title = external_id
            .strip_prefix("exact:")
            .unwrap_or("Completely Different Chronicle")
            .to_string();
        let mut external_ids = BTreeMap::new();
        external_ids.insert("tmdb".into(), "424242".into());
        Ok(ScrapedMetadata {
            provider_id: self.id.into(),
            external_id: external_id.to_string(),
            target: Some(target),
            title: Some(title.clone()),
            original_title: Some(format!("{title} Original")),
            series_or_album: Some(title.clone()),
            creators: vec!["Frank Herbert".into()],
            illustrators_or_directors: vec!["Denis Villeneuve".into()],
            cast: vec!["Lead Actor".into()],
            publisher_or_studio: Some("Test Studio".into()),
            year: Some(2024),
            published_date: Some("2024-05-01".into()),
            language: Some("en".into()),
            isbn: Some("9780441172719".into()),
            rating: Some(9.2),
            track_or_episode_number: None,
            disc_or_season_number: None,
            summary: Some(format!("Full scraped summary for {title}.")),
            show_summary: None,
            season_title: None,
            season_summary: None,
            season_poster_url: None,
            episode_still_url: None,
            genres: vec!["Sci-Fi".into()],
            tags: vec!["Classic".into()],
            cover_url: Some(self.cover_url.clone()),
            backdrop_url: None,
            synced_lyrics: None,
            plain_lyrics: None,
            external_ids,
        })
    }

    async fn fetch_season_episodes(
        &self,
        _external_id: &str,
        season: u32,
        _locale: &str,
        _creds: &ProviderCredentials,
    ) -> DomainResult<Vec<SeasonEpisodeMetadata>> {
        Ok(vec![
            SeasonEpisodeMetadata {
                season_number: season,
                episode_number: 1,
                title: Some("Good News About Hell".into()),
                summary: Some("Mark gets promoted.".into()),
                air_date: Some("2022-02-18".into()),
                rating: Some(8.7),
                still_url: Some(self.cover_url.clone()),
                external_id: Some(format!("tv:424242:s{season}:e1")),
            },
            SeasonEpisodeMetadata {
                season_number: season,
                episode_number: 2,
                title: Some("Half Loop".into()),
                summary: Some("Helly starts orientation.".into()),
                air_date: Some("2022-02-18".into()),
                rating: Some(8.5),
                still_url: Some(self.cover_url.clone()),
                external_id: Some(format!("tv:424242:s{season}:e2")),
            },
        ])
    }
}

async fn setup_app_with_mock(tmp: &TempDir, cover_url: String) -> (XMediaApp, String, String) {
    let db_path = tmp.path().join("xmedia.db");
    let app = XMediaApp::init_with_options(
        XMediaConfig {
            data_dir: tmp.path().join("data"),
            database_url: format!("sqlite:{}", db_path.display()),
            secret: "scraper-test-secret".into(),
            jwt_ttl_secs: 3600,
            ffmpeg_bin: "__missing_ffmpeg__".into(),
            external_web_dir: None,
        },
        XMediaInitOptions {
            allow_private_ips: true,
            scraper_providers: Some(vec![
                Arc::new(MockUniversalProvider {
                    id: "mock_primary",
                    name: "Mock Primary",
                    cover_url: cover_url.clone(),
                }),
                Arc::new(MockUniversalProvider {
                    id: "mock_secondary",
                    name: "Mock Secondary",
                    cover_url,
                }),
            ]),
            ..Default::default()
        },
    )
    .await
    .unwrap();

    // Setup initial Admin
    let setup_res = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/setup")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"username":"admin","display_name":"Admin","password":"password123"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(setup_res.status(), StatusCode::CREATED);
    let setup_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(setup_res.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    let admin_token = setup_json["token"].as_str().unwrap().to_string();

    // Create a normal member user for RBAC checks
    let create_member_res = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/users")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"username":"member","display_name":"Member","password":"password123","role":"member"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create_member_res.status(), StatusCode::CREATED);

    let login_member_res = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"username":"member","password":"password123"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(login_member_res.status(), StatusCode::OK);
    let login_json: serde_json::Value = serde_json::from_slice(
        &to_bytes(login_member_res.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    let member_token = login_json["token"].as_str().unwrap().to_string();

    (app, admin_token, member_token)
}

async fn mount_and_wait_scan(
    router: &axum::Router,
    events: &BroadcastEventHub,
    admin_token: &str,
    media_kind: &str,
    name: &str,
    root_path: &Path,
) -> String {
    let body = json!({
        "name": name,
        "media_kind": media_kind,
        "root_path": root_path.to_string_lossy(),
    });
    let res = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/libraries")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        res.status(),
        StatusCode::CREATED,
        "mount {media_kind} failed"
    );
    let lib_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(res.into_body(), usize::MAX).await.unwrap()).unwrap();
    let lib_id = lib_json["id"].as_str().unwrap().to_string();

    // Subscribe BEFORE triggering scan so we never miss LibraryScanCompleted
    let mut rx = events.subscribe();
    let scan_res = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/libraries/{lib_id}/scan"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        scan_res.status(),
        StatusCode::OK,
        "trigger scan {media_kind} failed"
    );

    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            match rx.recv().await {
                Ok(SystemEvent::LibraryScanCompleted { library_id, .. })
                    if library_id.to_string() == lib_id =>
                {
                    break;
                }
                Ok(SystemEvent::LibraryScanFailed {
                    library_id,
                    message,
                    ..
                }) if library_id.to_string() == lib_id => {
                    panic!("scan failed for {media_kind}: {message}");
                }
                Ok(_) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(e) => panic!("event bus error while scanning {media_kind}: {e}"),
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for {media_kind} scan completion"));
    lib_id
}

#[tokio::test]
async fn all_four_domains_nas_filter_audit_apply_and_sidecar_writeback() {
    let tmp = TempDir::new().unwrap();
    let (cover_url, _server_handle) = spawn_artwork_server().await;
    let (app, admin_token, _member_token) = setup_app_with_mock(&tmp, cover_url.clone()).await;
    let router = app.router.clone();

    // 1. Prepare 4 NAS-mounted directories with real media files + NAS junk/incomplete/.nomedia
    let book_dir = tmp.path().join("nas_books");
    std::fs::create_dir_all(book_dir.join("@eaDir")).unwrap();
    std::fs::create_dir_all(book_dir.join("IgnoredSub")).unwrap();
    std::fs::write(
        book_dir.join("Dune.txt"),
        b"Chapter 1\nArrakis desert planet.",
    )
    .unwrap();
    std::fs::write(book_dir.join("@eaDir/junk.txt"), b"synology thumb").unwrap();
    std::fs::write(book_dir.join("partial.txt.part"), b"downloading").unwrap();
    std::fs::write(book_dir.join("IgnoredSub/.nomedia"), b"").unwrap();
    std::fs::write(book_dir.join("IgnoredSub/Hidden.txt"), b"must ignore").unwrap();

    let comic_dir = tmp.path().join("nas_comics");
    let comic_series_dir = comic_dir.join("Akira");
    std::fs::create_dir_all(&comic_series_dir).unwrap();
    std::fs::create_dir_all(comic_dir.join("#recycle")).unwrap();
    write_minimal_cbz(&comic_series_dir.join("Akira Vol 01.cbz"));
    write_minimal_cbz(&comic_dir.join("#recycle/deleted.cbz"));

    let music_dir = tmp.path().join("nas_music");
    let album_dir = music_dir.join("Synthwave Anthology");
    std::fs::create_dir_all(&album_dir).unwrap();
    let wav_path = album_dir.join("01 Nightdrive.wav");
    std::fs::write(&wav_path, make_minimal_wav(8000)).unwrap();
    std::fs::write(
        album_dir.join("02 Incomplete.wav.!qB"),
        make_minimal_wav(8000),
    )
    .unwrap();

    let video_dir = tmp.path().join("nas_videos");
    let movie_dir = video_dir.join("Arrival (2016)");
    std::fs::create_dir_all(&movie_dir).unwrap();
    let mp4_path = movie_dir.join("Arrival.mp4");
    std::fs::write(&mp4_path, b"not-a-real-mp4-header-but-scannable").unwrap();
    std::fs::write(movie_dir.join("Arrival.mp4.aria2"), b"partial").unwrap();

    mount_and_wait_scan(
        &router,
        &app.events,
        &admin_token,
        "book",
        "NAS Books",
        &book_dir,
    )
    .await;
    mount_and_wait_scan(
        &router,
        &app.events,
        &admin_token,
        "comic",
        "NAS Comics",
        &comic_dir,
    )
    .await;
    mount_and_wait_scan(
        &router,
        &app.events,
        &admin_token,
        "music",
        "NAS Music",
        &music_dir,
    )
    .await;
    mount_and_wait_scan(
        &router,
        &app.events,
        &admin_token,
        "video",
        "NAS Videos",
        &video_dir,
    )
    .await;

    // 2. Zero-IO completeness audit should find exactly 4 items (1 per domain; all NAS junk skipped)
    let audit_res = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/scraper/audit?filter=all&page_size=50")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(audit_res.status(), StatusCode::OK);
    let audit_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(audit_res.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    let items = audit_json["items"].as_array().unwrap();
    assert_eq!(
        items.len(),
        4,
        "expected exactly 1 item per domain (junk/incomplete/.nomedia ignored), got: {items:#?}"
    );

    // 3. Apply scraped metadata + cover + standard sidecar write-back for each of the 4 domains
    for item in items {
        let entity_kind = item["entity_kind"].as_str().unwrap();
        let entity_id = item["entity_id"].as_str().unwrap();
        let title = item["title"].as_str().unwrap();

        let apply_body = json!({
            "entity_kind": entity_kind,
            "entity_id": entity_id,
            "metadata": {
                "provider_id": "mock_universal",
                "external_id": format!("exact:{title}"),
                "title": format!("{title} Scraped"),
                "original_title": format!("{title} Original"),
                "creators": ["Frank Herbert"],
                "illustrators_or_directors": ["Denis Villeneuve"],
                "cast": ["Lead Actor"],
                "publisher_or_studio": "Test Studio",
                "year": 2024,
                "summary": format!("Verified summary for {title}."),
                "genres": ["Sci-Fi"],
                "tags": ["Classic"],
                "cover_url": cover_url,
                "external_ids": { "tmdb": "424242" }
            },
            "only_fill_missing": false,
            "apply_cover": true,
            "write_sidecar": true
        });
        let apply_res = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/scraper/apply")
                    .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(apply_body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            apply_res.status(),
            StatusCode::OK,
            "apply failed for {entity_kind}"
        );
        let report: serde_json::Value =
            serde_json::from_slice(&to_bytes(apply_res.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(report["db_updated"], true, "{entity_kind} db_updated");
        assert_eq!(report["cover_updated"], true, "{entity_kind} cover_updated");
        assert_eq!(
            report["sidecar_written"], true,
            "{entity_kind} sidecar_written (warning={:?})",
            report["sidecar_warning"]
        );
    }

    // 4. Verify standard sidecars & artwork were physically written on disk for all 4 domains
    let book_opf = book_dir.join("Dune.opf");
    assert!(
        book_opf.exists(),
        "expected book sidecar {}",
        book_opf.display()
    );
    assert!(
        std::fs::read_to_string(&book_opf)
            .unwrap()
            .contains("Dune Scraped")
    );
    assert!(book_dir.join("Dune.png").exists() || book_dir.join("cover.png").exists());

    let comic_xml = comic_series_dir.join("ComicInfo.xml");
    assert!(
        comic_xml.exists(),
        "expected comic sidecar {}",
        comic_xml.display()
    );
    assert!(
        std::fs::read_to_string(&comic_xml)
            .unwrap()
            .contains("Akira Scraped")
    );
    assert!(comic_series_dir.join("cover.png").exists());

    assert!(
        album_dir.join("cover.png").exists(),
        "expected album directory cover.png"
    );
    let audio_meta = xmedia_formats::music::probe_audio_path(&wav_path, "wav", "").unwrap();
    assert_eq!(audio_meta.year, Some(2024));
    assert_eq!(audio_meta.genre.as_deref(), Some("Sci-Fi"));

    let movie_nfo = movie_dir.join("Arrival.nfo");
    assert!(
        movie_nfo.exists(),
        "expected video NFO {}",
        movie_nfo.display()
    );
    let nfo_xml = std::fs::read_to_string(&movie_nfo).unwrap();
    assert!(nfo_xml.contains("<movie>"));
    assert!(nfo_xml.contains("Arrival Scraped"));
    assert!(nfo_xml.contains("424242"));
    assert!(movie_dir.join("poster.png").exists());
}

#[cfg(unix)]
#[tokio::test]
async fn readonly_mount_gracefully_degrades_to_db_only() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = TempDir::new().unwrap();
    let (cover_url, _server_handle) = spawn_artwork_server().await;
    let (app, admin_token, _member_token) = setup_app_with_mock(&tmp, cover_url.clone()).await;
    let router = app.router.clone();

    let ro_dir = tmp.path().join("readonly_books");
    std::fs::create_dir_all(&ro_dir).unwrap();
    std::fs::write(ro_dir.join("Foundation.txt"), b"Hari Seldon").unwrap();

    mount_and_wait_scan(
        &router,
        &app.events,
        &admin_token,
        "book",
        "RO Books",
        &ro_dir,
    )
    .await;

    let audit_res = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/scraper/audit?media_kind=book&filter=all")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let audit_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(audit_res.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    let book_id = audit_json["items"][0]["entity_id"]
        .as_str()
        .unwrap()
        .to_string();

    // Flip directory to read-only (0o555). Under root/CAP_DAC_OVERRIDE (e.g. Docker CI),
    // chmod 0o555 still allows writes; fall back to placing non-empty directories at the
    // exact sidecar OPF and cover paths so both atomic writes fail with EISDIR even as root.
    std::fs::set_permissions(&ro_dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    let probe = ro_dir.join(".ro-probe");
    if std::fs::File::create(&probe).is_ok() {
        let _ = std::fs::remove_file(&probe);
        let _ = std::fs::set_permissions(&ro_dir, std::fs::Permissions::from_mode(0o755));
        for blocked in [
            "Foundation.opf",
            "Foundation.png",
            "Foundation.jpg",
            "Foundation.webp",
        ] {
            let blocker_dir = ro_dir.join(blocked);
            std::fs::create_dir_all(&blocker_dir).unwrap();
            std::fs::write(blocker_dir.join(".keep"), b"ro").unwrap();
        }
    }

    let apply_body = json!({
        "entity_kind": "book",
        "entity_id": book_id,
        "metadata": {
            "provider_id": "mock_universal",
            "external_id": "exact:Foundation",
            "title": "Foundation",
            "creators": ["Isaac Asimov"],
            "year": 1951,
            "summary": "Psychohistory epic.",
            "cover_url": cover_url
        },
        "apply_cover": true,
        "write_sidecar": true
    });
    let apply_res = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/scraper/apply")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(apply_body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();

    // Always restore writable permissions before assertions so TempDir cleanup cannot fail
    let _ = std::fs::set_permissions(&ro_dir, std::fs::Permissions::from_mode(0o755));

    assert_eq!(apply_res.status(), StatusCode::OK);
    let report: serde_json::Value =
        serde_json::from_slice(&to_bytes(apply_res.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    assert_eq!(report["db_updated"], true);
    assert_eq!(report["cover_updated"], true);
    assert_eq!(report["sidecar_written"], false);
    assert!(
        report["sidecar_warning"]
            .as_str()
            .is_some_and(|w| !w.is_empty()),
        "expected sidecar_warning on read-only mount, got: {report}"
    );
}

#[tokio::test]
async fn batch_confidence_routing_review_queue_library_settings_and_rbac() {
    let tmp = TempDir::new().unwrap();
    let (cover_url, _server_handle) = spawn_artwork_server().await;
    let (app, admin_token, member_token) = setup_app_with_mock(&tmp, cover_url).await;
    let router = app.router.clone();

    // 1. Member must be denied (403 Forbidden) on admin-only /api/v1/scraper/* endpoints
    for (method, uri) in [
        ("GET", "/api/v1/scraper/audit"),
        ("GET", "/api/v1/scraper/settings"),
        ("GET", "/api/v1/scraper/review-queue"),
    ] {
        let res = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(uri)
                    .header(header::AUTHORIZATION, format!("Bearer {member_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            res.status(),
            StatusCode::FORBIDDEN,
            "member should be forbidden from {uri}"
        );
    }

    // 2. Mount books directory with one exact-match book and one ambiguous book
    let book_dir = tmp.path().join("batch_books");
    std::fs::create_dir_all(&book_dir).unwrap();
    std::fs::write(book_dir.join("Dune.txt"), b"Desert planet").unwrap();
    std::fs::write(book_dir.join("Mystery Draft.txt"), b"Untitled draft").unwrap();

    let lib_id = mount_and_wait_scan(
        &router,
        &app.events,
        &admin_token,
        "book",
        "Batch Books",
        &book_dir,
    )
    .await;

    // 3. Persist per-library NAS discovery & sidecar settings via PATCH /api/v1/libraries/{id}
    let patch_body = json!({
        "settings": {
            "write_sidecar_on_scrape": true,
            "watch_mode": "periodic",
            "watch_debounce_secs": 60,
            "scan_interval_hours": 6,
            "auto_scrape_on_scan": true,
            "only_fill_missing_on_auto_scrape": true
        }
    });
    let patch_res = router
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/v1/libraries/{lib_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(patch_body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(patch_res.status(), StatusCode::OK);
    let patched: serde_json::Value =
        serde_json::from_slice(&to_bytes(patch_res.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    assert_eq!(patched["settings"]["watch_mode"], "periodic");
    assert_eq!(patched["settings"]["scan_interval_hours"], 6);
    assert_eq!(patched["settings"]["auto_scrape_on_scan"], true);

    // 4. Start batch scrape: high-confidence ("Dune") auto-applies; low-confidence ("Mystery Draft") goes to review queue
    let batch_body = json!({
        "media_kind": "book",
        "library_id": lib_id,
        "min_auto_apply_confidence": 82,
        "only_fill_missing": true,
        "apply_cover": true,
        "write_sidecar": true
    });
    let batch_res = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/scraper/batch")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(batch_body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(batch_res.status(), StatusCode::OK);
    let job: serde_json::Value =
        serde_json::from_slice(&to_bytes(batch_res.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    let job_id = job["id"].as_str().unwrap().to_string();

    let mut finished_job = None;
    for _ in 0..80 {
        let jobs_res = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/scraper/jobs")
                    .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let jobs: serde_json::Value =
            serde_json::from_slice(&to_bytes(jobs_res.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        if let Some(j) = jobs
            .as_array()
            .unwrap()
            .iter()
            .find(|j| j["id"].as_str() == Some(job_id.as_str()))
            && j["status"].as_str() != Some("running")
        {
            finished_job = Some(j.clone());
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let finished = finished_job.expect("batch job did not finish in time");
    assert_eq!(finished["status"], "completed");
    assert_eq!(finished["applied"], 1, "Dune should auto-apply: {finished}");
    assert_eq!(
        finished["review_queued"], 1,
        "Mystery Draft should route to review queue: {finished}"
    );
    assert!(book_dir.join("Dune.opf").exists());
    assert!(!book_dir.join("Mystery Draft.opf").exists());

    // 5. Inspect review queue & approve the queued item
    let rq_res = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/scraper/review-queue")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(rq_res.status(), StatusCode::OK);
    let rq: serde_json::Value =
        serde_json::from_slice(&to_bytes(rq_res.into_body(), usize::MAX).await.unwrap()).unwrap();
    let rq_items = rq.as_array().unwrap();
    assert_eq!(rq_items.len(), 1);
    let review_id = rq_items[0]["id"].as_str().unwrap().to_string();
    assert_eq!(rq_items[0]["current_title"], "Mystery Draft");

    // Approve concurrently twice -> exactly ONE succeeds (200) and the second gets 404 (no TOCTOU race!)
    let approve_req = || {
        Request::builder()
            .method("POST")
            .uri(format!("/api/v1/scraper/review-queue/{review_id}/approve"))
            .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                r#"{"only_fill_missing":true,"apply_cover":true,"write_sidecar":true}"#,
            ))
            .unwrap()
    };
    let (r_a, r_b) = tokio::join!(
        router.clone().oneshot(approve_req()),
        router.clone().oneshot(approve_req()),
    );
    let r_a = r_a.unwrap();
    let r_b = r_b.unwrap();
    let (ok_res, not_found_res) = if r_a.status() == StatusCode::OK {
        (r_a, r_b)
    } else {
        (r_b, r_a)
    };
    assert_eq!(ok_res.status(), StatusCode::OK);
    assert_eq!(
        not_found_res.status(),
        StatusCode::NOT_FOUND,
        "second concurrent approve must fail with 404 (TOCTOU eliminated)"
    );
    let approve_report: serde_json::Value =
        serde_json::from_slice(&to_bytes(ok_res.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(approve_report["db_updated"], true);
    assert_eq!(approve_report["sidecar_written"], true);
    assert!(book_dir.join("Mystery Draft.opf").exists());

    // Review queue should now be empty
    let rq_after_res = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/scraper/review-queue")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let rq_after: serde_json::Value = serde_json::from_slice(
        &to_bytes(rq_after_res.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    assert!(rq_after.as_array().unwrap().is_empty());
}

#[tokio::test]
async fn encrypted_settings_0600_locked_fields_and_show_season_episode_batch_scrape() {
    let tmp = TempDir::new().unwrap();
    let (cover_url, _server_handle) = spawn_artwork_server().await;
    let (app, admin_token, _member_token) = setup_app_with_mock(&tmp, cover_url.clone()).await;
    let router = app.router.clone();

    // 1. Update TMDB API key -> persisted encrypted with enc:v1: and 0600 mode (never plaintext on disk)
    let upd_res = router
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/v1/scraper/settings")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"tmdb_api_key":"super-secret-tmdb-key-999"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(upd_res.status(), StatusCode::OK);
    let settings_file = tmp.path().join("data/scraper-settings.json");
    let raw_on_disk = std::fs::read_to_string(&settings_file).unwrap();
    assert!(
        !raw_on_disk.contains("super-secret-tmdb-key-999"),
        "secret must NEVER be stored in plaintext on disk"
    );
    assert!(
        raw_on_disk.contains("enc:v1:"),
        "expected AES-256-GCM enc:v1: ciphertext on disk"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&settings_file)
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(
            mode, 0o600,
            "scraper-settings.json must have 0600 permissions"
        );
    }

    // 2. Mount a book, lock `title` and `summary`, apply metadata -> locked fields preserved, external_ids persisted!
    let book_dir = tmp.path().join("locked_books");
    std::fs::create_dir_all(&book_dir).unwrap();
    std::fs::write(book_dir.join("Handcrafted Title.txt"), b"Custom book").unwrap();
    mount_and_wait_scan(
        &router,
        &app.events,
        &admin_token,
        "book",
        "Locked Books",
        &book_dir,
    )
    .await;

    let audit_res = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/scraper/audit?media_kind=book&filter=all")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let audit_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(audit_res.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    let book_id = audit_json["items"][0]["entity_id"]
        .as_str()
        .unwrap()
        .to_string();

    let lock_res = router
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/v1/scraper/entity-state")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "entity_kind": "book",
                        "entity_id": book_id,
                        "locked_fields": ["title", "summary"]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(lock_res.status(), StatusCode::OK);

    let apply_res = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/scraper/apply")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "entity_kind": "book",
                        "entity_id": book_id,
                        "metadata": {
                            "provider_id": "mock_primary",
                            "external_id": "exact:Overwrite Attempt",
                            "title": "SHOULD NOT OVERWRITE",
                            "summary": "SHOULD NOT OVERWRITE SUMMARY",
                            "creators": ["Frank Herbert"],
                            "year": 2024,
                            "cover_url": cover_url,
                            "external_ids": { "douban": "1234567" }
                        },
                        "only_fill_missing": false,
                        "apply_cover": true,
                        "write_sidecar": true
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(apply_res.status(), StatusCode::OK);
    let report: serde_json::Value =
        serde_json::from_slice(&to_bytes(apply_res.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    assert_eq!(
        report["title"], "Handcrafted Title",
        "locked title must NOT be overwritten"
    );
    assert_eq!(report["cover_updated"], true);

    let state_res = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/scraper/entity-state?entity_kind=book&entity_id={book_id}"
                ))
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let state_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(state_res.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    assert_eq!(state_json["external_ids"]["douban"], "1234567");
    assert_eq!(state_json["locked_fields"], json!(["title", "summary"]));

    // 3. TV Show 1-call-per-season batch episode enrichment!
    let tv_dir = tmp.path().join("tv_shows");
    let s1_dir = tv_dir.join("Severance/Season 01");
    std::fs::create_dir_all(&s1_dir).unwrap();
    std::fs::write(s1_dir.join("Severance S01E01.mp4"), b"ep1").unwrap();
    std::fs::write(s1_dir.join("Severance S01E02.mp4"), b"ep2").unwrap();
    mount_and_wait_scan(
        &router,
        &app.events,
        &admin_token,
        "video",
        "TV Shows",
        &tv_dir,
    )
    .await;

    let tv_audit_res = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/scraper/audit?media_kind=video&filter=all")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let tv_audit: serde_json::Value = serde_json::from_slice(
        &to_bytes(tv_audit_res.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    let show_id = tv_audit["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["entity_kind"] == "video_show")
        .unwrap()["entity_id"]
        .as_str()
        .unwrap()
        .to_string();

    let ep_scrape_res = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/scraper/shows/{show_id}/scrape-episodes"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "provider_id": "mock_primary",
                        "external_id": "tv:424242",
                        "only_fill_missing": false,
                        "write_sidecar": true
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ep_scrape_res.status(), StatusCode::OK);
    let ep_report: serde_json::Value = serde_json::from_slice(
        &to_bytes(ep_scrape_res.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(ep_report["seasons_fetched"], 1);
    assert_eq!(ep_report["episodes_updated"], 2);
    let ep1_nfo = std::fs::read_to_string(s1_dir.join("Severance S01E01.nfo")).unwrap();
    let ep2_nfo = std::fs::read_to_string(s1_dir.join("Severance S01E02.nfo")).unwrap();
    assert!(ep1_nfo.contains("Good News About Hell"));
    assert!(ep2_nfo.contains("Half Loop"));
    assert!(s1_dir.join("Severance S01E01-thumb.png").exists());
}

#[tokio::test]
async fn provider_cache_endpoints_list_delete_and_clear_per_provider() {
    let tmp = TempDir::new().unwrap();
    let (cover_url, _server_handle) = spawn_artwork_server().await;
    let (app, admin_token, member_token) = setup_app_with_mock(&tmp, cover_url).await;
    let router = app.router.clone();

    // Non-admin must be rejected with 403
    let forbidden = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/scraper/providers/mock_primary/cache")
                .header(header::AUTHORIZATION, format!("Bearer {member_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);

    // Populate search + detail cache entries for mock_primary
    let search_res = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/scraper/search")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "target": "book",
                        "providers": ["mock_primary"],
                        "keyword": "Dune"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(search_res.status(), StatusCode::OK);

    let detail_res = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/scraper/detail")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "provider_id": "mock_primary",
                        "external_id": "exact:Dune",
                        "target": "book"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(detail_res.status(), StatusCode::OK);

    // List provider cache entries
    let list_res = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/scraper/providers/mock_primary/cache")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(list_res.status(), StatusCode::OK);
    let body: serde_json::Value =
        serde_json::from_slice(&to_bytes(list_res.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(body["provider_id"], "mock_primary");
    let entries = body["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 2, "expected search + detail cached entries");
    assert_eq!(body["stats"]["valid_entries"], 2);

    // Delete single cache entry
    let first_key = entries[0]["key"].as_str().unwrap().to_string();
    let del_one = router
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v1/scraper/cache/{first_key}"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del_one.status(), StatusCode::OK);
    let del_one_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(del_one.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(del_one_json["removed"], true);

    // Clear remaining entries for mock_primary
    let clear_res = router
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri("/api/v1/scraper/providers/mock_primary/cache")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(clear_res.status(), StatusCode::OK);
    let clear_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(clear_res.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    assert_eq!(clear_json["cleared"], 1);

    let after_res = router
        .oneshot(
            Request::builder()
                .uri("/api/v1/scraper/providers/mock_primary/cache")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let after_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(after_res.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    assert_eq!(after_json["entries"].as_array().unwrap().len(), 0);
}

async fn setup_real_js_scraper_app(tmp: &TempDir) -> (XMediaApp, String, String) {
    let db_path = tmp.path().join("xmedia_plugins.db");
    let app = XMediaApp::init_with_options(
        XMediaConfig {
            data_dir: tmp.path().join("data_plugins"),
            database_url: format!("sqlite:{}", db_path.display()),
            secret: "scraper-plugins-test-secret".into(),
            jwt_ttl_secs: 3600,
            ffmpeg_bin: "__missing_ffmpeg__".into(),
            external_web_dir: None,
        },
        XMediaInitOptions {
            allow_private_ips: true,
            scraper_providers: None,
            ..Default::default()
        },
    )
    .await
    .unwrap();

    let setup_res = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/setup")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"username":"admin","display_name":"Admin","password":"password123"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(setup_res.status(), StatusCode::CREATED);
    let setup_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(setup_res.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    let admin_token = setup_json["token"].as_str().unwrap().to_string();

    let create_member_res = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/users")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"username":"member","display_name":"Member","password":"password123","role":"member"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create_member_res.status(), StatusCode::CREATED);

    let login_member_res = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"username":"member","password":"password123"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let login_json: serde_json::Value = serde_json::from_slice(
        &to_bytes(login_member_res.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    let member_token = login_json["token"].as_str().unwrap().to_string();

    (app, admin_token, member_token)
}

#[tokio::test]
async fn scraper_plugin_creation_and_revision_checks_cover_reserved_ids() {
    let tmp = TempDir::new().unwrap();
    let (app, token, _) = setup_real_js_scraper_app(&tmp).await;
    let call = async |method: &str, path: &str, body: serde_json::Value| {
        let response = app
            .router
            .clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(format!("/api/v1/scraper/{path}"))
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let data: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        (status, data)
    };
    let script = "export default defineScraper({id:'market',name:'First',supportedTargets:['book'],search(){return []},fetchDetail(){return {}}})";
    let path = "plugins/by-id/market";
    let body = json!({"script":script});
    let (status, preview) = call("POST", "plugin-inspection", body.clone()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(preview["id"], "market");
    let (status, first) = call("POST", "plugins", body.clone()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        call("POST", "plugins", body.clone()).await.0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        call(
            "POST",
            "plugins",
            json!({"script":script.replace("market", "douban")})
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    assert_eq!(call("PUT", path, body).await.0, StatusCode::BAD_REQUEST);
    let wrong =
        json!({"script":script.replace("market", "douban"), "expected_sha256":first["sha256"]});
    assert_eq!(call("PUT", path, wrong).await.0, StatusCode::BAD_REQUEST);
    let update =
        json!({"script":script.replace("First", "Second"), "expected_sha256":first["sha256"]});
    assert_eq!(call("PUT", path, update.clone()).await.0, StatusCode::OK);
    assert_eq!(call("PUT", path, update).await.0, StatusCode::CONFLICT);
    assert_eq!(call("GET", path, json!(null)).await.1["name"], "Second");
    assert_eq!(call("DELETE", path, json!(null)).await.1["removed"], true);
    assert_eq!(
        call("GET", path, json!(null)).await.0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn scraper_plugins_http_lifecycle_hot_reload_override_reset_and_market() {
    let tmp = TempDir::new().unwrap();
    let (app, admin_token, member_token) = setup_real_js_scraper_app(&tmp).await;
    let router = app.router.clone();

    // 1. Member is forbidden from all /api/v1/scraper/plugins* routes
    for (method, uri, body) in [
        ("GET", "/api/v1/scraper/plugins", None),
        ("GET", "/api/v1/scraper/plugins/douban", None),
        ("GET", "/api/v1/scraper/plugins/market", None),
        ("POST", "/api/v1/scraper/plugins", Some(r#"{"script":""}"#)),
        (
            "POST",
            "/api/v1/scraper/plugins/market/install",
            Some(r#"{"download_url":"https://example.test/p.js"}"#),
        ),
        ("DELETE", "/api/v1/scraper/plugins/douban", None),
    ] {
        let mut builder = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::AUTHORIZATION, format!("Bearer {member_token}"));
        let req_body = if let Some(b) = body {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Body::from(b)
        } else {
            Body::empty()
        };
        let res = router
            .clone()
            .oneshot(builder.body(req_body).unwrap())
            .await
            .unwrap();
        assert_eq!(
            res.status(),
            StatusCode::FORBIDDEN,
            "member must be denied on {method} {uri}"
        );
    }

    // 2. Initial GET /plugins returns all built-in scrapers with builtin=true, overridden=false
    let list_res = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/scraper/plugins")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(list_res.status(), StatusCode::OK);
    let initial_plugins: serde_json::Value =
        serde_json::from_slice(&to_bytes(list_res.into_body(), usize::MAX).await.unwrap()).unwrap();
    let initial_arr = initial_plugins.as_array().unwrap();
    assert_eq!(initial_arr.len(), xmedia_scraper::BUILTIN_SCRAPERS.len());
    let douban_initial = initial_arr
        .iter()
        .find(|p| p["id"] == "douban")
        .expect("builtin douban should be listed");
    assert_eq!(douban_initial["builtin"], true);
    assert_eq!(douban_initial["overridden"], false);
    assert!(douban_initial["updated_at"].is_null());

    // 3. Upload a custom plugin via POST /plugins and verify hot-reload in live search
    let custom_script = r#"
export default defineScraper({
  id: "custom_hot_book",
  name: "Custom Hot Book",
  description: "Hot-reloaded custom scraper",
  website: "https://custom.example.test",
  version: "1.0.0",
  supportedTargets: ["book"],
  requiresApiKey: false,
  search(ctx, query) {
    return [{
      externalId: "hot-1",
      target: "book",
      title: "HotReload:" + query.keyword,
      year: 2025
    }];
  },
  fetchDetail(ctx, req) {
    return {
      externalId: req.externalId,
      target: "book",
      title: "HotReload Detail"
    };
  }
});
"#;
    let upsert_res = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/scraper/plugins")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "script": custom_script }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(upsert_res.status(), StatusCode::OK);
    let created: serde_json::Value =
        serde_json::from_slice(&to_bytes(upsert_res.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    assert_eq!(created["id"], "custom_hot_book");
    assert_eq!(created["builtin"], false);
    assert_eq!(created["overridden"], false);
    assert!(created["updated_at"].is_string());

    // Verify GET /plugins/{id} returns script + metadata
    let detail_res = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/scraper/plugins/custom_hot_book")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(detail_res.status(), StatusCode::OK);
    let detail_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(detail_res.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    assert_eq!(detail_json["id"], "custom_hot_book");
    assert!(
        detail_json["script"]
            .as_str()
            .unwrap()
            .contains("HotReload:")
    );

    // Search targeting the newly hot-reloaded custom provider works immediately
    let search_res = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/scraper/search")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "target": "book",
                        "providers": ["custom_hot_book"],
                        "keyword": "Hyperion"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(search_res.status(), StatusCode::OK);
    let candidates: serde_json::Value =
        serde_json::from_slice(&to_bytes(search_res.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    assert_eq!(candidates[0]["title"], "HotReload:Hyperion");

    // 4. Override built-in `douban`, verify overridden=true + live behavior, then reset to built-in
    let douban_override_script = r#"
export default defineScraper({
  id: "douban",
  name: "Douban Overridden",
  description: "Overridden douban for test",
  website: "https://book.douban.com",
  version: "9.9.9",
  supportedTargets: ["book"],
  requiresApiKey: false,
  search(ctx, query) {
    return [{
      externalId: "ov-1",
      target: "book",
      title: "OverriddenDouban:" + query.keyword
    }];
  },
  fetchDetail(ctx, req) {
    return { externalId: req.externalId, target: "book", title: "OverriddenDouban" };
  }
});
"#;
    let ov_res = router
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/v1/scraper/plugins/by-id/douban")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "script": douban_override_script, "expected_sha256": douban_initial["sha256"] }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ov_res.status(), StatusCode::OK);
    let ov_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(ov_res.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(ov_json["builtin"], true);
    assert_eq!(ov_json["overridden"], true);
    assert_eq!(ov_json["version"], "9.9.9");

    let ov_search = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/scraper/search")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "target": "book",
                        "providers": ["douban"],
                        "keyword": "ThreeBody"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let ov_cands: serde_json::Value =
        serde_json::from_slice(&to_bytes(ov_search.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    assert_eq!(ov_cands[0]["title"], "OverriddenDouban:ThreeBody");

    // Reset built-in `douban` via DELETE /plugins/douban
    let reset_res = router
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri("/api/v1/scraper/plugins/douban")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(reset_res.status(), StatusCode::OK);
    let reset_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(reset_res.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    assert_eq!(reset_json["removed"], true);
    assert_eq!(reset_json["restored_builtin"], true);

    let douban_after = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/scraper/plugins/douban")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let douban_after_json: serde_json::Value = serde_json::from_slice(
        &to_bytes(douban_after.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(douban_after_json["builtin"], true);
    assert_eq!(douban_after_json["overridden"], false);
    assert_eq!(douban_after_json["sha256"], douban_initial["sha256"]);

    // Delete custom plugin via DELETE /plugins/custom_hot_book
    let del_custom = router
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri("/api/v1/scraper/plugins/custom_hot_book")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let del_custom_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(del_custom.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    assert_eq!(del_custom_json["removed"], true);
    assert_eq!(del_custom_json["restored_builtin"], false);

    // 5. Mock Market HTTP server: verify GET /plugins/market & POST /plugins/market/install + SHA-256
    let market_plugin_js = r#"
export default defineScraper({
  id: "market_book_demo",
  name: "Market Book Demo",
  description: "Installed from mock market",
  website: "https://market.example.test",
  version: "2.0.0",
  supportedTargets: ["book"],
  requiresApiKey: false,
  search(ctx, query) {
    return [{ externalId: "mkt-1", target: "book", title: "Market:" + query.keyword }];
  },
  fetchDetail(ctx, req) {
    return { externalId: req.externalId, target: "book", title: "Market Detail" };
  }
});
"#;
    let market_sha256 = xmedia_scraper::compute_script_sha256(market_plugin_js);
    let douban_sha_v2 = "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";
    let index_json = json!({
        "name": "Mock Official Market",
        "scrapers": [
            {
                "id": "market_book_demo",
                "name": "Market Book Demo",
                "version": "2.0.0",
                "description": "Installed from mock market",
                "website": "https://market.example.test",
                "category": "book",
                "supportedTargets": ["book"],
                "path": "scrapers/market_book_demo.js",
                "sha256": market_sha256
            },
            {
                "id": "douban",
                "name": "Douban",
                "version": "2.5.0",
                "description": "Newer douban from market",
                "website": "https://book.douban.com",
                "supportedTargets": ["book"],
                "path": "scrapers/douban.js",
                "sha256": douban_sha_v2
            }
        ]
    })
    .to_string();

    let market_router = axum::Router::new()
        .route(
            "/index.min.json",
            get({
                let idx = index_json.clone();
                move || {
                    let idx = idx.clone();
                    async move { ([(header::CONTENT_TYPE, "application/json")], idx) }
                }
            }),
        )
        .route(
            "/scrapers/market_book_demo.js",
            get(move || async move {
                (
                    [(header::CONTENT_TYPE, "application/javascript")],
                    market_plugin_js,
                )
            }),
        );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let market_addr = listener.local_addr().unwrap();
    let _market_handle = tokio::spawn(async move {
        let _ = axum::serve(listener, market_router).await;
    });
    let repo_url = format!("http://{market_addr}/index.min.json");

    // GET /plugins/market must route cleanly (no conflict with /plugins/{id})
    let mkt_res = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/scraper/plugins/market?repo_url={}",
                    xmedia_source::http::url_encode_component(&repo_url)
                ))
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(mkt_res.status(), StatusCode::OK);
    let mkt_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(mkt_res.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(mkt_json["repo_name"], "Mock Official Market");
    let mkt_items = mkt_json["scrapers"].as_array().unwrap();
    assert_eq!(mkt_items.len(), 2);
    let mkt_new = mkt_items
        .iter()
        .find(|e| e["id"] == "market_book_demo")
        .unwrap();
    assert_eq!(mkt_new["installed"], false);
    assert_eq!(mkt_new["has_update"], false);
    let mkt_douban = mkt_items.iter().find(|e| e["id"] == "douban").unwrap();
    assert_eq!(mkt_douban["installed"], true);
    assert_eq!(mkt_douban["overridden"], false);
    assert_eq!(mkt_douban["has_update"], true);

    let download_url = mkt_new["download_url"].as_str().unwrap().to_string();

    // Wrong SHA-256 must fail with 400 BAD_REQUEST
    let bad_sha_res = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/scraper/plugins/market/install")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "download_url": download_url,
                        "sha256": "0000000000000000000000000000000000000000000000000000000000000000",
                        "source_repo": repo_url
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_sha_res.status(), StatusCode::BAD_REQUEST);

    // Valid SHA-256 installs and hot-reloads cleanly
    let ok_install_res = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/scraper/plugins/market/install")
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "download_url": download_url,
                        "sha256": market_sha256,
                        "plugin_id": "market_book_demo",
                        "source_repo": repo_url
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ok_install_res.status(), StatusCode::OK);
    let installed_dto: serde_json::Value = serde_json::from_slice(
        &to_bytes(ok_install_res.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(installed_dto["id"], "market_book_demo");
    assert_eq!(installed_dto["version"], "2.0.0");
    assert_eq!(installed_dto["source_repo"], repo_url);

    // Re-querying market now shows market_book_demo installed=true, has_update=false
    let mkt_after_res = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/scraper/plugins/market?repo_url={}",
                    xmedia_source::http::url_encode_component(&repo_url)
                ))
                .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let mkt_after: serde_json::Value = serde_json::from_slice(
        &to_bytes(mkt_after_res.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    let mkt_new_after = mkt_after["scrapers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == "market_book_demo")
        .unwrap();
    assert_eq!(mkt_new_after["installed"], true);
    assert_eq!(mkt_new_after["has_update"], false);
}

#[tokio::test]
async fn corrupted_persisted_scraper_plugins_do_not_block_startup() {
    use xmedia_core::domain::scrape_state::{ScrapeStoreRepository, ScraperPluginRecord};
    use xmedia_core::infra::persistence::repositories::SqlxScrapeStoreRepository;
    use xmedia_core::infra::persistence::{Db, ensure_core_schema};

    let tmp = TempDir::new().unwrap();
    let db_path = tmp.path().join("corrupt_plugins.db");
    let db_url = format!("sqlite:{}", db_path.display());

    // Pre-seed corrupted rows directly into SQLite before booting XMediaApp
    let db = Db::connect(&db_url).await.unwrap();
    ensure_core_schema(&db).await.unwrap();
    let store = SqlxScrapeStoreRepository::new(db);
    store
        .save_scraper_plugin(
            &ScraperPluginRecord {
                id: "douban".into(),
                script: "export default defineScraper({ broken syntax !!!".into(),
                version: "9.9.9".into(),
                source_repo: None,
                sha256: "deadbeef".into(),
                updated_at: jiff::Timestamp::now(),
            },
            None,
        )
        .await
        .unwrap();
    store
        .save_scraper_plugin(
            &ScraperPluginRecord {
                id: "broken_custom".into(),
                script: "not valid javascript at all {{{".into(),
                version: "1.0.0".into(),
                source_repo: None,
                sha256: "badcafe".into(),
                updated_at: jiff::Timestamp::now(),
            },
            None,
        )
        .await
        .unwrap();

    // App startup must succeed cleanly, falling back to built-in `douban` and skipping `broken_custom`
    let app = XMediaApp::init_with_options(
        XMediaConfig {
            data_dir: tmp.path().join("data_corrupt"),
            database_url: db_url,
            secret: "corrupt-plugin-test-secret".into(),
            jwt_ttl_secs: 3600,
            ffmpeg_bin: "__missing_ffmpeg__".into(),
            external_web_dir: None,
        },
        XMediaInitOptions {
            allow_private_ips: true,
            scraper_providers: None,
            ..Default::default()
        },
    )
    .await
    .expect("corrupted scraper plugins must not block startup");

    let listed = app.scraper.list_plugins().await.unwrap();
    assert_eq!(listed.len(), xmedia_scraper::BUILTIN_SCRAPERS.len());
    let douban = listed.iter().find(|p| p.id == "douban").unwrap();
    assert!(douban.builtin);
    assert!(!douban.overridden);
    assert!(listed.iter().all(|p| p.id != "broken_custom"));
}
