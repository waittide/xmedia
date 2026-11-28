use std::io::{Cursor, Read};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use axum::Router;
use axum::response::Html;
use axum::routing::get;
use tempfile::TempDir;
use xmedia_source::crud::SourceSpecAdapter;
use xmedia_source::http::{HttpClientConfig, validate_target_url};
use xmedia_source::js_runtime::{MAX_JS_HTTP_REQUESTS, MAX_PERSISTENT_CACHE_BYTES};
use zip::ZipArchive;

use super::packager::{PackBookMetadata, package_chapters_to_epub};
use super::tracked_store::TrackedBookStore;
use super::*;
use crate::domain::book::BookId;
use crate::domain::online::{
    BookJsContext, BookPluginSpec, ChapterJsContext, ConcurrentRateSpec, OnlineChapterItem,
    SourceRuntimeState, TrackedChapterFile,
};

fn parse_book_plugin(code: &str) -> BookPluginSpec {
    <BookPluginSpec as SourceSpecAdapter>::parse_single(code).expect("valid BookPluginSpec")
}

#[test]
fn parse_concurrent_rate_supports_ratio_and_interval_formats() {
    let make = |id: &str, rate: &str| {
        parse_book_plugin(&format!(
            r#"
export default definePlugin({{
  id: "{id}",
  name: "{id}",
  version: "1.0.0",
  domain: "book",
  baseUrl: "https://a.test",
  rateLimit: "{rate}",
  async search() {{ return []; }}
}});
"#
        ))
    };

    assert_eq!(
        make("a", "10/1000").parse_concurrent_rate(),
        Some(ConcurrentRateSpec {
            max_concurrency: 10,
            window_requests: 10,
            window_ms: 1000,
        })
    );
    assert_eq!(
        make("b", "200").parse_concurrent_rate(),
        Some(ConcurrentRateSpec {
            max_concurrency: 1,
            window_requests: 1,
            window_ms: 200,
        })
    );
    assert_eq!(make("c", "0").parse_concurrent_rate(), None);
    assert_eq!(
        make("d", "50/1000").parse_concurrent_rate(),
        Some(ConcurrentRateSpec {
            max_concurrency: 16,
            window_requests: 50,
            window_ms: 1000,
        })
    );
}

#[test]
fn epub_packager_maps_raster_cover_extensions_and_skips_svg() {
    let svg_meta = PackBookMetadata {
        identifier: None,
        title: "Test".into(),
        author: "Auth".into(),
        description: None,
        cover_bytes: Some((b"<svg/>".to_vec(), "image/svg+xml".into())),
    };
    let epub_no_svg = package_chapters_to_epub(&svg_meta, &[]).unwrap();
    let mut archive = ZipArchive::new(Cursor::new(epub_no_svg)).unwrap();
    let mut opf = String::new();
    archive
        .by_name("OEBPS/content.opf")
        .unwrap()
        .read_to_string(&mut opf)
        .unwrap();
    assert!(!opf.contains("cover-image"));
    assert!(!opf.contains("image/svg+xml"));

    let avif_meta = PackBookMetadata {
        identifier: None,
        title: "AVIF".into(),
        author: "Auth".into(),
        description: None,
        cover_bytes: Some((
            b"\x00\x00\x00\x1cftypavif".to_vec(),
            "image/avif; charset=binary".into(),
        )),
    };
    let epub_avif = package_chapters_to_epub(&avif_meta, &[]).unwrap();
    let mut archive2 = ZipArchive::new(Cursor::new(epub_avif)).unwrap();
    assert!(archive2.by_name("OEBPS/cover.avif").is_ok());
    let mut opf2 = String::new();
    archive2
        .by_name("OEBPS/content.opf")
        .unwrap()
        .read_to_string(&mut opf2)
        .unwrap();
    assert!(opf2.contains(r#"href="cover.avif" media-type="image/avif""#));
}

#[test]
fn concurrent_save_chapter_preserves_all_manifest_cached_flags() {
    let tmp = TempDir::new().unwrap();
    let store = TrackedBookStore::new(tmp.path()).unwrap();
    let book_id = BookId::new();
    let toc: Vec<OnlineChapterItem> = (0..12)
        .map(|i| OnlineChapterItem {
            index: i,
            title: format!("第{}章", i + 1),
            url: format!("https://example.com/ch/{i}"),
            update_time: None,
            is_volume: false,
        })
        .collect();
    store
        .update_manifest_from_toc(book_id, &toc, false)
        .unwrap();

    std::thread::scope(|s| {
        for i in 0..12 {
            let st = store.clone();
            s.spawn(move || {
                st.save_chapter(
                    book_id,
                    &TrackedChapterFile {
                        index: i,
                        title: format!("第{}章", i + 1),
                        url: format!("https://example.com/ch/{i}"),
                        content: format!("正文 {i}"),
                    },
                )
                .unwrap();
            });
        }
    });

    let (_, cached, total) = store.collect_cached_chapters_for_epub(book_id);
    assert_eq!(total, 12);
    assert_eq!(cached, 12);
}

#[test]
fn update_manifest_invalidates_cache_flag_when_chapter_url_changes() {
    let tmp = TempDir::new().unwrap();
    let store = TrackedBookStore::new(tmp.path()).unwrap();
    let book_id = BookId::new();
    let toc1 = vec![
        OnlineChapterItem {
            index: 0,
            title: "第一章".into(),
            url: "https://src-a.test/1".into(),
            update_time: None,
            is_volume: false,
        },
        OnlineChapterItem {
            index: 1,
            title: "第二章".into(),
            url: "https://src-a.test/2".into(),
            update_time: None,
            is_volume: false,
        },
    ];
    store
        .update_manifest_from_toc(book_id, &toc1, false)
        .unwrap();
    store
        .save_chapter(
            book_id,
            &TrackedChapterFile {
                index: 0,
                title: "第一章".into(),
                url: "https://src-a.test/1".into(),
                content: "旧源第一章".into(),
            },
        )
        .unwrap();

    let toc2 = vec![
        OnlineChapterItem {
            index: 0,
            title: "楔子".into(),
            url: "https://src-a.test/0".into(),
            update_time: None,
            is_volume: false,
        },
        OnlineChapterItem {
            index: 1,
            title: "第一章".into(),
            url: "https://src-a.test/1".into(),
            update_time: None,
            is_volume: false,
        },
    ];
    let manifest = store
        .update_manifest_from_toc(book_id, &toc2, true)
        .unwrap();
    assert!(!manifest.chapters[0].cached);
    assert!(
        store
            .load_chapter_matching_url(book_id, 0, "https://src-a.test/0")
            .is_none()
    );
    let (packed, cached, total) = store.collect_cached_chapters_for_epub(book_id);
    assert_eq!(total, 2);
    assert_eq!(cached, 0);
    assert!(packed.is_empty());
}

#[test]
fn ssrf_guard_blocks_loopback_and_private_ips() {
    assert!(validate_target_url("http://127.0.0.1:8080/api", false).is_err());
    assert!(validate_target_url("http://localhost/admin", false).is_err());
    assert!(validate_target_url("http://169.254.169.254/latest/meta-data", false).is_err());
    assert!(validate_target_url("http://10.0.0.1/secret", false).is_err());
    assert!(validate_target_url("http://192.168.1.1/", false).is_err());
    assert!(validate_target_url("file:///etc/passwd", false).is_err());
    assert!(validate_target_url("https://1.1.1.1/", false).is_ok());
}

#[test]
fn js_sandbox_interrupts_infinite_loop_within_timeout() {
    let src = parse_book_plugin(
        r#"
export default definePlugin({
  id: "loop-test",
  name: "LoopTest",
  version: "1.0.0",
  domain: "book",
  baseUrl: "https://example.com",
  async search() { while (true) {} }
});
"#,
    );
    let engine = BookSourceEngine::new(
        HttpClientConfig {
            allow_private_ips: true,
            ..Default::default()
        },
        Duration::from_millis(120),
    );
    let start = Instant::now();
    let err = engine
        .search_sync_with_control(
            &src,
            SourceRuntimeState::default(),
            "test",
            1,
            Duration::from_secs(5),
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap_err();
    assert!(start.elapsed() < Duration::from_secs(2));
    assert!(
        err.message.contains("interrupted")
            || err.message.contains("超时")
            || err.message.contains("失败"),
        "unexpected error: {}",
        err.message
    );
}

#[tokio::test]
async fn end_to_end_v2_html_css_and_http_book_plugin() {
    let app = Router::new()
        .route(
            "/search",
            get(|| async {
                Html(
                    r#"<div class="item"><a class="title" href="/book/1">深空彼岸</a><span class="author">辰东</span></div>"#,
                )
            }),
        )
        .route(
            "/book/1",
            get(|| async {
                Html(
                    r#"<h1 class="name">深空彼岸</h1><p class="intro">浩瀚的宇宙中，一片星系的生灭。</p><a class="toc" href="/book/1/toc">目录</a>"#,
                )
            }),
        )
        .route(
            "/book/1/toc",
            get(|| async {
                Html(
                    r#"<ul id="chapters"><li><a href="/book/1/ch1">第一章 旧土</a></li><li><a href="/book/1/ch2">第二章 新星</a></li></ul>"#,
                )
            }),
        )
        .route(
            "/book/1/ch1",
            get(|| async { Html(r#"<div id="content"><p>王煊站在窗前。</p><p>夜色深沉。</p></div>"#) }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let base = format!("http://{addr}");
    let src = parse_book_plugin(&format!(
        r##"
export default definePlugin({{
  id: "classic-html",
  name: "ClassicHTML",
  version: "1.0.0",
  domain: "book",
  baseUrl: "{base}",
  async search(ctx, {{ keyword }}) {{
    const html = ctx.http.get("{base}/search?q=" + encodeURIComponent(keyword)).text;
    return ctx.html.selectList(html, ".item").map(el => ({{
      name: ctx.html.selectText(el, ".title@text"),
      bookUrl: ctx.html.selectText(el, ".title@href"),
      author: ctx.html.selectText(el, ".author@text")
    }}));
  }},
  async getBookInfo(ctx, {{ bookUrl }}) {{
    const html = ctx.http.get(bookUrl).text;
    return {{
      name: ctx.html.selectText(html, ".name@text"),
      intro: ctx.html.selectText(html, ".intro@text"),
      tocUrl: ctx.html.selectText(html, ".toc@href")
    }};
  }},
  async getToc(ctx, {{ tocUrl }}) {{
    const html = ctx.http.get(tocUrl).text;
    return ctx.html.selectList(html, "#chapters li").map(el => ({{
      title: ctx.html.selectText(el, "a@text"),
      url: ctx.html.selectText(el, "a@href")
    }}));
  }},
  async getChapterContent(ctx, {{ chapterUrl }}) {{
    const html = ctx.http.get(chapterUrl).text;
    return ctx.html.selectText(html, "#content@html");
  }}
}});
"##
    ));

    let engine = BookSourceEngine::new(
        HttpClientConfig {
            allow_private_ips: true,
            ..Default::default()
        },
        Duration::from_secs(10),
    );
    let src_c = src.clone();
    let (items, detail, toc, content) = tokio::task::spawn_blocking(move || {
        let cancel = Arc::new(AtomicBool::new(false));
        let s = engine
            .search_sync_with_control(
                &src_c,
                SourceRuntimeState::default(),
                "深空",
                1,
                Duration::from_secs(10),
                cancel.clone(),
            )
            .unwrap();
        let d = engine
            .fetch_book_info_sync_with_control(
                &src_c,
                s.state,
                &s.data[0].book_url,
                Some(&BookJsContext::default()),
                Duration::from_secs(10),
                cancel.clone(),
            )
            .unwrap();
        let t = engine
            .fetch_toc_sync_with_control(
                &src_c,
                d.state,
                &d.data.toc_url,
                &BookJsContext::default(),
                Duration::from_secs(10),
                cancel.clone(),
            )
            .unwrap();
        let c = engine
            .fetch_chapter_content_sync_with_control(
                &src_c,
                t.state,
                &t.data[0].url,
                &BookJsContext::default(),
                &ChapterJsContext {
                    index: 0,
                    title: t.data[0].title.clone(),
                    url: t.data[0].url.clone(),
                },
                Duration::from_secs(10),
                cancel,
            )
            .unwrap();
        (s.data, d.data, t.data, c.data)
    })
    .await
    .unwrap();

    assert_eq!(items.len(), 1);
    assert_eq!(items[0].name, "深空彼岸");
    assert_eq!(items[0].author, "辰东");
    assert!(detail.intro.as_deref().unwrap_or("").contains("浩瀚"));
    assert_eq!(toc.len(), 2);
    assert_eq!(toc[0].title, "第一章 旧土");
    assert!(content.content.contains("王煊站在窗前"));
    server.abort();
}

#[test]
fn js_bridge_enforces_container_quotas_and_preserves_diagnostics() {
    let oversize_len = MAX_PERSISTENT_CACHE_BYTES + 1024;
    let src = parse_book_plugin(&format!(
        r#"
export default definePlugin({{
  id: "quota-test",
  name: "QuotaTest",
  version: "1.0.0",
  domain: "book",
  baseUrl: "https://example.com",
  async search(ctx) {{
    ctx.log("before-quota");
    ctx.toast("quota-toast");
    ctx.storage.set("big", "x".repeat({oversize_len}));
    return [];
  }}
}});
"#
    ));
    let engine = BookSourceEngine::new(HttpClientConfig::default(), Duration::from_secs(5));
    let out = engine
        .search_sync_with_control(
            &src,
            SourceRuntimeState::default(),
            "k",
            1,
            Duration::from_secs(5),
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap();
    assert!(
        out.state.cache.is_empty(),
        "oversized storage write must be rejected"
    );
    assert!(
        out.diagnostics
            .logs
            .iter()
            .any(|l| l.contains("before-quota"))
    );
    assert!(out.diagnostics.logs.iter().any(|l| l.contains("配额上限")));
    assert!(out.diagnostics.toasts.iter().any(|t| t == "quota-toast"));
}

#[test]
fn js_sandbox_external_cancel_flag_interrupts_promptly_and_preserves_diagnostics() {
    let src = parse_book_plugin(
        r#"
export default definePlugin({
  id: "cancel-test",
  name: "CancelTest",
  version: "1.0.0",
  domain: "book",
  baseUrl: "https://example.com",
  async search(ctx) {
    ctx.log("started-loop");
    while (true) {}
  }
});
"#,
    );
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_trigger = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(80));
        cancel_trigger.store(true, Ordering::SeqCst);
    });
    let engine = BookSourceEngine::new(HttpClientConfig::default(), Duration::from_secs(10));
    let start = Instant::now();
    let err = engine
        .search_sync_with_control(
            &src,
            SourceRuntimeState::default(),
            "k",
            1,
            Duration::from_secs(10),
            cancel,
        )
        .unwrap_err();
    assert!(start.elapsed() < Duration::from_secs(2));
    assert!(
        err.diagnostics
            .logs
            .iter()
            .any(|l| l.contains("started-loop"))
    );
}

#[tokio::test]
async fn js_sandbox_caps_http_requests_per_operation() {
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_c = hits.clone();
    let app = Router::new().route(
        "/ping",
        get(move || {
            let hits = hits_c.clone();
            async move {
                hits.fetch_add(1, Ordering::SeqCst);
                "ok"
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let src = parse_book_plugin(&format!(
        r#"
export default definePlugin({{
  id: "http-cap",
  name: "HttpCapTest",
  version: "1.0.0",
  domain: "book",
  baseUrl: "http://{addr}",
  async search(ctx) {{
    for (let i = 0; i < 40; i++) {{
      ctx.http.get("http://{addr}/ping");
    }}
    return [];
  }}
}});
"#
    ));
    let engine = BookSourceEngine::new(
        HttpClientConfig {
            allow_private_ips: true,
            ..Default::default()
        },
        Duration::from_secs(10),
    );
    let err = tokio::task::spawn_blocking(move || {
        engine.search_sync_with_control(
            &src,
            SourceRuntimeState::default(),
            "k",
            1,
            Duration::from_secs(10),
            Arc::new(AtomicBool::new(false)),
        )
    })
    .await
    .unwrap()
    .expect_err("HTTP flood above MAX_JS_HTTP_REQUESTS must throw JS exception");

    assert!(
        err.message.contains("上限"),
        "expected HTTP cap error message, got: {}",
        err.message
    );
    assert_eq!(hits.load(Ordering::SeqCst), MAX_JS_HTTP_REQUESTS);
    server.abort();
}
