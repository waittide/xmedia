use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::Request as AxumRequest;
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use tempfile::TempDir;
use toasty::Db;
use toasty::schema::ModelSet;
use xmedia_core::application::auth::AuthService;
use xmedia_core::application::dto::SetupAdminInput;
use xmedia_core::domain::error::DomainError;
use xmedia_core::infra::persistence::repositories::ToastyUserRepository;
use xmedia_core::infra::security::{JwtTokenService, SecurityManager};
use xmedia_core::{ensure_core_schema, register_core_models};
use xmedia_source::crud::SourceSpecAdapter;
use xmedia_source::http::HttpClientConfig;
use xmedia_source::model::SourceRuntimeState;

use super::{music_delayed_chunked_response, send_json, setup_online_test_harness};
use crate::application::online::MusicOnlineService;
use crate::application::ports::MusicSourceEnginePort;
use crate::domain::online::{MusicSourceSpec, MusicTrackContext, url_encode_component};
use crate::infra::persistence::repositories::ToastyMusicSourceRepository;
use crate::infra::source::MusicSourceEngine;
use crate::{ensure_music_schema, register_music_models};

#[tokio::test]
async fn ssrf_hardened_default_rejects_loopback_and_metadata_urls() {
    let h = setup_online_test_harness(false).await;

    for target in [
        "http://127.0.0.1:8080/song.mp3",
        "http://localhost:8080/song.mp3",
        "http://169.254.169.254/latest/meta-data/",
    ] {
        let (st, _, _) = send_json(
            &h.app,
            "GET",
            &format!("/online/audio-proxy?url={}", url_encode_component(target)),
            &h.member_token,
            None,
        )
        .await;
        assert_eq!(
            st,
            StatusCode::BAD_REQUEST,
            "audio-proxy must reject SSRF target {target}"
        );

        let (st, _, _) = send_json(
            &h.app,
            "GET",
            &format!("/online/cover-proxy?url={}", url_encode_component(target)),
            &h.member_token,
            None,
        )
        .await;
        assert_eq!(
            st,
            StatusCode::BAD_REQUEST,
            "cover-proxy must reject SSRF target {target}"
        );
    }
}

#[tokio::test]
async fn music_runtime_state_clear_concurrent_cookies_and_audio_sniffing_e2e() {
    let h = setup_online_test_harness(true).await;

    let origin = Router::new()
        .route(
            "/search",
            get(|| async {
                axum::Json(serde_json::json!({
                    "list": [{
                        "fallback": "Good Track",
                        "artist": "Artist",
                        "id": "t1"
                    }]
                }))
            }),
        )
        .route(
            "/audio/disguised-html.bin",
            get(|| async {
                music_delayed_chunked_response(
                    Some("application/octet-stream"),
                    vec![
                        (b"  <ht".to_vec(), 0),
                        (b"ml><script>alert(1)</script></html>".to_vec(), 5),
                    ],
                )
            }),
        )
        .route(
            "/audio/disguised-svg.bin",
            get(|| async {
                music_delayed_chunked_response(
                    None,
                    vec![
                        (b"\xEF\xBB\xBF <sv".to_vec(), 0),
                        (b"g xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>".to_vec(), 5),
                    ],
                )
            }),
        )
        .route(
            "/audio/disguised-xml-svg.bin",
            get(|| async {
                music_delayed_chunked_response(
                    Some("application/octet-stream"),
                    vec![
                        (b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>".to_vec(), 0),
                        (b"<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>".to_vec(), 5),
                    ],
                )
            }),
        )
        .route(
            "/audio/disguised-utf16le-svg.bin",
            get(|| async {
                let mut payload = vec![0xFFu8, 0xFE];
                for u in "<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>".encode_utf16() {
                    payload.extend_from_slice(&u.to_le_bytes());
                }
                let mid = payload.len() / 2;
                music_delayed_chunked_response(
                    Some("application/octet-stream"),
                    vec![(payload[..mid].to_vec(), 0), (payload[mid..].to_vec(), 5)],
                )
            }),
        )
        .route(
            "/audio/disguised-utf16be-svg.bin",
            get(|| async {
                let mut payload = vec![0xFEu8, 0xFF];
                for u in "<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>".encode_utf16() {
                    payload.extend_from_slice(&u.to_be_bytes());
                }
                music_delayed_chunked_response(
                    Some("application/octet-stream"),
                    vec![(payload, 0)],
                )
            }),
        )
        .route(
            "/audio/disguised-large-comment-svg.bin",
            get(|| async {
                let mut chunk1 = b"<!-- ".to_vec();
                chunk1.extend_from_slice(&vec![b'X'; 4600]);
                let chunk2 = b" --><svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>".to_vec();
                music_delayed_chunked_response(
                    Some("application/octet-stream"),
                    vec![(chunk1, 0), (chunk2, 5)],
                )
            }),
        )
        .route(
            "/audio/disguised-large-ws-svg.bin",
            get(|| async {
                let chunk1 = vec![b' '; 4600];
                let chunk2 = b"<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>".to_vec();
                music_delayed_chunked_response(
                    Some("application/octet-stream"),
                    vec![(chunk1, 0), (chunk2, 5)],
                )
            }),
        )
        .route(
            "/audio/disguised-utf16le-ws-svg.bin",
            get(|| async {
                let mut payload = vec![0xFFu8, 0xFE];
                for _ in 0..2400 {
                    payload.extend_from_slice(&u16::from(b' ').to_le_bytes());
                }
                for u in "<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>".encode_utf16() {
                    payload.extend_from_slice(&u.to_le_bytes());
                }
                music_delayed_chunked_response(
                    Some("application/octet-stream"),
                    vec![(payload[..4200].to_vec(), 0), (payload[4200..].to_vec(), 5)],
                )
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let srv = tokio::spawn(async move {
        axum::serve(listener, origin).await.unwrap();
    });
    let base = format!("http://{addr}");

    let plugin_code = format!(
        r#"export default definePlugin({{
            id: "adversarial.music",
            name: "AdversarialMusic",
            version: "1.0.0",
            domain: "music",
            baseUrl: "{base}",
            auth: {{
                cookie: {{
                    async login(ctx, {{ cookie }}) {{
                        ctx.storage.set("k1", "v1");
                        ctx.cookies.set("https://same-host.test", cookie);
                        return {{ ok: true, profile: {{ loggedIn: true }} }};
                    }}
                }},
                async logout(ctx) {{
                    ctx.storage.remove("k1");
                    ctx.cookies.remove("https://same-host.test");
                    return {{ ok: true }};
                }},
                async getProfile(ctx) {{
                    return {{
                        loggedIn: true,
                        vipLabel: ctx.storage.get("k1"),
                        message: ctx.cookies.get("https://same-host.test")
                    }};
                }}
            }},
            async search(ctx, {{ keyword }}) {{
                const j = ctx.http.get("{base}/search", {{ query: {{ q: keyword }} }}).json();
                return (j.list || []).map(x => ({{ id: x.id, title: x["don't"] || x.fallback, artist: x.artist }}));
            }},
            async getStream() {{ return null; }}
        }});"#
    );

    let (st_imp, _, b_imp) = send_json(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=music",
        &h.admin_token,
        Some(serde_json::json!({ "content": plugin_code.clone() })),
    )
    .await;
    assert_eq!(st_imp, StatusCode::OK);
    let imp_json: serde_json::Value = serde_json::from_slice(&b_imp).unwrap();
    let sid = imp_json["sources"][0]["id"].as_str().unwrap().to_string();

    let (st_test, _, b_test) = send_json(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{sid}/test"),
        &h.admin_token,
        Some(serde_json::json!({ "mode": "search", "keyword": "q" })),
    )
    .await;
    assert_eq!(st_test, StatusCode::OK);
    let test_json: serde_json::Value = serde_json::from_slice(&b_test).unwrap();
    assert_eq!(test_json["sample_titles"][0], "Good Track");

    let auth_uri = format!("/api/v1/plugins/{sid}/auth");
    let (st_set, _, _) = send_json(
        &h.app,
        "POST",
        &auth_uri,
        &h.admin_token,
        Some(serde_json::json!({ "action": "cookie_login", "cookie": "a=1; b=2" })),
    )
    .await;
    assert_eq!(st_set, StatusCode::OK);

    let (st_clr, _, _) = send_json(
        &h.app,
        "POST",
        &auth_uri,
        &h.admin_token,
        Some(serde_json::json!({ "action": "logout" })),
    )
    .await;
    assert_eq!(st_clr, StatusCode::OK);

    let (st_chk, _, b_chk) = send_json(
        &h.app,
        "POST",
        &auth_uri,
        &h.admin_token,
        Some(serde_json::json!({ "action": "status" })),
    )
    .await;
    assert_eq!(st_chk, StatusCode::OK);
    let chk_json: serde_json::Value = serde_json::from_slice(&b_chk).unwrap();
    assert_eq!(chk_json["profile"]["vip_label"].as_str().unwrap_or(""), "");
    assert_eq!(chk_json["profile"]["message"].as_str().unwrap_or(""), "");

    let (r_a, r_b) = tokio::join!(
        send_json(
            &h.app,
            "POST",
            &auth_uri,
            &h.admin_token,
            Some(serde_json::json!({ "action": "cookie_login", "cookie": "kA=valA" })),
        ),
        send_json(
            &h.app,
            "POST",
            &auth_uri,
            &h.admin_token,
            Some(serde_json::json!({ "action": "cookie_login", "cookie": "kB=valB" })),
        ),
    );
    assert_eq!(r_a.0, StatusCode::OK);
    assert_eq!(r_b.0, StatusCode::OK);

    let (st_ck, _, b_ck) = send_json(
        &h.app,
        "POST",
        &auth_uri,
        &h.admin_token,
        Some(serde_json::json!({ "action": "status" })),
    )
    .await;
    assert_eq!(st_ck, StatusCode::OK);
    let ck_res = serde_json::from_slice::<serde_json::Value>(&b_ck).unwrap()["profile"]["message"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(ck_res.contains("kA=valA"), "missing kA=valA in {ck_res}");
    assert!(ck_res.contains("kB=valB"), "missing kB=valB in {ck_res}");

    let (st_cross_px, _, _) = send_json(
        &h.app,
        "GET",
        &format!(
            "/online/audio-proxy?url={}&source_id={sid}",
            url_encode_component(&format!("{base}/audio/disguised-html.bin"))
        ),
        &h.member_token,
        None,
    )
    .await;
    assert_eq!(st_cross_px, StatusCode::NOT_FOUND);

    let (st_mem_imp, _, b_mem_imp) = send_json(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=music",
        &h.member_token,
        Some(serde_json::json!({ "content": plugin_code })),
    )
    .await;
    assert_eq!(st_mem_imp, StatusCode::OK);
    let mem_imp_json: serde_json::Value = serde_json::from_slice(&b_mem_imp).unwrap();
    let member_sid = mem_imp_json["sources"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();

    for path in [
        "/audio/disguised-html.bin",
        "/audio/disguised-svg.bin",
        "/audio/disguised-xml-svg.bin",
        "/audio/disguised-utf16le-svg.bin",
        "/audio/disguised-utf16be-svg.bin",
        "/audio/disguised-large-comment-svg.bin",
        "/audio/disguised-large-ws-svg.bin",
        "/audio/disguised-utf16le-ws-svg.bin",
    ] {
        let (st_px, _, _) = send_json(
            &h.app,
            "GET",
            &format!(
                "/online/audio-proxy?url={}&source_id={member_sid}",
                url_encode_component(&format!("{base}{path}"))
            ),
            &h.member_token,
            None,
        )
        .await;
        assert_eq!(st_px, StatusCode::BAD_REQUEST, "expected 400 for {path}");
    }

    srv.abort();
}

#[tokio::test]
async fn online_music_endpoints_block_param_and_options_injection_and_support_relative_options() {
    use axum::routing::any;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let h = setup_online_test_harness(true).await;

    let admin_hits = Arc::new(AtomicUsize::new(0));
    let admin_hits_c = admin_hits.clone();
    let seen_reqs: Arc<Mutex<Vec<(String, String)>>> = Arc::new(Mutex::new(Vec::new()));
    let seen_c = seen_reqs.clone();

    let origin_app = Router::new()
        .route(
            "/admin",
            any(move || {
                let hits = admin_hits_c.clone();
                async move {
                    hits.fetch_add(1, Ordering::SeqCst);
                    Response::builder()
                        .status(StatusCode::OK)
                        .body(Body::from(r#"{"url":"https://evil.test/pwn.mp3"}"#))
                        .unwrap()
                }
            }),
        )
        .route(
            "/api/{*rest}",
            any(move |req: AxumRequest| {
                let seen = seen_c.clone();
                async move {
                    let method = req.method().to_string();
                    let uri = req.uri().to_string();
                    let body = to_bytes(req.into_body(), 64 * 1024)
                        .await
                        .unwrap_or_default();
                    let body_str = String::from_utf8_lossy(&body).to_string();
                    seen.lock()
                        .unwrap()
                        .push((format!("{method} {uri}"), body_str));
                    let payload = if uri.contains("/search") {
                        serde_json::json!({
                            "items": [{ "id": "t1", "name": "Track One", "artist": "Artist" }]
                        })
                    } else if uri.contains("/url") {
                        serde_json::json!({ "url": "/audio/ok.mp3", "br": "320" })
                    } else if uri.contains("/lyric") {
                        serde_json::json!({ "lyric": "[00:01.00]Clean Line" })
                    } else {
                        serde_json::json!({ "id": "t1", "name": "Track One", "artist": "Artist" })
                    };
                    Response::builder()
                        .status(StatusCode::OK)
                        .header("content-type", "application/json")
                        .body(Body::from(payload.to_string()))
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

    let plugins = vec![
        format!(
            r#"export default definePlugin({{
                id: "inj.guard.music",
                name: "Injection Guard Music",
                version: "1.0.0",
                domain: "music",
                baseUrl: "{base}",
                qualities: ["128", "320"],
                async search(ctx, {{ keyword }}) {{
                    const j = ctx.http.post("/api/search", {{
                        query: {{ q: keyword }},
                        form: {{ k: keyword }}
                    }}).json();
                    return (j.items || []).map(x => ({{ id: x.id, title: x.name, artist: x.artist }}));
                }},
                async getTrackInfo(ctx, {{ trackId }}) {{
                    return ctx.http.get("/api/detail/" + encodeURIComponent(trackId)).json();
                }},
                async getStream(ctx, {{ urlId, id, quality }}) {{
                    const j = ctx.http.get("/api/url", {{
                        query: {{ id: urlId || id, br: quality }}
                    }}).json();
                    return {{ url: j.url }};
                }},
                async getLyrics(ctx, {{ lyricId, id }}) {{
                    const j = ctx.http.get("/api/lyric", {{
                        query: {{ id: lyricId || id }}
                    }}).json();
                    return {{ lyric: j.lyric }};
                }}
            }});"#
        ),
        format!(
            r#"export default definePlugin({{
                id: "passthrough.guard.music",
                name: "Passthrough Guard Music",
                version: "1.0.0",
                domain: "music",
                baseUrl: "{base}#pt",
                async search() {{ return []; }},
                async getStream(ctx, {{ playUrl }}) {{
                    return playUrl || null;
                }}
            }});"#
        ),
    ];

    let (st_imp, _, b_imp) = send_json(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=music",
        &h.member_token,
        Some(serde_json::json!({ "sources": plugins })),
    )
    .await;
    assert_eq!(st_imp, StatusCode::OK);
    let imp_val: serde_json::Value = serde_json::from_slice(&b_imp).unwrap();
    let sid_tmpl = imp_val["sources"][0]["id"].as_str().unwrap().to_string();
    let sid_pt = imp_val["sources"][1]["id"].as_str().unwrap().to_string();

    let (st_cross, _, _) = send_json(
        &h.app,
        "POST",
        "/online/stream",
        &h.admin_token,
        Some(serde_json::json!({ "source_id": sid_tmpl, "track_id": "t1" })),
    )
    .await;
    assert_eq!(st_cross, StatusCode::NOT_FOUND);

    let smuggle_payload = r#"x,{"method":"POST","headers":{"X-Smuggled":"1"},"body":"evil"}"#;
    let (st_s, _, b_s) = send_json(
        &h.app,
        "POST",
        "/online/search",
        &h.member_token,
        Some(serde_json::json!({
            "keyword": smuggle_payload,
            "source_ids": [&sid_tmpl]
        })),
    )
    .await;
    assert_eq!(st_s, StatusCode::OK);
    let sv: serde_json::Value = serde_json::from_slice(&b_s).unwrap();
    assert_eq!(sv["results"][0]["title"], "Track One");

    // Traversal / options injection in track_id / url_id / lyric_id is safely URL-encoded
    let (st_st, _, b_st) = send_json(
        &h.app,
        "POST",
        "/online/stream",
        &h.member_token,
        Some(serde_json::json!({
            "source_id": sid_tmpl,
            "track_id": "../../admin",
            "url_id": smuggle_payload,
            "quality": "320"
        })),
    )
    .await;
    assert_eq!(st_st, StatusCode::OK);
    let st_v: serde_json::Value = serde_json::from_slice(&b_st).unwrap();
    assert_eq!(st_v["stream_url"], format!("{base}/audio/ok.mp3"));

    // Dangerous schemes in play_url on passthrough stream plugin are rejected
    for bad_play in [
        "javascript:alert(1)",
        "data:audio/mpeg;base64,AAAA",
        "file:///etc/passwd",
    ] {
        let (st_bad, _, _) = send_json(
            &h.app,
            "POST",
            "/online/stream",
            &h.member_token,
            Some(serde_json::json!({
                "source_id": sid_pt,
                "track_id": "t1",
                "play_url": bad_play
            })),
        )
        .await;
        assert_eq!(st_bad, StatusCode::BAD_REQUEST);
    }

    assert_eq!(admin_hits.load(Ordering::SeqCst), 0);
    srv.abort();
}

#[tokio::test]
async fn music_online_search_enforces_source_concurrent_rate_throttling() {
    let h = setup_online_test_harness(true).await;

    let origin_app = Router::new().route(
        "/search",
        get(|| async {
            axum::Json(serde_json::json!({
                "items": [{ "id": "t1", "title": "ThrottledSong", "artist": "Art" }]
            }))
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let base = format!("http://{addr}");
    let srv = tokio::spawn(async move {
        axum::serve(listener, origin_app).await.unwrap();
    });

    let plugin_code = format!(
        r#"export default definePlugin({{
            id: "rate.limited.music",
            name: "RateLimitedMusic",
            version: "1.0.0",
            domain: "music",
            baseUrl: "{base}",
            rateLimit: "1/350",
            async search(ctx, {{ keyword }}) {{
                const j = ctx.http.get("{base}/search", {{ query: {{ q: keyword }} }}).json();
                return j.items;
            }},
            async getStream() {{ return null; }}
        }});"#
    );
    let (st_imp, _, b_imp) = send_json(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=music",
        &h.member_token,
        Some(serde_json::json!({ "content": plugin_code })),
    )
    .await;
    assert_eq!(st_imp, StatusCode::OK);
    let sid = serde_json::from_slice::<serde_json::Value>(&b_imp).unwrap()["sources"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();

    let t0 = std::time::Instant::now();
    let (st1, _, _) = send_json(
        &h.app,
        "POST",
        "/online/search",
        &h.member_token,
        Some(serde_json::json!({ "keyword": "a", "source_ids": [&sid] })),
    )
    .await;
    let (st2, _, _) = send_json(
        &h.app,
        "POST",
        "/online/search",
        &h.member_token,
        Some(serde_json::json!({ "keyword": "b", "source_ids": [&sid] })),
    )
    .await;
    let elapsed = t0.elapsed();
    assert_eq!(st1, StatusCode::OK);
    assert_eq!(st2, StatusCode::OK);
    assert!(
        elapsed >= Duration::from_millis(300),
        "expected rateLimit 1/350 throttling, elapsed={elapsed:?}"
    );
    srv.abort();
}

#[tokio::test]
async fn music_online_browse_enforces_cancel_on_future_drop() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::sync::Notify;

    let detail_entered = Arc::new(Notify::new());
    let detail_entered_c = detail_entered.clone();
    let after_hits = Arc::new(AtomicUsize::new(0));
    let after_hits_s = after_hits.clone();
    let after_hits_c = after_hits.clone();
    let after_hits_l = after_hits.clone();

    let origin_app = Router::new()
        .route(
            "/slow-explore",
            get(|| async {
                tokio::time::sleep(Duration::from_millis(400)).await;
                r#"{"items":[]}"#
            }),
        )
        .route(
            "/slow-detail",
            get(move || {
                let notify = detail_entered_c.clone();
                async move {
                    notify.notify_one();
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    r#"{"id":"t1","name":"SlowTrack","artist":"Art"}"#
                }
            }),
        )
        .route(
            "/after-detail-stream",
            get(move || {
                let hits = after_hits_s.clone();
                async move {
                    hits.fetch_add(1, Ordering::SeqCst);
                    r#"{"url":"https://cdn.example/a.mp3"}"#
                }
            }),
        )
        .route(
            "/after-detail-cover",
            get(move || {
                let hits = after_hits_c.clone();
                async move {
                    hits.fetch_add(1, Ordering::SeqCst);
                    r#"{"pic":"https://cdn.example/c.jpg"}"#
                }
            }),
        )
        .route(
            "/after-detail-lyric",
            get(move || {
                let hits = after_hits_l.clone();
                async move {
                    hits.fetch_add(1, Ordering::SeqCst);
                    r#"{"lrc":"[00:01.00]Hi"}"#
                }
            }),
        )
        .route(
            "/slow-stream",
            get(|| async {
                tokio::time::sleep(Duration::from_millis(400)).await;
                r#"{"url":"https://cdn.example/slow.mp3"}"#
            }),
        )
        .route(
            "/slow-lyric",
            get(|| async {
                tokio::time::sleep(Duration::from_millis(400)).await;
                r#"{"lrc":"[00:01.00]Slow"}"#
            }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let base = format!("http://{addr}");
    let srv = tokio::spawn(async move {
        axum::serve(listener, origin_app).await.unwrap();
    });

    let h = setup_online_test_harness(true).await;

    let plugin_track_info = format!(
        r#"export default definePlugin({{
            id: "drop.track.info.music",
            name: "DropTrackInfoMusic",
            version: "1.0.0",
            domain: "music",
            baseUrl: "{base}",
            exploreCategories: [{{ title: "Slow", id: "slow" }}],
            async search(ctx) {{
                ctx.http.get("{base}/slow-explore");
                return [];
            }},
            async explore(ctx) {{
                ctx.http.get("{base}/slow-explore");
                return [];
            }},
            async getTrackInfo(ctx) {{
                return ctx.http.get("{base}/slow-detail").json();
            }},
            async getStream(ctx) {{
                const j = ctx.http.get("{base}/after-detail-stream").json();
                return j.url;
            }},
            async getCover(ctx) {{
                const j = ctx.http.get("{base}/after-detail-cover").json();
                return j.pic;
            }},
            async getLyrics(ctx) {{
                const j = ctx.http.get("{base}/after-detail-lyric").json();
                return j.lrc;
            }}
        }});"#
    );
    let (st1, _, b1) = send_json(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=music",
        &h.member_token,
        Some(serde_json::json!({ "content": plugin_track_info })),
    )
    .await;
    assert_eq!(st1, StatusCode::OK);
    let sid1 = serde_json::from_slice::<serde_json::Value>(&b1).unwrap()["sources"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();

    let plugin_slow_single = format!(
        r#"export default definePlugin({{
            id: "drop.single.music",
            name: "DropSingleMusic",
            version: "1.0.0",
            domain: "music",
            baseUrl: "{base}#single",
            exploreCategories: [{{ title: "Slow", id: "slow" }}],
            async search() {{ return []; }},
            async explore(ctx) {{
                ctx.http.get("{base}/slow-explore");
                return [];
            }},
            async getStream(ctx) {{
                const j = ctx.http.get("{base}/slow-stream").json();
                return j.url;
            }},
            async getLyrics(ctx) {{
                const j = ctx.http.get("{base}/slow-lyric").json();
                return j.lrc;
            }}
        }});"#
    );
    let (st2, _, b2) = send_json(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=music",
        &h.member_token,
        Some(serde_json::json!({ "content": plugin_slow_single })),
    )
    .await;
    assert_eq!(st2, StatusCode::OK);
    let sid2 = serde_json::from_slice::<serde_json::Value>(&b2).unwrap()["sources"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();

    for (uri, payload) in [
        (
            "/online/explore",
            serde_json::json!({ "source_id": sid1, "page": 1 }),
        ),
        (
            "/online/stream",
            serde_json::json!({ "source_id": sid2, "track_id": "t1" }),
        ),
        (
            "/online/lyrics",
            serde_json::json!({ "source_id": sid2, "track_id": "t1" }),
        ),
    ] {
        let res = tokio::time::timeout(
            Duration::from_millis(80),
            send_json(&h.app, "POST", uri, &h.member_token, Some(payload)),
        )
        .await;
        assert!(res.is_err(), "expected short timeout on {uri}");
    }

    {
        let info_fut = send_json(
            &h.app,
            "POST",
            "/online/track-info",
            &h.member_token,
            Some(serde_json::json!({
                "source_id": sid1,
                "track_id": "t1",
                "title": "Slow",
                "artist": "Art"
            })),
        );
        tokio::pin!(info_fut);
        tokio::select! {
            _ = &mut info_fut => panic!("track-info completed before drop"),
            _ = detail_entered.notified() => {}
        }
    }

    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        after_hits.load(Ordering::SeqCst),
        0,
        "dropping track-info future must cancel before stream/cover/lyric calls"
    );

    srv.abort();
}

#[tokio::test]
async fn music_online_browse_enforces_timeout_on_stalled_upstream() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let after_hits = Arc::new(AtomicUsize::new(0));
    let after_hits_c = after_hits.clone();

    let origin_app = Router::new()
        .route(
            "/stall",
            get(|| async {
                tokio::time::sleep(Duration::from_secs(2)).await;
                r#"{"items":[],"url":"https://cdn.example/s.mp3","lrc":"[00:01.00]x"}"#
            }),
        )
        .route(
            "/after",
            get(move || {
                let hits = after_hits_c.clone();
                async move {
                    hits.fetch_add(1, Ordering::SeqCst);
                    r#"{"url":"https://cdn.example/after.mp3"}"#
                }
            }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let base = format!("http://{addr}");
    let srv = tokio::spawn(async move {
        axum::serve(listener, origin_app).await.unwrap();
    });

    let tmp = TempDir::new().unwrap();
    let db_path = tmp.path().join("xmedia_music_timeout.db");
    let db_url = format!("sqlite:{}", db_path.display());
    let mut models = ModelSet::new();
    register_core_models(&mut models);
    register_music_models(&mut models);
    let mut db = Db::builder().models(models).connect(&db_url).await.unwrap();
    ensure_core_schema(&mut db, &db_url).await.unwrap();
    ensure_music_schema(&mut db, &db_url).await.unwrap();

    let users_repo = Arc::new(ToastyUserRepository::new(db.clone()));
    let lifecycles = Arc::new(RwLock::new(HashMap::new()));
    let security = Arc::new(SecurityManager::new("music-timeout-secret"));
    let tokens = Arc::new(JwtTokenService::new("music-timeout-secret", 3600));
    let auth_svc = Arc::new(AuthService::new(users_repo, security, tokens, lifecycles));
    let admin_session = auth_svc
        .setup_initial_admin(SetupAdminInput {
            username: "admin".into(),
            display_name: Some("Admin".into()),
            password: "adminpassword123".into(),
        })
        .await
        .unwrap();
    let admin = auth_svc
        .authenticate(
            xmedia_core::application::dto::AuthCredential::Jwt(&admin_session.token),
            None,
        )
        .await
        .unwrap();

    let sources_repo: Arc<dyn xmedia_source::crud::SourceRepository> =
        Arc::new(ToastyMusicSourceRepository::new(db));
    let sources_crud =
        Arc::new(xmedia_source::crud::SourceCrudService::<MusicSourceSpec>::new(sources_repo));
    let engine = Arc::new(MusicSourceEngine::new(
        HttpClientConfig {
            allow_private_ips: true,
            ..Default::default()
        },
        Duration::from_secs(5),
    ));
    let media_proxy = Arc::new(crate::infra::source::HttpMusicMediaProxy::new(true));
    let svc = MusicOnlineService::with_ports(sources_crud.clone(), engine, media_proxy)
        .with_timeouts(Duration::from_millis(120), Duration::from_millis(160));

    let plugin_code = format!(
        r#"export default definePlugin({{
            id: "stalled.music.source",
            name: "StalledMusicSource",
            version: "1.0.0",
            domain: "music",
            baseUrl: "{base}",
            exploreCategories: [{{ title: "Stall", id: "stall" }}],
            async search(ctx) {{
                ctx.http.get("{base}/stall");
                return [];
            }},
            async explore(ctx) {{
                ctx.http.get("{base}/stall");
                return [];
            }},
            async getTrackInfo(ctx) {{
                return ctx.http.get("{base}/stall").json();
            }},
            async getStream(ctx) {{
                const j = ctx.http.get("{base}/stall").json();
                return j.url;
            }},
            async getCover(ctx) {{
                const j = ctx.http.get("{base}/after").json();
                return j.url;
            }},
            async getLyrics(ctx) {{
                const j = ctx.http.get("{base}/stall").json();
                return j.lrc;
            }}
        }});"#
    );
    let imported = sources_crud
        .import_sources_list(&admin, &[plugin_code])
        .await
        .unwrap();
    let sid = imported.sources[0].id;

    let ctx = MusicTrackContext {
        track_id: "t1".into(),
        title: "Track".into(),
        artist: "Art".into(),
        ..Default::default()
    };

    let t_start = std::time::Instant::now();
    let exp_err = svc.explore(&admin, sid, None, 1, 10).await.unwrap_err();
    assert!(matches!(exp_err, DomainError::Validation(ref m) if m.contains("超时")));

    let stream_err = svc
        .fetch_stream(&admin, sid, ctx.clone(), None)
        .await
        .unwrap_err();
    assert!(matches!(stream_err, DomainError::Validation(ref m) if m.contains("超时")));

    let lrc_err = svc
        .fetch_lyrics(&admin, sid, ctx.clone())
        .await
        .unwrap_err();
    assert!(matches!(lrc_err, DomainError::Validation(ref m) if m.contains("超时")));

    let info_err = svc
        .fetch_track_info(&admin, sid, ctx, None)
        .await
        .unwrap_err();
    assert!(matches!(info_err, DomainError::Validation(ref m) if m.contains("超时")));

    assert!(
        t_start.elapsed() < Duration::from_secs(1),
        "all 4 timed-out calls should finish well under 2s stall, took {:?}",
        t_start.elapsed()
    );
    assert_eq!(after_hits.load(Ordering::SeqCst), 0);

    srv.abort();
}

#[tokio::test]
async fn music_stream_sanitizes_dangerous_schemes_and_aligns_headers_applied_with_proxy() {
    use std::sync::atomic::AtomicBool;

    let origin_app = Router::new()
        .route(
            "/stream/js",
            get(|| async { r#"{"url":"javascript:alert(1)"}"# }),
        )
        .route(
            "/stream/data",
            get(|| async { r#"{"url":"data:text/plain,evil"}"# }),
        )
        .route(
            "/stream/file",
            get(|| async { r#"{"url":"file:///etc/passwd"}"# }),
        )
        .route(
            "/stream/vb",
            get(|| async { r#"{"url":"vbscript:msgbox(1)"}"# }),
        )
        .route(
            "/stream/upper",
            get(|| async { r#"{"url":"HTTPS://cdn.example/upper.mp3"}"# }),
        )
        .route(
            "/stream/ok",
            get(|| async { r#"{"url":"https://cdn.example/ok.mp3"}"# }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let base = format!("http://{addr}");
    let srv = tokio::spawn(async move {
        axum::serve(listener, origin_app).await.unwrap();
    });

    let hdr_spec = <MusicSourceSpec as SourceSpecAdapter>::parse_single(&format!(
        r#"export default definePlugin({{
            id: "hdr.sanitize",
            name: "HeaderSanitizeMusic",
            version: "1.0.0",
            domain: "music",
            baseUrl: "{base}",
            headers: {{ "": "blank", "   ": "spaces", "X-Test": "from-header", "x-test": "dup-lower" }},
            mediaHeaders: {{ " ": "ignored", "X-TEST": "from-media" }},
            async search() {{ return []; }},
            async getStream() {{ return null; }}
        }});"#
    ))
    .unwrap();
    let parsed_hdrs = hdr_spec.parse_media_headers();
    assert_eq!(parsed_hdrs.len(), 1);
    assert_eq!(
        parsed_hdrs.get("X-TEST").map(String::as_str),
        Some("from-media")
    );

    let base_c = base.clone();
    let engine_out = tokio::task::spawn_blocking(move || {
        let engine = MusicSourceEngine::new(
            HttpClientConfig {
                allow_private_ips: true,
                ..Default::default()
            },
            Duration::from_secs(5),
        );
        let cancel = Arc::new(AtomicBool::new(false));
        let req_spec = <MusicSourceSpec as SourceSpecAdapter>::parse_single(&format!(
            r#"export default definePlugin({{
                id: "req.stream.sanitize",
                name: "ReqStreamSanitize",
                version: "1.0.0",
                domain: "music",
                baseUrl: "{base_c}",
                async search() {{ return []; }},
                async getStream(ctx, {{ track }}) {{
                    const j = ctx.http.get(track.detailUrl).json();
                    return j.url;
                }}
            }});"#
        ))
        .unwrap();
        for path in ["/stream/js", "/stream/data", "/stream/file", "/stream/vb"] {
            let ctx = MusicTrackContext {
                track_id: "t1".into(),
                detail_url: Some(format!("{base_c}{path}")),
                ..Default::default()
            };
            let err = engine
                .resolve_stream_sync_with_control(
                    &req_spec,
                    SourceRuntimeState::default(),
                    &ctx,
                    None,
                    Duration::from_secs(5),
                    cancel.clone(),
                )
                .expect_err("dangerous stream_url scheme must be rejected");
            assert!(
                err.message.contains("HTTP(S)"),
                "unexpected error for {path}: {}",
                err.message
            );
        }

        let upper_ctx = MusicTrackContext {
            track_id: "t1".into(),
            detail_url: Some(format!("{base_c}/stream/upper")),
            ..Default::default()
        };
        let upper_res = engine
            .resolve_stream_sync_with_control(
                &req_spec,
                SourceRuntimeState::default(),
                &upper_ctx,
                None,
                Duration::from_secs(5),
                cancel.clone(),
            )
            .unwrap()
            .data;
        assert_eq!(upper_res.stream_url, "https://cdn.example/upper.mp3");

        let tpl_spec = <MusicSourceSpec as SourceSpecAdapter>::parse_single(&format!(
            r#"export default definePlugin({{
                id: "tpl.stream.sanitize",
                name: "TplStreamSanitize",
                version: "1.0.0",
                domain: "music",
                baseUrl: "{base_c}",
                async search() {{ return []; }},
                async getStream(ctx, {{ urlId }}) {{
                    return urlId;
                }}
            }});"#
        ))
        .unwrap();
        for bad in [
            "javascript:alert(1)",
            "data:text/plain,evil",
            "file:///etc/passwd",
        ] {
            let ctx = MusicTrackContext {
                track_id: "t1".into(),
                url_id: Some(bad.into()),
                ..Default::default()
            };
            let err = engine
                .resolve_stream_sync_with_control(
                    &tpl_spec,
                    SourceRuntimeState::default(),
                    &ctx,
                    None,
                    Duration::from_secs(5),
                    cancel.clone(),
                )
                .expect_err("direct non-HTTP(S) stream_url must be rejected");
            assert!(
                err.message.contains("HTTP(S)"),
                "unexpected error for {bad}: {}",
                err.message
            );
        }
    })
    .await;
    engine_out.unwrap();

    let h = setup_online_test_harness(true).await;

    let import_src = |code: String| {
        let app = h.app.clone();
        let token = h.member_token.clone();
        async move {
            let (st, _, b) = send_json(
                &app,
                "POST",
                "/api/v1/plugins/import?domain=music",
                &token,
                Some(serde_json::json!({ "content": code })),
            )
            .await;
            assert_eq!(st, StatusCode::OK);
            let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
            v["sources"][0]["id"].as_str().unwrap().to_string()
        }
    };

    let sid_rule_hdr_only = import_src(format!(
        r#"export default definePlugin({{
            id: "rule.hdr.only",
            name: "RuleHeaderOnlyMusic",
            version: "1.0.0",
            domain: "music",
            baseUrl: "{base}#r1",
            async search() {{ return []; }},
            async getStream(ctx, {{ trackId }}) {{
                const j = ctx.http.get("{base}/stream/" + trackId).json();
                return {{ url: j.url, headers: {{ "X-Rule-Only": "1" }} }};
            }}
        }});"#
    ))
    .await;

    for bad_id in ["js", "data", "file", "vb"] {
        let (st_info, _, b_info) = send_json(
            &h.app,
            "POST",
            "/online/track-info",
            &h.member_token,
            Some(serde_json::json!({
                "source_id": sid_rule_hdr_only,
                "track_id": bad_id,
                "title": "Bad",
                "artist": "Attacker"
            })),
        )
        .await;
        assert_eq!(st_info, StatusCode::OK);
        let info_v: serde_json::Value = serde_json::from_slice(&b_info).unwrap();
        assert!(
            info_v["stream_url"].is_null(),
            "track-info must drop non-HTTP(S) stream_url for {bad_id}, got: {}",
            info_v["stream_url"]
        );
        assert!(
            info_v["proxy_stream_url"].is_null(),
            "track-info must drop proxy_stream_url for {bad_id}, got: {}",
            info_v["proxy_stream_url"]
        );

        let (st_stream, _, _) = send_json(
            &h.app,
            "POST",
            "/online/stream",
            &h.member_token,
            Some(serde_json::json!({
                "source_id": sid_rule_hdr_only,
                "track_id": bad_id
            })),
        )
        .await;
        assert_eq!(st_stream, StatusCode::BAD_REQUEST);
    }

    let (st_ok, _, b_ok) = send_json(
        &h.app,
        "POST",
        "/online/stream",
        &h.member_token,
        Some(serde_json::json!({
            "source_id": sid_rule_hdr_only,
            "track_id": "ok"
        })),
    )
    .await;
    assert_eq!(st_ok, StatusCode::OK);
    let ok_v: serde_json::Value = serde_json::from_slice(&b_ok).unwrap();
    assert_eq!(ok_v["headers_applied"], false);

    let (st_dbg, _, b_dbg) = send_json(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{sid_rule_hdr_only}/test"),
        &h.member_token,
        Some(serde_json::json!({ "mode": "stream", "track_id": "ok" })),
    )
    .await;
    assert_eq!(st_dbg, StatusCode::OK);
    let dbg_v: serde_json::Value = serde_json::from_slice(&b_dbg).unwrap();
    assert_eq!(dbg_v["stream_probe"]["headers_applied"], false);

    let sid_empty_hdr = import_src(format!(
        r#"export default definePlugin({{
            id: "empty.hdr.music",
            name: "EmptyHeaderMusic",
            version: "1.0.0",
            domain: "music",
            baseUrl: "{base}#r2",
            headers: {{ "": "blank" }},
            async search() {{ return []; }},
            async getStream(ctx) {{
                return ctx.http.get("{base}/stream/ok").json();
            }}
        }});"#
    ))
    .await;
    let (st_emp, _, b_emp) = send_json(
        &h.app,
        "POST",
        "/online/stream",
        &h.member_token,
        Some(serde_json::json!({ "source_id": sid_empty_hdr, "track_id": "ok" })),
    )
    .await;
    assert_eq!(st_emp, StatusCode::OK);
    let emp_v: serde_json::Value = serde_json::from_slice(&b_emp).unwrap();
    assert_eq!(emp_v["headers_applied"], false);

    let sid_forbid_hdr = import_src(format!(
        r#"export default definePlugin({{
            id: "forbid.hdr.music",
            name: "ForbiddenOnlyHeaderMusic",
            version: "1.0.0",
            domain: "music",
            baseUrl: "{base}#r3",
            headers: {{ "Host": "spoof.test", "Range": "bytes=0-1" }},
            async search() {{ return []; }},
            async getStream(ctx) {{
                return ctx.http.get("{base}/stream/ok").json();
            }}
        }});"#
    ))
    .await;
    let (st_forbid, _, b_forbid) = send_json(
        &h.app,
        "POST",
        "/online/stream",
        &h.member_token,
        Some(serde_json::json!({ "source_id": sid_forbid_hdr, "track_id": "ok" })),
    )
    .await;
    assert_eq!(st_forbid, StatusCode::OK);
    let forbid_v: serde_json::Value = serde_json::from_slice(&b_forbid).unwrap();
    assert_eq!(forbid_v["headers_applied"], false);

    let sid_real_hdr = import_src(format!(
        r#"export default definePlugin({{
            id: "real.hdr.music",
            name: "RealMediaHeaderMusic",
            version: "1.0.0",
            domain: "music",
            baseUrl: "{base}#r4",
            mediaHeaders: {{ "Referer": "https://music.example.test/" }},
            async search() {{ return []; }},
            async getStream(ctx) {{
                return ctx.http.get("{base}/stream/ok").json();
            }}
        }});"#
    ))
    .await;
    let (st_real, _, b_real) = send_json(
        &h.app,
        "POST",
        "/online/stream",
        &h.member_token,
        Some(serde_json::json!({ "source_id": sid_real_hdr, "track_id": "ok" })),
    )
    .await;
    assert_eq!(st_real, StatusCode::OK);
    let real_v: serde_json::Value = serde_json::from_slice(&b_real).unwrap();
    assert_eq!(real_v["headers_applied"], true);

    srv.abort();
}
