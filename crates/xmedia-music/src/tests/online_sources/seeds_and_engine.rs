use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use axum::Router;
use axum::http::StatusCode;
use axum::routing::get;
use xmedia_source::crud::SourceSpecAdapter;
use xmedia_source::http::HttpClientConfig;
use xmedia_source::model::SourceRuntimeState;

use super::{send_json, setup_online_test_harness};
use crate::application::ports::MusicSourceEnginePort;
use crate::domain::catalog::StructuredLyrics;
use crate::domain::online::{
    MusicRuleKind, MusicSourceSpec, MusicTrackContext, infer_audio_format, normalize_artist,
    parse_duration_secs, url_encode_component,
};
use crate::infra::source::MusicSourceEngine;

#[test]
fn music_source_spec_rejects_json_rules_and_helpers_behave_correctly() {
    let json_err = <MusicSourceSpec as SourceSpecAdapter>::parse_single(
        r#"{"sourceName":"Legacy","sourceUrl":"https://example.test"}"#,
    )
    .unwrap_err();
    assert!(json_err.contains("definePlugin") || json_err.contains("JSON"));

    let custom_js = r#"
export default definePlugin({
    id: "custom.music",
    name: "Custom",
    version: "1.0.0",
    domain: "music",
    baseUrl: "https://example.test",
    enabled: false,
    weight: 42,
    headers: { "User-Agent": "CustomUA", "Host": "spoofed.local" },
    mediaHeaders: { "Referer": "https://media.test/", "Range": "bytes=0-1" },
    qualities: ["128", "320", "flac"],
    async search() { return []; },
    async explore() { return []; },
    async getTrackInfo() { return {}; },
    async getStream() { return null; },
    async getCover() { return null; },
    async getLyrics() { return null; }
});
"#;
    let spec = <MusicSourceSpec as SourceSpecAdapter>::parse_single(custom_js).unwrap();
    assert!(!spec.enabled());
    assert_eq!(spec.weight(), 42);
    assert_eq!(spec.supported_qualities, vec!["128", "320", "flac"]);
    for kind in [
        MusicRuleKind::Search,
        MusicRuleKind::Explore,
        MusicRuleKind::TrackDetail,
        MusicRuleKind::Stream,
        MusicRuleKind::Cover,
        MusicRuleKind::Lyric,
    ] {
        assert!(spec.has_rule(kind));
    }

    let merged_hdr = spec.parse_media_headers();
    assert_eq!(
        merged_hdr.get("User-Agent").map(String::as_str),
        Some("CustomUA")
    );
    assert_eq!(
        merged_hdr.get("Referer").map(String::as_str),
        Some("https://media.test/")
    );
    assert!(!merged_hdr.contains_key("Host"));
    assert!(!merged_hdr.contains_key("Range"));

    assert_eq!(
        url_encode_component("R&B #1 中文"),
        "R%26B%20%231%20%E4%B8%AD%E6%96%87"
    );
    assert_eq!(
        normalize_artist("  Artist A \n\n Artist B  "),
        "Artist A / Artist B"
    );
    assert_eq!(parse_duration_secs("35:57", None), Some(2157));
    assert_eq!(parse_duration_secs("1:02:03", None), Some(3723));
    assert_eq!(parse_duration_secs("225868", Some("ms")), Some(226));
    assert_eq!(parse_duration_secs("212", Some("s")), Some(212));
    assert_eq!(parse_duration_secs("3433.45", Some("auto")), Some(3433));
    assert_eq!(parse_duration_secs("180000", Some("auto")), Some(180));

    assert_eq!(
        infer_audio_format("https://cdn.example.com/track/song.MP3?token=abc#v1"),
        Some("mp3".into())
    );
    assert_eq!(
        infer_audio_format("https://cdn.example.com/track/song.m4a"),
        Some("m4a".into())
    );
    assert_eq!(
        infer_audio_format("https://cdn.example.com/track/noext"),
        None
    );

    let lrc =
        StructuredLyrics::from("[ti:Mojito]\n[ar:周杰伦]\n[00:01.20]麻烦给我的爱人来一杯Mojito\n");
    assert!(lrc.synced);
    assert_eq!(lrc.display_title.as_deref(), Some("Mojito"));
}

#[tokio::test]
async fn engine_v2_replays_search_explore_detail_stream_cover_lyrics_and_blocks_unknown_category() {
    let mock_app = Router::new()
        .route(
            "/api/search",
            get(|| async {
                axum::Json(serde_json::json!({
                    "songs": [{
                        "id": "s1",
                        "name": "晴天",
                        "artists": [{ "name": "周杰伦" }],
                        "album": { "name": "叶惠美" },
                        "duration": 269000,
                        "coverId": "cov-1",
                        "urlId": "u-1",
                        "lyricId": "l-1"
                    }]
                }))
            }),
        )
        .route(
            "/api/explore",
            get(|| async {
                axum::Json(serde_json::json!({
                    "songs": [{
                        "id": "e1",
                        "name": "七里香",
                        "artist": "周杰伦",
                        "duration": "04:59"
                    }]
                }))
            }),
        )
        .route(
            "/api/detail",
            get(|| async {
                axum::Json(serde_json::json!({
                    "id": "s1",
                    "title": "晴天 (Remastered)",
                    "album": "叶惠美 Deluxe"
                }))
            }),
        )
        .route(
            "/api/stream",
            get(|| async {
                axum::Json(serde_json::json!({
                    "url": "/cdn/s1.flac",
                    "type": "FLAC",
                    "br": 999000,
                    "expi": 600
                }))
            }),
        )
        .route(
            "/api/cover",
            get(|| async { axum::Json(serde_json::json!({ "coverUrl": "/cdn/cov1.jpg" })) }),
        )
        .route(
            "/api/lyric",
            get(|| async {
                axum::Json(serde_json::json!({
                    "lrc": "[00:01.00]故事的小黄花",
                    "tlyric": "[00:01.00]Little yellow flower"
                }))
            }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let srv = tokio::spawn(async move {
        axum::serve(listener, mock_app).await.unwrap();
    });
    let base = format!("http://{addr}");

    let js_code = format!(
        r#"export default definePlugin({{
            id: "v2.music.full",
            name: "V2MusicFull",
            version: "2.0.0",
            domain: "music",
            baseUrl: "{base}",
            qualities: ["320", "FLAC"],
            exploreCategories: [{{ title: "热门", id: "hot" }}],
            async search(ctx, {{ keyword }}) {{
                const j = ctx.http.get("{base}/api/search", {{ query: {{ q: keyword }} }}).json();
                return j.songs;
            }},
            async explore(ctx, {{ categoryId }}) {{
                const j = ctx.http.get("{base}/api/explore", {{ query: {{ cat: categoryId }} }}).json();
                return j.songs;
            }},
            async getTrackInfo(ctx) {{
                return ctx.http.get("{base}/api/detail").json();
            }},
            async getStream(ctx, {{ quality }}) {{
                const j = ctx.http.get("{base}/api/stream", {{ query: {{ q: quality }} }}).json();
                return j;
            }},
            async getCover(ctx) {{
                return ctx.http.get("{base}/api/cover").json();
            }},
            async getLyrics(ctx) {{
                return ctx.http.get("{base}/api/lyric").json();
            }}
        }});"#
    );

    let spec = <MusicSourceSpec as SourceSpecAdapter>::parse_single(&js_code).unwrap();
    let engine = MusicSourceEngine::new(
        HttpClientConfig {
            allow_private_ips: true,
            ..Default::default()
        },
        Duration::from_secs(10),
    );

    let spec_c = spec.clone();
    tokio::task::spawn_blocking(move || {
        let cancel = Arc::new(AtomicBool::new(false));
        let s = engine
            .search_sync_with_control(
                &spec_c,
                SourceRuntimeState::default(),
                "晴天",
                1,
                20,
                Duration::from_secs(5),
                cancel.clone(),
            )
            .unwrap();
        assert_eq!(s.data.len(), 1);
        assert_eq!(s.data[0].artist, "周杰伦");
        assert_eq!(s.data[0].duration_secs, Some(269));

        let exp = engine
            .explore_sync_with_control(
                &spec_c,
                s.state.clone(),
                Some("hot"),
                1,
                20,
                Duration::from_secs(5),
                cancel.clone(),
            )
            .unwrap();
        assert_eq!(exp.data.tracks[0].title, "七里香");
        assert_eq!(exp.data.tracks[0].duration_secs, Some(299));

        // Unknown category is rejected when exploreCategories is configured
        let bad_exp = engine.explore_sync_with_control(
            &spec_c,
            s.state.clone(),
            Some("@js:evil()"),
            1,
            20,
            Duration::from_secs(5),
            cancel.clone(),
        );
        assert!(bad_exp.is_err());

        let ctx = s.data[0].to_context(Some("FLAC".into()));
        let det = engine
            .fetch_track_detail_sync_with_control(
                &spec_c,
                s.state,
                &ctx,
                Duration::from_secs(5),
                cancel.clone(),
            )
            .unwrap();
        assert_eq!(det.data.title, "晴天 (Remastered)");
        assert_eq!(det.data.album.as_deref(), Some("叶惠美 Deluxe"));

        let st = engine
            .resolve_stream_sync_with_control(
                &spec_c,
                det.state,
                &MusicTrackContext {
                    track_id: "s1".into(),
                    ..Default::default()
                },
                Some("FLAC"),
                Duration::from_secs(5),
                cancel.clone(),
            )
            .unwrap();
        assert_eq!(st.data.format, "flac");
        assert_eq!(st.data.bitrate, Some(999));
        assert_eq!(st.data.expires_in_secs, Some(600));
        assert!(st.data.stream_url.ends_with("/cdn/s1.flac"));

        let cov = engine
            .resolve_cover_sync_with_control(
                &spec_c,
                st.state,
                &ctx,
                Duration::from_secs(5),
                cancel.clone(),
            )
            .unwrap();
        assert!(cov.data.unwrap().ends_with("/cdn/cov1.jpg"));

        let lrc = engine
            .resolve_lyrics_sync_with_control(
                &spec_c,
                cov.state,
                &ctx,
                Duration::from_secs(5),
                cancel,
            )
            .unwrap()
            .data
            .unwrap();
        assert!(lrc.lyrics.synced);
        assert!(lrc.translated_lyrics.is_some());
    })
    .await
    .unwrap();

    // Also verify HTTP explore endpoint returns 400 on unconfigured explore_url
    let h = setup_online_test_harness(true).await;
    let (st_imp, _, b_imp) = send_json(
        &h.app,
        "POST",
        "/api/v1/plugins/import?domain=music",
        &h.member_token,
        Some(serde_json::json!({ "content": js_code })),
    )
    .await;
    assert_eq!(st_imp, StatusCode::OK);
    let sid = serde_json::from_slice::<serde_json::Value>(&b_imp).unwrap()["sources"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();

    let (st_bad_exp, _, _) = send_json(
        &h.app,
        "POST",
        "/online/explore",
        &h.member_token,
        Some(serde_json::json!({
            "source_id": sid,
            "explore_url": "unconfigured_cat"
        })),
    )
    .await;
    assert_eq!(st_bad_exp, StatusCode::BAD_REQUEST);

    srv.abort();
}
