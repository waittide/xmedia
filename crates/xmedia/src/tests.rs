#[cfg(all(
    feature = "book",
    feature = "comic",
    feature = "music",
    feature = "video"
))]
mod smoke_and_overview_tests {
    use axum::body::{Body, to_bytes};
    use axum::http::{Request, StatusCode, header};
    use tempfile::TempDir;
    use tower::ServiceExt;

    use crate::{XMediaApp, XMediaConfig};

    #[tokio::test]
    async fn unified_gateway_all_four_domains_and_protocols_smoke_test() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("xmedia.db");
        let app_instance = XMediaApp::init(XMediaConfig {
            data_dir: tmp.path().to_path_buf(),
            database_url: format!("sqlite:{}", db_path.display()),
            secret: "unified-gateway-secret".into(),
            jwt_ttl_secs: 3600,
            ffmpeg_bin: "__missing_ffmpeg__".into(),
            external_web_dir: None,
        })
        .await
        .unwrap();

        assert_eq!(app_instance.enabled_modules.len(), 4);
        let app = app_instance.router;

        // 1. Capabilities endpoint lists all 4 enabled modules
        let cap_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/system/capabilities")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(cap_res.status(), StatusCode::OK);
        let cap_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(cap_res.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(cap_json["modules"].as_array().unwrap().len(), 4);

        // 2. Setup initial Admin -> sets HttpOnly session cookie + issues JWT + API key
        let setup_res = app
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
        assert!(setup_res.headers().get(header::SET_COOKIE).is_some());
        let setup_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(setup_res.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        let token = setup_json["token"].as_str().unwrap();
        let api_key = setup_json["user"]["api_key"].as_str().unwrap();

        // 3. System overview shows 4 default managed libraries (Book, Comic, Music, Video)
        let ov_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/system/overview")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ov_res.status(), StatusCode::OK);
        let ov_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(ov_res.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(ov_json["libraries"].as_array().unwrap().len(), 4);

        // 4. Verify all 4 domain REST endpoints + OpenSubsonic + OPDS Book & Comic routers are mounted
        for path in [
            "/api/v1/book/books",
            "/api/v1/comic/home",
            "/api/v1/music/home",
            "/api/v1/video/home",
            "/opds/book/v1.2",
            "/opds/book/v2",
            "/opds/comic/v1.2",
        ] {
            let res = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(path)
                        .header(header::AUTHORIZATION, format!("Bearer {token}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(res.status(), StatusCode::OK, "failed endpoint: {path}");
        }

        let opds_key_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/opds/book/v1.2?api_key={api_key}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(opds_key_res.status(), StatusCode::OK);

        let sub_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/rest/ping.view?apiKey={api_key}&f=json"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(sub_res.status(), StatusCode::OK);

        // 5. Verify SSE endpoint auth (401 without token, 200 with ?token= and Authorization header)
        let unauth_sse = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/events/stream")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(unauth_sse.status(), StatusCode::UNAUTHORIZED);

        let header_sse = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/events/stream")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(header_sse.status(), StatusCode::OK);
        assert!(
            header_sse
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .is_some_and(|ct| ct.starts_with("text/event-stream"))
        );
        assert_eq!(
            header_sse
                .headers()
                .get("x-accel-buffering")
                .and_then(|v| v.to_str().ok()),
            Some("no")
        );
        drop(header_sse);

        // 6. Verify SSE ?token= query auth + live SystemEvent JSON frame delivery
        let query_sse = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/events/stream?token={token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(query_sse.status(), StatusCode::OK);
        assert!(
            query_sse
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .is_some_and(|ct| ct.starts_with("text/event-stream"))
        );

        use futures_core::Stream;
        use std::future::poll_fn;
        use std::pin::Pin;
        use std::time::Duration;
        use xmedia_core::application::ports::{RealtimeEventPort, SystemEvent};
        use xmedia_core::domain::library::MediaKind;

        app_instance.events.publish(SystemEvent::MediaChanged {
            media_kind: MediaKind::Book,
        });

        let mut data_stream = query_sse.into_body().into_data_stream();
        let chunk = tokio::time::timeout(
            Duration::from_secs(2),
            poll_fn(|cx| Pin::new(&mut data_stream).poll_next(cx)),
        )
        .await
        .expect("timed out waiting for SSE event frame")
        .expect("SSE stream ended unexpectedly")
        .expect("SSE body chunk error");

        let raw_frame = String::from_utf8(chunk.to_vec()).unwrap();
        let data_line = raw_frame
            .lines()
            .find_map(|line| line.strip_prefix("data:"))
            .map(str::trim)
            .expect("SSE frame must contain a data: line");
        let parsed: serde_json::Value = serde_json::from_str(data_line).unwrap();
        assert_eq!(parsed["event"], "media_changed");
        assert_eq!(parsed["media_kind"], "book");
    }

    #[tokio::test]
    async fn disabled_permissive_cors_and_app_path_spa_exclusion() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("xmedia_nocors.db");
        let app_instance = XMediaApp::init(XMediaConfig {
            data_dir: tmp.path().to_path_buf(),
            database_url: format!("sqlite:{}", db_path.display()),
            secret: "no-cors-test-secret".into(),
            jwt_ttl_secs: 3600,
            ffmpeg_bin: "__missing_ffmpeg__".into(),
            external_web_dir: None,
        })
        .await
        .unwrap();

        let app = app_instance.router;

        let cors_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/system/capabilities")
                    .header(header::ORIGIN, "https://evil.example")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(cors_res.status(), StatusCode::OK);
        assert!(
            cors_res
                .headers()
                .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .is_none(),
            "Access-Control-Allow-Origin must not be set when permissive CORS is disabled"
        );

        for path in ["/_app", "/_app/", "/_app/unknown"] {
            let res = app
                .clone()
                .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(
                res.status(),
                StatusCode::NOT_FOUND,
                "SPA fallback must not serve HTML for {path}"
            );
        }
    }

    #[tokio::test]
    async fn unified_gateway_pool_and_per_user_overview_isolation() {
        use xmedia_core::application::dto::{CreateLibraryInput, CreateUserInput, SetupAdminInput};
        use xmedia_core::domain::library::{MediaKind, ScanStatus};
        use xmedia_core::domain::user::UserRole;

        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("xmedia_pool.db");
        let app_instance = XMediaApp::init(XMediaConfig {
            data_dir: tmp.path().to_path_buf(),
            database_url: format!("sqlite:{}", db_path.display()),
            secret: "pool-overview-secret-0123456789".into(),
            jwt_ttl_secs: 3600,
            ffmpeg_bin: "__missing_ffmpeg__".into(),
            external_web_dir: None,
        })
        .await
        .unwrap();

        let admin_sess = app_instance
            .auth
            .setup_initial_admin(SetupAdminInput {
                username: "admin".into(),
                display_name: Some("Admin".into()),
                password: "adminpassword123".into(),
            })
            .await
            .unwrap();
        let admin = app_instance
            .auth
            .authenticate(
                xmedia_core::application::dto::AuthCredential::Jwt(&admin_sess.token),
                None,
            )
            .await
            .unwrap();
        app_instance
            .auth
            .create_user(
                &admin,
                CreateUserInput {
                    username: "member".into(),
                    display_name: Some("Member".into()),
                    password: "memberpassword123".into(),
                    role: UserRole::Member,
                },
            )
            .await
            .unwrap();
        let member_sess = app_instance
            .auth
            .login("member", "memberpassword123", None)
            .await
            .unwrap();

        // Mount and scan a local book directory outside data_dir
        let books_tmp = TempDir::new().unwrap();
        let book_dir = books_tmp.path().join("mount_books");
        std::fs::create_dir_all(&book_dir).unwrap();
        std::fs::write(
            book_dir.join("Dune.txt"),
            "Chapter 1\nArrakis is a desert planet.\n",
        )
        .unwrap();
        let lib = app_instance
            .libraries
            .create_local_mount(
                &admin,
                CreateLibraryInput {
                    name: "Local Books".into(),
                    media_kind: MediaKind::Book,
                    root_path: book_dir.to_string_lossy().into_owned(),
                    localized_names: Default::default(),
                },
            )
            .await
            .unwrap();
        app_instance
            .libraries
            .trigger_scan(&admin, lib.id)
            .await
            .unwrap();
        for _ in 0..50 {
            let st = app_instance.libraries.get_library(lib.id).await.unwrap();
            if matches!(st.scan_status, ScanStatus::Completed { .. }) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }

        let app = app_instance.router;

        // All 4 pool endpoints are mounted and accessible to member
        for pool_path in [
            "/api/v1/book/pool",
            "/api/v1/comic/pool",
            "/api/v1/music/pool",
            "/api/v1/video/pool",
        ] {
            let res = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(pool_path)
                        .header(
                            header::AUTHORIZATION,
                            format!("Bearer {}", member_sess.token),
                        )
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(
                res.status(),
                StatusCode::OK,
                "failed pool path: {pool_path}"
            );
        }

        // Before claiming, both admin and member have 0 bound books in /system/overview
        let ov_before_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/system/overview")
                    .header(
                        header::AUTHORIZATION,
                        format!("Bearer {}", admin_sess.token),
                    )
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ov_before_res.status(), StatusCode::OK);
        let ov_before: serde_json::Value = serde_json::from_slice(
            &to_bytes(ov_before_res.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .unwrap();
        let admin_book_cnt_before = ov_before["domains"]
            .as_array()
            .unwrap()
            .iter()
            .find(|d| d["media_kind"] == "book")
            .unwrap()["item_count"]
            .as_u64()
            .unwrap();
        assert_eq!(admin_book_cnt_before, 0);

        // Admin claims the local book library
        let bind_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/book/bindings")
                    .header(
                        header::AUTHORIZATION,
                        format!("Bearer {}", admin_sess.token),
                    )
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({ "library_id": lib.id.0 }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bind_res.status(), StatusCode::OK);

        // Now admin sees 1 book in /system/overview, while member still sees 0
        let ov_admin_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/system/overview")
                    .header(
                        header::AUTHORIZATION,
                        format!("Bearer {}", admin_sess.token),
                    )
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let ov_admin: serde_json::Value = serde_json::from_slice(
            &to_bytes(ov_admin_res.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(
            ov_admin["domains"]
                .as_array()
                .unwrap()
                .iter()
                .find(|d| d["media_kind"] == "book")
                .unwrap()["item_count"]
                .as_u64()
                .unwrap(),
            1
        );

        let ov_member_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/system/overview")
                    .header(
                        header::AUTHORIZATION,
                        format!("Bearer {}", member_sess.token),
                    )
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let ov_member: serde_json::Value = serde_json::from_slice(
            &to_bytes(ov_member_res.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(
            ov_member["domains"]
                .as_array()
                .unwrap()
                .iter()
                .find(|d| d["media_kind"] == "book")
                .unwrap()["item_count"]
                .as_u64()
                .unwrap(),
            0
        );

        // Verify /system/overview exposes host root_path to Admin but redacts it for Member
        let admin_mount_lib = ov_admin["libraries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["name"] == "Local Books")
            .unwrap();
        assert!(
            !admin_mount_lib["kind"]["root_path"]
                .as_str()
                .unwrap()
                .is_empty(),
            "admin should see local mount root_path in /system/overview"
        );
        let member_mount_lib = ov_member["libraries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["name"] == "Local Books")
            .unwrap();
        assert_eq!(
            member_mount_lib["kind"]["root_path"].as_str().unwrap(),
            "",
            "member must never see host root_path in /system/overview"
        );
    }
}

mod unit_tests {
    use std::net::SocketAddr;

    use crate::resolve_allow_private_ips_for_testing;

    #[test]
    fn resolve_allow_private_ips_for_testing_gates_strictly_on_loopback() {
        let loopback_v4: SocketAddr = "127.0.0.1:8090".parse().unwrap();
        let loopback_v6: SocketAddr = "[::1]:8090".parse().unwrap();
        let wildcard_v4: SocketAddr = "0.0.0.0:8090".parse().unwrap();
        let wildcard_v6: SocketAddr = "[::]:8090".parse().unwrap();
        let lan_v4: SocketAddr = "192.168.1.5:8090".parse().unwrap();

        for env_val in [None, Some(""), Some("0"), Some("true"), Some("yes")] {
            assert!(!resolve_allow_private_ips_for_testing(loopback_v4, env_val));
            assert!(!resolve_allow_private_ips_for_testing(loopback_v6, env_val));
            assert!(!resolve_allow_private_ips_for_testing(wildcard_v4, env_val));
            assert!(!resolve_allow_private_ips_for_testing(wildcard_v6, env_val));
            assert!(!resolve_allow_private_ips_for_testing(lan_v4, env_val));
        }

        assert!(resolve_allow_private_ips_for_testing(
            loopback_v4,
            Some("1")
        ));
        assert!(resolve_allow_private_ips_for_testing(
            loopback_v4,
            Some(" 1 ")
        ));
        assert!(resolve_allow_private_ips_for_testing(
            loopback_v6,
            Some("1")
        ));

        assert!(!resolve_allow_private_ips_for_testing(
            wildcard_v4,
            Some("1")
        ));
        assert!(!resolve_allow_private_ips_for_testing(
            wildcard_v6,
            Some("1")
        ));
        assert!(!resolve_allow_private_ips_for_testing(lan_v4, Some("1")));
    }
}

#[cfg(all(feature = "comic", feature = "music", feature = "video"))]
mod gateway_integration_tests {
    use axum::Router;
    use axum::body::{Body, to_bytes};
    use axum::http::header::{AUTHORIZATION, CONTENT_TYPE};
    use axum::http::{Request, StatusCode};
    use axum::routing::get;
    use tempfile::TempDir;
    use tokio::net::TcpListener;
    use tower::ServiceExt;
    use xmedia_core::application::dto::{CreateUserInput, SetupAdminInput};
    use xmedia_core::domain::user::UserRole;

    use crate::{XMediaApp, XMediaConfig, XMediaInitOptions};

    const PNG_1X1: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49,
        0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];

    fn make_cfg(dir: &TempDir) -> XMediaConfig {
        let db_path = dir.path().join("xmedia.db");
        XMediaConfig {
            data_dir: dir.path().to_path_buf(),
            database_url: format!("sqlite:{}", db_path.display()),
            secret: "gateway-seed-test-secret-0123456789".into(),
            jwt_ttl_secs: 3600,
            ffmpeg_bin: "__missing_ffmpeg__".into(),
            external_web_dir: None,
        }
    }

    async fn setup_admin_and_member(app_instance: &XMediaApp) -> (String, String) {
        let admin_sess = app_instance
            .auth
            .setup_initial_admin(SetupAdminInput {
                username: "admin".into(),
                display_name: Some("Admin".into()),
                password: "adminpassword123".into(),
            })
            .await
            .unwrap();
        let admin = app_instance
            .auth
            .authenticate(
                xmedia_core::application::dto::AuthCredential::Jwt(&admin_sess.token),
                None,
            )
            .await
            .unwrap();
        app_instance
            .auth
            .create_user(
                &admin,
                CreateUserInput {
                    username: "member".into(),
                    display_name: Some("Member".into()),
                    password: "memberpassword123".into(),
                    role: UserRole::Member,
                },
            )
            .await
            .unwrap();
        let member_sess = app_instance
            .auth
            .login("member", "memberpassword123", None)
            .await
            .unwrap();
        (admin_sess.token, member_sess.token)
    }

    async fn send_req(
        router: &Router,
        method: &str,
        uri: &str,
        token: Option<&str>,
        body: Body,
        content_type: Option<&str>,
    ) -> (StatusCode, serde_json::Value) {
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(t) = token {
            builder = builder.header(AUTHORIZATION, format!("Bearer {t}"));
        }
        if let Some(ct) = content_type {
            builder = builder.header(CONTENT_TYPE, ct);
        }
        let resp = router
            .clone()
            .oneshot(builder.body(body).unwrap())
            .await
            .unwrap();
        let status = resp.status();
        let bytes = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        let json = if bytes.is_empty() {
            serde_json::Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap_or_else(|_| {
                serde_json::Value::String(String::from_utf8_lossy(&bytes).into_owned())
            })
        };
        (status, json)
    }

    #[tokio::test]
    async fn loopback_allow_private_ips_gating_through_gateway() {
        let mock_router = Router::new()
            .route(
                "/search",
                get(|| async {
                    axum::Json(serde_json::json!({
                        "items": [{
                            "title": "Local Mock Comic",
                            "url": "/comic/1",
                            "cover": "/cover.png"
                        }]
                    }))
                }),
            )
            .route(
                "/cover.png",
                get(|| async { ([(CONTENT_TYPE, "image/png")], PNG_1X1.to_vec()) }),
            );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server_handle = tokio::spawn(async move {
            axum::serve(listener, mock_router).await.unwrap();
        });

        let base_url = format!("http://{addr}");
        let comic_source_json = format!(
            r#"export default definePlugin({{
                id: "loopback.mock.comic",
                name: "Loopback Mock Comic",
                version: "1.0.0",
                domain: "comic",
                baseUrl: "{base_url}",
                async search(ctx, {{ keyword }}) {{
                    const j = ctx.http.get("{base_url}/search", {{ query: {{ q: keyword }} }}).json();
                    return (j.items || []).map(x => ({{ title: x.title, comicUrl: x.url, coverUrl: x.cover }}));
                }},
                async getChapters() {{ return []; }},
                async getPages() {{ return []; }}
            }});"#
        );

        // 1. Default allow_private_ips == false blocks loopback requests
        {
            let tmp_blocked = TempDir::new().unwrap();
            let app_blocked = XMediaApp::init(make_cfg(&tmp_blocked)).await.unwrap();
            let (token, _) = setup_admin_and_member(&app_blocked).await;

            let (st_imp, imp_json) = send_req(
                &app_blocked.router,
                "POST",
                "/api/v1/plugins/import?domain=comic",
                Some(&token),
                Body::from(serde_json::json!({ "raw_json": comic_source_json }).to_string()),
                Some("application/json"),
            )
            .await;
            assert_eq!(st_imp, StatusCode::OK);
            let source_id = imp_json["sources"][0]["id"].as_str().unwrap();

            let (st_search, search_json) = send_req(
                &app_blocked.router,
                "POST",
                "/api/v1/comic/online/search",
                Some(&token),
                Body::from(serde_json::json!({ "keyword": "test" }).to_string()),
                Some("application/json"),
            )
            .await;
            assert_eq!(st_search, StatusCode::OK);
            assert!(search_json["results"].as_array().unwrap().is_empty());
            assert!(!search_json["errors"].as_array().unwrap().is_empty());

            let (st_proxy, _) = send_req(
                &app_blocked.router,
                "GET",
                &format!(
                    "/api/v1/comic/online/image-proxy?url={base_url}/cover.png&source_id={source_id}"
                ),
                Some(&token),
                Body::empty(),
                None,
            )
            .await;
            assert!(
                st_proxy == StatusCode::BAD_REQUEST || st_proxy == StatusCode::FORBIDDEN,
                "expected SSRF rejection, got {st_proxy}"
            );

            for proxy_path in [
                format!("/api/v1/music/online/cover-proxy?url={base_url}/cover.png"),
                format!("/api/v1/video/online/poster-proxy?url={base_url}/cover.png"),
            ] {
                let (st_dom_proxy, _) = send_req(
                    &app_blocked.router,
                    "GET",
                    &proxy_path,
                    Some(&token),
                    Body::empty(),
                    None,
                )
                .await;
                assert!(
                    st_dom_proxy == StatusCode::BAD_REQUEST
                        || st_dom_proxy == StatusCode::FORBIDDEN,
                    "expected SSRF rejection on {proxy_path}, got {st_dom_proxy}"
                );
            }
        }

        // 2. Opt-in allow_private_ips == true allows loopback mock server
        {
            let tmp_allowed = TempDir::new().unwrap();
            let app_allowed = XMediaApp::init_with_options(
                make_cfg(&tmp_allowed),
                XMediaInitOptions {
                    allow_private_ips: true,
                    ..Default::default()
                },
            )
            .await
            .unwrap();
            let (token, _) = setup_admin_and_member(&app_allowed).await;

            let (st_imp, imp_json) = send_req(
                &app_allowed.router,
                "POST",
                "/api/v1/plugins/import?domain=comic",
                Some(&token),
                Body::from(serde_json::json!({ "raw_json": comic_source_json }).to_string()),
                Some("application/json"),
            )
            .await;
            assert_eq!(st_imp, StatusCode::OK);
            let source_id = imp_json["sources"][0]["id"].as_str().unwrap();

            let (st_search, search_json) = send_req(
                &app_allowed.router,
                "POST",
                "/api/v1/comic/online/search",
                Some(&token),
                Body::from(serde_json::json!({ "keyword": "test" }).to_string()),
                Some("application/json"),
            )
            .await;
            assert_eq!(st_search, StatusCode::OK);
            assert_eq!(search_json["results"].as_array().unwrap().len(), 1);
            assert_eq!(search_json["results"][0]["title"], "Local Mock Comic");

            let proxy_resp = app_allowed
                .router
                .clone()
                .oneshot(
                    Request::builder()
                        .method("GET")
                        .uri(format!(
                            "/api/v1/comic/online/image-proxy?url={base_url}/cover.png&source_id={source_id}"
                        ))
                        .header(AUTHORIZATION, format!("Bearer {token}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(proxy_resp.status(), StatusCode::OK);
            assert_eq!(
                proxy_resp
                    .headers()
                    .get(CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok()),
                Some("image/png")
            );

            for proxy_path in [
                format!("/api/v1/music/online/cover-proxy?url={base_url}/cover.png"),
                format!("/api/v1/video/online/poster-proxy?url={base_url}/cover.png"),
            ] {
                let dom_resp = app_allowed
                    .router
                    .clone()
                    .oneshot(
                        Request::builder()
                            .method("GET")
                            .uri(&proxy_path)
                            .header(AUTHORIZATION, format!("Bearer {token}"))
                            .body(Body::empty())
                            .unwrap(),
                    )
                    .await
                    .unwrap();
                assert_eq!(
                    dom_resp.status(),
                    StatusCode::OK,
                    "expected 200 OK on {proxy_path}"
                );
                assert_eq!(
                    dom_resp
                        .headers()
                        .get(CONTENT_TYPE)
                        .and_then(|v| v.to_str().ok()),
                    Some("image/png")
                );
            }
        }

        server_handle.abort();
    }

    #[tokio::test]
    async fn concurrent_manual_imports_produce_no_duplicates() {
        use std::collections::HashSet;
        use std::sync::Arc;
        use tokio::sync::Barrier;

        let tmp = TempDir::new().unwrap();
        let app_instance = XMediaApp::init(make_cfg(&tmp)).await.unwrap();
        let (admin_token, _) = setup_admin_and_member(&app_instance).await;
        let router = app_instance.router;

        let build_domain_plugins = |domain: &str, count: usize| -> Vec<String> {
            (1..=count)
                .map(|idx| match domain {
                    "comic" => format!(
                        r#"export default definePlugin({{
                            id: "conc.comic.{idx}",
                            name: "Conc Comic {idx}",
                            version: "1.0.0",
                            domain: "comic",
                            baseUrl: "https://comic-{idx}.conc.test",
                            async search() {{ return []; }},
                            async getChapters() {{ return []; }},
                            async getPages() {{ return []; }}
                        }});"#
                    ),
                    "music" => format!(
                        r#"export default definePlugin({{
                            id: "conc.music.{idx}",
                            name: "Conc Music {idx}",
                            version: "1.0.0",
                            domain: "music",
                            baseUrl: "https://music-{idx}.conc.test",
                            async search() {{ return []; }},
                            async getStream() {{ return null; }}
                        }});"#
                    ),
                    _ => format!(
                        r#"export default definePlugin({{
                            id: "conc.video.{idx}",
                            name: "Conc Video {idx}",
                            version: "1.0.0",
                            domain: "video",
                            baseUrl: "https://video-{idx}.conc.test",
                            async search() {{ return []; }},
                            async getDetail() {{ return {{ id: "1", title: "T", playGroups: [] }}; }}
                        }});"#
                    ),
                })
                .collect()
        };

        let domains: [(&str, usize); 3] = [("comic", 3), ("music", 3), ("video", 3)];

        // 8 concurrent manual imports per domain = 24 concurrent tasks across a barrier
        let tasks_per_domain = 8usize;
        let total_tasks = domains.len() * tasks_per_domain;
        let barrier = Arc::new(Barrier::new(total_tasks));
        let mut handles = Vec::with_capacity(total_tasks);

        for (domain, count) in domains {
            let sources_vec = build_domain_plugins(domain, count);
            let import_payload =
                Arc::new(serde_json::json!({ "sources": sources_vec }).to_string());
            for _ in 0..tasks_per_domain {
                let r = router.clone();
                let tok = admin_token.clone();
                let bar = barrier.clone();
                let payload = import_payload.clone();
                handles.push(tokio::spawn(async move {
                    bar.wait().await;
                    let (st, json) = send_req(
                        &r,
                        "POST",
                        &format!("/api/v1/plugins/import?domain={domain}"),
                        Some(&tok),
                        Body::from(payload.as_str().to_owned()),
                        Some("application/json"),
                    )
                    .await;
                    (domain, st, json)
                }));
            }
        }

        let mut imported_sums: std::collections::HashMap<&'static str, u64> =
            std::collections::HashMap::new();
        for handle in handles {
            let (domain, st, json) = handle.await.unwrap();
            assert_eq!(st, StatusCode::OK, "domain={domain} body={json}");
            let imp = json["imported_count"].as_u64().unwrap();
            *imported_sums.entry(domain).or_insert(0) += imp;
        }

        for (domain, expected_count) in domains {
            assert_eq!(
                imported_sums.get(domain).copied().unwrap_or(0),
                expected_count as u64,
                "sum of imported_count for {domain} must equal {expected_count}"
            );

            let (st, listed) = send_req(
                &router,
                "GET",
                &format!("/api/v1/plugins?domain={domain}"),
                Some(&admin_token),
                Body::empty(),
                None,
            )
            .await;
            assert_eq!(st, StatusCode::OK);
            let arr = listed.as_array().unwrap();
            assert_eq!(
                arr.len(),
                expected_count,
                "duplicate rows detected for {domain}: got {}",
                arr.len()
            );

            let unique_keys: HashSet<(String, String)> = arr
                .iter()
                .map(|item| {
                    (
                        item["name"].as_str().unwrap().to_string(),
                        item["source_url"].as_str().unwrap().to_string(),
                    )
                })
                .collect();
            assert_eq!(
                unique_keys.len(),
                expected_count,
                "expected {expected_count} unique (name, source_url) entries for {domain}"
            );
        }
    }

    #[tokio::test]
    async fn unified_gateway_theme_defaults_and_online_items_cross_domain_e2e() {
        let tmp = TempDir::new().unwrap();
        let app_instance = XMediaApp::init(make_cfg(&tmp)).await.unwrap();
        let (admin_token, member_token) = setup_admin_and_member(&app_instance).await;
        let router = app_instance.router;

        // 1. New user receives clean Material You defaults via /auth/me
        let (st_me, me) = send_req(
            &router,
            "GET",
            "/api/v1/auth/me",
            Some(&member_token),
            Body::empty(),
            None,
        )
        .await;
        assert_eq!(st_me, StatusCode::OK);
        let member_id = me["id"].as_str().unwrap().to_string();
        assert_eq!(me["preferences"]["theme_mode"], "system");
        assert!(me["preferences"]["seed_color"].is_null());
        assert!(me["preferences"].get("light_preset").is_none());
        assert!(me["preferences"].get("dark_preset").is_none());
        assert!(me["preferences"].get("accent_mode").is_none());

        // 2. Theme mode, seed color, and all four domain preferences persist cleanly across GET /auth/me
        let (st_min, min_res) = send_req(
            &router,
            "PUT",
            "/api/v1/auth/preferences",
            Some(&member_token),
            Body::from(
                serde_json::json!({
                    "theme_mode": "dark",
                    "seed_color": "#006A6A",
                    "book": {
                        "font_family": "serif",
                        "font_size": 21,
                        "line_height": 2.0,
                        "margin_px": 48,
                        "flow": "scrolled"
                    },
                    "comic": {
                        "default_reader_mode": "webtoon",
                        "default_fit_mode": "fit_width",
                        "offset_cover_page": false,
                        "dim_images_in_dark": true
                    },
                    "music": {
                        "transcode_profile": "mp3320"
                    },
                    "video": {
                        "default_quality": "p720",
                        "autoplay_next": false
                    }
                })
                .to_string(),
            ),
            Some("application/json"),
        )
        .await;
        assert_eq!(st_min, StatusCode::OK);
        assert_eq!(min_res["preferences"]["theme_mode"], "dark");
        assert_eq!(min_res["preferences"]["seed_color"], "#006a6a");

        let (st_me_after, me_after) = send_req(
            &router,
            "GET",
            "/api/v1/auth/me",
            Some(&member_token),
            Body::empty(),
            None,
        )
        .await;
        assert_eq!(st_me_after, StatusCode::OK);
        assert_eq!(me_after["preferences"]["book"]["font_family"], "serif");
        assert_eq!(me_after["preferences"]["book"]["font_size"], 21);
        assert_eq!(me_after["preferences"]["book"]["flow"], "scrolled");
        assert_eq!(
            me_after["preferences"]["comic"]["default_reader_mode"],
            "webtoon"
        );
        assert_eq!(
            me_after["preferences"]["comic"]["default_fit_mode"],
            "fit_width"
        );
        assert_eq!(me_after["preferences"]["comic"]["offset_cover_page"], false);
        assert_eq!(me_after["preferences"]["comic"]["dim_images_in_dark"], true);
        assert_eq!(
            me_after["preferences"]["music"]["transcode_profile"],
            "mp3320"
        );
        assert_eq!(me_after["preferences"]["video"]["default_quality"], "p720");
        assert_eq!(me_after["preferences"]["video"]["autoplay_next"], false);

        // 4. Online items are mounted on book/comic/music/video and strictly isolated per domain
        for domain in ["book", "comic", "music", "video"] {
            let (st_put, put_val) = send_req(
                &router,
                "PUT",
                &format!("/api/v1/{domain}/online/items"),
                Some(&member_token),
                Body::from(
                    serde_json::json!({
                        "source_kind": "remote",
                        "source_id": "remote-1",
                        "item_key": "shared-key",
                        "title": format!("Item in {domain}"),
                        "favorite": true,
                        "progress": { "position": 10.0, "duration": 100.0, "completed": false }
                    })
                    .to_string(),
                ),
                Some("application/json"),
            )
            .await;
            assert_eq!(st_put, StatusCode::OK, "domain={domain} body={put_val}");
            assert_eq!(put_val["media_kind"], domain);
            assert_eq!(put_val["availability"], "unverified");
        }

        for domain in ["book", "comic", "music", "video"] {
            let (st_list, list_val) = send_req(
                &router,
                "GET",
                &format!("/api/v1/{domain}/online/items?view=continue"),
                Some(&member_token),
                Body::empty(),
                None,
            )
            .await;
            assert_eq!(st_list, StatusCode::OK);
            assert_eq!(list_val["total"], 1);
            assert_eq!(list_val["items"][0]["media_kind"], domain);
        }

        // 5. Deleting member succeeds and purges online items
        let (st_del_user, del_val) = send_req(
            &router,
            "DELETE",
            &format!("/api/v1/users/{member_id}"),
            Some(&admin_token),
            Body::empty(),
            None,
        )
        .await;
        assert_eq!(st_del_user, StatusCode::OK);
        assert_eq!(del_val["ok"], true);
    }

    #[tokio::test]
    async fn direct_rust_imports_and_ip_scoped_login_rate_limit_work_end_to_end() {
        use axum::extract::ConnectInfo;
        use bytes::Bytes;
        use std::io::{Cursor, Write};
        use std::net::SocketAddr;
        use xmedia_core::application::dto::SetupAdminInput;
        use xmedia_core::domain::library::MediaKind;
        use zip::ZipWriter;
        use zip::write::SimpleFileOptions;

        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("xmedia_direct.db");
        let app_instance = XMediaApp::init(XMediaConfig {
            data_dir: tmp.path().to_path_buf(),
            database_url: format!("sqlite:{}", db_path.display()),
            secret: "direct-import-gateway-secret-32b!".into(),
            jwt_ttl_secs: 3600,
            ffmpeg_bin: "__missing_ffmpeg__".into(),
            external_web_dir: None,
        })
        .await
        .unwrap();

        let session = app_instance
            .auth
            .setup_initial_admin(SetupAdminInput {
                username: "admin".into(),
                display_name: Some("Admin".into()),
                password: "password123".into(),
            })
            .await
            .unwrap();
        let admin_user = app_instance
            .auth
            .authenticate(
                xmedia_core::application::dto::AuthCredential::Jwt(&session.token),
                None,
            )
            .await
            .unwrap();

        // 1. Direct book import without HTTP loopback
        let (book_id, book_title) = app_instance
            .import_local_media(
                &admin_user,
                MediaKind::Book,
                "Direct Book Sample.txt".into(),
                Bytes::from_static(b"Chapter 1\n\nHello direct Rust book import!\n"),
            )
            .await
            .unwrap();
        assert!(!book_id.is_empty());
        assert_eq!(book_title, "Direct Book Sample");

        // 2. Direct comic CBZ import without HTTP loopback (1x1 PNG inside CBZ)
        let tiny_png: &[u8] = &[
            0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, b'I', b'H',
            b'D', b'R', 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, b'I', b'D', b'A', b'T', 0x78,
            0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00,
            0x00, 0x00, 0x00, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82,
        ];
        let mut cbz_buf = Vec::new();
        {
            let mut zip = ZipWriter::new(Cursor::new(&mut cbz_buf));
            zip.start_file("001.png", SimpleFileOptions::default())
                .unwrap();
            zip.write_all(tiny_png).unwrap();
            zip.finish().unwrap();
        }
        let (series_id, series_title) = app_instance
            .import_local_media(
                &admin_user,
                MediaKind::Comic,
                "Direct Manga Vol.01.cbz".into(),
                Bytes::from(cbz_buf),
            )
            .await
            .unwrap();
        assert!(!series_id.is_empty());
        assert!(!series_title.is_empty());

        // 3. Direct WAV audio track import without HTTP loopback
        let sample_rate: u32 = 8000;
        let num_samples: u32 = 8000; // 1 second mono 16-bit PCM
        let data_bytes = num_samples * 2;
        let mut wav = Vec::with_capacity(44 + data_bytes as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&1u16.to_le_bytes()); // mono
        wav.extend_from_slice(&sample_rate.to_le_bytes());
        wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());
        wav.resize(44 + data_bytes as usize, 0u8);

        let (track_id, track_title) = app_instance
            .import_local_media(
                &admin_user,
                MediaKind::Music,
                "Direct Song.wav".into(),
                Bytes::from(wav),
            )
            .await
            .unwrap();
        assert!(!track_id.is_empty());
        assert_eq!(track_title, "Direct Song");

        // 4. Verify IP-scoped login rate limiting on /api/v1/auth/login:
        // Attacker on IP A spamming failed "admin" logins gets 429, while legitimate admin on IP B still logs in with 200 OK!
        let router = app_instance.router;
        let attacker_addr: SocketAddr = "198.51.100.10:50000".parse().unwrap();
        let legit_addr: SocketAddr = "198.51.100.20:50001".parse().unwrap();

        let mut hit_429 = false;
        for _ in 0..25 {
            let mut req = Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header(axum::http::header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"username":"admin","password":"wrong-password"}"#,
                ))
                .unwrap();
            req.extensions_mut().insert(ConnectInfo(attacker_addr));
            let res = router.clone().oneshot(req).await.unwrap();
            if res.status() == StatusCode::TOO_MANY_REQUESTS {
                hit_429 = true;
                break;
            }
            assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
        }
        assert!(
            hit_429,
            "attacker IP must be rate-limited after repeated failures"
        );

        let mut legit_req = Request::builder()
            .method("POST")
            .uri("/api/v1/auth/login")
            .header(axum::http::header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                r#"{"username":"admin","password":"password123"}"#,
            ))
            .unwrap();
        legit_req.extensions_mut().insert(ConnectInfo(legit_addr));
        let legit_res = router.oneshot(legit_req).await.unwrap();
        assert_eq!(
            legit_res.status(),
            StatusCode::OK,
            "legitimate client from distinct IP must not be locked out by attacker IP"
        );
    }

    #[tokio::test]
    async fn unified_plugins_reject_json_rules_auto_infer_domain_and_purge_on_user_deletion() {
        use xmedia_core::domain::repository::UserPluginRepository;

        let tmp = TempDir::new().unwrap();
        let cfg = make_cfg(&tmp);

        let app = XMediaApp::init(cfg.clone()).await.unwrap();
        let (st_setup, setup_json) = send_req(
            &app.router,
            "POST",
            "/api/v1/auth/setup",
            None,
            Body::from(
                serde_json::json!({
                    "username": "admin",
                    "display_name": "Admin",
                    "password": "adminpassword123"
                })
                .to_string(),
            ),
            Some("application/json"),
        )
        .await;
        assert_eq!(st_setup, StatusCode::CREATED);
        let admin_tok = setup_json["token"].as_str().unwrap().to_string();

        // Legacy `/api/v1/music/sources` route is gone (404 under /api/v1)
        let (st_old_route, _) = send_req(
            &app.router,
            "GET",
            "/api/v1/music/sources",
            Some(&admin_tok),
            Body::empty(),
            None,
        )
        .await;
        assert_eq!(st_old_route, StatusCode::NOT_FOUND);

        // Legacy JSON rule imports are rejected with 400 BAD_REQUEST
        let (st_json_reject, _) = send_req(
            &app.router,
            "POST",
            "/api/v1/plugins/import",
            Some(&admin_tok),
            Body::from(
                serde_json::json!({
                    "raw_json": r#"{"sourceName":"LegacyMusic","sourceUrl":"https://legacy-music.example"}"#
                })
                .to_string(),
            ),
            Some("application/json"),
        )
        .await;
        assert_eq!(st_json_reject, StatusCode::BAD_REQUEST);

        // Multi-domain Plugin v2 import without ?domain= auto-infers music + comic!
        let admin_plugins = vec![
            r#"export default definePlugin({
                id: "admin.music.v2",
                name: "AdminMusic",
                version: "1.0.0",
                domain: "music",
                baseUrl: "https://admin-music.example",
                async search() { return []; },
                async getStream() { return null; }
            });"#,
            r#"export default definePlugin({
                id: "admin.comic.v2",
                name: "AdminComic",
                version: "1.0.0",
                domain: "comic",
                baseUrl: "https://admin-comic.example",
                async search() { return []; },
                async getChapters() { return []; },
                async getPages() { return []; }
            });"#,
        ];
        let (st_adm_imp, adm_imp) = send_req(
            &app.router,
            "POST",
            "/api/v1/plugins/import",
            Some(&admin_tok),
            Body::from(serde_json::json!({ "sources": admin_plugins }).to_string()),
            Some("application/json"),
        )
        .await;
        assert_eq!(st_adm_imp, StatusCode::OK);
        let legacy_music_id =
            uuid::Uuid::parse_str(adm_imp["sources"][0]["id"].as_str().unwrap()).unwrap();

        let (st_all, all_plugins) = send_req(
            &app.router,
            "GET",
            "/api/v1/plugins",
            Some(&admin_tok),
            Body::empty(),
            None,
        )
        .await;
        assert_eq!(st_all, StatusCode::OK);
        let all_arr = all_plugins.as_array().unwrap();
        assert_eq!(all_arr.len(), 2);

        // 3. Create member user -> strict isolation (member sees 0 of admin's plugins and gets 404 on admin's IDs)
        let (st_cu, cu_json) = send_req(
            &app.router,
            "POST",
            "/api/v1/users",
            Some(&admin_tok),
            Body::from(
                serde_json::json!({
                    "username": "alice",
                    "display_name": "Alice",
                    "password": "alicepassword123",
                    "role": "member"
                })
                .to_string(),
            ),
            Some("application/json"),
        )
        .await;
        assert_eq!(st_cu, StatusCode::CREATED);
        let alice_id = cu_json["id"].as_str().unwrap().to_string();

        let (st_login, alice_sess) = send_req(
            &app.router,
            "POST",
            "/api/v1/auth/login",
            None,
            Body::from(
                serde_json::json!({
                    "username": "alice",
                    "password": "alicepassword123"
                })
                .to_string(),
            ),
            Some("application/json"),
        )
        .await;
        assert_eq!(st_login, StatusCode::OK);
        let alice_tok = alice_sess["token"].as_str().unwrap().to_string();

        let (st_alice_empty, alice_list0) = send_req(
            &app.router,
            "GET",
            "/api/v1/plugins",
            Some(&alice_tok),
            Body::empty(),
            None,
        )
        .await;
        assert_eq!(st_alice_empty, StatusCode::OK);
        assert!(alice_list0.as_array().unwrap().is_empty());

        let (st_cross, _) = send_req(
            &app.router,
            "GET",
            &format!("/api/v1/plugins/{legacy_music_id}"),
            Some(&alice_tok),
            Body::empty(),
            None,
        )
        .await;
        assert_eq!(st_cross, StatusCode::NOT_FOUND);

        // 4. Alice imports her own music plugin -> invisible to Admin, purged when Admin deletes Alice
        let (st_alice_imp, alice_imp) = send_req(
            &app.router,
            "POST",
            "/api/v1/plugins/import?domain=music",
            Some(&alice_tok),
            Body::from(
                serde_json::json!({
                    "content": r#"export default definePlugin({
                        id: "alice.private.music",
                        name: "AlicePrivate",
                        version: "1.0.0",
                        domain: "music",
                        baseUrl: "https://alice-music.example",
                        async search() { return []; },
                        async getStream() { return null; }
                    });"#
                })
                .to_string(),
            ),
            Some("application/json"),
        )
        .await;
        assert_eq!(st_alice_imp, StatusCode::OK);
        let alice_plugin_id =
            uuid::Uuid::parse_str(alice_imp["sources"][0]["id"].as_str().unwrap()).unwrap();

        // Admin cannot access Alice's private plugin either!
        let (st_admin_cross, _) = send_req(
            &app.router,
            "GET",
            &format!("/api/v1/plugins/{alice_plugin_id}"),
            Some(&admin_tok),
            Body::empty(),
            None,
        )
        .await;
        assert_eq!(st_admin_cross, StatusCode::NOT_FOUND);

        // Delete Alice -> her plugin record in `user_plugins` is purged!
        let (st_del_user, _) = send_req(
            &app.router,
            "DELETE",
            &format!("/api/v1/users/{alice_id}"),
            Some(&admin_tok),
            Body::empty(),
            None,
        )
        .await;
        assert_eq!(st_del_user, StatusCode::OK);

        let (check_db, _) = crate::connect_and_migrate_db(&cfg.database_url)
            .await
            .unwrap();
        let plugins_repo = crate::ToastyUserPluginRepository::new(check_db);
        assert!(
            plugins_repo
                .find_by_id(alice_plugin_id)
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            plugins_repo
                .find_by_id(legacy_music_id)
                .await
                .unwrap()
                .is_some()
        );
    }
}

mod custom_font_and_preferences_tests {
    use axum::body::{Body, to_bytes};
    use axum::http::{Request, StatusCode, header};
    use tempfile::TempDir;
    use tower::ServiceExt;

    use crate::{XMediaApp, XMediaConfig};

    fn build_multipart_body(boundary: &str, parts: &[(&str, Option<&str>, &[u8])]) -> Vec<u8> {
        let mut body = Vec::new();
        for (field, filename, data) in parts {
            body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
            match filename {
                Some(fname) => body.extend_from_slice(
                    format!(
                        "Content-Disposition: form-data; name=\"{field}\"; filename=\"{fname}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
                    )
                    .as_bytes(),
                ),
                None => body.extend_from_slice(
                    format!("Content-Disposition: form-data; name=\"{field}\"\r\n\r\n").as_bytes(),
                ),
            }
            body.extend_from_slice(data);
            body.extend_from_slice(b"\r\n");
        }
        body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
        body
    }

    #[tokio::test]
    async fn custom_fonts_crud_csp_and_ui_font_preferences_roundtrip() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("xmedia_fonts.db");
        let app_instance = XMediaApp::init(XMediaConfig {
            data_dir: tmp.path().to_path_buf(),
            database_url: format!("sqlite:{}", db_path.display()),
            secret: "fonts-integration-secret".into(),
            jwt_ttl_secs: 3600,
            ffmpeg_bin: "__missing_ffmpeg__".into(),
            external_web_dir: None,
        })
        .await
        .unwrap();
        let app = app_instance.router;

        // 1. SPA HTML CSP allows blob: in font-src
        let spa_res = app
            .clone()
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(spa_res.status(), StatusCode::OK);
        let csp = spa_res
            .headers()
            .get(header::CONTENT_SECURITY_POLICY)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(
            csp.contains("font-src 'self' data: blob:"),
            "unexpected SPA CSP: {csp}"
        );

        // 2. Unauthenticated GET /api/v1/fonts is rejected
        let unauth_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/fonts")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(unauth_res.status(), StatusCode::UNAUTHORIZED);

        // 3. Setup initial admin
        let setup_res = app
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
        let cookie_hdr = setup_res
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string();
        let setup_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(setup_res.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        let token = setup_json["token"].as_str().unwrap().to_string();

        // 4. Cookie CSRF blocks cross-origin POST /api/v1/fonts
        let boundary = "XMediaFontBoundary";
        let valid_ttf = b"\x00\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00synthetic-ttf";
        let csrf_body = build_multipart_body(
            boundary,
            &[("file", Some("LXGWWenKai-Regular.ttf"), valid_ttf)],
        );
        let csrf_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/fonts")
                    .header(header::COOKIE, &cookie_hdr)
                    .header(header::HOST, "127.0.0.1:8090")
                    .header(header::ORIGIN, "https://evil.example")
                    .header(
                        header::CONTENT_TYPE,
                        format!("multipart/form-data; boundary={boundary}"),
                    )
                    .body(Body::from(csrf_body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(csrf_res.status(), StatusCode::FORBIDDEN);

        // 5. Reject disguised non-font payload (415 Unsupported Media Type)
        let bad_body = build_multipart_body(
            boundary,
            &[(
                "file",
                Some("disguised.ttf"),
                b"<!doctype html><script>alert(1)</script>",
            )],
        );
        let bad_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/fonts")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .header(
                        header::CONTENT_TYPE,
                        format!("multipart/form-data; boundary={boundary}"),
                    )
                    .body(Body::from(bad_body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_res.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);

        // 6. Upload valid TTF + WOFF2 fonts
        let valid_woff2 = b"wOF2\x00\x01\x00\x00synthetic-woff2-data";
        let upload_body = build_multipart_body(
            boundary,
            &[
                ("file", Some("LXGWWenKai-Regular.ttf"), valid_ttf),
                ("files", Some("JetBrainsMono.woff2"), valid_woff2),
            ],
        );
        let upload_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/fonts")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .header(
                        header::CONTENT_TYPE,
                        format!("multipart/form-data; boundary={boundary}"),
                    )
                    .body(Body::from(upload_body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(upload_res.status(), StatusCode::CREATED);
        let uploaded: serde_json::Value =
            serde_json::from_slice(&to_bytes(upload_res.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        let arr = uploaded.as_array().unwrap();
        assert_eq!(arr.len(), 2);
        let font_id = arr[0]["id"].as_str().unwrap().to_string();
        assert_eq!(arr[0]["name"], "LXGWWenKai-Regular");
        assert_eq!(arr[0]["format"], "ttf");
        assert_eq!(arr[0]["css_format"], "truetype");
        assert_eq!(arr[0]["mime_type"], "font/ttf");
        assert_eq!(arr[0]["size_bytes"], valid_ttf.len());
        assert_eq!(arr[1]["format"], "woff2");
        assert_eq!(arr[1]["css_format"], "woff2");
        assert_eq!(arr[1]["mime_type"], "font/woff2");

        // 7. List fonts & fetch binary font stream
        let list_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/fonts")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(list_res.status(), StatusCode::OK);
        let listed: serde_json::Value =
            serde_json::from_slice(&to_bytes(list_res.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(listed.as_array().unwrap().len(), 2);

        let file_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/fonts/{font_id}/file"))
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(file_res.status(), StatusCode::OK);
        assert_eq!(
            file_res
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok()),
            Some("font/ttf")
        );
        assert_eq!(
            file_res
                .headers()
                .get(header::X_CONTENT_TYPE_OPTIONS)
                .and_then(|v| v.to_str().ok()),
            Some("nosniff")
        );
        assert_eq!(
            file_res
                .headers()
                .get(header::CACHE_CONTROL)
                .and_then(|v| v.to_str().ok()),
            Some("private, max-age=31536000, immutable")
        );
        let fetched_bytes = to_bytes(file_res.into_body(), usize::MAX).await.unwrap();
        assert_eq!(fetched_bytes.as_ref(), valid_ttf);

        // 8. Roundtrip ui_font and book.font_family on /api/v1/auth/preferences
        let prefs_payload = serde_json::json!({
            "theme_mode": "dark",
            "ui_font": format!("  font:{font_id};{{}}<>\"'\\  "),
            "book": {
                "font_family": "inherit"
            }
        });
        let put_prefs_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri("/api/v1/auth/preferences")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(prefs_payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(put_prefs_res.status(), StatusCode::OK);
        let updated_user: serde_json::Value = serde_json::from_slice(
            &to_bytes(put_prefs_res.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .unwrap();
        let expected_spec = format!("font:{font_id}");
        assert_eq!(
            updated_user["preferences"]["ui_font"].as_str(),
            Some(expected_spec.as_str())
        );
        assert_eq!(
            updated_user["preferences"]["book"]["font_family"].as_str(),
            Some("inherit")
        );

        let me_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/auth/me")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let me_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(me_res.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(
            me_json["preferences"]["ui_font"].as_str(),
            Some(expected_spec.as_str())
        );

        // 8b. Non-admin member can list & read global fonts, but cannot upload or delete them
        let create_member_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/users")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        r#"{"username":"member1","display_name":"Member","password":"password123","role":"member"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(create_member_res.status(), StatusCode::CREATED);

        let member_login_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/login")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        r#"{"username":"member1","password":"password123"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(member_login_res.status(), StatusCode::OK);
        let member_login_json: serde_json::Value = serde_json::from_slice(
            &to_bytes(member_login_res.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .unwrap();
        let member_token = member_login_json["token"].as_str().unwrap().to_string();

        let member_list_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/fonts")
                    .header(header::AUTHORIZATION, format!("Bearer {member_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(member_list_res.status(), StatusCode::OK);

        let member_upload_body = build_multipart_body(
            boundary,
            &[("file", Some("LXGWWenKai-Regular.ttf"), valid_ttf)],
        );
        let member_upload_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/fonts")
                    .header(header::AUTHORIZATION, format!("Bearer {member_token}"))
                    .header(
                        header::CONTENT_TYPE,
                        format!("multipart/form-data; boundary={boundary}"),
                    )
                    .body(Body::from(member_upload_body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(member_upload_res.status(), StatusCode::FORBIDDEN);

        let member_del_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("DELETE")
                    .uri(format!("/api/v1/fonts/{font_id}"))
                    .header(header::AUTHORIZATION, format!("Bearer {member_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(member_del_res.status(), StatusCode::FORBIDDEN);

        // Missing /assets/* bundle and unknown /jellyfin/* return 404 (not SPA HTML)
        for not_found_uri in ["/assets/nonexistent-chunk.js", "/jellyfin/nonexistent"] {
            let nf_res = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(not_found_uri)
                        .header(header::AUTHORIZATION, format!("Bearer {token}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(
                nf_res.status(),
                StatusCode::NOT_FOUND,
                "uri={not_found_uri}"
            );
        }

        // 9. Delete font and confirm 404 on subsequent file fetch
        let del_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("DELETE")
                    .uri(format!("/api/v1/fonts/{font_id}"))
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(del_res.status(), StatusCode::OK);
        let del_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(del_res.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(del_json["ok"], true);

        let gone_res = app
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/fonts/{font_id}/file"))
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(gone_res.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn data_dir_lock_and_admin_sqlite_hot_backup_lifecycle() {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("xmedia_backup_e2e.db");
        let cfg = XMediaConfig {
            data_dir: tmp.path().to_path_buf(),
            database_url: format!("sqlite:{}", db_path.display()),
            secret: "backup-e2e-secret-0123456789abcdef".into(),
            jwt_ttl_secs: 3600,
            ffmpeg_bin: "__missing_ffmpeg__".into(),
            external_web_dir: None,
        };

        let app = {
            let app_instance = XMediaApp::init(cfg.clone()).await.unwrap();

            // Concurrent XMediaApp::init against the same data_dir must fail with lock conflict
            let conflict_err = match XMediaApp::init(cfg.clone()).await {
                Ok(_) => panic!("second XMediaApp::init on locked data_dir must fail"),
                Err(err) => err,
            };
            assert!(
                conflict_err.to_string().contains("already locked"),
                "unexpected error: {conflict_err}"
            );

            app_instance.router
        };
        let setup_res = app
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

        // Create member user and verify 403 on /api/v1/system/backups
        let create_member_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/users")
                    .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        r#"{"username":"reader","password":"password123","role":"member"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(create_member_res.status(), StatusCode::CREATED);

        let login_member_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/login")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        r#"{"username":"reader","password":"password123"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        let member_json: serde_json::Value = serde_json::from_slice(
            &to_bytes(login_member_res.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .unwrap();
        let member_token = member_json["token"].as_str().unwrap();

        let forbidden_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/system/backups")
                    .header(header::AUTHORIZATION, format!("Bearer {member_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(forbidden_res.status(), StatusCode::FORBIDDEN);

        // Admin creates online SQLite VACUUM INTO snapshot
        let create_bk_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/system/backups")
                    .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(create_bk_res.status(), StatusCode::CREATED);
        let snap_json: serde_json::Value = serde_json::from_slice(
            &to_bytes(create_bk_res.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .unwrap();
        let snap_name = snap_json["filename"].as_str().unwrap().to_string();

        // Download snapshot and verify SQLite 3 magic header
        let dl_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/system/backups/{snap_name}/download"))
                    .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(dl_res.status(), StatusCode::OK);
        let dl_bytes = to_bytes(dl_res.into_body(), usize::MAX).await.unwrap();
        assert!(dl_bytes.starts_with(b"SQLite format 3\0"));

        // Stage restore and verify restart applies it cleanly after dropping first router
        let stage_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/v1/system/backups/{snap_name}/restore"))
                    .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(stage_res.status(), StatusCode::OK);

        drop(app);
        let restarted = XMediaApp::init(cfg)
            .await
            .expect("re-init after lock drop and staged restore must succeed");
        drop(restarted);
    }

    #[tokio::test]
    async fn interconnect_ping_host_addresses_and_single_use_qr_pairing_lifecycle() {
        let dir = TempDir::new().unwrap();
        let db_path = dir.path().join("xmedia_pair.db");
        let cfg = XMediaConfig {
            data_dir: dir.path().to_path_buf(),
            database_url: format!("sqlite:{}", db_path.display()),
            secret: "test-interconnect-secret-key".to_string(),
            jwt_ttl_secs: 3600,
            ffmpeg_bin: "ffmpeg-nonexistent-bin".to_string(),
            external_web_dir: None,
        };
        let app = {
            let inst = XMediaApp::init(cfg).await.unwrap();
            inst.router
        };

        // 1. Unauthenticated /api/v1/ping returns deterministic 32-char hex host_id matching capabilities
        let ping_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/ping")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ping_res.status(), StatusCode::OK);
        let ping_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(ping_res.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(ping_json["ok"], true);
        let host_id = ping_json["host_id"].as_str().unwrap().to_string();
        assert_eq!(host_id.len(), 32);

        let cap_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/system/capabilities")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let cap_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(cap_res.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(cap_json["host_id"].as_str(), Some(host_id.as_str()));

        // 2. Setup admin & issue QR pairing ticket
        let setup_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/setup")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        r#"{"username":"admin","password":"password123"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        let setup_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(setup_res.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        let admin_token = setup_json["token"].as_str().unwrap();

        let addrs_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/host/addresses")
                    .header(header::HOST, "192.168.1.99:3000")
                    .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(addrs_res.status(), StatusCode::OK);
        let addrs_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(addrs_res.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(addrs_json["host_id"].as_str(), Some(host_id.as_str()));
        assert!(
            addrs_json["addresses"]
                .as_array()
                .unwrap()
                .iter()
                .any(|a| a["url"] == "http://192.168.1.99:3000")
        );

        let ticket_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/pair-ticket")
                    .header(header::HOST, "localhost:3000")
                    .header(header::AUTHORIZATION, format!("Bearer {admin_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ticket_res.status(), StatusCode::CREATED);
        let ticket_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(ticket_res.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        let ticket = ticket_json["ticket"].as_str().unwrap().to_string();
        assert_eq!(ticket_json["expires_in_secs"], 300);

        // 3. Redeem ticket once -> succeeds with session cookie + JWT; replay -> 401
        let redeem_ok = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/pair-redeem")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({ "ticket": ticket }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(redeem_ok.status(), StatusCode::OK);
        assert!(
            redeem_ok
                .headers()
                .get(header::SET_COOKIE)
                .and_then(|v| v.to_str().ok())
                .is_some_and(|c| c.contains("xmedia_token=") && c.contains("HttpOnly"))
        );
        let redeemed_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(redeem_ok.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(redeemed_json["user"]["username"], "admin");

        let redeem_replay = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/pair-redeem")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({ "ticket": ticket }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(redeem_replay.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn serve_exits_promptly_and_releases_data_dir_lock_when_sse_client_is_connected() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let tmp = TempDir::new().unwrap();
        let build_cfg = |dir: &TempDir| XMediaConfig {
            data_dir: dir.path().to_path_buf(),
            database_url: format!("sqlite:{}", dir.path().join("xmedia.db").display()),
            secret: "test-sse-shutdown-secret-key-0123456789".to_string(),
            jwt_ttl_secs: 3600,
            ffmpeg_bin: "ffmpeg-nonexistent-bin".to_string(),
            external_web_dir: None,
        };
        let app = XMediaApp::init(build_cfg(&tmp)).await.unwrap();
        let setup_res = app
            .router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/setup")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        r#"{"username":"admin","password":"password123"}"#,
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

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();

        let server_task = tokio::spawn(async move {
            app.serve(addr, listener, async move {
                let _ = stop_rx.await;
            })
            .await
        });

        // Open a real TCP connection holding `GET /api/v1/events/stream` SSE stream active
        let mut tcp = tokio::net::TcpStream::connect(addr).await.unwrap();
        let req_raw = format!(
            "GET /api/v1/events/stream HTTP/1.1\r\nHost: {addr}\r\nAuthorization: Bearer {admin_token}\r\nAccept: text/event-stream\r\n\r\n"
        );
        tcp.write_all(req_raw.as_bytes()).await.unwrap();

        let mut hdr_buf = [0u8; 512];
        let n = tokio::time::timeout(std::time::Duration::from_secs(2), tcp.read(&mut hdr_buf))
            .await
            .expect("SSE response headers should arrive")
            .unwrap();
        let hdr_text = String::from_utf8_lossy(&hdr_buf[..n]);
        assert!(
            hdr_text.starts_with("HTTP/1.1 200 OK") && hdr_text.contains("text/event-stream"),
            "unexpected SSE response: {hdr_text}"
        );

        // Trigger graceful shutdown while the SSE TCP socket is still open
        let _ = stop_tx.send(());
        let serve_res = tokio::time::timeout(std::time::Duration::from_secs(1), server_task)
            .await
            .expect("XMediaApp::serve must exit promptly without hanging on open SSE stream")
            .unwrap();
        serve_res.unwrap();

        // Immediately restarting XMediaApp on the exact same data_dir must succeed without lock conflict
        let restarted = XMediaApp::init(build_cfg(&tmp))
            .await
            .expect("data_dir lock must be released immediately after serve() returns");
        drop(restarted);
    }

    #[tokio::test]
    async fn system_metrics_enforces_admin_rbac_and_serves_json_and_prometheus() {
        let tmp = TempDir::new().unwrap();
        let cfg = XMediaConfig {
            data_dir: tmp.path().to_path_buf(),
            database_url: format!("sqlite:{}", tmp.path().join("xmedia.db").display()),
            secret: "test-metrics-secret-key-0123456789".to_string(),
            jwt_ttl_secs: 3600,
            ffmpeg_bin: "ffmpeg-nonexistent-bin".to_string(),
            external_web_dir: None,
        };
        let app = XMediaApp::init(cfg).await.unwrap();
        let router = app.router.clone();

        // Setup admin
        let setup_res = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/setup")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "username": "metrics-admin",
                            "password": "strong-password-123"
                        })
                        .to_string(),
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

        // Create standard user
        let create_user_res = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/users")
                    .header("content-type", "application/json")
                    .header("authorization", format!("Bearer {admin_token}"))
                    .body(Body::from(
                        serde_json::json!({
                            "username": "regular-viewer",
                            "display_name": "Viewer",
                            "password": "viewer-password-123",
                            "role": "member"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(create_user_res.status(), StatusCode::CREATED);

        let login_res = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/login")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "username": "regular-viewer",
                            "password": "viewer-password-123"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(login_res.status(), StatusCode::OK);
        let login_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(login_res.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        let user_token = login_json["token"].as_str().unwrap().to_string();

        // Unauthenticated -> 401
        let unauth_res = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/system/metrics")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(unauth_res.status(), StatusCode::UNAUTHORIZED);

        // Non-admin -> 403
        let forbidden_res = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/system/metrics")
                    .header("authorization", format!("Bearer {user_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(forbidden_res.status(), StatusCode::FORBIDDEN);

        // Admin JSON -> 200
        let json_res = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/system/metrics")
                    .header("authorization", format!("Bearer {admin_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(json_res.status(), StatusCode::OK);
        let metrics_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(json_res.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert!(metrics_json["zip_index_cache"].is_object());
        assert!(metrics_json["thumbnail_cache"].is_object());
        assert!(metrics_json["js_bytecode_cache"].is_object());
        assert!(metrics_json["http_client_cache"].is_object());
        assert_eq!(metrics_json["sse_active_connections"], 0);

        // Admin Prometheus -> 200 text/plain
        let prom_res = router
            .oneshot(
                Request::builder()
                    .uri("/api/v1/system/metrics?format=prometheus")
                    .header("authorization", format!("Bearer {admin_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(prom_res.status(), StatusCode::OK);
        let prom_body = String::from_utf8(
            to_bytes(prom_res.into_body(), usize::MAX)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(prom_body.contains("xmedia_zip_index_cache_hits_total"));
        assert!(prom_body.contains("xmedia_js_bytecode_cache_hits_total"));
        assert!(prom_body.contains("xmedia_thumbnail_singleflight_coalesced_total"));
    }

    #[tokio::test]
    async fn sync_info_and_media_check_enforce_admin_only_and_dedup_bind() {
        let tmp = TempDir::new().unwrap();
        let cfg = XMediaConfig {
            data_dir: tmp.path().to_path_buf(),
            database_url: format!("sqlite:{}", tmp.path().join("xmedia.db").display()),
            secret: "test-sync-media-check-secret-0123456789".to_string(),
            jwt_ttl_secs: 3600,
            ffmpeg_bin: "ffmpeg-nonexistent-bin".to_string(),
            external_web_dir: None,
        };
        let app = XMediaApp::init(cfg).await.unwrap();
        let router = app.router.clone();

        // Setup admin
        let setup_res = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/setup")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "username": "sync-admin",
                            "password": "strong-password-123"
                        })
                        .to_string(),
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

        // Create regular member
        let create_user_res = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/users")
                    .header("content-type", "application/json")
                    .header("authorization", format!("Bearer {admin_token}"))
                    .body(Body::from(
                        serde_json::json!({
                            "username": "sync-member",
                            "display_name": "Member",
                            "password": "member-password-123",
                            "role": "member"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(create_user_res.status(), StatusCode::CREATED);

        let login_res = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/login")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "username": "sync-member",
                            "password": "member-password-123"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(login_res.status(), StatusCode::OK);
        let login_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(login_res.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        let member_token = login_json["token"].as_str().unwrap().to_string();

        // 1. GET /api/v1/sync/info reports can_upload_media accurately by role
        let admin_info_res = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/sync/info")
                    .header("authorization", format!("Bearer {admin_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(admin_info_res.status(), StatusCode::OK);
        let admin_info: serde_json::Value = serde_json::from_slice(
            &to_bytes(admin_info_res.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(admin_info["can_upload_media"], true);

        let member_info_res = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/sync/info")
                    .header("authorization", format!("Bearer {member_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(member_info_res.status(), StatusCode::OK);
        let member_info: serde_json::Value = serde_json::from_slice(
            &to_bytes(member_info_res.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(member_info["can_upload_media"], false);

        // 2. Non-admin POST /api/v1/sync/media/check -> 403 Forbidden
        let member_check_res = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/sync/media/check")
                    .header("content-type", "application/json")
                    .header("authorization", format!("Bearer {member_token}"))
                    .body(Body::from(
                        serde_json::json!({
                            "media_kind": "book",
                            "items": [{ "hashes": ["deadbeef"] }],
                            "bind_existing": true
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(member_check_res.status(), StatusCode::FORBIDDEN);

        // 3. Import a book into server pool, unbind it from admin, then verify check_and_bind_media re-binds it
        let txt_bytes = bytes::Bytes::from_static(b"Chapter 1\n\nHello sync deduplication test.");
        let expected_hash = xmedia_core::infra::fingerprint::fast_bytes_fingerprint(&txt_bytes);
        let admin_actor = app
            .auth
            .authenticate(
                xmedia_core::application::dto::AuthCredential::Jwt(&admin_token),
                None,
            )
            .await
            .unwrap();
        let (book_id_str, _title) = app
            .import_local_media(
                &admin_actor,
                xmedia_core::domain::library::MediaKind::Book,
                "dedup-test.txt".to_string(),
                txt_bytes,
            )
            .await
            .unwrap();

        let unbind_res = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("DELETE")
                    .uri(format!("/api/v1/book/bindings/{book_id_str}"))
                    .header("authorization", format!("Bearer {admin_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(unbind_res.status(), StatusCode::OK);

        let check_res = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/sync/media/check")
                    .header("content-type", "application/json")
                    .header("authorization", format!("Bearer {admin_token}"))
                    .body(Body::from(
                        serde_json::json!({
                            "media_kind": "book",
                            "items": [
                                { "hashes": ["nonexistent-hash"] },
                                { "hashes": [expected_hash.to_ascii_uppercase()] }
                            ],
                            "bind_existing": true
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(check_res.status(), StatusCode::OK);
        let check_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(check_res.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        let matches = check_json["matches"].as_array().unwrap();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0]["index"], 1);
        assert_eq!(matches[0]["item_id"], book_id_str);
        assert_eq!(matches[0]["newly_bound"], true);

        // Second check on same hash reports newly_bound == false (idempotent)
        let check_res2 = router
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/sync/media/check")
                    .header("content-type", "application/json")
                    .header("authorization", format!("Bearer {admin_token}"))
                    .body(Body::from(
                        serde_json::json!({
                            "media_kind": "book",
                            "items": [{ "hashes": [expected_hash] }],
                            "bind_existing": true
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(check_res2.status(), StatusCode::OK);
        let check_json2: serde_json::Value =
            serde_json::from_slice(&to_bytes(check_res2.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(check_json2["matches"][0]["newly_bound"], false);
    }
}
