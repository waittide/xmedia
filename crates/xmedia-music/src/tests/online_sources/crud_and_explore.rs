use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::Request as AxumRequest;
use axum::http::{HeaderMap, Request, StatusCode, header};
use axum::response::Response;
use axum::routing::get;
use bytes::Bytes;
use tower::ServiceExt;
use uuid::Uuid;
use xmedia_source::crud::MASKED_SECRET_PLACEHOLDER;
use xmedia_source::proxy::IMAGE_PROXY_CSP;

use super::{PNG_1X1, send_json, setup_online_test_harness};
use crate::domain::catalog::StructuredLyrics;
use crate::domain::online::url_encode_component;

#[tokio::test]
async fn music_online_crud_masking_rbac_and_proxy_streaming_e2e() {
    let captured_headers: Arc<Mutex<HashMap<String, String>>> =
        Arc::new(Mutex::new(HashMap::new()));
    let cap_clone = captured_headers.clone();

    let audio_payload: Vec<u8> = (0u8..120).collect();
    let audio_for_range = audio_payload.clone();
    let audio_for_chunked = audio_payload;

    let mock_app = Router::new()
        .route(
            "/gd/search",
            get(|| async {
                axum::Json(serde_json::json!([{
                    "id": "track-1",
                    "name": "Test Song",
                    "artist": ["Artist One", "Artist Two"],
                    "album": "Test Album",
                    "pic_id": "pic-1",
                    "url_id": "url-1",
                    "lyric_id": "lrc-1"
                }]))
            }),
        )
        .route(
            "/gd/explore",
            get(|| async {
                axum::Json(serde_json::json!([{
                    "id": "exp-1",
                    "name": "Top Hit",
                    "artist": ["Chart Artist"],
                    "album": "Charts",
                    "pic_id": "pic-1",
                    "url_id": "url-1",
                    "lyric_id": "lrc-1"
                }]))
            }),
        )
        .route(
            "/gd/url",
            get(|headers: HeaderMap| async move {
                let host = headers
                    .get(header::HOST)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("127.0.0.1");
                axum::Json(serde_json::json!({
                    "url": format!("http://{host}/audio/song.mp3"),
                    "br": 320
                }))
            }),
        )
        .route(
            "/gd/pic",
            get(|headers: HeaderMap| async move {
                let host = headers
                    .get(header::HOST)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("127.0.0.1");
                axum::Json(serde_json::json!({
                    "url": format!("http://{host}/cover/art.png")
                }))
            }),
        )
        .route(
            "/gd/lyric",
            get(|| async {
                axum::Json(serde_json::json!({
                    "lyric": "[ti:Test Song]\n[00:01.00]Line One\n[00:02.50]Line Two"
                }))
            }),
        )
        .route(
            "/cover/art.png",
            get(|| async {
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "image/png")
                    .body(Body::from(PNG_1X1.to_vec()))
                    .unwrap()
            }),
        )
        .route(
            "/cover/evil.svg",
            get(|| async {
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "image/svg+xml")
                    .body(Body::from("<svg></svg>"))
                    .unwrap()
            }),
        )
        .route(
            "/audio/song.mp3",
            get(move |req: AxumRequest| {
                let cap = cap_clone.clone();
                let data_range = audio_for_range.clone();
                let data_full = audio_for_chunked.clone();
                async move {
                    {
                        let mut g = cap.lock().unwrap();
                        g.clear();
                        for (k, v) in req.headers() {
                            if let Ok(s) = v.to_str() {
                                g.insert(k.as_str().to_ascii_lowercase(), s.to_string());
                            }
                        }
                    }
                    if let Some(range_hdr) =
                        req.headers().get("range").and_then(|v| v.to_str().ok())
                        && let Some(spec) = range_hdr.strip_prefix("bytes=")
                        && let Some((s_str, e_str)) = spec.split_once('-')
                        && let (Ok(s), Ok(e)) = (s_str.parse::<usize>(), e_str.parse::<usize>())
                        && s <= e
                        && e < data_range.len()
                    {
                        let slice = data_range[s..=e].to_vec();
                        let len = slice.len();
                        let total = data_range.len();
                        return Response::builder()
                            .status(StatusCode::PARTIAL_CONTENT)
                            .header("content-type", "audio/mpeg")
                            .header("content-length", len.to_string())
                            .header("content-range", format!("bytes {s}-{e}/{total}"))
                            .header("accept-ranges", "bytes")
                            .body(Body::from(slice))
                            .unwrap();
                    }

                    let (tx, rx) = tokio::sync::mpsc::channel::<
                        xmedia_core::domain::error::DomainResult<Bytes>,
                    >(4);
                    tokio::spawn(async move {
                        for chunk in data_full.chunks(30) {
                            let _ = tx.send(Ok(Bytes::copy_from_slice(chunk))).await;
                        }
                    });
                    let stream = xmedia_core::infra::stream::MpscByteStream::into_boxed(rx);
                    Response::builder()
                        .status(StatusCode::OK)
                        .header("content-type", "audio/mpeg")
                        .header("content-length", audio_for_chunked.len().to_string())
                        .header("accept-ranges", "bytes")
                        .body(Body::from_stream(stream))
                        .unwrap()
                }
            }),
        )
        .route(
            "/audio/evil.html",
            get(|| async {
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "text/html")
                    .body(Body::from("<html>nope</html>"))
                    .unwrap()
            }),
        )
        .route(
            "/audio/missing.mp3",
            get(|| async { (StatusCode::NOT_FOUND, "not found") }),
        )
        .route(
            "/audio/ratelimit.mp3",
            get(|| async { (StatusCode::TOO_MANY_REQUESTS, "slow down") }),
        )
        .route(
            "/audio/oob.mp3",
            get(|| async {
                Response::builder()
                    .status(StatusCode::RANGE_NOT_SATISFIABLE)
                    .header("content-range", "bytes */120")
                    .body(Body::empty())
                    .unwrap()
            }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(listener, mock_app).await.unwrap();
    });
    let base = format!("http://{addr}");

    let h = setup_online_test_harness(true).await;

    // Legacy JSON rule imports return 400 BAD_REQUEST
    let (st_json, _, _) = send_json(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=music",
        &h.admin_token,
        Some(serde_json::json!({
            "raw_json": r#"[{"sourceName":"LegacyJsonMusic","sourceUrl":"https://legacy.test"}]"#
        })),
    )
    .await;
    assert_eq!(st_json, StatusCode::BAD_REQUEST);

    let source_one = format!(
        "\u{feff}export default definePlugin({{\n\
            id: \"mock.music.a\",\n\
            name: \"Mock Music A\",\n\
            version: \"1.0.0\",\n\
            domain: \"music\",\n\
            baseUrl: \"{base}\",\n\
            group: \"TestGroup\",\n\
            checkKeyword: \"Test\",\n\
            qualities: [\"128\", \"320\"],\n\
            headers: {{ \"X-Shared\": \"from-header\", \"Host\": \"spoofed.local\" }},\n\
            mediaHeaders: {{ \"X-Shared\": \"from-media-header\", \"Referer\": \"https://music.example.test/\" }},\n\
            exploreCategories: [{{ title: \"热门榜\", id: \"hot\" }}],\n\
            settings: [\n\
                {{ key: \"username\", label: \"Username\", type: \"text\" }},\n\
                {{ key: \"secretToken\", label: \"Secret\", type: \"password\" }}\n\
            ],\n\
            auth: {{\n\
                cookie: {{\n\
                    async login(ctx, {{ cookie }}) {{\n\
                        ctx.cookies.set(\"{base}\", cookie);\n\
                        return {{ ok: true, profile: {{ loggedIn: true }} }};\n\
                    }}\n\
                }},\n\
                async getProfile(ctx) {{\n\
                    return {{\n\
                        loggedIn: Boolean(ctx.cookies.get(\"{base}\")),\n\
                        userId: ctx.settings.username || \"\",\n\
                        message: ctx.settings.secretToken || \"\"\n\
                    }};\n\
                }}\n\
            }},\n\
            async search(ctx, {{ keyword }}) {{\n\
                const arr = ctx.http.get(\"{base}/gd/search\", {{ query: {{ q: keyword }} }}).json();\n\
                return arr.map(x => ({{ id: x.id, title: x.name, artists: x.artist, album: x.album, coverId: x.pic_id, urlId: x.url_id, lyricId: x.lyric_id }}));\n\
            }},\n\
            async explore(ctx) {{\n\
                const arr = ctx.http.get(\"{base}/gd/explore\").json();\n\
                return arr.map(x => ({{ id: x.id, title: x.name, artists: x.artist, album: x.album, coverId: x.pic_id, urlId: x.url_id, lyricId: x.lyric_id }}));\n\
            }},\n\
            async getStream(ctx, {{ urlId, quality }}) {{\n\
                const j = ctx.http.get(\"{base}/gd/url\", {{ query: {{ id: urlId, br: quality }} }}).json();\n\
                return {{ url: j.url, bitrate: j.br }};\n\
            }},\n\
            async getCover(ctx, {{ coverId }}) {{\n\
                const j = ctx.http.get(\"{base}/gd/pic\", {{ query: {{ id: coverId }} }}).json();\n\
                return j.url;\n\
            }},\n\
            async getLyrics(ctx, {{ lyricId }}) {{\n\
                const j = ctx.http.get(\"{base}/gd/lyric\", {{ query: {{ id: lyricId }} }}).json();\n\
                return {{ lyric: j.lyric }};\n\
            }}\n\
        }});"
    );

    let source_two = format!(
        r#"export default definePlugin({{
            id: "disabled.source.b",
            name: "Disabled Source B",
            version: "1.0.0",
            domain: "music",
            baseUrl: "{base}#b",
            enabled: false,
            async search() {{ return []; }},
            async getStream() {{ return null; }}
        }});"#
    );

    let (st, _, body) = send_json(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=music",
        &h.admin_token,
        Some(serde_json::json!({ "sources": [source_one.clone(), source_two] })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let import_rep: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(import_rep["imported_count"], 2);
    let id_a = import_rep["sources"][0]["id"].as_str().unwrap().to_string();
    let id_b = import_rep["sources"][1]["id"].as_str().unwrap().to_string();

    // Secret settings masking + placeholder preservation
    let (st_set1, _, b_set1) = send_json(
        &h.app,
        "PUT",
        &format!("/api/v1/plugins/{id_a}/settings"),
        &h.admin_token,
        Some(serde_json::json!({
            "values": { "username": "alice", "secretToken": "my-real-secret" }
        })),
    )
    .await;
    assert_eq!(st_set1, StatusCode::OK);
    let set1_dto: serde_json::Value = serde_json::from_slice(&b_set1).unwrap();
    assert_eq!(
        set1_dto["settings_values"]["secretToken"],
        MASKED_SECRET_PLACEHOLDER
    );

    let (st_set2, _, _) = send_json(
        &h.app,
        "PUT",
        &format!("/api/v1/plugins/{id_a}/settings"),
        &h.admin_token,
        Some(serde_json::json!({
            "values": { "username": "alice", "secretToken": MASKED_SECRET_PLACEHOLDER }
        })),
    )
    .await;
    assert_eq!(st_set2, StatusCode::OK);

    let (st_prof, _, b_prof) = send_json(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{id_a}/auth"),
        &h.admin_token,
        Some(serde_json::json!({ "action": "status" })),
    )
    .await;
    assert_eq!(st_prof, StatusCode::OK);
    let prof_dto: serde_json::Value = serde_json::from_slice(&b_prof).unwrap();
    assert_eq!(prof_dto["profile"]["message"], "my-real-secret");

    // Cross-user RBAC 404 isolation
    for (method, path, payload) in [
        ("GET", format!("/api/v1/plugins/{id_a}"), None),
        ("GET", format!("/api/v1/plugins/{id_a}/export"), None),
        (
            "PUT",
            format!("/api/v1/plugins/{id_a}/settings"),
            Some(serde_json::json!({"values": {}})),
        ),
        (
            "POST",
            format!("/api/v1/plugins/{id_a}/auth"),
            Some(serde_json::json!({"action": "status"})),
        ),
        (
            "POST",
            format!("/api/v1/plugins/{id_a}/test"),
            Some(serde_json::json!({"mode": "search"})),
        ),
        (
            "POST",
            "/online/explore".into(),
            Some(serde_json::json!({"source_id": id_a})),
        ),
        (
            "POST",
            "/online/stream".into(),
            Some(serde_json::json!({"source_id": id_a, "track_id": "track-1"})),
        ),
    ] {
        let (st_cross, _, _) = send_json(&h.app, method, &path, &h.member_token, payload).await;
        assert_eq!(
            st_cross,
            StatusCode::NOT_FOUND,
            "expected 404 on {method} {path}"
        );
    }

    // Member imports Source A independently and sets session cookie
    let (st_m_imp, _, b_m_imp) = send_json(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=music",
        &h.member_token,
        Some(serde_json::json!({ "content": source_one })),
    )
    .await;
    assert_eq!(st_m_imp, StatusCode::OK);
    let member_id_a = serde_json::from_slice::<serde_json::Value>(&b_m_imp).unwrap()["sources"][0]
        ["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_ne!(member_id_a, id_a);

    let (st_m_ck, _, _) = send_json(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{member_id_a}/auth"),
        &h.member_token,
        Some(serde_json::json!({ "action": "cookie_login", "cookie": "session=abc123" })),
    )
    .await;
    assert_eq!(st_m_ck, StatusCode::OK);

    let (st, _, body) = send_json(
        &h.app,
        "POST",
        "/online/search",
        &h.member_token,
        Some(serde_json::json!({ "keyword": "Test", "source_ids": [&member_id_a] })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let search_dto: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(search_dto["results"].as_array().unwrap().len(), 1);
    assert_eq!(
        search_dto["results"][0]["artist"],
        "Artist One / Artist Two"
    );
    let lazy_cover_url = search_dto["results"][0]["proxy_cover_url"]
        .as_str()
        .expect("search item with cover_id + getCover should expose lazy proxy_cover_url")
        .to_string();
    assert!(lazy_cover_url.starts_with("/api/v1/music/online/cover-proxy?source_id="));
    assert!(lazy_cover_url.contains("cover_id=pic-1"));
    let rel_lazy_cover = lazy_cover_url.strip_prefix("/api/v1/music").unwrap();
    let (st, hdrs, bytes) = send_json(&h.app, "GET", rel_lazy_cover, &h.member_token, None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(bytes, PNG_1X1);
    assert_eq!(hdrs.get(header::CONTENT_TYPE).unwrap(), "image/png");

    let (st, _, body) = send_json(
        &h.app,
        "POST",
        "/online/explore",
        &h.member_token,
        Some(serde_json::json!({"source_id": member_id_a})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let exp_dto: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(exp_dto["results"][0]["track_id"], "exp-1");
    assert!(!exp_dto["categories"].as_array().unwrap().is_empty());

    let (st, _, body) = send_json(
        &h.app,
        "POST",
        "/online/track-info",
        &h.member_token,
        Some(serde_json::json!({
            "source_id": member_id_a,
            "track_id": "track-1",
            "title": "Test Song",
            "artist": "Artist One",
            "cover_id": "pic-1",
            "url_id": "url-1",
            "lyric_id": "lrc-1",
            "quality": "320"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let resolved_dto: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let proxy_stream_url = resolved_dto["proxy_stream_url"]
        .as_str()
        .unwrap()
        .to_string();
    let proxy_cover_url = resolved_dto["proxy_cover_url"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(proxy_stream_url.starts_with("/api/v1/music/online/audio-proxy?url="));
    assert!(proxy_cover_url.starts_with("/api/v1/music/online/cover-proxy?url="));
    assert_eq!(resolved_dto["lyrics"]["synced"], true);
    assert_eq!(resolved_dto["lyrics"]["lines"].as_array().unwrap().len(), 2);

    let (st, _, body) = send_json(
        &h.app,
        "POST",
        "/online/stream",
        &h.member_token,
        Some(serde_json::json!({
            "source_id": member_id_a,
            "track_id": "track-1",
            "url_id": "url-1",
            "quality": "320"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let stream_dto: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(stream_dto["headers_applied"], true);
    assert_eq!(stream_dto["bitrate"], 320);

    let (st, _, body) = send_json(
        &h.app,
        "POST",
        "/online/lyrics",
        &h.member_token,
        Some(serde_json::json!({
            "source_id": member_id_a,
            "track_id": "track-1",
            "lyric_id": "lrc-1"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let lrc_dto: StructuredLyrics = serde_json::from_slice(&body).unwrap();
    assert!(lrc_dto.synced);
    assert_eq!(lrc_dto.lines.len(), 2);

    let (st, _, body) = send_json(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{id_a}/test"),
        &h.admin_token,
        Some(serde_json::json!({"mode": "full"})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let test_rep: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(test_rep["ok"], true);
    assert_eq!(test_rep["steps"].as_array().unwrap().len(), 4);

    let (st, _, body) = send_json(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{id_a}/test"),
        &h.admin_token,
        Some(serde_json::json!({"mode": "stream", "url_id": "url-1", "quality": "320"})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let stream_test_rep: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(stream_test_rep["ok"], true);

    let (st, _, body) = send_json(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{id_a}/test"),
        &h.admin_token,
        Some(serde_json::json!({"mode": "lyric", "lyric_id": "lrc-1"})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let lyric_test_rep: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(lyric_test_rep["ok"], true);

    let rel_cover = proxy_cover_url.strip_prefix("/api/v1/music").unwrap();
    let (st, hdrs, bytes) = send_json(&h.app, "GET", rel_cover, &h.member_token, None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(bytes, PNG_1X1);
    assert_eq!(hdrs.get(header::CONTENT_TYPE).unwrap(), "image/png");
    assert_eq!(hdrs.get(header::X_CONTENT_TYPE_OPTIONS).unwrap(), "nosniff");
    assert_eq!(
        hdrs.get(header::CONTENT_SECURITY_POLICY).unwrap(),
        IMAGE_PROXY_CSP
    );

    let (st, _, _) = send_json(
        &h.app,
        "GET",
        &format!(
            "/online/cover-proxy?url={}&source_id={member_id_a}",
            url_encode_component(&format!("{base}/cover/evil.svg"))
        ),
        &h.member_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    let rel_audio = proxy_stream_url.strip_prefix("/api/v1/music").unwrap();
    let range_req = Request::builder()
        .method("GET")
        .uri(rel_audio)
        .header(header::AUTHORIZATION, format!("Bearer {}", h.member_token))
        .header(header::RANGE, "bytes=10-29")
        .body(Body::empty())
        .unwrap();
    let range_resp = h.app.clone().oneshot(range_req).await.unwrap();
    assert_eq!(range_resp.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        range_resp.headers().get(header::CONTENT_RANGE).unwrap(),
        "bytes 10-29/120"
    );
    assert_eq!(
        range_resp.headers().get(header::CONTENT_LENGTH).unwrap(),
        "20"
    );
    assert_eq!(
        range_resp.headers().get(header::ACCEPT_RANGES).unwrap(),
        "bytes"
    );
    assert_eq!(
        range_resp.headers().get(header::CONTENT_TYPE).unwrap(),
        "audio/mpeg"
    );
    assert_eq!(
        range_resp
            .headers()
            .get(header::X_CONTENT_TYPE_OPTIONS)
            .unwrap(),
        "nosniff"
    );
    let range_body = to_bytes(range_resp.into_body(), 1024).await.unwrap();
    assert_eq!(range_body.as_ref(), &(10u8..30).collect::<Vec<u8>>()[..]);

    {
        let cap = captured_headers.lock().unwrap();
        assert_eq!(
            cap.get("x-shared").map(String::as_str),
            Some("from-media-header")
        );
        assert_eq!(
            cap.get("referer").map(String::as_str),
            Some("https://music.example.test/")
        );
        assert_eq!(
            cap.get("cookie").map(String::as_str),
            Some("session=abc123")
        );
        assert_eq!(cap.get("range").map(String::as_str), Some("bytes=10-29"));
        assert_ne!(cap.get("host").map(String::as_str), Some("spoofed.local"));
    }

    let download_uri = format!("{rel_audio}&download=1&filename=Artist%20-%20Song");
    let (st, dl_hdrs, dl_bytes) =
        send_json(&h.app, "GET", &download_uri, &h.member_token, None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(dl_bytes.len(), 120);
    let disp = dl_hdrs
        .get(header::CONTENT_DISPOSITION)
        .expect("download=1 should set Content-Disposition")
        .to_str()
        .unwrap();
    assert!(disp.starts_with("attachment;"));
    assert!(disp.contains("Artist%20-%20Song.mp3"));

    let (st, hdrs, full_bytes) = send_json(&h.app, "GET", rel_audio, &h.member_token, None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(hdrs.get(header::CONTENT_LENGTH).unwrap(), "120");
    assert_eq!(full_bytes, (0u8..120).collect::<Vec<u8>>());

    let (st, _, _) = send_json(
        &h.app,
        "GET",
        &format!(
            "/online/audio-proxy?url={}&source_id={member_id_a}",
            url_encode_component(&format!("{base}/audio/evil.html"))
        ),
        &h.member_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::UNSUPPORTED_MEDIA_TYPE);

    let (st, _, _) = send_json(
        &h.app,
        "GET",
        &format!(
            "/online/audio-proxy?url={}&source_id={member_id_a}",
            url_encode_component(&format!("{base}/audio/missing.mp3"))
        ),
        &h.member_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);

    let (st, _, _) = send_json(
        &h.app,
        "GET",
        &format!(
            "/online/audio-proxy?url={}&source_id={member_id_a}",
            url_encode_component(&format!("{base}/audio/ratelimit.mp3"))
        ),
        &h.member_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::TOO_MANY_REQUESTS);

    let (st, _, _) = send_json(
        &h.app,
        "GET",
        &format!(
            "/online/audio-proxy?url={}&source_id={member_id_a}",
            url_encode_component(&format!("{base}/audio/oob.mp3"))
        ),
        &h.member_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::RANGE_NOT_SATISFIABLE);

    let bad_range_req = Request::builder()
        .method("GET")
        .uri(rel_audio)
        .header(header::AUTHORIZATION, format!("Bearer {}", h.member_token))
        .header(header::RANGE, "bytes=invalid-range")
        .body(Body::empty())
        .unwrap();
    let bad_range_resp = h.app.clone().oneshot(bad_range_req).await.unwrap();
    assert_eq!(bad_range_resp.status(), StatusCode::BAD_REQUEST);

    let id_a_uuid = Uuid::parse_str(&id_a).unwrap();
    let id_b_uuid = Uuid::parse_str(&id_b).unwrap();
    let (st, _, body) = send_json(
        &h.app,
        "POST",
        "/api/v1/plugins/reorder?domain=music",
        &h.admin_token,
        Some(serde_json::json!({"ordered_ids": [id_b_uuid, id_a_uuid]})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let reordered: Vec<serde_json::Value> = serde_json::from_slice(&body).unwrap();
    assert_eq!(reordered[0]["id"], id_b);

    let (st, exp_hdrs, exp_body) = send_json(
        &h.app,
        "GET",
        &format!("/api/v1/plugins/{id_a}/export"),
        &h.admin_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        exp_hdrs.get(header::CONTENT_TYPE).unwrap(),
        "application/javascript; charset=utf-8"
    );
    assert!(
        String::from_utf8(exp_body)
            .unwrap()
            .contains("definePlugin")
    );

    let (st, _, body) = send_json(
        &h.app,
        "PATCH",
        &format!("/api/v1/plugins/{id_a}"),
        &h.admin_token,
        Some(serde_json::json!({
            "group_name": "  新分组  ",
            "weight": 88
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let patched: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(patched["group_name"], "新分组");
    assert_eq!(patched["weight"], 88);

    let (st, _, body) = send_json(
        &h.app,
        "POST",
        "/api/v1/plugins/batch",
        &h.admin_token,
        Some(serde_json::json!({
            "ids": [id_a_uuid],
            "action": "disable"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let batch_rep: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(batch_rep["affected_count"], 1);

    let (st, _, _) = send_json(
        &h.app,
        "DELETE",
        &format!("/api/v1/plugins/{id_b}"),
        &h.admin_token,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    server.abort();
}

#[tokio::test]
async fn concurrent_import_patch_test_source_and_dynamic_explore_categories_preserve_state() {
    use tokio::sync::Notify;

    let search_entered = Arc::new(Notify::new());
    let search_release = Arc::new(Notify::new());
    let se = search_entered.clone();
    let sr = search_release.clone();

    let mock_app = Router::new()
        .route(
            "/slow-search",
            get(move || {
                let se = se.clone();
                let sr = sr.clone();
                async move {
                    se.notify_one();
                    sr.notified().await;
                    axum::Json(serde_json::json!({
                        "items": [{ "id": "t1", "title": "Song", "artist": "Art" }]
                    }))
                }
            }),
        )
        .route(
            "/dyn-explore",
            get(|| async {
                axum::Json(serde_json::json!({
                    "cats": [
                        { "title": "动态飙升", "id": "rise" },
                        { "title": "动态新歌", "id": "new" }
                    ],
                    "items": [{ "id": "e1", "title": "Dynamic Hit", "artist": "Art" }]
                }))
            }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(listener, mock_app).await.unwrap();
    });
    let base = format!("http://{addr}");

    let h = setup_online_test_harness(true).await;

    let build_plugin = |group: &str, weight: i64| {
        format!(
            r#"export default definePlugin({{
                id: "concurrent.music.plugin",
                name: "ConcurrentMusicPlugin",
                version: "1.0.0",
                domain: "music",
                baseUrl: "{base}",
                group: "{group}",
                weight: {weight},
                settings: [{{ key: "apiToken", label: "Token", type: "password" }}],
                auth: {{
                    cookie: {{
                        async login(ctx, {{ cookie }}) {{
                            ctx.cookies.set("{base}", cookie);
                            ctx.storage.set("tok", cookie);
                            return {{ ok: true, profile: {{ loggedIn: true }} }};
                        }}
                    }},
                    async getProfile(ctx) {{
                        return {{
                            loggedIn: true,
                            vipLabel: ctx.storage.get("tok"),
                            message: ctx.settings.apiToken || ""
                        }};
                    }}
                }},
                async search(ctx) {{
                    const j = ctx.http.get("{base}/slow-search").json();
                    return j.items;
                }},
                async explore(ctx) {{
                    const j = ctx.http.get("{base}/dyn-explore").json();
                    return {{ tracks: j.items, categories: j.cats }};
                }},
                async getStream() {{ return "{base}/audio.mp3"; }}
            }});"#
        )
    };

    let (st_imp, _, b_imp) = send_json(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=music",
        &h.admin_token,
        Some(serde_json::json!({ "content": build_plugin("Init", 10) })),
    )
    .await;
    assert_eq!(st_imp, StatusCode::OK);
    let sid = serde_json::from_slice::<serde_json::Value>(&b_imp).unwrap()["sources"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();

    // 1. Dynamic categories returned by explore() work cleanly
    let (st_exp, _, b_exp) = send_json(
        &h.app,
        "POST",
        "/online/explore",
        &h.admin_token,
        Some(serde_json::json!({ "source_id": sid })),
    )
    .await;
    assert_eq!(st_exp, StatusCode::OK);
    let exp_v: serde_json::Value = serde_json::from_slice(&b_exp).unwrap();
    assert_eq!(exp_v["categories"].as_array().unwrap().len(), 2);
    assert_eq!(exp_v["results"][0]["title"], "Dynamic Hit");

    // 2. Concurrent test_source vs settings + auth preserves fresh state
    let app_t = h.app.clone();
    let tok_t = h.admin_token.clone();
    let sid_t = sid.clone();
    let test_task = tokio::spawn(async move {
        send_json(
            &app_t,
            "POST",
            &format!("/api/v1/plugins/{sid_t}/test"),
            &tok_t,
            Some(serde_json::json!({ "mode": "search", "keyword": "q" })),
        )
        .await
    });

    search_entered.notified().await;
    let (st_s, _, _) = send_json(
        &h.app,
        "PUT",
        &format!("/api/v1/plugins/{sid}/settings"),
        &h.admin_token,
        Some(serde_json::json!({ "values": { "apiToken": "fresh_secret" } })),
    )
    .await;
    assert_eq!(st_s, StatusCode::OK);
    let (st_a, _, _) = send_json(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{sid}/auth"),
        &h.admin_token,
        Some(serde_json::json!({ "action": "cookie_login", "cookie": "sid=fresh_ck" })),
    )
    .await;
    assert_eq!(st_a, StatusCode::OK);
    search_release.notify_one();

    let (st_test, _, _) = test_task.await.unwrap();
    assert_eq!(st_test, StatusCode::OK);

    // 3. Concurrent import upsert + patch + auth preserves runtime state
    let patch_uri = format!("/api/v1/plugins/{sid}");
    let (r_imp, r_patch) = tokio::join!(
        send_json(
            &h.app,
            "POST",
            "/api/v1/plugins/import?domain=music",
            &h.admin_token,
            Some(serde_json::json!({ "content": build_plugin("UpsertedGroup", 55) })),
        ),
        send_json(
            &h.app,
            "PATCH",
            &patch_uri,
            &h.admin_token,
            Some(serde_json::json!({ "weight": 55 })),
        ),
    );
    assert_eq!(r_imp.0, StatusCode::OK);
    assert_eq!(r_patch.0, StatusCode::OK);

    let (st_chk, _, b_chk) = send_json(
        &h.app,
        "POST",
        &format!("/api/v1/plugins/{sid}/auth"),
        &h.admin_token,
        Some(serde_json::json!({ "action": "status" })),
    )
    .await;
    assert_eq!(st_chk, StatusCode::OK);
    let chk_v: serde_json::Value = serde_json::from_slice(&b_chk).unwrap();
    assert_eq!(chk_v["profile"]["vip_label"], "sid=fresh_ck");
    assert_eq!(chk_v["profile"]["message"], "fresh_secret");

    server.abort();
}
