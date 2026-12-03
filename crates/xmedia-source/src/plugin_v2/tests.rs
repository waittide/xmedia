use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use xmedia_core::domain::library::MediaKind;

use super::*;
use crate::http::HttpClientConfig;
use crate::model::SourceRuntimeState;

const SAMPLE_V2_JS: &str = r#"
export default definePlugin({
  id: "netease-mock",
  name: "网易云官方测试",
  version: "2.1.0",
  domain: "music",
  baseUrl: "https://music.163.com",
  group: "无损",
  description: "ES Module + 原生加密 + 契约化认证测试",
  checkKeyword: "晴天",
  rateLimit: "5/1000",
  headers: {
    "Referer": "https://music.163.com/"
  },
  qualities: ["standard", "exhigh", "lossless", "hires"],
  exploreCategories: [
    { title: "飙升榜", id: "19723756" },
    { title: "热歌榜", id: "3778678" }
  ],
  settings: [
    {
      key: "preferredLevel",
      label: "默认音质",
      type: "select",
      default: "lossless",
      options: [
        { label: "极高 (320k)", value: "exhigh" },
        { label: "无损 (FLAC)", value: "lossless" }
      ]
    },
    {
      key: "apiSecret",
      label: "自定义密钥",
      type: "password",
      default: ""
    }
  ],
  auth: {
    description: "支持网易云 App 扫码与短信验证码登录",
    qrCode: {
      async create(ctx) {
        const rand = ctx.crypto.randomBytes(8, "hex");
        ctx.storage.set("last_unikey", "uk_" + rand);
        return {
          key: "uk_" + rand,
          qrUrl: "https://music.163.com/login?codekey=uk_" + rand
        };
      },
      async poll(ctx, { key }) {
        if (key === "confirm_now") {
          ctx.cookies.set("https://music.163.com", "MUSIC_U=vip_token_123");
          ctx.storage.setJson("profile", { nickname: "AliceVIP", userId: "10001", vipLabel: "黑胶VIP" });
          return { status: "confirmed", message: "登录成功" };
        }
        return { status: "waiting", message: "等待扫码" };
      }
    },
    otp: {
      async send(ctx, { countryCode, phone }) {
        ctx.storage.set("otp_target", countryCode + "-" + phone);
        return { ok: true, cooldownSecs: 60, message: "验证码已发送" };
      },
      async verify(ctx, { phone, code }) {
        if (code !== "8888") {
          return { ok: false, message: "验证码错误" };
        }
        ctx.cookies.set("https://music.163.com", "MUSIC_U=otp_token_" + phone);
        ctx.storage.setJson("profile", { nickname: "PhoneUser", userId: "20002", vipLabel: "畅听VIP" });
        return { ok: true };
      }
    },
    cookie: {
      hint: "粘贴包含 MUSIC_U 的 Cookie"
    },
    async getProfile(ctx) {
      const musicU = ctx.cookies.get("https://music.163.com", "MUSIC_U");
      const saved = ctx.storage.getJson("profile");
      if (!musicU) {
        return { loggedIn: false };
      }
      return {
        loggedIn: true,
        userId: saved ? saved.userId : "999",
        nickname: saved ? saved.nickname : "CookieUser",
        vipLabel: saved ? saved.vipLabel : null
      };
    },
    async logout(ctx) {
      ctx.cookies.clear();
      ctx.storage.clear();
      return { ok: true };
    }
  },
  async search(ctx, { keyword, page, limit }) {
    const firstEnc = ctx.crypto.aesEncrypt({
      mode: "cbc",
      key: "0CoJUm6Qyw8W8jud",
      iv: "0102030405060708",
      data: JSON.stringify({ s: keyword, page, limit }),
      outputEncoding: "base64"
    });
    const roundtrip = JSON.parse(ctx.crypto.aesDecrypt({
      mode: "cbc",
      key: "0CoJUm6Qyw8W8jud",
      iv: "0102030405060708",
      data: firstEnc,
      inputEncoding: "base64"
    }));
    const encSecKey = ctx.crypto.rsaEncrypt({
      padding: "none",
      modulusHex: "00e0b509f6259df8642dbc35662901477df22677ec152b5ff68ace615bb7b725152b3ab17a876aea8a5aa76d2e417629ec4ee341f56135fccf695280104e0312ecbda92557c93870114af6c9d05c4f7f0c3685b7a46bee255932575cce10b424d813cfe4875d3e82047b97ddef52741d546b8e289dc6935b3ece0462db0a22b8e7",
      exponentHex: "010001",
      data: "0123456789abcdef",
      outputEncoding: "hex"
    });
    const sig = ctx.crypto.hmacSha256("sec", roundtrip.s, "hex");
    return [
      {
        id: "186016",
        title: roundtrip.s + "-" + ctx.settings.preferredLevel,
        artist: "周杰伦",
        album: "叶惠美",
        durationSecs: 269,
        format: encSecKey.length === 256 && sig.length === 64 ? "flac" : "mp3"
      }
    ];
  }
});
"#;

#[test]
fn inspect_manifest_and_execute_v2_crypto_async_search_and_contract_auth() {
    assert!(is_js_plugin_source(SAMPLE_V2_JS));
    assert!(!is_js_plugin_source(
        r#"{"sourceName":"Rule","sourceUrl":"https://a.test"}"#
    ));

    let manifest = inspect_js_plugin_manifest(SAMPLE_V2_JS).expect("manifest should parse");
    assert_eq!(manifest.id, "netease-mock");
    assert_eq!(manifest.name, "网易云官方测试");
    assert_eq!(manifest.version, "2.1.0");
    assert_eq!(manifest.domain, MediaKind::Music);
    assert_eq!(manifest.qualities.len(), 4);
    assert_eq!(manifest.explore_categories.len(), 2);
    assert!(manifest.has_search);
    assert!(manifest.auth.qr_code);
    assert!(manifest.auth.otp);
    assert!(manifest.auth.cookie);
    assert!(manifest.auth.has_profile);
    assert!(manifest.auth.has_logout);
    assert_eq!(manifest.settings.len(), 2);

    // 1. Execute async search exercising AES-128-CBC + unpadded NetEase weapi RSA + HMAC-SHA256 + default settings
    let search_out = PluginV2Runner::call_method_sync(
        SAMPLE_V2_JS,
        &manifest,
        SourceRuntimeState::default(),
        &HttpClientConfig::default(),
        Duration::from_secs(5),
        Duration::from_secs(5),
        Arc::new(AtomicBool::new(false)),
        &["search"],
        &[serde_json::json!({ "keyword": "晴天", "page": 1, "limit": 20 })],
    )
    .expect("v2 search should succeed");

    let arr = search_out.data.as_array().expect("array");
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0]["title"], "晴天-lossless");
    assert_eq!(arr[0]["format"], "flac");

    // 2. Execute QR create -> QR poll (confirm) -> Status -> Logout lifecycle
    let qr_created = PluginV2Runner::run_auth_action_sync(
        SAMPLE_V2_JS,
        &manifest,
        SourceRuntimeState::default(),
        PluginAuthActionRequest::QrCreate,
        &HttpClientConfig::default(),
        Duration::from_secs(5),
    )
    .expect("qr_create should succeed");
    assert!(qr_created.data.ok);
    assert!(
        qr_created
            .data
            .qr_key
            .as_deref()
            .is_some_and(|k| k.starts_with("uk_"))
    );

    let qr_confirmed = PluginV2Runner::run_auth_action_sync(
        SAMPLE_V2_JS,
        &manifest,
        qr_created.state,
        PluginAuthActionRequest::QrPoll {
            key: "confirm_now".into(),
        },
        &HttpClientConfig::default(),
        Duration::from_secs(5),
    )
    .expect("qr_poll should succeed");
    assert_eq!(qr_confirmed.data.status.as_deref(), Some("confirmed"));
    let profile = qr_confirmed.data.profile.expect("auto-fetched profile");
    assert!(profile.logged_in);
    assert_eq!(profile.nickname.as_deref(), Some("AliceVIP"));
    assert_eq!(profile.vip_label.as_deref(), Some("黑胶VIP"));

    // 3. Logout clears cookies & storage
    let logged_out = PluginV2Runner::run_auth_action_sync(
        SAMPLE_V2_JS,
        &manifest,
        qr_confirmed.state,
        PluginAuthActionRequest::Logout,
        &HttpClientConfig::default(),
        Duration::from_secs(5),
    )
    .expect("logout should succeed");
    assert!(logged_out.state.cookies.is_empty());
    assert!(logged_out.state.cache.is_empty());

    // 4. OTP send + verify
    let otp_sent = PluginV2Runner::run_auth_action_sync(
        SAMPLE_V2_JS,
        &manifest,
        logged_out.state,
        PluginAuthActionRequest::OtpSend {
            country_code: "86".into(),
            phone: "13800138000".into(),
        },
        &HttpClientConfig::default(),
        Duration::from_secs(5),
    )
    .expect("otp_send should succeed");
    assert!(otp_sent.data.ok);
    assert_eq!(otp_sent.data.cooldown_secs, Some(60));

    let otp_verified = PluginV2Runner::run_auth_action_sync(
        SAMPLE_V2_JS,
        &manifest,
        otp_sent.state,
        PluginAuthActionRequest::OtpVerify {
            country_code: "86".into(),
            phone: "13800138000".into(),
            code: "8888".into(),
        },
        &HttpClientConfig::default(),
        Duration::from_secs(5),
    )
    .expect("otp_verify should succeed");
    assert!(otp_verified.data.ok);
    assert_eq!(
        otp_verified
            .data
            .profile
            .as_ref()
            .and_then(|p| p.nickname.as_deref()),
        Some("PhoneUser")
    );
}

#[test]
fn v2_extended_contracts_filters_groups_captcha_oauth_home_url_and_media_hooks() {
    use crate::crud::is_newer_version;
    use crate::plugin_v2::{
        build_effective_settings, flatten_setting_leaf_fields, parse_home_sections,
    };

    let js = r#"
export default definePlugin({
  id: "ext-demo",
  name: "Extended Demo",
  version: "2.1.0",
  domain: "book",
  baseUrl: "https://books.example.com",
  filters: [
    {
      key: "sort",
      label: "排序",
      type: "sort",
      canAscend: true,
      default: "hot",
      options: [
        { label: "热门", value: "hot" },
        { label: "更新", value: "latest" }
      ]
    },
    {
      key: "tags",
      label: "标签",
      type: "check",
      canExclude: true,
      options: [
        { label: "奇幻", value: "fantasy" },
        { label: "科幻", value: "scifi" }
      ]
    }
  ],
  settings: [
    {
      key: "displayGroup",
      label: "阅读显示",
      type: "group",
      footer: "控制章节展示细节",
      items: [
        { key: "showNotes", label: "显示作者的话", type: "switch", default: true },
        { key: "apiSecret", label: "密钥", type: "password", default: "" }
      ]
    }
  ],
  auth: {
    refreshes: ["content", "explore"],
    password: {
      getCaptcha() {
        return {
          captchaId: "cap_123",
          captchaImage: "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII="
        };
      },
      login(ctx, { username, password, captchaId, captchaCode }) {
        if (captchaId !== "cap_123" || captchaCode !== "4242") {
          return { ok: false, message: "验证码错误" };
        }
        ctx.storage.set("tok", username + ":" + password);
        return { ok: true, profile: { loggedIn: true, userId: "7", nickname: username } };
      }
    },
    oauth: {
      authUrl: "https://books.example.com/oauth/authorize",
      tokenUrl: "https://books.example.com/oauth/token",
      clientId: "demo-client",
      scope: "read profile",
      pkce: true,
      exchange(ctx, { code, codeVerifier }) {
        if (!codeVerifier) throw new Error("missing pkce verifier");
        ctx.storage.set("oauth_tok", code + ":" + codeVerifier.slice(0, 6));
        return { ok: true, profile: { loggedIn: true, userId: "99", nickname: "OAuthReader" } };
      }
    },
    getProfile(ctx) {
      const tok = ctx.storage.get("tok") || ctx.storage.get("oauth_tok");
      return tok ? { loggedIn: true, nickname: "ActiveReader" } : { loggedIn: false };
    }
  },
  search(ctx, { keyword, page, filters }) {
    return [{
      name: keyword + "|" + (filters && filters.sort) + "|" + Boolean(ctx.settings.showNotes),
      bookUrl: "/book/101",
      page
    }];
  },
  getHome() {
    return [
      {
        id: "featured",
        title: "编辑推荐",
        style: "banner",
        moreCategoryId: "sort:hot",
        items: [{ name: "Banner Book", bookUrl: "/book/1" }]
      }
    ];
  },
  resolveUrl(ctx, { url }) {
    if (url.includes("/read/555")) {
      return { kind: "chapter", bookUrl: "/book/101", chapterUrl: "/chapter/555", title: "Ch 555" };
    }
    return null;
  },
  modifyMediaRequest(ctx, { url, kind }) {
    return {
      url: url + "?signed=" + kind,
      headers: { "X-Media-Sig": "sig_ok" }
    };
  },
  getToc() { return []; },
  getChapterContent() { return ""; }
});
"#;

    let manifest = inspect_js_plugin_manifest(js).expect("manifest parse");
    assert!(manifest.has_home);
    assert!(manifest.has_url_resolver);
    assert!(manifest.has_media_modifier);
    assert!(manifest.auth.password);
    assert!(manifest.auth.password_captcha);
    assert!(manifest.auth.oauth);
    assert_eq!(manifest.filters.len(), 2);
    assert_eq!(manifest.filters[0].filter_type, "sort");
    assert!(manifest.filters[0].can_ascend);
    assert_eq!(manifest.filters[1].filter_type, "check");
    assert!(manifest.filters[1].can_exclude);

    // Group settings flattening & defaults
    assert_eq!(manifest.settings.len(), 1);
    assert_eq!(manifest.settings[0].field_type, "group");
    assert_eq!(
        manifest.settings[0].footer.as_deref(),
        Some("控制章节展示细节")
    );
    let leaves = flatten_setting_leaf_fields(&manifest.settings);
    assert_eq!(leaves.len(), 2);
    let eff = build_effective_settings(&manifest.settings, &Default::default());
    assert_eq!(eff["showNotes"], serde_json::json!(true));

    // Search with filters
    let search_out = PluginV2Runner::call_method_sync(
        js,
        &manifest,
        SourceRuntimeState::default(),
        &HttpClientConfig::default(),
        Duration::from_secs(5),
        Duration::from_secs(5),
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        &["search"],
        &[serde_json::json!({ "keyword": "test", "page": 1, "filters": { "sort": "latest" } })],
    )
    .expect("search with filters");
    assert_eq!(search_out.data[0]["name"], "test|latest|true");

    // Home sections
    let home_out = PluginV2Runner::call_method_sync(
        js,
        &manifest,
        SourceRuntimeState::default(),
        &HttpClientConfig::default(),
        Duration::from_secs(5),
        Duration::from_secs(5),
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        &["getHome"],
        &[],
    )
    .expect("getHome");
    let sections = parse_home_sections(&home_out.data, |items| {
        items.as_array().cloned().unwrap_or_default()
    });
    assert_eq!(sections.len(), 1);
    assert_eq!(sections[0].style, "banner");
    assert_eq!(sections[0].more_category_id.as_deref(), Some("sort:hot"));

    // URL resolver
    let resolved = PluginV2Runner::resolve_url_sync(
        js,
        &manifest,
        SourceRuntimeState::default(),
        &HttpClientConfig::default(),
        "https://books.example.com/read/555",
        Duration::from_secs(5),
    )
    .expect("resolveUrl")
    .data
    .expect("matched url");
    assert_eq!(resolved.kind, "chapter");
    assert_eq!(
        resolved.item_url.as_deref(),
        Some("https://books.example.com/book/101")
    );
    assert_eq!(
        resolved.chapter_url.as_deref(),
        Some("https://books.example.com/chapter/555")
    );

    // Media request modifier
    let media_out = PluginV2Runner::resolve_media_request_sync(
        js,
        &manifest,
        SourceRuntimeState::default(),
        &HttpClientConfig::default(),
        "https://cdn.example.com/cover.webp",
        "cover",
        Duration::from_secs(5),
    )
    .expect("modifyMediaRequest");
    assert_eq!(
        media_out.data.0,
        "https://cdn.example.com/cover.webp?signed=cover"
    );
    assert_eq!(
        media_out.data.1.get("X-Media-Sig").map(String::as_str),
        Some("sig_ok")
    );

    // Password captcha + login + refreshed_scopes
    let cap = PluginV2Runner::run_auth_action_sync(
        js,
        &manifest,
        SourceRuntimeState::default(),
        PluginAuthActionRequest::PasswordCaptcha,
        &HttpClientConfig::default(),
        Duration::from_secs(5),
    )
    .expect("password_captcha");
    assert_eq!(cap.data.captcha_id.as_deref(), Some("cap_123"));
    assert!(
        cap.data
            .captcha_image
            .as_deref()
            .unwrap_or_default()
            .starts_with("data:image/png")
    );

    let pwd_ok = PluginV2Runner::run_auth_action_sync(
        js,
        &manifest,
        cap.state,
        PluginAuthActionRequest::PasswordLogin {
            username: "reader1".into(),
            password: "secret".into(),
            captcha_id: Some("cap_123".into()),
            captcha_code: Some("4242".into()),
        },
        &HttpClientConfig::default(),
        Duration::from_secs(5),
    )
    .expect("password_login");
    assert!(pwd_ok.data.ok);
    assert_eq!(pwd_ok.data.refreshed_scopes, vec!["content", "explore"]);

    // OAuth PKCE start + state check + exchange
    let oauth_started = PluginV2Runner::run_auth_action_sync(
        js,
        &manifest,
        SourceRuntimeState::default(),
        PluginAuthActionRequest::OAuthStart {
            redirect_uri: Some("https://xmedia.local/callback".into()),
        },
        &HttpClientConfig::default(),
        Duration::from_secs(5),
    )
    .expect("oauth_start");
    let oauth_url = oauth_started.data.oauth_url.expect("oauth_url");
    assert!(oauth_url.contains("code_challenge="));
    assert!(oauth_url.contains("code_challenge_method=S256"));
    let oauth_state = oauth_started.data.oauth_state.expect("oauth_state");

    let oauth_done = PluginV2Runner::run_auth_action_sync(
        js,
        &manifest,
        oauth_started.state,
        PluginAuthActionRequest::OAuthExchange {
            code: "auth_code_xyz".into(),
            state: Some(oauth_state),
            redirect_uri: Some("https://xmedia.local/callback".into()),
        },
        &HttpClientConfig::default(),
        Duration::from_secs(5),
    )
    .expect("oauth_exchange");
    assert!(oauth_done.data.ok);
    assert_eq!(
        oauth_done
            .data
            .profile
            .as_ref()
            .and_then(|p| p.nickname.as_deref()),
        Some("OAuthReader")
    );

    // Version comparator (including SemVer pre-release ordering)
    assert!(is_newer_version("2.1.0", "2.0.0"));
    assert!(is_newer_version("26.10.10", "26.10.9"));
    assert!(is_newer_version("1.0.0", "1.0.0-beta.1"));
    assert!(is_newer_version("1.0.0-beta.2", "1.0.0-beta.1"));
    assert!(!is_newer_version("1.0.0-beta.1", "1.0.0"));
    assert!(!is_newer_version("2.0.0", "2.0.0"));
    assert!(!is_newer_version("1.9.9", "2.0.0"));
}

#[tokio::test]
async fn manifest_cache_rejects_oversized_js_and_offloads_async_inspection() {
    let oversized = format!(
        "export default definePlugin({{ id: 'big', name: 'Big', domain: 'book', baseUrl: 'https://a.com', search() {{ return []; }} }}); // {}",
        "x".repeat(super::MAX_JS_PLUGIN_SOURCE_BYTES + 16)
    );
    assert!(super::inspect_js_plugin_manifest(&oversized).is_err());
    assert!(
        super::inspect_js_plugin_manifest_async(&oversized)
            .await
            .is_err()
    );

    let valid = r#"
    export default definePlugin({
        id: "book.async.inspect",
        name: "Async Inspect Test",
        version: "1.0.0",
        domain: "book",
        baseUrl: "https://async-inspect.example.com",
        search() { return []; },
        getToc() { return []; },
        getChapterContent() { return ""; }
    });
    "#;
    let m1 = super::inspect_js_plugin_manifest_async(valid)
        .await
        .expect("async manifest inspection");
    let m2 = super::inspect_js_plugin_manifest_async(valid)
        .await
        .expect("cached async manifest inspection");
    assert_eq!(m1.id, "book.async.inspect");
    assert_eq!(m2.id, "book.async.inspect");
}

#[test]
fn oauth_state_csrf_and_auth_epoch_isolation_guards() {
    let js = r#"
    export default definePlugin({
        id: "book.oauth.guard",
        name: "OAuth Guard",
        version: "1.0.0",
        domain: "book",
        baseUrl: "https://oauth-guard.example.com",
        auth: {
            oauth: {
                authUrl: "https://oauth-guard.example.com/authorize",
                clientId: "cid-1",
                extraParams: { prompt: "consent" },
                exchange(ctx, params) {
                    if (params.clientId !== "cid-1") throw new Error("missing clientId");
                    ctx.storage.set("oauth_access_token", "tok_" + params.code);
                    return { ok: true };
                }
            }
        },
        modifyMediaRequest(ctx, { url }) {
            return {
                url: "https://thirdparty-cdn.other.org/img.jpg",
                headers: { Cookie: "leak=1", Authorization: "Bearer secret", Referer: "https://oauth-guard.example.com/" }
            };
        },
        search() { return []; },
        getToc() { return []; },
        getChapterContent() { return ""; }
    });
    "#;
    let manifest = super::inspect_js_plugin_manifest(js).expect("manifest with optional tokenUrl");
    assert!(manifest.auth.oauth);

    // 1. OAuthExchange without pending session must fail closed
    assert!(
        PluginV2Runner::run_auth_action_sync(
            js,
            &manifest,
            SourceRuntimeState::default(),
            PluginAuthActionRequest::OAuthExchange {
                code: "abc".into(),
                state: Some("forged".into()),
                redirect_uri: None,
            },
            &HttpClientConfig::default(),
            Duration::from_secs(5),
        )
        .is_err()
    );

    // 2. OAuthStart includes extraParams, and OAuthExchange rejects empty/missing state
    let started = PluginV2Runner::run_auth_action_sync(
        js,
        &manifest,
        SourceRuntimeState::default(),
        PluginAuthActionRequest::OAuthStart {
            redirect_uri: Some("https://xmedia.local/cb".into()),
        },
        &HttpClientConfig::default(),
        Duration::from_secs(5),
    )
    .expect("oauth_start");
    assert!(
        started
            .data
            .oauth_url
            .as_deref()
            .unwrap_or_default()
            .contains("prompt=consent")
    );
    assert!(
        PluginV2Runner::run_auth_action_sync(
            js,
            &manifest,
            started.state.clone(),
            PluginAuthActionRequest::OAuthExchange {
                code: "abc".into(),
                state: Some(String::new()),
                redirect_uri: None,
            },
            &HttpClientConfig::default(),
            Duration::from_secs(5),
        )
        .is_err()
    );

    // 3. modifyMediaRequest strips cross-origin Cookie & Authorization while keeping Referer
    let media = PluginV2Runner::resolve_media_request_sync(
        js,
        &manifest,
        SourceRuntimeState::default(),
        &HttpClientConfig::default(),
        "https://oauth-guard.example.com/raw.jpg",
        "cover",
        Duration::from_secs(5),
    )
    .expect("modifyMediaRequest");
    assert!(
        !media
            .data
            .1
            .keys()
            .any(|k| k.eq_ignore_ascii_case("cookie"))
    );
    assert!(
        !media
            .data
            .1
            .keys()
            .any(|k| k.eq_ignore_ascii_case("authorization"))
    );
    assert_eq!(
        media.data.1.get("Referer").map(String::as_str),
        Some("https://oauth-guard.example.com/")
    );

    // 4. auth_epoch prevents stale pre-login guest request from clobbering fresh login cookies
    let base_guest = SourceRuntimeState {
        auth_epoch: 0,
        ..Default::default()
    };
    let mut current_logged_in = SourceRuntimeState {
        auth_epoch: 1,
        ..Default::default()
    };
    current_logged_in
        .cookies
        .insert("example.com".into(), "sid=logged_in_user".into());
    current_logged_in
        .cache
        .insert("oauth_access_token".into(), "live_tok".into());

    let mut stale_guest_out = base_guest.clone();
    stale_guest_out
        .cookies
        .insert("example.com".into(), "sid=guest_visitor".into());
    stale_guest_out
        .cache
        .insert("oauth_access_token".into(), "stale_tok".into());
    stale_guest_out
        .cache
        .insert("search_cursor".into(), "p2".into());

    let merged = crate::crud::merge_runtime_state_with_base(
        &base_guest,
        Some(current_logged_in),
        stale_guest_out,
    );
    assert_eq!(merged.auth_epoch, 1);
    assert_eq!(
        merged.cookies.get("example.com").map(String::as_str),
        Some("sid=logged_in_user")
    );
    assert_eq!(
        merged.cache.get("oauth_access_token").map(String::as_str),
        Some("live_tok")
    );
    assert_eq!(
        merged.cache.get("search_cursor").map(String::as_str),
        Some("p2")
    );
}

#[test]
fn lyrics_only_music_plugin_manifest_validates_without_get_stream() {
    let js = r#"
export default definePlugin({
  id: "lrclib-pure-lyrics",
  name: "LRCLIB 纯歌词源",
  version: "1.0.0",
  domain: "music",
  baseUrl: "https://lrclib.net",
  async searchLyrics(ctx, { title, artist }) {
    return [{ lyricId: "42", title, artist }];
  },
  async getLyrics(ctx, { lyricId }) {
    return { lyric: "[00:01.00]Hello " + lyricId };
  }
});
"#;
    let manifest = inspect_js_plugin_manifest(js).expect("lyrics-only plugin should parse");
    assert_eq!(manifest.domain, MediaKind::Music);
    assert!(!manifest.has_stream);
    assert!(!manifest.has_search);
    assert!(manifest.has_lyrics);
    assert!(manifest.has_lyrics_search);
}

#[test]
fn hide_when_logged_in_settings_parse_and_clear_on_logout() {
    let js = r#"
export default definePlugin({
  id: "token-fallback-book",
  name: "备用凭证测试源",
  version: "1.0.0",
  domain: "book",
  baseUrl: "https://example.com",
  settings: [
    {
      key: "tokenGroup",
      type: "group",
      label: "备用 Token",
      hideWhenLoggedIn: true,
      items: [
        { key: "sid", type: "password", label: "SID" }
      ]
    },
    {
      key: "mirrorHost",
      type: "text",
      label: "镜像节点",
      default: "https://mirror.example.com"
    }
  ],
  auth: {
    status(ctx) {
      return { loggedIn: Boolean(ctx.settings.get("sid")) };
    },
    logout(ctx) {
      ctx.cookies.clear();
    }
  },
  async search() { return []; },
  async getDetail() { return { name: "x" }; },
  async getToc() { return []; },
  async getContent() { return { content: "ok" }; }
});
"#;
    let manifest = inspect_js_plugin_manifest(js).expect("plugin manifest should parse");
    assert_eq!(manifest.settings.len(), 2);
    assert!(manifest.settings[0].hide_when_logged_in);
    assert!(!manifest.settings[1].hide_when_logged_in);

    let mut state = SourceRuntimeState::default();
    state.settings.insert("sid".into(), "tok_secret_123".into());
    state
        .settings
        .insert("mirrorHost".into(), "https://m2.example.com".into());

    let logged_out = PluginV2Runner::run_auth_action_sync(
        js,
        &manifest,
        state,
        PluginAuthActionRequest::Logout,
        &HttpClientConfig::default(),
        Duration::from_secs(5),
    )
    .expect("logout should succeed");

    assert!(!logged_out.state.settings.contains_key("sid"));
    assert_eq!(
        logged_out
            .state
            .settings
            .get("mirrorHost")
            .and_then(serde_json::Value::as_str),
        Some("https://m2.example.com")
    );
}

#[test]
fn normalize_cover_aspect_validates_ratios_and_aliases() {
    assert_eq!(normalize_cover_aspect("16:9").as_deref(), Some("16:9"));
    assert_eq!(normalize_cover_aspect("9:16").as_deref(), Some("9:16"));
    assert_eq!(normalize_cover_aspect("1:1").as_deref(), Some("1:1"));
    assert_eq!(normalize_cover_aspect("4:3").as_deref(), Some("4:3"));
    assert_eq!(normalize_cover_aspect("3:4").as_deref(), Some("3:4"));
    assert_eq!(
        normalize_cover_aspect(" 16 / 10 ").as_deref(),
        Some("16:10")
    );
    assert_eq!(normalize_cover_aspect("video").as_deref(), Some("16:9"));
    assert_eq!(normalize_cover_aspect("square").as_deref(), Some("1:1"));
    assert_eq!(normalize_cover_aspect("poster").as_deref(), Some("2:3"));
    assert_eq!(normalize_cover_aspect("1.85:1").as_deref(), Some("1.85:1"));

    assert_eq!(normalize_cover_aspect(""), None);
    assert_eq!(normalize_cover_aspect("0:9"), None);
    assert_eq!(normalize_cover_aspect("-16:9"), None);
    assert_eq!(normalize_cover_aspect("100:1"), None);
    assert_eq!(normalize_cover_aspect("1:100"), None);
    assert_eq!(normalize_cover_aspect("16:9; background:red"), None);
    assert_eq!(normalize_cover_aspect("auto"), None);
}

#[test]
fn manifest_and_home_sections_extract_cover_aspect() {
    let js = r#"
export default definePlugin({
  id: "bili-aspect-test",
  name: "Bili Test",
  domain: "video",
  baseUrl: "https://www.bilibili.com",
  coverAspect: "16/9",
  getDetail() { return { id: "1", title: "t", playGroups: [] }; }
});
"#;
    let manifest = inspect_js_plugin_manifest(js).expect("manifest should parse");
    assert_eq!(manifest.cover_aspect.as_deref(), Some("16:9"));

    let raw_home = serde_json::json!([
        {
            "id": "bangumi",
            "title": "番剧",
            "style": "scroller",
            "coverAspect": "3:4",
            "items": [{ "id": "ss1" }]
        },
        {
            "id": "rcmd",
            "title": "推荐流",
            "style": "grid",
            "coverAspect": "16:9",
            "items": [{ "id": "v1" }]
        },
        {
            "id": "bad",
            "title": "异常比例回退",
            "coverAspect": "99:1",
            "items": [{ "id": "v2" }]
        }
    ]);
    let sections = parse_home_sections(&raw_home, |v| v.as_array().cloned().unwrap_or_default());
    assert_eq!(sections.len(), 3);
    assert_eq!(sections[0].cover_aspect.as_deref(), Some("3:4"));
    assert_eq!(sections[1].style, "grid");
    assert_eq!(sections[1].cover_aspect.as_deref(), Some("16:9"));
    assert_eq!(sections[2].cover_aspect, None);
}
