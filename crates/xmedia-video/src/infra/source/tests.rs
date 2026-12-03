use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use url::Url;
use uuid::Uuid;
use xmedia_source::crud::SourceSpecAdapter;
use xmedia_source::http::HttpClientConfig;

use crate::application::ports::VideoSourceEnginePort;
use crate::domain::online::{SourceRuntimeState, VideoSourceSpec, infer_stream_type};
use crate::infra::source::engine::VideoSourceEngine;
use crate::infra::source::hls::{
    MAX_SUBTITLE_BYTES, infer_segment_content_type, is_hls_playlist_response,
    looks_like_html_bytes, rewrite_m3u8_playlist_with, validate_and_normalize_subtitle_to_vtt,
};

fn test_hls_proxy_url(target_url: &str, source_id: Option<Uuid>, token: Option<&str>) -> String {
    let encoded: String = form_urlencoded::byte_serialize(target_url.as_bytes()).collect();
    let mut out = format!("/proxy/hls?url={encoded}");
    if let Some(sid) = source_id {
        out.push_str(&format!("&source_id={sid}"));
    }
    if let Some(tok) = token {
        let enc_tok: String = form_urlencoded::byte_serialize(tok.as_bytes()).collect();
        out.push_str(&format!("&token={enc_tok}"));
    }
    out
}

#[test]
fn video_source_spec_rejects_applecms_and_json_rules_and_parses_v2_manifest() {
    let applecms_err = <VideoSourceSpec as SourceSpecAdapter>::parse_single(
        r#"{"sourceName":"LegacyCMS","apiUrl":"https://cms.example.com/api.php/provide/vod/"}"#,
    )
    .unwrap_err();
    assert!(applecms_err.contains("definePlugin") || applecms_err.contains("JSON"));

    let rule_err = <VideoSourceSpec as SourceSpecAdapter>::parse_single(
        r#"{"sourceName":"LegacyRule","sourceUrl":"https://v.example.com","sourceFormat":"rule"}"#,
    )
    .unwrap_err();
    assert!(rule_err.contains("definePlugin") || rule_err.contains("JSON"));

    let code = r#"
export default definePlugin({
    id: "v2.vod",
    name: "V2Vod",
    version: "1.0.0",
    domain: "video",
    baseUrl: "https://vod.example.com",
    checkKeyword: "科幻",
    rateLimit: "2/500",
    async search() { return []; },
    async getDetail() { return { id: "1", title: "T", playGroups: [] }; }
});
"#;
    let spec = <VideoSourceSpec as SourceSpecAdapter>::parse_single(code).unwrap();
    assert_eq!(spec.source_name, "V2Vod");
    assert_eq!(spec.effective_source_url(), "https://vod.example.com");
    assert!(spec.searchable);
    assert_eq!(spec.default_test_keyword(), "科幻");
    assert!(spec.parse_concurrent_rate().is_some());
}

#[tokio::test]
async fn video_engine_v2_categories_search_browse_detail_play_subtitles_and_scheme_guards() {
    use axum::Router;
    use axum::routing::get;

    let app = Router::new()
        .route(
            "/cats",
            get(|| async { r#"[{"id":"1","name":"电影"},{"id":"2","name":"剧集"}]"# }),
        )
        .route(
            "/search",
            get(|| async {
                r#"[{"vodId":"101","title":"流浪地球2","coverUrl":"/img/e2.jpg","remarks":"HD"}]"#
            }),
        )
        .route(
            "/detail",
            get(|| async {
                r#"{"id":"101","title":"流浪地球2","intro":"科幻大片","playGroups":[{"name":"HLS","episodes":[{"name":"正片","playUrl":"/play/101"}]}]}"#
            }),
        )
        .route(
            "/play/101",
            get(|| async {
                r#"{"streamUrl":"/hls/master.m3u8","subtitles":[{"label":"简中","lang":"zh","url":"/subs/zh.vtt"}]}"#
            }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let srv = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let base = format!("http://{addr}");

    let spec = <VideoSourceSpec as SourceSpecAdapter>::parse_single(&format!(
        r#"export default definePlugin({{
            id: "v2.vod.e2e",
            name: "V2VodE2E",
            version: "1.0.0",
            domain: "video",
            baseUrl: "{base}",
            mediaHeaders: {{ "Referer": "https://vod.example/" }},
            async getCategories(ctx) {{
                return ctx.http.get("{base}/cats").json();
            }},
            async search(ctx, {{ keyword }}) {{
                return ctx.http.get("{base}/search", {{ query: {{ wd: keyword }} }}).json();
            }},
            async browse(ctx) {{
                return {{ items: ctx.http.get("{base}/search").json(), total: 1, pageCount: 1 }};
            }},
            async getDetail(ctx) {{
                return ctx.http.get("{base}/detail").json();
            }},
            async getPlayInfo(ctx, {{ playUrl }}) {{
                if (playUrl.includes("evil")) return "javascript:alert(1)";
                return ctx.http.get(playUrl).json();
            }}
        }});"#
    ))
    .unwrap();

    let engine = VideoSourceEngine::new(
        HttpClientConfig {
            allow_private_ips: true,
            ..Default::default()
        },
        Duration::from_secs(10),
    );
    let spec_c = spec.clone();
    tokio::task::spawn_blocking(move || {
        let cancel = Arc::new(AtomicBool::new(false));
        let cats = engine
            .fetch_categories_sync_with_control(
                &spec_c,
                SourceRuntimeState::default(),
                Duration::from_secs(5),
                cancel.clone(),
            )
            .unwrap();
        assert_eq!(cats.data.len(), 2);

        let s = engine
            .search_sync_with_control(
                &spec_c,
                cats.state,
                "流浪",
                1,
                Duration::from_secs(5),
                cancel.clone(),
            )
            .unwrap();
        assert_eq!(s.data[0].title, "流浪地球2");

        let b = engine
            .browse_sync_with_control(
                &spec_c,
                s.state,
                Some("1"),
                1,
                Duration::from_secs(5),
                cancel.clone(),
            )
            .unwrap();
        assert_eq!(b.data.items.len(), 1);

        let d = engine
            .fetch_detail_sync_with_control(
                &spec_c,
                b.state,
                Some("101"),
                None,
                Duration::from_secs(5),
                cancel.clone(),
            )
            .unwrap();
        assert_eq!(d.data.play_groups[0].episodes[0].name, "正片");

        let p = engine
            .resolve_play_sync_with_control(
                &spec_c,
                d.state.clone(),
                &d.data.play_groups[0].episodes[0].play_url,
                Some("HLS"),
                None,
                Duration::from_secs(5),
                cancel.clone(),
            )
            .unwrap();
        assert_eq!(p.data.stream_type, "hls");
        assert!(p.data.headers_applied);
        assert_eq!(p.data.subtitles.len(), 1);
        assert!(p.data.subtitles[0].url.ends_with("/subs/zh.vtt"));

        let bad = engine.resolve_play_sync_with_control(
            &spec_c,
            d.state,
            "https://evil.example/evil",
            None,
            None,
            Duration::from_secs(5),
            cancel,
        );
        assert!(bad.is_err());
    })
    .await
    .unwrap();

    srv.abort();
}

#[test]
fn rewrite_m3u8_playlist_rewrites_all_five_directives_and_segment_lines() {
    let sid = Uuid::from_u128(42);
    let base_url = Url::parse("https://cdn.example.com/hls/v2/master.m3u8").unwrap();
    let playlist = "\u{feff}#EXTM3U\n\
        #EXT-X-VERSION:7\n\
        #EXT-X-SESSION-KEY:METHOD=AES-128,URI=\"keys/session.key\"\n\
        #EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"subs\",NAME=\"Chinese\",URI=\"subs/zh.m3u8\"\n\
        #EXT-X-I-FRAME-STREAM-INF:BANDWIDTH=80000,URI=\"iframe/720.m3u8\"\n\
        #EXT-X-STREAM-INF:BANDWIDTH=2000000,SUBTITLES=\"subs\"\n\
        720p/media.m3u8\n\
        #EXT-X-KEY:METHOD=AES-128,URI=\"https://keys.example.net/ep1.key\",IV=0x01\n\
        #EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://fairplay-key-id\"\n\
        #EXT-X-MAP:URI=\"720p/init.mp4\",BYTERANGE=\"1334@0\"\n\
        #EXT-X-PART:DURATION=0.5,URI=\"720p/part1.m4s\"\n\
        #EXT-X-BYTERANGE:108238@1334\n\
        720p/seg0.m4s\n\
        https://alt.cdn.example.com:8443/seg1.ts?auth=ok\n";

    let out_no_tok = rewrite_m3u8_playlist_with(playlist, &base_url, |u| {
        test_hls_proxy_url(u, Some(sid), None)
    });
    assert!(!out_no_tok.contains("token="));
    assert!(out_no_tok.contains(
        "#EXT-X-SESSION-KEY:METHOD=AES-128,URI=\"/proxy/hls?url=https%3A%2F%2Fcdn.example.com%2Fhls%2Fv2%2Fkeys%2Fsession.key&source_id="
    ));
    assert!(out_no_tok.contains(
        "#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"subs\",NAME=\"Chinese\",URI=\"/proxy/hls?url=https%3A%2F%2Fcdn.example.com%2Fhls%2Fv2%2Fsubs%2Fzh.m3u8&source_id="
    ));
    assert!(out_no_tok.contains(
        "#EXT-X-I-FRAME-STREAM-INF:BANDWIDTH=80000,URI=\"/proxy/hls?url=https%3A%2F%2Fcdn.example.com%2Fhls%2Fv2%2Fiframe%2F720.m3u8&source_id="
    ));
    assert!(out_no_tok.contains(
        "#EXT-X-KEY:METHOD=AES-128,URI=\"/proxy/hls?url=https%3A%2F%2Fkeys.example.net%2Fep1.key&source_id="
    ));
    assert!(out_no_tok.contains("URI=\"skd://fairplay-key-id\""));
    assert!(out_no_tok.contains(
        "#EXT-X-MAP:URI=\"/proxy/hls?url=https%3A%2F%2Fcdn.example.com%2Fhls%2Fv2%2F720p%2Finit.mp4&source_id="
    ));
    assert!(out_no_tok.contains("BYTERANGE=\"1334@0\""));
    assert!(out_no_tok.contains(
        "#EXT-X-PART:DURATION=0.5,URI=\"/proxy/hls?url=https%3A%2F%2Fcdn.example.com%2Fhls%2Fv2%2F720p%2Fpart1.m4s&source_id="
    ));
    assert!(out_no_tok.contains("#EXT-X-BYTERANGE:108238@1334\n"));
    assert!(out_no_tok.contains(
        "/proxy/hls?url=https%3A%2F%2Fcdn.example.com%2Fhls%2Fv2%2F720p%2Fmedia.m3u8&source_id="
    ));
    assert!(out_no_tok.contains(
        "/proxy/hls?url=https%3A%2F%2Fcdn.example.com%2Fhls%2Fv2%2F720p%2Fseg0.m4s&source_id="
    ));
    assert!(out_no_tok.contains(
        "/proxy/hls?url=https%3A%2F%2Falt.cdn.example.com%3A8443%2Fseg1.ts%3Fauth%3Dok&source_id="
    ));

    let out_with_tok = rewrite_m3u8_playlist_with(playlist, &base_url, |u| {
        test_hls_proxy_url(u, Some(sid), Some("jwt+123"))
    });
    assert!(out_with_tok.contains("&token=jwt%2B123"));
}

#[test]
fn hls_detection_and_segment_mime_inference_avoid_text_and_detect_bom_extm3u() {
    let url_no_ext = Url::parse("https://cdn.example.com/stream/playlist").unwrap();
    assert!(is_hls_playlist_response(
        "text/plain",
        &url_no_ext,
        b"\xEF\xBB\xBF  #EXTM3U\n#EXT-X-TARGETDURATION:4\n"
    ));
    assert!(!is_hls_playlist_response(
        "application/vnd.apple.mpegurl",
        &url_no_ext,
        b"<!DOCTYPE html><html>blocked</html>"
    ));
    assert!(looks_like_html_bytes(b"  <HTML><body>err</body></html>"));
    assert!(!looks_like_html_bytes(&[0x47, 0x40, 0x00, 0x10, 0x00]));

    assert_eq!(
        infer_segment_content_type(
            Some("text/plain"),
            &Url::parse("https://cdn.example.com/seg0.ts").unwrap()
        ),
        "video/mp2t"
    );
    assert_eq!(
        infer_segment_content_type(
            None,
            &Url::parse("https://cdn.example.com/init.m4s").unwrap()
        ),
        "video/mp4"
    );
    assert_eq!(
        infer_segment_content_type(
            None,
            &Url::parse("https://cdn.example.com/sub.vtt").unwrap()
        ),
        "text/vtt; charset=utf-8"
    );
    assert_eq!(
        infer_segment_content_type(
            None,
            &Url::parse("https://cdn.example.com/enc.key").unwrap()
        ),
        "application/octet-stream"
    );
    assert_eq!(
        infer_stream_type("https://cdn.example.com/live/index.m3u8?a=1"),
        "hls"
    );
    assert_eq!(
        infer_stream_type("https://cdn.example.com/movie/play.mp4?t=2"),
        "mp4"
    );
}

#[test]
fn rewrite_m3u8_playlist_strips_leading_bom_and_whitespace_before_extm3u() {
    let base_url = Url::parse("https://cdn.example.com/hls/master.m3u8").unwrap();
    let playlist = "\u{feff}  \r\n\t#EXTM3U\n#EXTINF:5.0,\nseg0.ts\n#EXT-X-ENDLIST\n";
    let rewritten =
        rewrite_m3u8_playlist_with(playlist, &base_url, |u| test_hls_proxy_url(u, None, None));
    assert!(
        rewritten.starts_with("#EXTM3U\n"),
        "expected line 1 to start with #EXTM3U, got: {rewritten:?}"
    );
    assert!(rewritten.contains("/proxy/hls?url=https%3A%2F%2Fcdn.example.com%2Fhls%2Fseg0.ts"));
}

#[test]
fn infer_segment_content_type_normalizes_case_and_generic_binary_for_compression_safety() {
    assert_eq!(
        infer_segment_content_type(
            Some("Video/MP4"),
            &Url::parse("https://cdn.example.com/media/stream").unwrap()
        ),
        "video/mp4"
    );
    assert_eq!(
        infer_segment_content_type(
            Some("  VIDEO/MP2T ; codecs=\"mp2t\" "),
            &Url::parse("https://cdn.example.com/seg").unwrap()
        ),
        "video/mp2t; codecs=\"mp2t\""
    );
    assert_eq!(
        infer_segment_content_type(
            Some("Audio/AAC"),
            &Url::parse("https://cdn.example.com/audio").unwrap()
        ),
        "audio/aac"
    );
    assert_eq!(
        infer_segment_content_type(
            Some("binary/octet-stream"),
            &Url::parse("https://cdn.example.com/seg0.ts").unwrap()
        ),
        "video/mp2t"
    );
    assert_eq!(
        infer_segment_content_type(
            Some("binary/octet-stream"),
            &Url::parse("https://cdn.example.com/blob").unwrap()
        ),
        "application/octet-stream"
    );
    assert_eq!(
        infer_segment_content_type(
            Some("application/force-download"),
            &Url::parse("https://cdn.example.com/movie.mp4").unwrap()
        ),
        "video/mp4"
    );
    assert_eq!(
        infer_segment_content_type(
            Some("application/x-binary"),
            &Url::parse("https://cdn.example.com/init.m4s").unwrap()
        ),
        "video/mp4"
    );
    assert_eq!(
        infer_segment_content_type(
            Some("application/octet-stream"),
            &Url::parse("https://cdn.example.com/seg0.ts").unwrap()
        ),
        "video/mp2t"
    );
    assert_eq!(
        infer_segment_content_type(
            Some("application/octet-stream"),
            &Url::parse("https://cdn.example.com/init.m4s").unwrap()
        ),
        "video/mp4"
    );
    assert_eq!(
        infer_segment_content_type(
            Some("application/octet-stream"),
            &Url::parse("https://cdn.example.com/movie.mp4").unwrap()
        ),
        "video/mp4"
    );
    assert_eq!(
        infer_segment_content_type(
            Some("application/octet-stream"),
            &Url::parse("https://cdn.example.com/audio.aac").unwrap()
        ),
        "audio/aac"
    );
    assert_eq!(
        infer_segment_content_type(
            Some("application/octet-stream"),
            &Url::parse("https://cdn.example.com/enc.key").unwrap()
        ),
        "application/octet-stream"
    );
    assert_eq!(
        infer_segment_content_type(
            Some("application/mp4"),
            &Url::parse("https://cdn.example.com/video").unwrap()
        ),
        "video/mp4"
    );
}

#[test]
fn subtitle_proxy_normalizer_passes_vtt_converts_srt_and_rejects_xss_or_oversized() {
    let vtt = b"\xEF\xBB\xBFWEBVTT\r\n\r\n00:00:01.000 --> 00:00:03.000\r\nHello, world!\r\n";
    let vtt_out = validate_and_normalize_subtitle_to_vtt(vtt, Some("text/vtt")).unwrap();
    assert_eq!(
        vtt_out,
        "WEBVTT\n\n00:00:01.000 --> 00:00:03.000\nHello, world!\n"
    );

    let vtt_leading_blank = b"\n\n  \r\nWEBVTT\n\n00:00:00.100 --> 00:00:05.000\nHello VTT\n\n";
    let vtt_leading_out =
        validate_and_normalize_subtitle_to_vtt(vtt_leading_blank, Some("text/vtt")).unwrap();
    assert_eq!(
        vtt_leading_out,
        "WEBVTT\n\n00:00:00.100 --> 00:00:05.000\nHello VTT\n"
    );

    let srt = b"1\r\n00:00:01,250 --> 00:00:04,500 align:start\r\nHello, SRT!\r\n\r\n2\r\n00:05,000 --> 00:08,100\r\nSecond\r\n\r\n3\r\n0:01:02,345 --> 1:02:03,678\r\nOne-digit hour\r\n";
    let srt_out =
        validate_and_normalize_subtitle_to_vtt(srt, Some("application/x-subrip")).unwrap();
    assert!(srt_out.starts_with("WEBVTT\n\n"));
    assert!(srt_out.contains("00:00:01.250 --> 00:00:04.500 align:start\nHello, SRT!"));
    assert!(srt_out.contains("00:05.000 --> 00:08.100\nSecond"));
    assert!(srt_out.contains("00:01:02.345 --> 01:02:03.678\nOne-digit hour"));

    // Reject HTML/SVG/XML/script, invalid UTF-8, non-subtitle text, and >4 MiB payloads
    assert!(
        validate_and_normalize_subtitle_to_vtt(b"<html><body>xss</body></html>", None).is_err()
    );
    assert!(
        validate_and_normalize_subtitle_to_vtt(
            b"WEBVTT\n\n00:00:01.000 --> 00:00:02.000\n<script>alert(1)</script>",
            None
        )
        .is_err()
    );
    assert!(validate_and_normalize_subtitle_to_vtt(b"WEBVTT", Some("text/html")).is_err());
    assert!(validate_and_normalize_subtitle_to_vtt(b"WEBVTT", Some("application/xml")).is_err());
    assert!(validate_and_normalize_subtitle_to_vtt(b"plain text without cues", None).is_err());
    assert!(validate_and_normalize_subtitle_to_vtt(&[0xFF, 0xFE, b'W', 0x00], None).is_err());
    let oversized = vec![b'a'; MAX_SUBTITLE_BYTES + 1];
    assert!(validate_and_normalize_subtitle_to_vtt(&oversized, None).is_err());
}

#[tokio::test]
async fn stream_transport_enforces_content_length_and_stream_byte_limiter_caps() {
    use axum::Router;
    use axum::body::Body;
    use axum::http::StatusCode;
    use axum::response::Response;
    use axum::routing::get;
    use xmedia_core::domain::error::DomainError;
    use xmedia_core::infra::stream::MpscByteStream;

    use crate::application::ports::{
        HlsProxyOutcome, ProxyStreamOutcome, VideoStreamTransportPort,
    };
    use crate::infra::source::HttpVideoStreamTransport;

    let app = Router::new()
        .route(
            "/video/oversized-cl.mp4",
            get(|| async {
                let mut body = vec![0u8; 2048];
                body[4..8].copy_from_slice(b"ftyp");
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "video/mp4")
                    .header("content-length", "2048")
                    .body(Body::from(body))
                    .unwrap()
            }),
        )
        .route(
            "/video/oversized-chunked.mp4",
            get(|| async {
                let (tx, rx) = tokio::sync::mpsc::channel(4);
                tokio::spawn(async move {
                    let mut c1 = vec![0u8; 600];
                    c1[4..8].copy_from_slice(b"ftyp");
                    let _ = tx.send(Ok(bytes::Bytes::from(c1))).await;
                    let _ = tx.send(Ok(bytes::Bytes::from(vec![1u8; 600]))).await;
                });
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "video/mp4")
                    .body(Body::from_stream(MpscByteStream::into_boxed(rx)))
                    .unwrap()
            }),
        )
        .route(
            "/hls/oversized-seg.ts",
            get(|| async {
                let (tx, rx) = tokio::sync::mpsc::channel(4);
                tokio::spawn(async move {
                    let mut c1 = vec![0xAAu8; 600];
                    c1[0] = 0x47;
                    c1[188] = 0x47;
                    let _ = tx.send(Ok(bytes::Bytes::from(c1))).await;
                    let _ = tx.send(Ok(bytes::Bytes::from(vec![0xBBu8; 600]))).await;
                });
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "video/mp2t")
                    .body(Body::from_stream(MpscByteStream::into_boxed(rx)))
                    .unwrap()
            }),
        )
        .route(
            "/subs/oversized-chunked.vtt",
            get(|| async {
                let (tx, rx) = tokio::sync::mpsc::channel(4);
                tokio::spawn(async move {
                    let _ = tx
                        .send(Ok(bytes::Bytes::from_static(
                            b"WEBVTT\n\n00:00:01.000 --> 00:00:02.000\n",
                        )))
                        .await;
                    let _ = tx.send(Ok(bytes::Bytes::from(vec![b'a'; 600]))).await;
                });
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "text/vtt")
                    .body(Body::from_stream(MpscByteStream::into_boxed(rx)))
                    .unwrap()
            }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let origin = format!("http://{addr}");
    let srv = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let transport = HttpVideoStreamTransport::new(HttpClientConfig {
        allow_private_ips: true,
        ..Default::default()
    })
    .with_max_bytes(1024, 512);

    // 1. Declared Content-Length > max_bytes rejected immediately
    let cl_res = transport
        .open_stream_proxy(
            &format!("{origin}/video/oversized-cl.mp4"),
            HashMap::new(),
            None,
        )
        .await;
    assert!(matches!(cl_res, Err(DomainError::Validation(_))));

    // 2. Chunked stream without Content-Length cut off by StreamByteLimiter
    let ProxyStreamOutcome::Stream(mut payload) = transport
        .open_stream_proxy(
            &format!("{origin}/video/oversized-chunked.mp4"),
            HashMap::new(),
            None,
        )
        .await
        .expect("initial sniff under 1024 bytes succeeds")
    else {
        panic!("expected Stream outcome");
    };
    let mut saw_limit_err = false;
    while let Some(item) = std::future::poll_fn(|cx| payload.stream.as_mut().poll_next(cx)).await {
        if let Err(DomainError::Validation(msg)) = item
            && msg.contains("1024")
        {
            saw_limit_err = true;
            break;
        }
    }
    assert!(
        saw_limit_err,
        "expected StreamByteLimiter error on stream-proxy"
    );

    // 3. Chunked HLS segment cut off by StreamByteLimiter
    let HlsProxyOutcome::Segment(mut seg_payload) = transport
        .open_hls_proxy(
            &format!("{origin}/hls/oversized-seg.ts"),
            HashMap::new(),
            None,
            &|u| u.to_string(),
        )
        .await
        .expect("initial segment sniff under 1024 bytes succeeds")
    else {
        panic!("expected Segment outcome");
    };
    let mut saw_seg_err = false;
    while let Some(item) =
        std::future::poll_fn(|cx| seg_payload.stream.as_mut().poll_next(cx)).await
    {
        if let Err(DomainError::Validation(msg)) = item
            && msg.contains("1024")
        {
            saw_seg_err = true;
            break;
        }
    }
    assert!(
        saw_seg_err,
        "expected StreamByteLimiter error on hls-proxy segment"
    );

    // 4. Chunked subtitle cut off by StreamByteLimiter
    let sub_err = transport
        .fetch_subtitle_vtt(
            &format!("{origin}/subs/oversized-chunked.vtt"),
            &HashMap::new(),
        )
        .await
        .expect_err("chunked subtitle exceeding 512 bytes must fail");
    assert!(matches!(sub_err, DomainError::Validation(ref m) if m.contains("512")));

    srv.abort();
}
