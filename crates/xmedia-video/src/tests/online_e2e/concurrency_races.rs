use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::Query;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::Response;
use axum::routing::get;
use serde::Deserialize;

use super::{patch_json, post_json, send_json_with_method, setup_test_app};

#[derive(Debug, Default, Deserialize)]
struct DelayedSearchQuery {
    wd: Option<String>,
}

#[tokio::test]
async fn test_source_concurrent_auth_and_settings_preserves_updated_state_e2e() {
    let (_tmp, app, admin_tok, _member_tok) = setup_test_app(true).await;

    let entered = Arc::new(tokio::sync::Notify::new());
    let release = Arc::new(tokio::sync::Notify::new());
    let entered_srv = entered.clone();
    let release_srv = release.clone();

    let origin_app = Router::new().route(
        "/delayed/search",
        get(move |Query(q): Query<DelayedSearchQuery>| {
            let entered_inner = entered_srv.clone();
            let release_inner = release_srv.clone();
            async move {
                if q.wd.as_deref() == Some("Delayed") {
                    entered_inner.notify_one();
                    let _ = tokio::time::timeout(
                        std::time::Duration::from_secs(5),
                        release_inner.notified(),
                    )
                    .await;
                }
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::json!([{
                            "vodId": "9901",
                            "title": "Delayed Movie",
                            "remarks": "HD"
                        }])
                        .to_string(),
                    ))
                    .unwrap()
            }
        }),
    );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let origin = format!("http://{addr}");
    let srv = tokio::spawn(async move {
        axum::serve(listener, origin_app).await.unwrap();
    });

    let plugin_code = format!(
        r#"export default definePlugin({{
            id: "delayed.mock.vod",
            name: "Delayed Mock VOD",
            version: "1.0.0",
            domain: "video",
            baseUrl: "{origin}",
            settings: [
                {{ key: "username", label: "Username", type: "text" }},
                {{ key: "apiToken", label: "Token", type: "password" }}
            ],
            auth: {{
                cookie: {{
                    async login(ctx, {{ cookie }}) {{
                        ctx.storage.set("var", cookie);
                        return {{ ok: true, profile: {{ loggedIn: true }} }};
                    }}
                }},
                async getProfile(ctx) {{
                    return {{
                        loggedIn: true,
                        userId: ctx.settings.username || "",
                        vipLabel: ctx.storage.get("var"),
                        message: ctx.settings.apiToken || ""
                    }};
                }}
            }},
            async search(ctx, {{ keyword }}) {{
                return ctx.http.get("{origin}/delayed/search", {{ query: {{ wd: keyword }} }}).json();
            }},
            async getDetail() {{
                return {{ id: "9901", title: "Delayed Movie", playGroups: [] }};
            }}
        }});"#
    );

    let (st, import_res) = post_json(
        &app,
        "/api/v1/plugins/import?domain=video",
        &admin_tok,
        serde_json::json!({ "content": plugin_code }),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let sid = import_res["sources"][0]["id"].as_str().unwrap().to_string();

    let (st, _) = send_json_with_method(
        &app,
        "PUT",
        &format!("/api/v1/plugins/{sid}/settings"),
        &admin_tok,
        Some(serde_json::json!({ "values": { "username": "alice_1", "apiToken": "secret_1" } })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let (st, _) = post_json(
        &app,
        &format!("/api/v1/plugins/{sid}/auth"),
        &admin_tok,
        serde_json::json!({ "action": "cookie_login", "cookie": "var_1" }),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let app_for_test = app.clone();
    let tok_for_test = admin_tok.clone();
    let sid_for_test = sid.clone();
    let test_task = tokio::spawn(async move {
        post_json(
            &app_for_test,
            &format!("/api/v1/plugins/{sid_for_test}/test"),
            &tok_for_test,
            serde_json::json!({ "mode": "search", "keyword": "Delayed" }),
        )
        .await
    });

    tokio::time::timeout(std::time::Duration::from_secs(5), entered.notified())
        .await
        .expect("delayed mock search request should reach upstream");

    let (st, _) = send_json_with_method(
        &app,
        "PUT",
        &format!("/api/v1/plugins/{sid}/settings"),
        &admin_tok,
        Some(serde_json::json!({ "values": { "username": "alice_2", "apiToken": "secret_2" } })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let (st, _) = post_json(
        &app,
        &format!("/api/v1/plugins/{sid}/auth"),
        &admin_tok,
        serde_json::json!({ "action": "cookie_login", "cookie": "var_2" }),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    release.notify_one();

    let (st_test, _) = test_task.await.unwrap();
    assert_eq!(st_test, StatusCode::OK);

    let (st_chk, chk) = post_json(
        &app,
        &format!("/api/v1/plugins/{sid}/auth"),
        &admin_tok,
        serde_json::json!({ "action": "status" }),
    )
    .await;
    assert_eq!(st_chk, StatusCode::OK);
    assert_eq!(chk["profile"]["user_id"], "alice_2");
    assert_eq!(chk["profile"]["vip_label"], "var_2");
    assert_eq!(chk["profile"]["message"], "secret_2");

    srv.abort();
}

fn race_plugin_code(origin: &str, weight: i64, group_name: &str) -> String {
    format!(
        r#"export default definePlugin({{
            id: "race.vod.plugin",
            name: "Race VOD Plugin",
            version: "1.0.0",
            domain: "video",
            baseUrl: "{origin}",
            group: "{group_name}",
            weight: {weight},
            settings: [
                {{ key: "user", label: "User", type: "text" }},
                {{ key: "apiToken", label: "Token", type: "password" }}
            ],
            auth: {{
                password: {{
                    async login(ctx, {{ username, password }}) {{
                        ctx.cookies.set("{origin}", "sid=" + username);
                        ctx.storage.set("cache_u", password);
                        return {{ ok: true, profile: {{ loggedIn: true }} }};
                    }}
                }},
                async getProfile(ctx) {{
                    return {{
                        loggedIn: true,
                        userId: ctx.cookies.get("{origin}"),
                        vipLabel: ctx.storage.get("cache_u"),
                        message: ctx.settings.apiToken || ""
                    }};
                }}
            }},
            async search() {{ return []; }},
            async getDetail() {{ return {{ id: "1", title: "T", playGroups: [] }}; }}
        }});"#
    )
}

#[tokio::test]
async fn patch_and_import_upsert_concurrent_with_auth_and_settings_have_zero_lost_updates_e2e() {
    let (_tmp, app, admin_tok, _member_tok) = setup_test_app(true).await;
    let origin = "https://race-vod.example";

    let (st, imp) = post_json(
        &app,
        "/api/v1/plugins/import?domain=video",
        &admin_tok,
        serde_json::json!({ "content": race_plugin_code(origin, 10, "Init") }),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let sid = imp["sources"][0]["id"].as_str().unwrap().to_string();

    for round in 1..=10i64 {
        let w = 100 + round;
        let grp = format!("Grp_{round}");
        let tok = format!("tok_{round}");
        let auth_uri = format!("/api/v1/plugins/{sid}/auth");
        let settings_uri = format!("/api/v1/plugins/{sid}/settings");
        let patch_uri = format!("/api/v1/plugins/{sid}");

        let (r_patch, r_auth, r_set) = tokio::join!(
            patch_json(
                &app,
                &patch_uri,
                &admin_tok,
                serde_json::json!({ "weight": w, "group_name": grp }),
            ),
            post_json(
                &app,
                &auth_uri,
                &admin_tok,
                serde_json::json!({
                    "action": "password_login",
                    "username": format!("u{round}"),
                    "password": format!("c{round}")
                }),
            ),
            send_json_with_method(
                &app,
                "PUT",
                &settings_uri,
                &admin_tok,
                Some(
                    serde_json::json!({ "values": { "user": format!("u{round}"), "apiToken": tok } })
                ),
            ),
        );
        assert_eq!(r_patch.0, StatusCode::OK);
        assert_eq!(r_auth.0, StatusCode::OK);
        assert_eq!(r_set.0, StatusCode::OK);

        // Also race import upsert with auth
        let grp2 = format!("Upsert_{round}");
        let (r_imp, r_auth2) = tokio::join!(
            post_json(
                &app,
                "/api/v1/plugins/import?domain=video",
                &admin_tok,
                serde_json::json!({ "content": race_plugin_code(origin, w, &grp2) }),
            ),
            post_json(
                &app,
                &auth_uri,
                &admin_tok,
                serde_json::json!({
                    "action": "password_login",
                    "username": format!("u{round}_b"),
                    "password": format!("c{round}_b")
                }),
            ),
        );
        assert_eq!(r_imp.0, StatusCode::OK);
        assert_eq!(r_auth2.0, StatusCode::OK);

        let (st_chk, chk) = post_json(
            &app,
            &auth_uri,
            &admin_tok,
            serde_json::json!({ "action": "status" }),
        )
        .await;
        assert_eq!(st_chk, StatusCode::OK);
        assert!(
            chk["profile"]["user_id"]
                .as_str()
                .unwrap()
                .contains(&format!("sid=u{round}_b"))
        );
        assert_eq!(chk["profile"]["vip_label"], format!("c{round}_b"));
        assert_eq!(chk["profile"]["message"], tok);
        assert_eq!(chk["source"]["weight"], w);
        assert_eq!(chk["source"]["group_name"], grp2);
    }
}

#[tokio::test]
async fn same_host_browse_set_cookie_concurrent_with_auth_preserves_both_e2e() {
    let (_tmp, app, admin_tok, member_tok) = setup_test_app(true).await;

    let entered = Arc::new(tokio::sync::Notify::new());
    let release = Arc::new(tokio::sync::Notify::new());
    let entered_srv = entered.clone();
    let release_srv = release.clone();

    let origin_app = Router::new()
        .route(
            "/browse",
            get(move || {
                let entered_inner = entered_srv.clone();
                let release_inner = release_srv.clone();
                async move {
                    entered_inner.notify_one();
                    let _ = tokio::time::timeout(
                        std::time::Duration::from_secs(5),
                        release_inner.notified(),
                    )
                    .await;
                    Response::builder()
                        .status(StatusCode::OK)
                        .header("content-type", "application/json")
                        .header(
                            header::SET_COOKIE,
                            "cf_bm=browse_cookie_123; Path=/; HttpOnly",
                        )
                        .body(Body::from(
                            serde_json::json!({
                                "list": [{ "id": "vid-1", "title": "SameHost Movie" }]
                            })
                            .to_string(),
                        ))
                        .unwrap()
                }
            }),
        )
        .route(
            "/echo",
            get(|headers: HeaderMap| async move {
                let cookie_hdr = headers
                    .get(header::COOKIE)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("")
                    .to_string();
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::json!({ "cookie": cookie_hdr }).to_string(),
                    ))
                    .unwrap()
            }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let origin = format!("http://{addr}");
    let srv = tokio::spawn(async move {
        axum::serve(listener, origin_app).await.unwrap();
    });

    let plugin_code = format!(
        r#"export default definePlugin({{
            id: "same.host.cookie.source",
            name: "Same Host Cookie Source",
            version: "1.0.0",
            domain: "video",
            baseUrl: "{origin}",
            auth: {{
                cookie: {{
                    async login(ctx, {{ cookie }}) {{
                        ctx.cookies.set("{origin}", cookie);
                        return {{ ok: true, profile: {{ loggedIn: true }} }};
                    }}
                }},
                async getProfile(ctx) {{
                    const echo = ctx.http.get("{origin}/echo").json();
                    return {{
                        loggedIn: true,
                        message: echo.cookie || ""
                    }};
                }}
            }},
            async search() {{ return []; }},
            async browse(ctx) {{
                const j = ctx.http.get("{origin}/browse").json();
                return (j.list || []).map(x => ({{ vodId: x.id, title: x.title }}));
            }},
            async getDetail() {{ return {{ id: "1", title: "T", playGroups: [] }}; }}
        }});"#
    );

    let (st, import_res) = post_json(
        &app,
        "/api/v1/plugins/import?domain=video",
        &admin_tok,
        serde_json::json!({ "content": plugin_code }),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let sid = import_res["sources"][0]["id"].as_str().unwrap().to_string();

    let (st_foreign, _) = post_json(
        &app,
        &format!("/api/v1/plugins/{sid}/auth"),
        &member_tok,
        serde_json::json!({ "action": "cookie_login", "cookie": "session_id=hijack" }),
    )
    .await;
    assert_eq!(st_foreign, StatusCode::NOT_FOUND);

    let (st, _) = post_json(
        &app,
        &format!("/api/v1/plugins/{sid}/auth"),
        &admin_tok,
        serde_json::json!({ "action": "cookie_login", "cookie": "session_id=old_session" }),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let app_browse = app.clone();
    let tok_browse = admin_tok.clone();
    let sid_browse = sid.clone();
    let browse_task = tokio::spawn(async move {
        post_json(
            &app_browse,
            "/api/v1/video/online/browse",
            &tok_browse,
            serde_json::json!({ "source_id": sid_browse, "page": 1 }),
        )
        .await
    });

    tokio::time::timeout(std::time::Duration::from_secs(5), entered.notified())
        .await
        .expect("browse request should enter mock server");

    let (st_rot, _) = post_json(
        &app,
        &format!("/api/v1/plugins/{sid}/auth"),
        &admin_tok,
        serde_json::json!({ "action": "cookie_login", "cookie": "session_id=fresh_session" }),
    )
    .await;
    assert_eq!(st_rot, StatusCode::OK);
    release.notify_one();

    let (st_browse, _) = browse_task.await.unwrap();
    assert_eq!(st_browse, StatusCode::OK);

    let (st_echo, echo_res) = post_json(
        &app,
        &format!("/api/v1/plugins/{sid}/auth"),
        &admin_tok,
        serde_json::json!({ "action": "status" }),
    )
    .await;
    assert_eq!(st_echo, StatusCode::OK);
    let echo_cookie = echo_res["profile"]["message"].as_str().unwrap();
    assert!(
        echo_cookie.contains("session_id=fresh_session"),
        "expected fresh_session in {echo_cookie}"
    );
    assert!(
        echo_cookie.contains("cf_bm=browse_cookie_123"),
        "expected cf_bm in {echo_cookie}"
    );

    srv.abort();
}
