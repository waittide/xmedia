//! Architectural ratchet & wiring guard tests inspired by solve-by-class engineering governance.
//!
//! These fast source-scanning tests run inside standard `cargo test` to permanently lock down
//! cross-cutting security and contract invariants across Rust crates and the Vue frontend.

use std::path::{Path, PathBuf};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root directory")
        .to_path_buf()
}

fn read_workspace_file(rel: &str) -> String {
    let full = workspace_root().join(rel);
    std::fs::read_to_string(&full)
        .unwrap_or_else(|e| panic!("failed to read workspace file {}: {e}", full.display()))
}

#[test]
fn plugin_sdk_and_runtime_auth_filter_contract_stay_in_sync() {
    let sdk = read_workspace_file("docs/plugin-sdk.d.ts");
    let runtime = read_workspace_file("crates/xmedia-source/src/plugin_v2/runtime.rs");

    for token in [
        "buildAuthUrl",
        "extraParams",
        "codeVerifier",
        "clientSecret",
        "modifyMediaRequest",
        "resolveUrl",
        "getHome",
        "searchLyrics",
        "getComments",
        "getDanmaku",
        "searchDanmaku",
    ] {
        assert!(
            sdk.contains(token),
            "docs/plugin-sdk.d.ts missing contract symbol `{token}`"
        );
        assert!(
            runtime.contains(token),
            "plugin_v2/runtime.rs missing support for SDK contract symbol `{token}`"
        );
    }

    // Ensure `authorize` / `buildAuthUrl` never leaks PKCE `codeVerifier` into authorization URL builders.
    let auth_start_slice = runtime
        .split("PluginAuthActionRequest::OAuthStart")
        .nth(1)
        .and_then(|s| s.split("PluginAuthActionRequest::OAuthExchange").next())
        .expect("OAuthStart arm in runtime.rs");
    assert!(
        !auth_start_slice.contains("\"codeVerifier\""),
        "OAuthStart must never pass secret PKCE `codeVerifier` into authorize/buildAuthUrl"
    );
}

#[test]
fn frontend_auth_token_helper_enforces_same_origin_and_safe_schemes() {
    let client_ts = read_workspace_file("web/src/api/client.ts");
    let app_host_ts = read_workspace_file("web/src/api/appHost.ts");

    assert!(
        app_host_ts.contains("startsWith('//')"),
        "resolveAppApiUrl must reject protocol-relative `//` URLs"
    );
    assert!(
        client_ts.contains("targetParsed.origin !== baseParsed.origin"),
        "withAuthToken must verify same-origin before appending Bearer token"
    );
    assert!(
        client_ts.contains("/^(data|blob):/i"),
        "withAuthToken must leave data: and blob: URIs untouched"
    );
}

#[test]
fn four_domain_media_proxies_wire_modify_media_request_and_origin_baseline() {
    let book_reader = read_workspace_file("crates/xmedia-book/src/application/online/reader.rs");
    let comic_reader =
        read_workspace_file("crates/xmedia-comic/src/application/online/reader/mod.rs");
    let comic_cache =
        read_workspace_file("crates/xmedia-comic/src/application/online/tracked/cache.rs");
    let music_cache =
        read_workspace_file("crates/xmedia-music/src/application/online/tracked/cache.rs");
    let video_proxy = read_workspace_file("crates/xmedia-video/src/application/online/proxy.rs");
    let video_cache = read_workspace_file("crates/xmedia-video/src/application/online/cache.rs");

    assert!(
        !book_reader.contains("Some(effective_url.clone())"),
        "book cover proxy must use rec.source_url, never effective_url, as origin baseline"
    );
    assert!(
        !comic_reader.contains("Some(effective_url.clone())"),
        "comic image proxy must use parsed.source_url, never effective_url, as origin baseline"
    );
    assert!(
        comic_cache.contains("resolve_source_media_request"),
        "comic tracked cache must route page fetches through resolve_source_media_request"
    );
    assert!(
        music_cache.contains("resolve_source_media_request"),
        "music tracked cache must route media fetches through resolve_source_media_request"
    );
    assert!(
        !video_proxy.contains("\"video\", false"),
        "authenticated video stream/HLS proxies must preserve origin-scoped cookies and media hooks"
    );
    assert!(
        video_cache.contains("resolve_internal_media_request"),
        "video tracked cache must route downloads through resolve_internal_media_request"
    );
}
