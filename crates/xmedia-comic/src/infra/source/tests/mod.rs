use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use axum::Router;
use axum::routing::get;
use xmedia_source::crud::SourceSpecAdapter;
use xmedia_source::http::HttpClientConfig;
use xmedia_source::model::SourceRuntimeState;

use crate::domain::online::{
    ComicChapterJsContext, ComicJsContext, ComicSourceSpec, ComicSourceTestMode,
};
use crate::domain::series::ReadingDirection;
use crate::infra::source::ComicSourceEngine;

fn parse_comic_plugin(code: &str) -> ComicSourceSpec {
    <ComicSourceSpec as SourceSpecAdapter>::parse_single(code).expect("valid ComicSourceSpec")
}

#[test]
fn comic_source_spec_rejects_json_rules_and_parses_v2_manifest() {
    let json_err = <ComicSourceSpec as SourceSpecAdapter>::parse_single(
        r#"{"sourceName":"Legacy","sourceUrl":"https://legacy.example"}"#,
    )
    .unwrap_err();
    assert!(json_err.contains("definePlugin") || json_err.contains("JSON"));

    let spec = parse_comic_plugin(
        r#"
export default definePlugin({
  id: "comic.webtoon",
  name: "WebtoonSource",
  version: "1.2.0",
  domain: "comic",
  baseUrl: "https://webtoon.example.com",
  readingDirection: "webtoon",
  checkKeyword: "Solo",
  async search() { return []; },
  async getChapters() { return []; },
  async getPages() { return []; }
});
"#,
    );
    assert_eq!(
        spec.effective_reading_direction(),
        ReadingDirection::Webtoon
    );
    assert_eq!(spec.default_test_keyword(), "Solo");
    assert!(spec.supports_stage(ComicSourceTestMode::Search));
    assert!(!spec.supports_stage(ComicSourceTestMode::Explore));
    assert!(!spec.supports_stage(ComicSourceTestMode::Detail));
    assert!(spec.supports_stage(ComicSourceTestMode::Chapters));
    assert!(spec.supports_stage(ComicSourceTestMode::Pages));
}

#[test]
fn merged_image_headers_overrides_json_accept_unless_media_headers_specifies_accept() {
    let base_only = parse_comic_plugin(
        r#"
export default definePlugin({
  id: "md.like",
  name: "MdLike",
  version: "1.0.0",
  domain: "comic",
  baseUrl: "https://api.mangadex.org",
  headers: { "User-Agent": "xmedia/0.1.0", "accept": "application/json" },
  mediaHeaders: { "User-Agent": "xmedia/0.1.0" },
  async search() { return []; }
});
"#,
    );
    let h1 = base_only.image_headers(None);
    assert_eq!(
        h1.get("Accept").map(String::as_str),
        Some("image/avif,image/webp,image/apng,image/*,*/*;q=0.8")
    );
    assert!(!h1.contains_key("accept"));

    let with_img_accept = parse_comic_plugin(
        r#"
export default definePlugin({
  id: "explicit.accept",
  name: "ExplicitAccept",
  version: "1.0.0",
  domain: "comic",
  baseUrl: "https://api.mangadex.org",
  headers: { "Accept": "application/json" },
  mediaHeaders: { "Accept": "image/webp" },
  async search() { return []; }
});
"#,
    );
    assert_eq!(
        with_img_accept
            .image_headers(None)
            .get("Accept")
            .map(String::as_str),
        Some("image/webp")
    );
}

#[tokio::test]
async fn comic_engine_v2_end_to_end_search_explore_detail_chapters_and_pages() {
    let app = Router::new()
        .route(
            "/api/search",
            get(|| async {
                r#"[{"title":"镖人","comicUrl":"/c/1","author":"许先哲","coverUrl":"/img/cover.jpg"}]"#
            }),
        )
        .route(
            "/api/detail",
            get(|| async {
                r#"{"title":"镖人","author":"许先哲","intro":"大漠豪侠","tocUrl":"/c/1/toc"}"#
            }),
        )
        .route(
            "/api/toc",
            get(|| async { r#"[{"title":"第一回","url":"/c/1/ep1"}]"# }),
        )
        .route(
            "/api/pages",
            get(|| async { r#"["/img/p1.jpg","/img/p2.jpg"]"# }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let srv = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let base = format!("http://{addr}");

    let spec = parse_comic_plugin(&format!(
        r#"
export default definePlugin({{
  id: "comic.e2e",
  name: "ComicE2E",
  version: "1.0.0",
  domain: "comic",
  baseUrl: "{base}",
  exploreCategories: [{{ title: "热门", id: "hot" }}],
  async search(ctx, {{ keyword }}) {{
    return ctx.http.get("{base}/api/search?q=" + encodeURIComponent(keyword)).json();
  }},
  async explore(ctx) {{
    return ctx.http.get("{base}/api/search").json();
  }},
  async getComicDetail(ctx) {{
    return ctx.http.get("{base}/api/detail").json();
  }},
  async getChapters(ctx) {{
    return ctx.http.get("{base}/api/toc").json();
  }},
  async getPages(ctx) {{
    return ctx.http.get("{base}/api/pages").json();
  }}
}});
"#
    ));

    let engine = ComicSourceEngine::new(
        HttpClientConfig {
            allow_private_ips: true,
            ..Default::default()
        },
        Duration::from_secs(10),
    );
    let spec_c = spec.clone();
    let (cats, items, detail, chs, pages) = tokio::task::spawn_blocking(move || {
        let cancel = Arc::new(AtomicBool::new(false));
        let cats = engine
            .parse_explore_categories_with_control(
                &spec_c,
                SourceRuntimeState::default(),
                Duration::from_secs(5),
                cancel.clone(),
            )
            .unwrap();
        let s = engine
            .search_sync_with_control(
                &spec_c,
                cats.state,
                "镖人",
                1,
                Duration::from_secs(5),
                cancel.clone(),
            )
            .unwrap();
        let d = engine
            .fetch_detail_sync_with_control(
                &spec_c,
                s.state,
                &s.data[0].comic_url,
                None,
                Duration::from_secs(5),
                cancel.clone(),
            )
            .unwrap();
        let c = engine
            .fetch_chapters_sync_with_control(
                &spec_c,
                d.state,
                &d.data.toc_url,
                &ComicJsContext::default(),
                Duration::from_secs(5),
                cancel.clone(),
            )
            .unwrap();
        let p = engine
            .fetch_pages_sync_with_control(
                &spec_c,
                c.state,
                &c.data[0].url,
                &ComicJsContext::default(),
                &ComicChapterJsContext::default(),
                Duration::from_secs(5),
                cancel,
            )
            .unwrap();
        (cats.data, s.data, d.data, c.data, p.data)
    })
    .await
    .unwrap();

    assert_eq!(cats.len(), 1);
    assert_eq!(items[0].title, "镖人");
    assert_eq!(detail.intro.as_deref(), Some("大漠豪侠"));
    assert_eq!(chs.len(), 1);
    assert_eq!(pages.len(), 2);
    assert!(pages[0].ends_with("/img/p1.jpg"));
    srv.abort();
}
