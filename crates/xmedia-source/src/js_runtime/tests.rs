use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Router;
use axum::routing::get;

use crate::http::{HttpClientConfig, LegadoHttpClient};
use crate::model::{ExecutionDiagnostics, SourceMetadata, SourceRuntimeState};

use super::{JsExecutionContext, JsSandboxConfig, now_mono_ms};

fn sample_metadata() -> SourceMetadata {
    SourceMetadata {
        source_name: "TestComic".into(),
        source_url: "https://comic.example.com".into(),
        header: Some(r#"{"Referer":"https://comic.example.com"}"#.into()),
        enabled_cookie_jar: true,
    }
}

fn make_test_http(
    allow_private_ips: bool,
) -> (LegadoHttpClient, Arc<Mutex<HashMap<String, String>>>) {
    let cookies = Arc::new(Mutex::new(HashMap::new()));
    let http = LegadoHttpClient::new(
        HttpClientConfig {
            allow_private_ips,
            ..Default::default()
        },
        cookies.clone(),
        None,
        true,
    )
    .unwrap();
    (http, cookies)
}

#[test]
fn sandbox_memory_and_stack_limits() {
    let meta = sample_metadata();
    let (http, _) = make_test_http(true);
    let mut ctx = JsExecutionContext::new(
        &meta,
        http,
        Arc::new(Mutex::new(SourceRuntimeState::default())),
        Arc::new(Mutex::new(ExecutionDiagnostics::default())),
        JsSandboxConfig {
            memory_limit_bytes: 2 * 1024 * 1024,
            max_stack_bytes: 128 * 1024,
            eval_timeout: Duration::from_secs(5),
            ..Default::default()
        },
    )
    .unwrap();

    let js = r#"
    export default definePlugin({
      id: "limits",
      name: "Limits",
      domain: "book",
      baseUrl: "https://example.com",
      recurse() {
        function rec(n) { return rec(n + 1) + 1; }
        return rec(0);
      },
      oom() {
        var arr = [];
        for (var i = 0; i < 100000; i++) arr.push("x".repeat(1024));
        return arr.length;
      }
    });
    "#;
    ctx.load_v2_plugin(js, &serde_json::json!({})).unwrap();

    let stack_err = ctx.call_v2_method(&["recurse"], &[]).unwrap_err();
    assert!(
        !stack_err.is_empty(),
        "deep recursion should raise catchable JS error"
    );

    let mem_err = ctx.call_v2_method(&["oom"], &[]).unwrap_err();
    assert!(
        !mem_err.is_empty(),
        "excessive allocation should hit memory limit cleanly"
    );
}

#[test]
fn sandbox_deadline_and_cancel_flag() {
    let meta = sample_metadata();
    let (http, _) = make_test_http(true);
    let diag = Arc::new(Mutex::new(ExecutionDiagnostics::default()));
    let mut ctx = JsExecutionContext::new(
        &meta,
        http.clone(),
        Arc::new(Mutex::new(SourceRuntimeState::default())),
        diag,
        JsSandboxConfig::with_timeout(Duration::from_millis(120)),
    )
    .unwrap();

    let js = r#"
    export default definePlugin({
      id: "hang",
      name: "Hang",
      domain: "book",
      baseUrl: "https://example.com",
      spin(ctx) {
        ctx.log("kept-log");
        while (true) {}
      },
      dangling() {
        return new Promise(function() {});
      }
    });
    "#;
    ctx.load_v2_plugin(js, &serde_json::json!({})).unwrap();

    let dangling_err = ctx.call_v2_method(&["dangling"], &[]).unwrap_err();
    assert!(
        dangling_err.contains("未决的 Promise"),
        "expected pending promise rejection, got {dangling_err}"
    );

    let err = ctx.call_v2_method(&["spin"], &[]).unwrap_err();
    assert!(
        err.contains("interrupted") || err.contains("失败"),
        "expected timeout interruption, got {err}"
    );

    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_bg = cancel.clone();
    let op_dl = Arc::new(AtomicU64::new(now_mono_ms().saturating_add(10_000)));
    let diag2 = Arc::new(Mutex::new(ExecutionDiagnostics::default()));
    let mut ctx2 = JsExecutionContext::new_with_control(
        &meta,
        http,
        Arc::new(Mutex::new(SourceRuntimeState::default())),
        diag2.clone(),
        JsSandboxConfig::with_timeout(Duration::from_secs(10)),
        op_dl,
        cancel,
    )
    .unwrap();
    ctx2.load_v2_plugin(js, &serde_json::json!({})).unwrap();

    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(60));
        cancel_bg.store(true, Ordering::Relaxed);
    });
    let started = Instant::now();
    let cancel_err = ctx2.call_v2_method(&["spin"], &[]).unwrap_err();
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(!cancel_err.is_empty());
    let logs = &diag2.lock().unwrap().logs;
    assert!(logs.iter().any(|l| l == "kept-log"), "logs: {logs:?}");
}

#[tokio::test]
async fn sandbox_http_request_quota_and_html_selectors() {
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_c = hits.clone();
    let app = Router::new().route(
        "/ping",
        get(move || {
            let hits = hits_c.clone();
            async move {
                hits.fetch_add(1, Ordering::SeqCst);
                "<div class='msg'>ok</div>"
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let meta = SourceMetadata {
        source_name: "QuotaSource".into(),
        source_url: format!("http://{addr}"),
        ..Default::default()
    };
    let diag = Arc::new(Mutex::new(ExecutionDiagnostics::default()));
    let cfg = JsSandboxConfig {
        max_http_requests: 3,
        eval_timeout: Duration::from_secs(10),
        ..Default::default()
    };

    let out = tokio::task::spawn_blocking(move || {
        let (http, _) = make_test_http(true);
        let mut ctx = JsExecutionContext::new(
            &meta,
            http,
            Arc::new(Mutex::new(SourceRuntimeState::default())),
            diag.clone(),
            cfg,
        )
        .unwrap();
        let js = format!(
            r#"
            export default definePlugin({{
              id: "quota",
              name: "Quota",
              domain: "book",
              baseUrl: "http://{addr}",
              run(ctx) {{
                var ok = 0;
                for (var i = 0; i < 6; i++) {{
                  var html = ctx.http.get("http://{addr}/ping").text;
                  if (ctx.html.selectText(html, ".msg@text") === "ok") ok++;
                }}
                return ok;
              }}
            }});
            "#
        );
        ctx.load_v2_plugin(&js, &serde_json::json!({})).unwrap();
        let err = ctx.call_v2_method(&["run"], &[]).unwrap_err();
        let logs = diag.lock().unwrap().logs.clone();
        (err, logs)
    })
    .await
    .unwrap();

    assert!(out.0.contains("上限"), "got: {}", out.0);
    assert_eq!(hits.load(Ordering::SeqCst), 3);
    server.abort();
}

#[test]
fn esm_plugin_bytecode_cache_hits_on_repeat_loads_and_resolves_nested_methods() {
    let js = r#"
        export default definePlugin({
          id: "bc-test",
          name: "BytecodeCacheTest",
          domain: "book",
          baseUrl: "https://example.com",
          auth: {
            qrCode: {
              create(ctx, payload) {
                return { echo: payload.nonce, src: ctx.settings.tag || "" };
              }
            }
          }
        });
    "#;
    let meta = SourceMetadata {
        source_name: "BytecodeCacheTest".into(),
        source_url: "https://example.com".into(),
        ..Default::default()
    };

    let before = super::js_bytecode_cache_stats();
    for round in 0..3 {
        let (http, _) = make_test_http(true);
        let mut ctx = JsExecutionContext::new(
            &meta,
            http,
            Arc::new(Mutex::new(SourceRuntimeState::default())),
            Arc::new(Mutex::new(ExecutionDiagnostics::default())),
            JsSandboxConfig::default(),
        )
        .unwrap();
        ctx.load_v2_plugin(js, &serde_json::json!({ "tag": format!("r{round}") }))
            .unwrap();
        let matched = ctx
            .find_first_v2_method(&[&["auth", "missing"], &["auth", "qrCode", "create"]])
            .unwrap();
        assert_eq!(matched, Some(1));
        let out = ctx
            .call_v2_method(
                &["auth", "qrCode", "create"],
                &[serde_json::json!({ "nonce": round })],
            )
            .unwrap();
        assert_eq!(out["echo"], round);
        assert_eq!(out["src"], format!("r{round}"));
    }
    let after = super::js_bytecode_cache_stats();
    assert!(
        after.hits >= before.hits + 2,
        "expected >= 2 bytecode cache hits; before={before:?}, after={after:?}"
    );
}
