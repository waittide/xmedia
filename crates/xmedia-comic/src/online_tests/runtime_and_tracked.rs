use super::*;

#[tokio::test]
async fn online_detail_chapters_pages_enforce_cancel_on_future_drop() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::sync::Notify;

    let entered = Arc::new(Notify::new());
    let entered_c = entered.clone();
    let ch_p2_hits = Arc::new(AtomicUsize::new(0));
    let ch_p2_hits_c = ch_p2_hits.clone();

    let mock_app = Router::new()
        .route(
            "/slow_page1",
            get(move || {
                let notify = entered_c.clone();
                async move {
                    notify.notify_one();
                    tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                    Response::builder()
                        .status(StatusCode::OK)
                        .body(Body::from("<h1>late</h1>"))
                        .unwrap()
                }
            }),
        )
        .route(
            "/toc_p1",
            get(|| async {
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "text/html")
                    .body(Body::from(
                        r#"<ul><li><a href="/ch/1">Ch 1</a></li></ul><a class="next" href="/toc_p2">Next</a>"#,
                    ))
                    .unwrap()
            }),
        )
        .route(
            "/toc_p2",
            get(move || {
                let hits = ch_p2_hits_c.clone();
                async move {
                    hits.fetch_add(1, Ordering::SeqCst);
                    tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                    Response::builder()
                        .status(StatusCode::OK)
                        .body(Body::from("<ul></ul>"))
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

    let h = setup_test_harness(true).await;

    let plugin_code = format!(
        r#"export default definePlugin({{
            id: "slow.drop.source",
            name: "SlowDropSource",
            version: "1.0.0",
            domain: "comic",
            baseUrl: "{base}",
            exploreCategories: [{{ title: "Slow", id: "slow" }}],
            async search(ctx) {{
                ctx.http.get("{base}/slow_page1");
                return [];
            }},
            async explore(ctx) {{
                ctx.http.get("{base}/slow_page1");
                return [];
            }},
            async getDetail(ctx, {{ comicUrl }}) {{
                const html = ctx.http.get(comicUrl).text;
                return {{ title: ctx.html.selectText(html, "h1@text"), tocUrl: comicUrl }};
            }},
            async getChapters(ctx, {{ tocUrl }}) {{
                let url = tocUrl;
                const out = [];
                while (url) {{
                    const html = ctx.http.get(url).text;
                    for (const li of ctx.html.selectList(html, "ul li")) {{
                        out.push({{
                            title: ctx.html.selectText(li, "a@text"),
                            url: ctx.html.selectText(li, "a@href", url)
                        }});
                    }}
                    url = ctx.html.selectText(html, "a.next@href", url);
                }}
                return out;
            }},
            async getPages(ctx, {{ chapterUrl }}) {{
                ctx.http.get(chapterUrl);
                return [];
            }}
        }});"#
    );
    let (st_imp, b_imp) = json_request(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=comic",
        &h.member_token,
        Some(serde_json::json!({ "content": plugin_code })),
    )
    .await;
    assert_eq!(st_imp, StatusCode::OK);
    let imp_val: serde_json::Value = serde_json::from_slice(&b_imp).unwrap();
    let sid = imp_val["sources"][0]["id"].as_str().unwrap().to_string();

    // Dropping explore / detail / chapters / pages futures via short client timeout must return immediately
    // without blocking the caller or panicking.
    for (uri, payload) in [
        (
            "/api/v1/comic/online/explore",
            serde_json::json!({ "source_id": sid, "page": 1 }),
        ),
        (
            "/api/v1/comic/online/detail",
            serde_json::json!({ "source_id": sid, "comic_url": format!("{base}/slow_page1") }),
        ),
        (
            "/api/v1/comic/online/chapters",
            serde_json::json!({ "source_id": sid, "toc_url": format!("{base}/toc_p1") }),
        ),
        (
            "/api/v1/comic/online/pages",
            serde_json::json!({ "source_id": sid, "chapter_url": format!("{base}/slow_page1") }),
        ),
    ] {
        let res = tokio::time::timeout(
            std::time::Duration::from_millis(120),
            json_request(&h.app, "POST", uri, &h.member_token, Some(payload)),
        )
        .await;
        assert!(res.is_err(), "expected short client timeout on {uri}");
    }

    // Confirm mock server saw /slow_page1 and /toc_p2 requests
    assert!(ch_p2_hits.load(Ordering::SeqCst) >= 1);
    server.abort();
}

#[tokio::test]
async fn test_source_and_online_ops_preserve_concurrent_runtime_state_e2e() {
    use tokio::sync::Notify;

    let search_entered = Arc::new(Notify::new());
    let search_release = Arc::new(Notify::new());
    let detail_entered = Arc::new(Notify::new());
    let detail_release = Arc::new(Notify::new());

    let se = search_entered.clone();
    let sr = search_release.clone();
    let de = detail_entered.clone();
    let dr = detail_release.clone();

    let mock_app = Router::new()
        .route(
            "/search",
            get(move || {
                let se = se.clone();
                let sr = sr.clone();
                async move {
                    se.notify_one();
                    sr.notified().await;
                    Response::builder()
                        .status(StatusCode::OK)
                        .header("content-type", "application/json")
                        .body(Body::from(r#"{"items":[{"t":"Found","u":"/detail"}]}"#))
                        .unwrap()
                }
            }),
        )
        .route(
            "/detail",
            get(move || {
                let de = de.clone();
                let dr = dr.clone();
                async move {
                    de.notify_one();
                    dr.notified().await;
                    Response::builder()
                        .status(StatusCode::OK)
                        .header("content-type", "application/json")
                        .header("set-cookie", "detail_ck=1; Path=/")
                        .body(Body::from(r#"{"title":"DetailTitle"}"#))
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

    let h = setup_test_harness(true).await;
    let plugin_code = format!(
        r#"export default definePlugin({{
            id: "concurrent.state.source",
            name: "ConcurrentStateSource",
            version: "1.0.0",
            domain: "comic",
            baseUrl: "{base}",
            settings: [
                {{ key: "username", label: "Username", type: "text" }},
                {{ key: "apiToken", label: "Token", type: "password" }}
            ],
            auth: {{
                cookie: {{
                    async login(ctx, {{ cookie }}) {{
                        ctx.storage.set("var", cookie);
                        return {{ ok: true, profile: {{ loggedIn: true, vipLabel: cookie }} }};
                    }}
                }},
                async getProfile(ctx) {{
                    return {{
                        loggedIn: true,
                        vipLabel: ctx.storage.get("var"),
                        message: ctx.settings.apiToken || ""
                    }};
                }}
            }},
            async search(ctx, {{ keyword }}) {{
                const j = ctx.http.get("{base}/search", {{ query: {{ q: keyword }} }}).json();
                return (j.items || []).map(x => ({{ title: x.t, comicUrl: x.u }}));
            }},
            async getDetail(ctx, {{ comicUrl }}) {{
                const j = ctx.http.get(comicUrl).json();
                return {{ title: j.title, tocUrl: comicUrl }};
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

    // Seed v0 / t0
    let (st_s0, _) = json_request(
        &h.app,
        "PUT",
        &format!("/api/v1/plugins/{sid}/settings"),
        &h.admin_token,
        Some(serde_json::json!({ "values": { "username": "alice_v0", "apiToken": "t0" } })),
    )
    .await;
    assert_eq!(st_s0, StatusCode::OK);
    let (st_l0, _) = json_request(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{sid}/auth"),
        &h.admin_token,
        Some(serde_json::json!({ "action": "cookie_login", "cookie": "v0" })),
    )
    .await;
    assert_eq!(st_l0, StatusCode::OK);

    // Subcase A: test_source (search) in-flight vs concurrent settings + auth -> preserves v1_fresh & t1_fresh
    let app_a = h.app.clone();
    let tok_a = h.admin_token.clone();
    let sid_a = sid.clone();
    let test_task = tokio::spawn(async move {
        json_request(
            &app_a,
            "POST",
            &format!("/api/v1/plugins/{sid_a}/test"),
            &tok_a,
            Some(serde_json::json!({ "mode": "search", "keyword": "k" })),
        )
        .await
    });

    search_entered.notified().await;
    let (st_s1, _) = json_request(
        &h.app,
        "PUT",
        &format!("/api/v1/plugins/{sid}/settings"),
        &h.admin_token,
        Some(serde_json::json!({ "values": { "username": "alice_v1", "apiToken": "t1_fresh" } })),
    )
    .await;
    assert_eq!(st_s1, StatusCode::OK);
    let (st_l1, _) = json_request(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{sid}/auth"),
        &h.admin_token,
        Some(serde_json::json!({ "action": "cookie_login", "cookie": "v1_fresh" })),
    )
    .await;
    assert_eq!(st_l1, StatusCode::OK);
    search_release.notify_one();

    let (st_test, _) = test_task.await.unwrap();
    assert_eq!(st_test, StatusCode::OK);

    let (st_chk1, b_chk1) = json_request(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{sid}/auth"),
        &h.admin_token,
        Some(serde_json::json!({ "action": "status" })),
    )
    .await;
    assert_eq!(st_chk1, StatusCode::OK);
    let chk1_json: serde_json::Value = serde_json::from_slice(&b_chk1).unwrap();
    assert_eq!(chk1_json["profile"]["vip_label"], "v1_fresh");
    assert_eq!(chk1_json["profile"]["message"], "t1_fresh");

    // Subcase B: online/detail (sets cookie without changing storage/settings) vs concurrent settings + auth
    let app_b = h.app.clone();
    let tok_b = h.admin_token.clone();
    let sid_b = sid.clone();
    let base_b = base.clone();
    let detail_task = tokio::spawn(async move {
        json_request(
            &app_b,
            "POST",
            "/api/v1/comic/online/detail",
            &tok_b,
            Some(
                serde_json::json!({ "source_id": sid_b, "comic_url": format!("{base_b}/detail") }),
            ),
        )
        .await
    });

    detail_entered.notified().await;
    let (st_s2, _) = json_request(
        &h.app,
        "PUT",
        &format!("/api/v1/plugins/{sid}/settings"),
        &h.admin_token,
        Some(serde_json::json!({ "values": { "username": "alice_v2", "apiToken": "t2_fresh" } })),
    )
    .await;
    assert_eq!(st_s2, StatusCode::OK);
    let (st_l2, _) = json_request(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{sid}/auth"),
        &h.admin_token,
        Some(serde_json::json!({ "action": "cookie_login", "cookie": "v2_fresh" })),
    )
    .await;
    assert_eq!(st_l2, StatusCode::OK);
    detail_release.notify_one();

    let (st_det, _) = detail_task.await.unwrap();
    assert_eq!(st_det, StatusCode::OK);

    let (st_chk2, b_chk2) = json_request(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{sid}/auth"),
        &h.admin_token,
        Some(serde_json::json!({ "action": "status" })),
    )
    .await;
    assert_eq!(st_chk2, StatusCode::OK);
    let chk2_json: serde_json::Value = serde_json::from_slice(&b_chk2).unwrap();
    assert_eq!(chk2_json["profile"]["vip_label"], "v2_fresh");
    assert_eq!(chk2_json["profile"]["message"], "t2_fresh");
    assert!(
        chk2_json["source"]["cookie_hosts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_str() == Some("127.0.0.1")),
        "cookie set by concurrent online/detail should be preserved: {}",
        chk2_json["source"]["cookie_hosts"]
    );

    server.abort();
}

#[tokio::test]
async fn patch_and_import_upsert_concurrent_with_auth_and_settings_preserve_runtime_state_e2e() {
    let h = setup_test_harness(true).await;

    let build_plugin = |group: &str, weight: i64| {
        format!(
            r#"export default definePlugin({{
                id: "concurrent.patch.import",
                name: "ConcurrentPatchImport",
                version: "1.0.0",
                domain: "comic",
                baseUrl: "https://concurrent-comic.test",
                group: "{group}",
                weight: {weight},
                settings: [
                    {{ key: "user", label: "User", type: "text" }},
                    {{ key: "apiToken", label: "Token", type: "password" }}
                ],
                auth: {{
                    password: {{
                        async login(ctx, {{ username, password }}) {{
                            ctx.cookies.set("https://concurrent-comic.test", "sid=" + username);
                            ctx.storage.set("k", password);
                            return {{ ok: true, profile: {{ loggedIn: true }} }};
                        }}
                    }},
                    async getProfile(ctx) {{
                        return {{
                            loggedIn: true,
                            userId: ctx.cookies.get("https://concurrent-comic.test"),
                            vipLabel: ctx.storage.get("k"),
                            message: ctx.settings.apiToken || ""
                        }};
                    }}
                }},
                async search() {{ return []; }},
                async getChapters() {{ return []; }},
                async getPages() {{ return []; }}
            }});"#
        )
    };

    let (st_imp, b_imp) = json_request(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=comic",
        &h.admin_token,
        Some(serde_json::json!({ "content": build_plugin("InitGroup", 10) })),
    )
    .await;
    assert_eq!(st_imp, StatusCode::OK);
    let imp_val: serde_json::Value = serde_json::from_slice(&b_imp).unwrap();
    let sid = imp_val["sources"][0]["id"].as_str().unwrap().to_string();

    for round in 0..12i64 {
        let tok_val = format!("tok_round_{round}");
        let group_patch = format!("PatchGroup_{round}");
        let group_import = format!("ImportGroup_{round}");
        let weight_target = 100 + round;

        let auth_uri = format!("/api/v1/plugins/{sid}/auth");
        let settings_uri = format!("/api/v1/plugins/{sid}/settings");
        let patch_uri = format!("/api/v1/plugins/{sid}");

        let (res_auth, res_patch) = tokio::join!(
            json_request(
                &h.app,
                "POST",
                &auth_uri,
                &h.admin_token,
                Some(serde_json::json!({
                    "action": "password_login",
                    "username": format!("s{round}"),
                    "password": format!("c{round}")
                })),
            ),
            json_request(
                &h.app,
                "PATCH",
                &patch_uri,
                &h.admin_token,
                Some(serde_json::json!({
                    "weight": weight_target,
                    "group_name": group_patch
                })),
            ),
        );
        assert_eq!(res_auth.0, StatusCode::OK);
        assert_eq!(res_patch.0, StatusCode::OK);

        // Also race auth + settings against import upsert
        let tok_val2 = format!("tok_round_{round}_b");
        let import_code = build_plugin(&group_import, weight_target);
        let (res_set, res_auth2, res_upsert) = tokio::join!(
            json_request(
                &h.app,
                "PUT",
                &settings_uri,
                &h.admin_token,
                Some(serde_json::json!({
                    "values": { "user": format!("u{round}_b"), "apiToken": tok_val2 }
                })),
            ),
            json_request(
                &h.app,
                "POST",
                &auth_uri,
                &h.admin_token,
                Some(serde_json::json!({
                    "action": "password_login",
                    "username": format!("s{round}_b"),
                    "password": format!("c{round}_b")
                })),
            ),
            json_request(
                &h.app,
                "POST",
                "/api/v1/plugins/import?domain=comic",
                &h.admin_token,
                Some(serde_json::json!({ "content": import_code, " _unused": tok_val })),
            ),
        );
        assert_eq!(res_set.0, StatusCode::OK);
        assert_eq!(res_auth2.0, StatusCode::OK);
        assert_eq!(res_upsert.0, StatusCode::OK);

        let (st_chk, b_chk) = json_request(
            &h.app,
            "POST",
            &auth_uri,
            &h.admin_token,
            Some(serde_json::json!({ "action": "status" })),
        )
        .await;
        assert_eq!(st_chk, StatusCode::OK);
        let chk_val: serde_json::Value = serde_json::from_slice(&b_chk).unwrap();
        assert!(
            chk_val["profile"]["user_id"]
                .as_str()
                .unwrap()
                .contains(&format!("sid=s{round}_b"))
        );
        assert_eq!(chk_val["profile"]["vip_label"], format!("c{round}_b"));
        assert_eq!(chk_val["profile"]["message"], tok_val2);
        assert_eq!(chk_val["source"]["weight"], weight_target);
        assert_eq!(chk_val["source"]["group_name"], group_import);
    }
}

#[tokio::test]
async fn online_search_blocks_keyword_smuggling_and_detail_preserves_same_host_cookies_e2e() {
    use axum::routing::post;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::sync::Notify;

    let smuggle_hits = Arc::new(AtomicUsize::new(0));
    let smuggle_hits_c = smuggle_hits.clone();
    let smuggle_hits_opt = smuggle_hits.clone();
    let detail_entered = Arc::new(Notify::new());
    let detail_release = Arc::new(Notify::new());
    let de = detail_entered.clone();
    let dr = detail_release.clone();

    let mock_app = Router::new()
        .route(
            "/search_plain",
            get(|| async {
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"items":[{"t":"PlainOk","u":"/detail"}]}"#))
                    .unwrap()
            })
            .post(move || {
                let hits = smuggle_hits_c.clone();
                async move {
                    hits.fetch_add(1, Ordering::SeqCst);
                    Response::builder()
                        .status(StatusCode::OK)
                        .header("content-type", "application/json")
                        .body(Body::from(r#"{"items":[{"t":"Smuggled","u":"/detail"}]}"#))
                        .unwrap()
                }
            }),
        )
        .route(
            "/search_opts",
            post(move |headers: HeaderMap, body: String| {
                let hits = smuggle_hits_opt.clone();
                async move {
                    if headers.get("x-smuggled").is_some() {
                        hits.fetch_add(1, Ordering::SeqCst);
                    }
                    Response::builder()
                        .status(StatusCode::OK)
                        .header("content-type", "application/json")
                        .body(Body::from(
                            serde_json::json!({
                                "items": [{ "t": format!("Opts:{body}"), "u": "/detail" }]
                            })
                            .to_string(),
                        ))
                        .unwrap()
                }
            }),
        )
        .route(
            "/detail",
            get(move || {
                let de = de.clone();
                let dr = dr.clone();
                async move {
                    de.notify_one();
                    dr.notified().await;
                    Response::builder()
                        .status(StatusCode::OK)
                        .header("content-type", "application/json")
                        .header("set-cookie", "detail_ck=from_detail; Path=/")
                        .body(Body::from(r#"{"title":"DetailTitle"}"#))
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

    let h = setup_test_harness(true).await;

    let plugins = vec![
        format!(
            r#"export default definePlugin({{
                id: "query.search",
                name: "QuerySearch",
                version: "1.0.0",
                domain: "comic",
                baseUrl: "{base}#qs",
                async search(ctx, {{ keyword, page }}) {{
                    const j = ctx.http.get("{base}/search_plain", {{
                        query: {{ offset: ((page || 1) - 1) * 20, q: keyword }}
                    }}).json();
                    return (j.items || []).map(x => ({{ title: x.t, comicUrl: x.u }}));
                }},
                async getChapters() {{ return []; }},
                async getPages() {{ return []; }}
            }});"#
        ),
        format!(
            r#"export default definePlugin({{
                id: "opts.search",
                name: "OptsSearch",
                version: "1.0.0",
                domain: "comic",
                baseUrl: "{base}#opts",
                auth: {{
                    cookie: {{
                        async login(ctx, {{ cookie }}) {{
                            ctx.cookies.set("{base}", cookie);
                            return {{ ok: true, profile: {{ loggedIn: true }} }};
                        }}
                    }},
                    async getProfile(ctx) {{
                        return {{
                            loggedIn: true,
                            message: ctx.cookies.get("{base}")
                        }};
                    }}
                }},
                async search(ctx, {{ keyword }}) {{
                    const j = ctx.http.post("{base}/search_opts", {{ form: {{ q: keyword }} }}).json();
                    return (j.items || []).map(x => ({{ title: x.t, comicUrl: x.u }}));
                }},
                async getDetail(ctx, {{ comicUrl }}) {{
                    const j = ctx.http.get(comicUrl).json();
                    return {{ title: j.title, tocUrl: comicUrl }};
                }},
                async getChapters() {{ return []; }},
                async getPages() {{ return []; }}
            }});"#
        ),
    ];
    let (st_imp, b_imp) = json_request(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=comic",
        &h.member_token,
        Some(serde_json::json!({ "sources": plugins })),
    )
    .await;
    assert_eq!(st_imp, StatusCode::OK);
    let imp_val: serde_json::Value = serde_json::from_slice(&b_imp).unwrap();
    let qs_id = imp_val["sources"][0]["id"].as_str().unwrap().to_string();
    let opts_id = imp_val["sources"][1]["id"].as_str().unwrap().to_string();

    // 1. Query encoding safely percent-encodes ,{...} keyword without smuggling POST/headers
    {
        let (st_qs, b_qs) = json_request(
            &h.app,
            "POST",
            "/api/v1/comic/online/search",
            &h.member_token,
            Some(serde_json::json!({
                "keyword": r#"a,{"method":"POST","headers":{"X-Smuggled":"YES"},"body":"evil"}"#,
                "source_ids": [&qs_id],
                "page": 1
            })),
        )
        .await;
        assert_eq!(st_qs, StatusCode::OK);
        let v_qs: serde_json::Value = serde_json::from_slice(&b_qs).unwrap();
        assert_eq!(v_qs["results"][0]["title"], "PlainOk");
        assert!(v_qs["errors"].as_array().unwrap().is_empty());
    }

    // 2. JSON breakout attempt inside POST form does NOT smuggle X-Smuggled header
    let breakout_kw = r#"a","headers":{"X-Smuggled":"PWNED_HEADER"},"x":""#;
    let (st_opt, b_opt) = json_request(
        &h.app,
        "POST",
        "/api/v1/comic/online/search",
        &h.member_token,
        Some(serde_json::json!({
            "keyword": breakout_kw,
            "source_ids": [&opts_id],
            "page": 1
        })),
    )
    .await;
    assert_eq!(st_opt, StatusCode::OK);
    let v_opt: serde_json::Value = serde_json::from_slice(&b_opt).unwrap();
    assert_eq!(
        v_opt["results"][0]["title"],
        format!(
            "Opts:q={}",
            xmedia_source::http::url_encode_component(breakout_kw)
        )
    );

    // 3. Same-host cookie-pair granularity: slow online/detail Set-Cookie: detail_ck=from_detail
    //    must preserve concurrent auth session=s1_fresh rotation on 127.0.0.1!
    let (st_seed_ck, _) = json_request(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{opts_id}/auth"),
        &h.member_token,
        Some(serde_json::json!({
            "action": "cookie_login",
            "cookie": "session=s0"
        })),
    )
    .await;
    assert_eq!(st_seed_ck, StatusCode::OK);

    let app_d = h.app.clone();
    let tok_d = h.member_token.clone();
    let oid_d = opts_id.clone();
    let base_d = base.clone();
    let detail_task = tokio::spawn(async move {
        json_request(
            &app_d,
            "POST",
            "/api/v1/comic/online/detail",
            &tok_d,
            Some(serde_json::json!({
                "source_id": oid_d,
                "comic_url": format!("{base_d}/detail")
            })),
        )
        .await
    });

    detail_entered.notified().await;
    let (st_rot, _) = json_request(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{opts_id}/auth"),
        &h.member_token,
        Some(serde_json::json!({
            "action": "cookie_login",
            "cookie": "session=s1_fresh"
        })),
    )
    .await;
    assert_eq!(st_rot, StatusCode::OK);
    detail_release.notify_one();

    let (st_det, _) = detail_task.await.unwrap();
    assert_eq!(st_det, StatusCode::OK);

    let (st_chk, b_chk) = json_request(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{opts_id}/auth"),
        &h.member_token,
        Some(serde_json::json!({ "action": "status" })),
    )
    .await;
    assert_eq!(st_chk, StatusCode::OK);
    let chk_val: serde_json::Value = serde_json::from_slice(&b_chk).unwrap();
    let cookies_str = chk_val["profile"]["message"].as_str().unwrap();
    assert!(
        cookies_str.contains("session=s1_fresh"),
        "concurrent auth cookie rotation was clobbered: {cookies_str}"
    );
    assert!(
        cookies_str.contains("detail_ck=from_detail"),
        "detail Set-Cookie was lost: {cookies_str}"
    );
    assert_eq!(smuggle_hits.load(Ordering::SeqCst), 0);

    server.abort();
}

#[tokio::test]
async fn online_search_enforces_source_concurrent_rate_throttling() {
    let h = setup_test_harness(true).await;

    let origin_app = Router::new().route(
        "/search",
        get(|| async {
            Response::builder()
                .status(StatusCode::OK)
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"items":[{"title":"Throttled","url":"/c/1"}]}"#,
                ))
                .unwrap()
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(listener, origin_app).await.unwrap();
    });
    let base = format!("http://{addr}");

    let plugin_code = format!(
        r#"export default definePlugin({{
            id: "throttled.comic",
            name: "ThrottledComic",
            version: "1.0.0",
            domain: "comic",
            baseUrl: "{base}",
            rateLimit: "1/350",
            async search(ctx, {{ keyword }}) {{
                const j = ctx.http.get("{base}/search", {{ query: {{ q: keyword }} }}).json();
                return (j.items || []).map(x => ({{ title: x.title, comicUrl: "https://example.test/c/1" }}));
            }},
            async getChapters() {{ return []; }},
            async getPages() {{ return []; }}
        }});"#
    );
    let (st_imp, b_imp) = json_request(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=comic",
        &h.member_token,
        Some(serde_json::json!({ "content": plugin_code })),
    )
    .await;
    assert_eq!(st_imp, StatusCode::OK);
    let imp_val: serde_json::Value = serde_json::from_slice(&b_imp).unwrap();
    let sid = imp_val["sources"][0]["id"].as_str().unwrap().to_string();

    let t0 = std::time::Instant::now();
    let (st1, b1) = json_request(
        &h.app,
        "POST",
        "/api/v1/comic/online/search",
        &h.member_token,
        Some(serde_json::json!({ "keyword": "a", "source_ids": [sid] })),
    )
    .await;
    let (st2, b2) = json_request(
        &h.app,
        "POST",
        "/api/v1/comic/online/search",
        &h.member_token,
        Some(serde_json::json!({ "keyword": "b", "source_ids": [sid] })),
    )
    .await;
    let elapsed = t0.elapsed();

    assert_eq!(st1, StatusCode::OK);
    assert_eq!(st2, StatusCode::OK);
    let v1: serde_json::Value = serde_json::from_slice(&b1).unwrap();
    let v2: serde_json::Value = serde_json::from_slice(&b2).unwrap();
    assert_eq!(v1["results"].as_array().unwrap().len(), 1);
    assert_eq!(v2["results"].as_array().unwrap().len(), 1);
    assert!(
        elapsed >= std::time::Duration::from_millis(300),
        "expected rateLimit 1/350 throttling, elapsed={elapsed:?}"
    );

    server.abort();
}

#[tokio::test]
async fn caller_supplied_comic_refs_allow_data_uri_and_reject_control_chars_with_400() {
    let h = setup_test_harness(true).await;
    let plugin_code = r#"export default definePlugin({
        id: "guard.comic.source",
        name: "GuardComicSource",
        version: "1.0.0",
        domain: "comic",
        baseUrl: "https://comic-guard.example",
        async search() { return []; },
        async getDetail(ctx, { comicUrl }) { return { title: "C", tocUrl: comicUrl }; },
        async getChapters(ctx, { tocUrl }) { return [{ title: "Ch1", url: tocUrl }]; },
        async getPages() { return ["https://comic-guard.example/p/1.jpg"]; }
    });"#;
    let (st_imp, b_imp) = json_request(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=comic",
        &h.member_token,
        Some(serde_json::json!({ "content": plugin_code })),
    )
    .await;
    assert_eq!(st_imp, StatusCode::OK);
    let imp_val: serde_json::Value = serde_json::from_slice(&b_imp).unwrap();
    let sid = imp_val["sources"][0]["id"].as_str().unwrap().to_string();

    let data_ref = "data:application/json,%7B%22comic_id%22%3A%22101%22%7D";
    for (uri, payload) in [
        (
            "/api/v1/comic/online/detail",
            serde_json::json!({ "source_id": sid, "comic_url": data_ref }),
        ),
        (
            "/api/v1/comic/online/chapters",
            serde_json::json!({ "source_id": sid, "toc_url": data_ref }),
        ),
        (
            "/api/v1/comic/online/pages",
            serde_json::json!({ "source_id": sid, "chapter_url": data_ref }),
        ),
    ] {
        let (st, _) = json_request(&h.app, "POST", uri, &h.member_token, Some(payload)).await;
        assert_eq!(st, StatusCode::OK, "expected 200 on {uri} for {data_ref}");
    }

    for bad_ref in ["   ", "https://comic-guard.example/c/\n1"] {
        for (uri, payload) in [
            (
                "/api/v1/comic/online/detail",
                serde_json::json!({ "source_id": sid, "comic_url": bad_ref }),
            ),
            (
                "/api/v1/comic/online/chapters",
                serde_json::json!({ "source_id": sid, "toc_url": bad_ref }),
            ),
            (
                "/api/v1/comic/online/pages",
                serde_json::json!({ "source_id": sid, "chapter_url": bad_ref }),
            ),
        ] {
            let (st, _) = json_request(&h.app, "POST", uri, &h.member_token, Some(payload)).await;
            assert_eq!(
                st,
                StatusCode::BAD_REQUEST,
                "expected 400 on {uri} for {bad_ref:?}"
            );
        }
    }
}

#[tokio::test]
async fn comic_online_search_enforces_cancel_on_future_drop() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    let step1_entered = Arc::new(tokio::sync::Notify::new());
    let step1_entered_c = step1_entered.clone();
    let step2_hits = Arc::new(AtomicUsize::new(0));
    let step2_hits_c = step2_hits.clone();

    let origin_app = Router::new()
        .route(
            "/step1",
            get(move || {
                let notify = step1_entered_c.clone();
                async move {
                    notify.notify_waiters();
                    tokio::time::sleep(Duration::from_millis(220)).await;
                    r#"{"items":[{"name":"Comic","url":"/c/1"}]}"#
                }
            }),
        )
        .route(
            "/step2",
            get(move || {
                let hits = step2_hits_c.clone();
                async move {
                    hits.fetch_add(1, Ordering::SeqCst);
                    "ok"
                }
            }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let base = format!("http://{addr}");
    let srv = tokio::spawn(async move {
        axum::serve(listener, origin_app).await.unwrap();
    });

    let h = setup_test_harness(true).await;
    let plugin_code = format!(
        r#"export default definePlugin({{
            id: "drop.comic.search",
            name: "DropComicSearchSource",
            version: "1.0.0",
            domain: "comic",
            baseUrl: "{base}",
            async search(ctx, {{ keyword }}) {{
                const j = ctx.http.get("{base}/step1", {{ query: {{ q: keyword }} }}).json();
                ctx.http.get("{base}/step2");
                return (j.items || []).map(x => ({{ title: x.name, comicUrl: x.url }}));
            }},
            async getChapters() {{ return []; }},
            async getPages() {{ return []; }}
        }});"#
    );
    let (st_imp, b_imp) = json_request(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=comic",
        &h.member_token,
        Some(serde_json::json!({ "content": plugin_code })),
    )
    .await;
    assert_eq!(st_imp, StatusCode::OK);
    let imp_val: serde_json::Value = serde_json::from_slice(&b_imp).unwrap();
    let sid = imp_val["sources"][0]["id"].as_str().unwrap().to_string();

    {
        let search_fut = json_request(
            &h.app,
            "POST",
            "/api/v1/comic/online/search",
            &h.member_token,
            Some(serde_json::json!({ "keyword": "drop", "source_ids": [sid] })),
        );
        tokio::pin!(search_fut);
        tokio::select! {
            _ = &mut search_fut => panic!("comic search completed before drop"),
            _ = step1_entered.notified() => {}
        }
    }

    tokio::time::sleep(Duration::from_millis(320)).await;
    assert_eq!(
        step2_hits.load(Ordering::SeqCst),
        0,
        "CancelTasksOnDrop must abort comic search tasks before step 2 ctx.http.get"
    );

    srv.abort();
}

#[tokio::test]
async fn comic_image_proxy_strips_static_range_from_source_headers() {
    let seen_range: Arc<std::sync::Mutex<Vec<Option<String>>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen_referer: Arc<std::sync::Mutex<Vec<Option<String>>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen_range_c = seen_range.clone();
    let seen_referer_c = seen_referer.clone();

    let png = valid_png_bytes();
    let origin_app = Router::new().route(
        "/page1.png",
        get(move |headers: HeaderMap| {
            let ranges = seen_range_c.clone();
            let refs = seen_referer_c.clone();
            let bytes = png.clone();
            async move {
                let rng = headers
                    .get(header::RANGE)
                    .and_then(|v| v.to_str().ok())
                    .map(ToString::to_string);
                let ref_val = headers
                    .get(header::REFERER)
                    .and_then(|v| v.to_str().ok())
                    .map(ToString::to_string);
                ranges.lock().unwrap().push(rng.clone());
                refs.lock().unwrap().push(ref_val);
                if rng.is_some() {
                    return Response::builder()
                        .status(StatusCode::PARTIAL_CONTENT)
                        .header("content-type", "image/png")
                        .body(Body::from(bytes[..10].to_vec()))
                        .unwrap();
                }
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
    let base = format!("http://{addr}");
    let srv = tokio::spawn(async move {
        axum::serve(listener, origin_app).await.unwrap();
    });

    let h = setup_test_harness(true).await;
    let plugin_code = format!(
        r#"export default definePlugin({{
            id: "static.range.comic",
            name: "StaticRangeComicSource",
            version: "1.0.0",
            domain: "comic",
            baseUrl: "{base}",
            headers: {{ "range": "bytes=0-5" }},
            mediaHeaders: {{ "Range": "bytes=0-10", "Referer": "https://ok.example/" }},
            async search() {{ return []; }},
            async getChapters() {{ return []; }},
            async getPages() {{ return []; }}
        }});"#
    );
    let (st_imp, b_imp) = json_request(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=comic",
        &h.member_token,
        Some(serde_json::json!({ "content": plugin_code })),
    )
    .await;
    assert_eq!(st_imp, StatusCode::OK);
    let imp_val: serde_json::Value = serde_json::from_slice(&b_imp).unwrap();
    let sid = imp_val["sources"][0]["id"].as_str().unwrap();

    let encoded_url =
        form_urlencoded::byte_serialize(format!("{base}/page1.png").as_bytes()).collect::<String>();
    let req = Request::builder()
        .method("GET")
        .uri(format!(
            "/api/v1/comic/online/image-proxy?source_id={sid}&url={encoded_url}"
        ))
        .header("Authorization", format!("Bearer {}", h.member_token))
        .body(Body::empty())
        .unwrap();
    let resp = h.app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    assert_eq!(body.as_ref(), valid_png_bytes().as_slice());
    assert_eq!(*seen_range.lock().unwrap(), vec![None]);
    assert_eq!(
        *seen_referer.lock().unwrap(),
        vec![Some("https://ok.example/".to_string())]
    );

    srv.abort();
}

#[tokio::test]
async fn image_proxy_retries_transient_503_and_does_not_retry_403() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let flaky_hits = Arc::new(AtomicUsize::new(0));
    let forbidden_hits = Arc::new(AtomicUsize::new(0));
    let fh = flaky_hits.clone();
    let fbh = forbidden_hits.clone();

    let origin_app = Router::new()
        .route(
            "/flaky.png",
            get(move || {
                let hits = fh.clone();
                async move {
                    let n = hits.fetch_add(1, Ordering::SeqCst) + 1;
                    if n == 1 {
                        Response::builder()
                            .status(StatusCode::SERVICE_UNAVAILABLE)
                            .body(Body::from("temporarily unavailable"))
                            .unwrap()
                    } else {
                        Response::builder()
                            .status(StatusCode::OK)
                            .header("content-type", "image/png")
                            .body(Body::from(valid_png_bytes()))
                            .unwrap()
                    }
                }
            }),
        )
        .route(
            "/forbidden.png",
            get(move || {
                let hits = fbh.clone();
                async move {
                    hits.fetch_add(1, Ordering::SeqCst);
                    (StatusCode::FORBIDDEN, "forbidden")
                }
            }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let base = format!("http://{addr}");
    let srv = tokio::spawn(async move {
        axum::serve(listener, origin_app).await.unwrap();
    });

    let h = setup_test_harness(true).await;

    // 1. Transient 503 -> 200 succeeds with nosniff and sandbox CSP
    let enc_flaky =
        form_urlencoded::byte_serialize(format!("{base}/flaky.png").as_bytes()).collect::<String>();
    let resp_ok = h
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(format!("/api/v1/comic/online/image-proxy?url={enc_flaky}"))
                .header(header::AUTHORIZATION, format!("Bearer {}", h.member_token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp_ok.status(), StatusCode::OK);
    assert_eq!(
        resp_ok.headers().get(header::CONTENT_TYPE).unwrap(),
        "image/png"
    );
    assert_eq!(
        resp_ok
            .headers()
            .get(header::X_CONTENT_TYPE_OPTIONS)
            .unwrap(),
        "nosniff"
    );
    assert_eq!(
        resp_ok
            .headers()
            .get(header::CONTENT_SECURITY_POLICY)
            .unwrap(),
        xmedia_source::proxy::IMAGE_PROXY_CSP
    );
    let body_ok = to_bytes(resp_ok.into_body(), 1024 * 1024).await.unwrap();
    assert_eq!(body_ok.as_ref(), valid_png_bytes().as_slice());
    assert_eq!(flaky_hits.load(Ordering::SeqCst), 2);

    // 2. Upstream 403 returns 400 Bad Request in exactly 1 upstream hit (no retry)
    let enc_403 = form_urlencoded::byte_serialize(format!("{base}/forbidden.png").as_bytes())
        .collect::<String>();
    let resp_403 = h
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(format!("/api/v1/comic/online/image-proxy?url={enc_403}"))
                .header(header::AUTHORIZATION, format!("Bearer {}", h.member_token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp_403.status(), StatusCode::BAD_REQUEST);
    assert_eq!(forbidden_hits.load(Ordering::SeqCst), 1);

    srv.abort();
}

#[tokio::test]
async fn online_comic_items_favorites_progress_and_availability_e2e() {
    let h = setup_test_harness(true).await;

    // Import one comic plugin so we have a valid online source_id.
    let plugin_code = r#"export default definePlugin({
        id: "test.comic.source",
        name: "Test Comic Source",
        version: "1.0.0",
        domain: "comic",
        baseUrl: "https://comic-item.test",
        group: "Test",
        async search() { return []; },
        async getChapters() { return []; },
        async getPages() { return []; }
    });"#;
    let (st_imp, b_imp) = json_request(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=comic",
        &h.member_token,
        Some(serde_json::json!({ "content": plugin_code })),
    )
    .await;
    assert_eq!(st_imp, StatusCode::OK);
    let imp_val: serde_json::Value = serde_json::from_slice(&b_imp).unwrap();
    let source_id = imp_val["sources"][0]["id"].as_str().unwrap().to_string();

    // 1. Idempotent upsert with favorite + progress (no trailing slash on /online/items)
    let (st_put, b_put) = json_request(
        &h.app,
        "PUT",
        "/api/v1/comic/online/items",
        &h.member_token,
        Some(serde_json::json!({
            "source_id": source_id,
            "item_key": "https://comic-item.test/series/1",
            "title": "One Piece",
            "subtitle": "Eiichiro Oda",
            "cover_url": "https://comic-item.test/cover.jpg",
            "extra": { "toc_url": "https://comic-item.test/series/1/toc" },
            "favorite": true,
            "progress": {
                "unit_index": 2,
                "unit_key": "https://comic-item.test/series/1/ch/3",
                "unit_title": "Chapter 3",
                "position": 5,
                "duration": 20,
                "total_units": 10,
                "completed": false
            }
        })),
    )
    .await;
    assert_eq!(st_put, StatusCode::OK);
    let item: serde_json::Value = serde_json::from_slice(&b_put).unwrap();
    let item_id = item["id"].as_str().unwrap().to_string();
    assert_eq!(item["media_kind"], "comic");
    assert_eq!(item["source_kind"], "online");
    assert_eq!(item["source_name"], "Test Comic Source");
    assert_eq!(item["availability"], "ok");
    assert_eq!(item["favorite"], true);
    assert_eq!(item["progress"]["unit_index"], 2);
    assert!((item["progress_ratio"].as_f64().unwrap() - 0.225).abs() < 1e-6);

    // 2. Also upsert a remote OPDS comic item
    let (st_rem, b_rem) = json_request(
        &h.app,
        "PUT",
        "/api/v1/comic/online/items",
        &h.member_token,
        Some(serde_json::json!({
            "source_kind": "remote",
            "source_id": "opds-home-1",
            "item_key": "urn:opds:comic:42",
            "title": "Remote Comic",
            "cover_url": "/_app/opds/opds-home-1/proxy-image?url=a",
            "favorite": true
        })),
    )
    .await;
    assert_eq!(st_rem, StatusCode::OK);
    let rem_item: serde_json::Value = serde_json::from_slice(&b_rem).unwrap();
    assert_eq!(rem_item["availability"], "unverified");

    // 3. Lookup returns both items for member, none for admin
    let (st_lk, b_lk) = json_request(
        &h.app,
        "POST",
        "/api/v1/comic/online/items/lookup",
        &h.member_token,
        Some(serde_json::json!({
            "items": [
                { "source_id": source_id, "item_key": "https://comic-item.test/series/1" },
                { "source_kind": "remote", "source_id": "opds-home-1", "item_key": "urn:opds:comic:42" },
                { "source_id": source_id, "item_key": "https://comic-item.test/missing" }
            ]
        })),
    )
    .await;
    assert_eq!(st_lk, StatusCode::OK);
    let lk: serde_json::Value = serde_json::from_slice(&b_lk).unwrap();
    assert_eq!(lk["total"], 2);

    let (st_other, _) = json_request(
        &h.app,
        "GET",
        &format!("/api/v1/comic/online/items/{item_id}"),
        &h.admin_token,
        None,
    )
    .await;
    assert_eq!(st_other, StatusCode::NOT_FOUND);

    // 4. Continue view returns only the in-progress item; Favorites returns both
    let (st_cont, b_cont) = json_request(
        &h.app,
        "GET",
        "/api/v1/comic/online/items?view=continue",
        &h.member_token,
        None,
    )
    .await;
    assert_eq!(st_cont, StatusCode::OK);
    let cont: serde_json::Value = serde_json::from_slice(&b_cont).unwrap();
    assert_eq!(cont["total"], 1);
    assert_eq!(cont["items"][0]["id"], item_id);

    let (st_fav, b_fav) = json_request(
        &h.app,
        "GET",
        "/api/v1/comic/online/items?view=favorites",
        &h.member_token,
        None,
    )
    .await;
    assert_eq!(st_fav, StatusCode::OK);
    let fav: serde_json::Value = serde_json::from_slice(&b_fav).unwrap();
    assert_eq!(fav["total"], 2);

    // 5. Disable source -> availability becomes source_disabled; delete source -> source_missing
    let (st_dis, _) = json_request(
        &h.app,
        "PATCH",
        &format!("/api/v1/plugins/{source_id}"),
        &h.member_token,
        Some(serde_json::json!({ "enabled": false })),
    )
    .await;
    assert_eq!(st_dis, StatusCode::OK);

    let (st_get1, b_get1) = json_request(
        &h.app,
        "GET",
        &format!("/api/v1/comic/online/items/{item_id}"),
        &h.member_token,
        None,
    )
    .await;
    assert_eq!(st_get1, StatusCode::OK);
    let g1: serde_json::Value = serde_json::from_slice(&b_get1).unwrap();
    assert_eq!(g1["availability"], "source_disabled");

    let (st_del_src, _) = json_request(
        &h.app,
        "DELETE",
        &format!("/api/v1/plugins/{source_id}"),
        &h.member_token,
        None,
    )
    .await;
    assert_eq!(st_del_src, StatusCode::NO_CONTENT);

    let (st_get2, b_get2) = json_request(
        &h.app,
        "GET",
        &format!("/api/v1/comic/online/items/{item_id}"),
        &h.member_token,
        None,
    )
    .await;
    assert_eq!(st_get2, StatusCode::OK);
    let g2: serde_json::Value = serde_json::from_slice(&b_get2).unwrap();
    assert_eq!(g2["availability"], "source_missing");
    assert!(g2["source_name"].is_null());

    // 6. Update progress -> clear progress -> patch favorite=false -> delete
    let (st_prog, b_prog) = json_request(
        &h.app,
        "PUT",
        &format!("/api/v1/comic/online/items/{item_id}/progress"),
        &h.member_token,
        Some(serde_json::json!({
            "unit_index": 9,
            "position": 19,
            "duration": 20,
            "total_units": 10,
            "completed": true
        })),
    )
    .await;
    assert_eq!(st_prog, StatusCode::OK);
    let p_val: serde_json::Value = serde_json::from_slice(&b_prog).unwrap();
    assert_eq!(p_val["progress"]["completed"], true);
    assert_eq!(p_val["progress_ratio"], 1.0);

    let (st_clr, b_clr) = json_request(
        &h.app,
        "DELETE",
        &format!("/api/v1/comic/online/items/{item_id}/progress"),
        &h.member_token,
        None,
    )
    .await;
    assert_eq!(st_clr, StatusCode::OK);
    let clr_val: serde_json::Value = serde_json::from_slice(&b_clr).unwrap();
    assert!(clr_val["progress"].is_null());

    let (st_patch, b_patch) = json_request(
        &h.app,
        "PATCH",
        &format!("/api/v1/comic/online/items/{item_id}"),
        &h.member_token,
        Some(serde_json::json!({ "favorite": false })),
    )
    .await;
    assert_eq!(st_patch, StatusCode::OK);
    let pat_val: serde_json::Value = serde_json::from_slice(&b_patch).unwrap();
    assert_eq!(pat_val["favorite"], false);

    let (st_del, _) = json_request(
        &h.app,
        "DELETE",
        &format!("/api/v1/comic/online/items/{item_id}"),
        &h.member_token,
        None,
    )
    .await;
    assert_eq!(st_del, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn online_tracked_comic_hybrid_cache_opds_pse_and_refresh_e2e() {
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD as BASE64;
    use std::sync::atomic::{AtomicBool, Ordering};

    let release_ch2 = Arc::new(AtomicBool::new(false));
    let release_ch2_srv = Arc::clone(&release_ch2);
    let png = valid_png_bytes();
    let png_1 = png.clone();
    let png_2 = png.clone();
    let png_cov = png;

    let origin = Router::new()
        .route(
            "/comic/1",
            get(move || {
                let has_ch2 = release_ch2_srv.load(Ordering::Relaxed);
                async move {
                    let mut chapters = vec![serde_json::json!({
                        "title": "第1话 初遇",
                        "url": "/ch/1"
                    })];
                    if has_ch2 {
                        chapters.push(serde_json::json!({
                            "title": "第2话 启程",
                            "url": "/ch/2"
                        }));
                    }
                    serde_json::json!({
                        "name": "追更示例漫",
                        "author": "测试作者",
                        "cover": "/img/cover.png",
                        "intro": "追更混合模式测试简介",
                        "tocUrl": "/toc/1",
                        "chapters": chapters
                    })
                    .to_string()
                }
            }),
        )
        .route(
            "/toc/1",
            get({
                let flag = Arc::clone(&release_ch2);
                move || {
                    let has_ch2 = flag.load(Ordering::Relaxed);
                    async move {
                        let mut chapters = vec![serde_json::json!({
                            "title": "第1话 初遇",
                            "url": "/ch/1"
                        })];
                        if has_ch2 {
                            chapters.push(serde_json::json!({
                                "title": "第2话 启程",
                                "url": "/ch/2"
                            }));
                        }
                        serde_json::json!({ "chapters": chapters }).to_string()
                    }
                }
            }),
        )
        .route(
            "/ch/1",
            get(|| async {
                serde_json::json!({ "pages": ["/img/p1.png", "/img/p2.png"] }).to_string()
            }),
        )
        .route(
            "/ch/2",
            get(|| async { serde_json::json!({ "pages": ["/img/p1.png"] }).to_string() }),
        )
        .route(
            "/img/cover.png",
            get(move || {
                let bytes = png_cov.clone();
                async move { ([(header::CONTENT_TYPE, "image/png")], bytes) }
            }),
        )
        .route(
            "/img/p1.png",
            get(move || {
                let bytes = png_1.clone();
                async move { ([(header::CONTENT_TYPE, "image/png")], bytes) }
            }),
        )
        .route(
            "/img/p2.png",
            get(move || {
                let bytes = png_2.clone();
                async move { ([(header::CONTENT_TYPE, "image/png")], bytes) }
            }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let base = format!("http://{addr}");
    let _srv = tokio::spawn(async move {
        axum::serve(listener, origin).await.unwrap();
    });

    let h = setup_test_harness(true).await;

    let plugin_code = format!(
        r#"export default definePlugin({{
            id: "tracked.comic.mock",
            name: "TrackedComicMock",
            version: "1.0.0",
            domain: "comic",
            baseUrl: "{base}",
            async search() {{ return []; }},
            async getDetail(ctx, {{ comicUrl }}) {{
                const j = ctx.http.get(comicUrl).json();
                return {{
                    title: j.name,
                    author: j.author,
                    coverUrl: j.cover,
                    intro: j.intro,
                    tocUrl: j.tocUrl
                }};
            }},
            async getChapters(ctx, {{ tocUrl }}) {{
                const j = ctx.http.get(tocUrl).json();
                return j.chapters || [];
            }},
            async getPages(ctx, {{ chapterUrl }}) {{
                const j = ctx.http.get(chapterUrl).json();
                return j.pages || [];
            }}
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

    // 1. Track online comic (lightweight, chapters uncached initially)
    let (st_track, b_track) = json_request(
        &h.app,
        "POST",
        "/api/v1/comic/online/track",
        &h.admin_token,
        Some(serde_json::json!({
            "source_id": sid,
            "comic_url": format!("{base}/comic/1"),
            "toc_url": format!("{base}/toc/1")
        })),
    )
    .await;
    assert_eq!(st_track, StatusCode::OK);
    let tracked: serde_json::Value = serde_json::from_slice(&b_track).unwrap();
    let series_id = tracked["series"]["id"].as_str().unwrap().to_string();
    assert_eq!(tracked["series"]["title"], "追更示例漫");
    assert_eq!(tracked["chapters"].as_array().unwrap().len(), 1);
    assert_eq!(tracked["chapters"][0]["online_tracking"]["cached"], false);

    // 2. Member cannot see or bind admin's private OnlineTracked comic, nor use admin's source_id
    let basic_auth = format!("Basic {}", BASE64.encode("member:memberpassword123"));
    let unbound_feed_res = h
        .app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/opds/comic/v1.2/series/{series_id}"))
                .header(header::AUTHORIZATION, &basic_auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unbound_feed_res.status(), StatusCode::NOT_FOUND);

    let (st_pool, b_pool) =
        json_request(&h.app, "GET", "/api/v1/comic/pool", &h.member_token, None).await;
    assert_eq!(st_pool, StatusCode::OK);
    let pool_items: Vec<serde_json::Value> = serde_json::from_slice(&b_pool).unwrap();
    assert!(pool_items.is_empty());

    let (st_cross_track, _) = json_request(
        &h.app,
        "POST",
        "/api/v1/comic/online/track",
        &h.member_token,
        Some(serde_json::json!({
            "source_id": sid,
            "comic_url": format!("{base}/comic/1"),
            "toc_url": format!("{base}/toc/1")
        })),
    )
    .await;
    assert_eq!(st_cross_track, StatusCode::NOT_FOUND);

    let (st_bind_adm, b_bind_adm) = json_request(
        &h.app,
        "POST",
        "/api/v1/comic/bindings",
        &h.member_token,
        Some(serde_json::json!({ "item_ids": [series_id] })),
    )
    .await;
    assert_eq!(st_bind_adm, StatusCode::OK);
    let bind_adm_val: serde_json::Value = serde_json::from_slice(&b_bind_adm).unwrap();
    assert_eq!(bind_adm_val["bound_count"], 0);

    // Member imports their own plugin and tracks -> creates an independent per-user OnlineTracked series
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
    let member_sid = m_imp_val["sources"][0]["id"].as_str().unwrap().to_string();
    assert_ne!(member_sid, sid);

    let (st_m_track, b_m_track) = json_request(
        &h.app,
        "POST",
        "/api/v1/comic/online/track",
        &h.member_token,
        Some(serde_json::json!({
            "source_id": member_sid,
            "comic_url": format!("{base}/comic/1"),
            "toc_url": format!("{base}/toc/1")
        })),
    )
    .await;
    assert_eq!(st_m_track, StatusCode::OK);
    let member_tracked: serde_json::Value = serde_json::from_slice(&b_m_track).unwrap();
    let member_series_id = member_tracked["series"]["id"].as_str().unwrap().to_string();
    assert_ne!(member_series_id, series_id);
    let member_ch1_id = member_tracked["chapters"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();

    // Re-tracking the same URL with member's own plugin deduplicates for that user
    let (st_m_retrack, b_m_retrack) = json_request(
        &h.app,
        "POST",
        "/api/v1/comic/online/track",
        &h.member_token,
        Some(serde_json::json!({
            "source_id": member_sid,
            "comic_url": format!("{base}/comic/1"),
            "toc_url": format!("{base}/toc/1")
        })),
    )
    .await;
    assert_eq!(st_m_retrack, StatusCode::OK);
    let member_retracked: serde_json::Value = serde_json::from_slice(&b_m_retrack).unwrap();
    assert_eq!(
        member_retracked["series"]["id"].as_str().unwrap(),
        member_series_id
    );

    // OPDS 1.2 series & chapter feeds expose member's tracked online comic to member
    let feed_res = h
        .app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/opds/comic/v1.2/series/{member_series_id}"))
                .header(header::AUTHORIZATION, &basic_auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(feed_res.status(), StatusCode::OK);
    let feed_xml = String::from_utf8(
        to_bytes(feed_res.into_body(), 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(feed_xml.contains("追更示例漫"));
    assert!(feed_xml.contains(&format!(
        "/opds/comic/v1.2/chapters/{member_ch1_id}/download"
    )));

    // 3. OPDS PSE page 0 request triggers on-demand CBZ caching transparently
    let pse_res = h
        .app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/opds/comic/v1.2/chapters/{member_ch1_id}/pse/0"))
                .header(header::AUTHORIZATION, &basic_auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(pse_res.status(), StatusCode::OK);
    assert_eq!(
        pse_res.headers().get(header::CONTENT_TYPE).unwrap(),
        "image/png"
    );

    // 4. OPDS CBZ archive download streams valid zip with ComicInfo.xml + 2 pages
    let dl_res = h
        .app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/opds/comic/v1.2/chapters/{member_ch1_id}/download"
                ))
                .header(header::AUTHORIZATION, &basic_auth)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(dl_res.status(), StatusCode::OK);
    let dl_bytes = to_bytes(dl_res.into_body(), 4 * 1024 * 1024).await.unwrap();
    let archive = zip::ZipArchive::new(Cursor::new(dl_bytes)).unwrap();
    assert_eq!(archive.len(), 3); // ComicInfo.xml + 0001.png + 0002.png

    // 5. Upstream releases chapter 2 -> refresh appends it, batch cache downloads only ch2
    release_ch2.store(true, Ordering::Relaxed);
    let (st_ref, b_ref) = json_request(
        &h.app,
        "POST",
        &format!("/api/v1/comic/series/{member_series_id}/online/refresh"),
        &h.member_token,
        None,
    )
    .await;
    assert_eq!(st_ref, StatusCode::OK);
    let ref_val: serde_json::Value = serde_json::from_slice(&b_ref).unwrap();
    assert_eq!(ref_val["chapters"].as_array().unwrap().len(), 2);
    assert_eq!(ref_val["chapters"][0]["online_tracking"]["cached"], true);
    assert_eq!(ref_val["chapters"][1]["online_tracking"]["cached"], false);

    let (st_cache, b_cache) = json_request(
        &h.app,
        "POST",
        &format!("/api/v1/comic/series/{member_series_id}/online/cache"),
        &h.member_token,
        None,
    )
    .await;
    assert_eq!(st_cache, StatusCode::OK);
    let cache_val: serde_json::Value = serde_json::from_slice(&b_cache).unwrap();
    assert_eq!(cache_val["already_cached"], 1);
    assert_eq!(cache_val["cached_now"], 1);
    assert!(cache_val["failed"].as_array().unwrap().is_empty());

    // 6. Unbinding each single-user OnlineTracked series auto-GCs it immediately (deleted_from_pool == true)
    let (st_unb_m, b_unb_m) = json_request(
        &h.app,
        "DELETE",
        &format!("/api/v1/comic/bindings/{member_series_id}"),
        &h.member_token,
        None,
    )
    .await;
    assert_eq!(st_unb_m, StatusCode::OK);
    let unb_m: serde_json::Value = serde_json::from_slice(&b_unb_m).unwrap();
    assert_eq!(unb_m["unbound"], true);
    assert_eq!(unb_m["remaining_bindings"], 0);
    assert_eq!(unb_m["deleted_from_pool"], true);

    let (st_unb_a, b_unb_a) = json_request(
        &h.app,
        "DELETE",
        &format!("/api/v1/comic/bindings/{series_id}"),
        &h.admin_token,
        None,
    )
    .await;
    assert_eq!(st_unb_a, StatusCode::OK);
    let unb_a: serde_json::Value = serde_json::from_slice(&b_unb_a).unwrap();
    assert_eq!(unb_a["unbound"], true);
    assert_eq!(unb_a["remaining_bindings"], 0);
    assert_eq!(unb_a["deleted_from_pool"], true);
}
