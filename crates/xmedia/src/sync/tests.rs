use jiff::{SignedDuration, Timestamp};
use tempfile::TempDir;
use uuid::Uuid;
use xmedia_core::application::dto::SetupAdminInput;
use xmedia_core::domain::activity::UserActivityDaily;
use xmedia_core::domain::library::MediaKind;
use xmedia_core::domain::online_item::{
    OnlineItemProgress, OnlineItemSourceKind, OnlineLibraryItem,
};
use xmedia_core::domain::preferences::{ThemeMode, UiPreferences};
use xmedia_core::domain::repository::{UserLookup, UserMutation, UserPluginRow};
use xmedia_core::domain::sync::SyncExchangeRequest;
use xmedia_core::domain::user::UserId;

use crate::{XMediaApp, XMediaConfig, XMediaInitOptions};

struct TestInstance {
    _tmp: TempDir,
    app: XMediaApp,
    user_id: UserId,
}

impl TestInstance {
    async fn start(secret: &str, username: &str) -> Self {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("xmedia.db");
        let cfg = XMediaConfig {
            data_dir: tmp.path().to_path_buf(),
            database_url: format!("sqlite:{}?mode=rwc", db_path.display()),
            secret: secret.to_string(),
            jwt_ttl_secs: 3600,
            ffmpeg_bin: "ffmpeg".to_string(),
            external_web_dir: None,
        };
        let app = XMediaApp::init_with_options(cfg, XMediaInitOptions::default())
            .await
            .expect("init test XMediaApp");
        let session = app
            .auth
            .setup_initial_admin(SetupAdminInput {
                username: username.to_string(),
                display_name: Some(username.to_string()),
                password: "password123".to_string(),
            })
            .await
            .expect("setup admin");
        Self {
            _tmp: tmp,
            app,
            user_id: session.user.id,
        }
    }

    async fn user(&self) -> xmedia_core::domain::user::User {
        self.app
            .sync
            .users
            .find(UserLookup::Id(self.user_id))
            .await
            .unwrap()
            .unwrap()
    }
}

async fn run_bidirectional_sync(
    client: &TestInstance,
    server: &TestInstance,
    device_id: &str,
    client_local_cursor: &mut i64,
    server_cursor: &mut i64,
) {
    let (push_changes, next_local_seq) = client
        .app
        .sync
        .prepare_client_push(client.user_id, device_id, *client_local_cursor)
        .await
        .expect("prepare push");
    let server_user = server.user().await;
    let resp = server
        .app
        .sync
        .exchange_as_server(
            &server_user,
            SyncExchangeRequest {
                device_id: device_id.to_string(),
                since_seq: *server_cursor,
                changes: push_changes,
            },
        )
        .await
        .expect("server exchange");
    *server_cursor = resp.next_seq;
    let (_stats, after_pull_seq) = client
        .app
        .sync
        .apply_client_pull(client.user_id, resp.changes)
        .await
        .expect("apply pull");
    *client_local_cursor = next_local_seq.max(after_pull_seq);
}

#[tokio::test]
async fn sync_merges_preferences_plugins_cookies_online_items_and_activity_across_instances() {
    let server = TestInstance::start("server-secret-value-1234567890", "alice").await;
    let client = TestInstance::start("client-secret-value-0987654321", "local").await;

    let t_old = Timestamp::now()
        .checked_sub(SignedDuration::from_secs(120))
        .unwrap();
    let t_new = Timestamp::now()
        .checked_sub(SignedDuration::from_secs(10))
        .unwrap();

    // 1. Server has Dark UI preference; client is untouched default -> server wins UI.
    //    Client changes book font size -> client wins book prefs; neither clobbers the other!
    let mut server_user = server.user().await;
    let mut srv_prefs = server_user.preferences.clone();
    srv_prefs.apply_ui(UiPreferences {
        theme_mode: ThemeMode::Dark,
        seed_color: Some("#2563eb".to_string()),
        ..UiPreferences::default()
    });
    server
        .app
        .sync
        .users
        .update(server.user_id, UserMutation::Preferences(&srv_prefs), t_old)
        .await
        .unwrap();

    let mut client_user = client.user().await;
    let mut cli_prefs = client_user.preferences.clone();
    let mut book_pref = cli_prefs.book().clone();
    book_pref.font_size = 22;
    cli_prefs.apply_book(book_pref);
    client
        .app
        .sync
        .users
        .update(client.user_id, UserMutation::Preferences(&cli_prefs), t_new)
        .await
        .unwrap();

    // 2. Same plugin installed on both with DIFFERENT UUIDs; server has newer cookie in runtime_state,
    //    client updated group_name later -> both changes must survive independently!
    let plugin_src = r#"export default definePlugin({ id: 'demo.book.alpha', name: 'Alpha', version: '1.0.0', domain: 'book', baseUrl: 'https://alpha.example', search() { return []; } });"#;
    let srv_plugin_id = Uuid::now_v7();
    server
        .app
        .sync
        .plugins
        .save(&UserPluginRow {
            id: srv_plugin_id,
            user_id: server.user_id.0,
            media_kind: MediaKind::Book,
            name: "Alpha".to_string(),
            source_url: "https://alpha.example".to_string(),
            group_name: "OldGroup".to_string(),
            enabled: true,
            weight: 0,
            raw_source: plugin_src.to_string(),
            runtime_state: serde_json::json!({ "cookies": { "alpha.example": "SID=fresh_cookie_123" } }),
            last_test_ok: Some(true),
            last_test_msg: None,
            created_at: t_old,
            updated_at: t_new,
        })
        .await
        .unwrap();

    // Online library item on server referencing srv_plugin_id
    server
        .app
        .sync
        .online_items
        .save(&OnlineLibraryItem {
            id: Uuid::now_v7(),
            user_id: server.user_id,
            media_kind: MediaKind::Book,
            source_kind: OnlineItemSourceKind::Online,
            source_id: srv_plugin_id.to_string(),
            item_key: "book-42".to_string(),
            title: "Synced Online Novel".to_string(),
            subtitle: None,
            cover_url: None,
            intro: None,
            kind: None,
            extra: serde_json::json!({}),
            favorite: true,
            favorited_at: Some(t_new),
            progress: Some(OnlineItemProgress {
                unit_index: Some(12),
                position: 0.65,
                total_units: Some(100),
                ..OnlineItemProgress::default()
            }),
            progress_at: Some(t_new),
            created_at: t_old,
            updated_at: t_new,
        })
        .await
        .unwrap();

    // 3. Multi-device daily activity heatmap on the same calendar day -> must SUM without duplicating
    server
        .app
        .sync
        .activity
        .save(&UserActivityDaily {
            id: Uuid::now_v7(),
            user_id: server.user_id,
            media_kind: MediaKind::Book,
            activity_date: "2026-12-02".to_string(),
            duration_secs: 600,
            active_sessions: 2,
            last_item_title: Some("Server Book".to_string()),
            updated_at: t_old,
        })
        .await
        .unwrap();
    client
        .app
        .sync
        .activity
        .save(&UserActivityDaily {
            id: Uuid::now_v7(),
            user_id: client.user_id,
            media_kind: MediaKind::Book,
            activity_date: "2026-12-02".to_string(),
            duration_secs: 400,
            active_sessions: 1,
            last_item_title: Some("Client Book".to_string()),
            updated_at: t_new,
        })
        .await
        .unwrap();

    let mut cli_cursor = 0i64;
    let mut srv_cursor = 0i64;
    run_bidirectional_sync(
        &client,
        &server,
        "dev-phone",
        &mut cli_cursor,
        &mut srv_cursor,
    )
    .await;

    // Verify preferences merged cleanly on both sides
    server_user = server.user().await;
    client_user = client.user().await;
    assert_eq!(client_user.preferences.ui().theme_mode, ThemeMode::Dark);
    assert_eq!(client_user.preferences.book().font_size, 22);
    assert_eq!(server_user.preferences.ui().theme_mode, ThemeMode::Dark);
    assert_eq!(server_user.preferences.book().font_size, 22);

    // Verify plugin & cookie synced to client with its own local UUID, and online item remapped!
    let client_plugins = client
        .app
        .sync
        .plugins
        .list_by_user(client.user_id, Some(MediaKind::Book))
        .await
        .unwrap();
    assert_eq!(client_plugins.len(), 1);
    assert_eq!(
        client_plugins[0].runtime_state["cookies"]["alpha.example"],
        serde_json::json!("SID=fresh_cookie_123")
    );
    let client_online = client
        .app
        .sync
        .online_items
        .list_by_user(client.user_id, MediaKind::Book)
        .await
        .unwrap();
    assert_eq!(client_online.len(), 1);
    assert_eq!(client_online[0].source_id, client_plugins[0].id.to_string());
    assert_eq!(client_online[0].title, "Synced Online Novel");
    assert!(client_online[0].favorite);

    // Verify daily activity summed accurately (600 + 400 = 1000s) on both sides
    let cli_act = client
        .app
        .sync
        .activity
        .find_by_key(client.user_id, MediaKind::Book, "2026-12-02")
        .await
        .unwrap()
        .unwrap();
    let srv_act = server
        .app
        .sync
        .activity
        .find_by_key(server.user_id, MediaKind::Book, "2026-12-02")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(cli_act.duration_secs, 1000);
    assert_eq!(srv_act.duration_secs, 1000);

    // Re-sync with no changes must remain 1000s (no double counting!)
    run_bidirectional_sync(
        &client,
        &server,
        "dev-phone",
        &mut cli_cursor,
        &mut srv_cursor,
    )
    .await;
    let srv_act_after = server
        .app
        .sync
        .activity
        .find_by_key(server.user_id, MediaKind::Book, "2026-12-02")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(srv_act_after.duration_secs, 1000);

    // Now client edits plugin group_name while server updates cookie -> independent LWW preserves both!
    let mut cp = client_plugins[0].clone();
    cp.group_name = "PhoneGroup".to_string();
    cp.updated_at = Timestamp::now();
    client.app.sync.plugins.save(&cp).await.unwrap();

    let mut sp = server
        .app
        .sync
        .plugins
        .find_by_id(srv_plugin_id)
        .await
        .unwrap()
        .unwrap();
    sp.runtime_state = serde_json::json!({ "cookies": { "alpha.example": "SID=rotated_999" } });
    sp.updated_at = Timestamp::now();
    server.app.sync.plugins.save(&sp).await.unwrap();

    run_bidirectional_sync(
        &client,
        &server,
        "dev-phone",
        &mut cli_cursor,
        &mut srv_cursor,
    )
    .await;
    let sp_final = server
        .app
        .sync
        .plugins
        .find_by_id(srv_plugin_id)
        .await
        .unwrap()
        .unwrap();
    let cp_final = client
        .app
        .sync
        .plugins
        .find_by_id(cp.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(sp_final.group_name, "PhoneGroup");
    assert_eq!(cp_final.group_name, "PhoneGroup");
    assert_eq!(
        sp_final.runtime_state["cookies"]["alpha.example"],
        serde_json::json!("SID=rotated_999")
    );
    assert_eq!(
        cp_final.runtime_state["cookies"]["alpha.example"],
        serde_json::json!("SID=rotated_999")
    );
}

#[cfg(feature = "book")]
#[tokio::test]
async fn sync_aligns_books_by_file_hash_supports_tombstones_and_deferred_reapply() {
    use xmedia_book::domain::book::{Book, BookFormat, BookId, BookMetadata, BookSource};
    use xmedia_book::domain::reading::{Bookmark, ReadingLocation, ReadingProgress};
    use xmedia_book::domain::repository::{ProgressScope, ReadingDeleteScope, ReadingMutation};

    let server = TestInstance::start("srv-book-secret-1234567890", "alice").await;
    let client = TestInstance::start("cli-book-secret-0987654321", "local").await;

    let srv_lib = server
        .app
        .libraries
        .ensure_managed_library(MediaKind::Book)
        .await
        .unwrap();
    let cli_lib = client
        .app
        .libraries
        .ensure_managed_library(MediaKind::Book)
        .await
        .unwrap();
    let _ = (srv_lib.id, cli_lib.id);

    let shared_hash = "deadbeef00112233445566778899aabb".to_string();
    let srv_book_id = BookId::new();
    let now = Timestamp::now();
    server
        .app
        .sync
        .book_repo
        .save(&Book {
            id: srv_book_id,
            library_id: srv_lib.id,
            format: BookFormat::Epub,
            source: BookSource::ManagedUpload {
                storage_key: "srv/dune.epub".to_string(),
            },
            file_size: 1024,
            file_hash: shared_hash.clone(),
            cover_key: None,
            metadata: BookMetadata::new("Dune").unwrap(),
            is_missing: false,
            created_at: now,
            updated_at: now,
        })
        .await
        .unwrap();

    // Server sets progress, favorite, and a bookmark BEFORE client imports the book!
    let loc = ReadingLocation {
        progress_percent: 42.5,
        locator: "epubcfi(/6/8!/4/2)".to_string(),
        chapter_index: Some(4),
        page_number: None,
        scroll_ratio: Some(0.5),
    };
    server
        .app
        .sync
        .book_reading_repo
        .save(ReadingMutation::Progress(&ReadingProgress {
            user_id: server.user_id,
            book_id: srv_book_id,
            location: loc.clone(),
            last_read_at: now,
        }))
        .await
        .unwrap();
    server
        .app
        .sync
        .book_reading_repo
        .save(ReadingMutation::Favorite {
            user_id: server.user_id,
            book_id: srv_book_id,
            favorite: true,
        })
        .await
        .unwrap();
    let srv_bm = Bookmark::create(
        server.user_id,
        srv_book_id,
        "Chapter 4",
        Some("Great scene".to_string()),
        42.5,
        "epubcfi(/6/8!/4/2)",
        Some(4),
        None,
        Some(0.5),
    )
    .unwrap();
    server
        .app
        .sync
        .book_reading_repo
        .save(ReadingMutation::Bookmark(&srv_bm))
        .await
        .unwrap();

    // Sync while client does NOT have the file yet -> stored as deferred!
    let mut cli_cursor = 0i64;
    let mut srv_cursor = 0i64;
    run_bidirectional_sync(
        &client,
        &server,
        "dev-tablet",
        &mut cli_cursor,
        &mut srv_cursor,
    )
    .await;
    let deferred = client
        .app
        .sync
        .sync_records
        .list_deferred(client.user_id)
        .await
        .unwrap();
    assert_eq!(
        deferred.len(),
        3,
        "progress + favorite + bookmark must be deferred"
    );

    // Now client imports the same EPUB (different UUID, same file_hash) and calls reapply_deferred()
    let cli_book_id = BookId::new();
    client
        .app
        .sync
        .book_repo
        .save(&Book {
            id: cli_book_id,
            library_id: cli_lib.id,
            format: BookFormat::Epub,
            source: BookSource::ManagedUpload {
                storage_key: "tablet/dune_copy.epub".to_string(),
            },
            file_size: 1024,
            file_hash: shared_hash.clone(),
            cover_key: None,
            metadata: BookMetadata::new("Dune").unwrap(),
            is_missing: false,
            created_at: now,
            updated_at: now,
        })
        .await
        .unwrap();

    let applied = client
        .app
        .sync
        .reapply_deferred(client.user_id)
        .await
        .unwrap();
    assert_eq!(applied, 3);

    let cli_progs = client
        .app
        .sync
        .book_reading_repo
        .query_progress(client.user_id, ProgressScope::Book(cli_book_id))
        .await
        .unwrap();
    assert_eq!(cli_progs.len(), 1);
    assert!((cli_progs[0].location.progress_percent - 42.5).abs() < 1e-6);

    let cli_favs = client
        .app
        .sync
        .book_reading_repo
        .list_favorite_book_ids(client.user_id)
        .await
        .unwrap();
    assert_eq!(cli_favs, vec![cli_book_id]);

    let cli_bms = client
        .app
        .sync
        .book_reading_repo
        .list_bookmarks(client.user_id, Some(cli_book_id))
        .await
        .unwrap();
    assert_eq!(cli_bms.len(), 1);

    // Now delete the bookmark on client -> sync -> must tombstone and delete on server (no resurrection!)
    client
        .app
        .sync
        .book_reading_repo
        .delete_scope(ReadingDeleteScope::Bookmark {
            user_id: client.user_id,
            bookmark_id: cli_bms[0].id,
        })
        .await
        .unwrap();

    run_bidirectional_sync(
        &client,
        &server,
        "dev-tablet",
        &mut cli_cursor,
        &mut srv_cursor,
    )
    .await;
    let srv_bms_after = server
        .app
        .sync
        .book_reading_repo
        .list_bookmarks(server.user_id, Some(srv_book_id))
        .await
        .unwrap();
    assert!(
        srv_bms_after.is_empty(),
        "bookmark deleted on client must be tombstoned on server"
    );
}

#[tokio::test]
async fn sync_http_endpoints_authenticate_via_api_key_and_resolve_lww_conflicts() {
    use axum::body::{Body, to_bytes};
    use axum::http::{Request, StatusCode, header};
    use tower::ServiceExt;
    use xmedia_core::domain::sync::{SyncChangeDto, SyncExchangeResponse, SyncInfoDto, SyncScope};

    let server = TestInstance::start("http-sync-secret-1234567890", "alice").await;
    let user = server.user().await;
    let api_key = user.api_key.clone();
    let router = server.app.router.clone();

    // 1. Unauthenticated request must fail with 401
    let unauth = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/sync/info")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

    // 2. GET /api/v1/sync/info with x-api-key succeeds
    let info_res = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/sync/info")
                .header("x-api-key", api_key.as_str())
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(info_res.status(), StatusCode::OK);
    let info_bytes = to_bytes(info_res.into_body(), 64 * 1024).await.unwrap();
    let info: SyncInfoDto = serde_json::from_slice(&info_bytes).unwrap();
    assert_eq!(info.username, "alice");
    assert_eq!(info.protocol_version, 1);

    // 3. POST /api/v1/sync/exchange pushes a newer UI preference and then rejects a stale one
    let t_new = Timestamp::now();
    let t_stale = t_new.checked_sub(SignedDuration::from_secs(3600)).unwrap();
    let dark_ui = serde_json::to_value(UiPreferences {
        theme_mode: ThemeMode::Dark,
        ..UiPreferences::default()
    })
    .unwrap();
    let light_ui = serde_json::to_value(UiPreferences {
        theme_mode: ThemeMode::Light,
        ..UiPreferences::default()
    })
    .unwrap();

    let req1 = SyncExchangeRequest {
        device_id: "dev-a".to_string(),
        since_seq: 0,
        changes: vec![SyncChangeDto {
            scope: SyncScope::UserPref,
            entity_key: "ui".to_string(),
            updated_at: t_new,
            deleted: false,
            device_id: "dev-a".to_string(),
            payload: dark_ui.clone(),
        }],
    };
    let res1 = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/sync/exchange")
                .header("x-api-key", api_key.as_str())
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(serde_json::to_vec(&req1).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res1.status(), StatusCode::OK);
    let ex1: SyncExchangeResponse =
        serde_json::from_slice(&to_bytes(res1.into_body(), 1024 * 1024).await.unwrap()).unwrap();
    assert_eq!(ex1.push_stats.accepted, 1);

    // Stale push from dev-b must be skipped and server returns the winning Dark UI preference
    let req2 = SyncExchangeRequest {
        device_id: "dev-b".to_string(),
        since_seq: 0,
        changes: vec![SyncChangeDto {
            scope: SyncScope::UserPref,
            entity_key: "ui".to_string(),
            updated_at: t_stale,
            deleted: false,
            device_id: "dev-b".to_string(),
            payload: light_ui,
        }],
    };
    let res2 = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/sync/exchange")
                .header("x-api-key", api_key.as_str())
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(serde_json::to_vec(&req2).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res2.status(), StatusCode::OK);
    let ex2: SyncExchangeResponse =
        serde_json::from_slice(&to_bytes(res2.into_body(), 1024 * 1024).await.unwrap()).unwrap();
    assert_eq!(ex2.push_stats.skipped_stale, 1);
    let ui_back = ex2
        .changes
        .iter()
        .find(|c| c.scope == SyncScope::UserPref && c.entity_key == "ui")
        .expect("server must send back winning ui preference");
    assert_eq!(ui_back.payload, dark_ui);
}
