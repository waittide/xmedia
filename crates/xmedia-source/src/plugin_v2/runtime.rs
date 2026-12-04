use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as BASE64_URL_NO_PAD;
use sha2::{Digest, Sha256};
use xmedia_core::domain::library::MediaKind;

use super::schema::{
    PluginAuthActionRequest, PluginAuthCapsDto, PluginExploreCategoryDto, PluginFilterFieldDto,
    PluginProfileDto, PluginResolvedUrlPayload, PluginSettingFieldDto, PluginSettingOptionDto,
    PluginV2Manifest, collect_login_hidden_setting_keys, flatten_setting_leaf_fields,
};
use crate::http::{
    HttpClientConfig, LegadoHttpClient, is_forbidden_custom_header, resolve_relative_url,
};
use crate::js_runtime::{JsExecutionContext, JsSandboxConfig, now_mono_ms};
use crate::model::{
    ExecutionDiagnostics, SourceCallError, SourceCallOutput, SourceMetadata, SourceRuntimeState,
};

const OAUTH_PENDING_CACHE_KEY: &str = "__x_oauth_pending";

/// Raw outcome produced by [`PluginV2Runner::run_auth_action_sync`] before wrapping `SourceSummaryDto`.
#[derive(Debug, Clone, Default)]
pub struct PluginV2AuthExecResult {
    pub ok: bool,
    pub status: Option<String>,
    pub message: Option<String>,
    pub qr_key: Option<String>,
    pub qr_url: Option<String>,
    pub qr_image: Option<String>,
    pub captcha_id: Option<String>,
    pub captcha_image: Option<String>,
    pub oauth_url: Option<String>,
    pub oauth_state: Option<String>,
    pub cooldown_secs: Option<u32>,
    pub profile: Option<PluginProfileDto>,
    pub refreshed_scopes: Vec<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct PendingOAuthSession {
    state: String,
    code_verifier: String,
    redirect_uri: Option<String>,
}

fn default_refresh_scopes(manifest: &PluginV2Manifest) -> Vec<String> {
    if !manifest.auth.refreshes.is_empty() {
        manifest.auth.refreshes.clone()
    } else {
        vec!["content".into(), "explore".into(), "toc".into()]
    }
}

fn generate_pkce_pair() -> Result<(String, String, String), String> {
    let mut state_bytes = [0u8; 16];
    getrandom::fill(&mut state_bytes).map_err(|e| format!("生成 OAuth state 失败: {e}"))?;
    let state = hex::encode(state_bytes);

    let mut verifier_bytes = [0u8; 32];
    getrandom::fill(&mut verifier_bytes).map_err(|e| format!("生成 PKCE verifier 失败: {e}"))?;
    let verifier = BASE64_URL_NO_PAD.encode(verifier_bytes);
    let challenge = BASE64_URL_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    Ok((state, verifier, challenge))
}

/// Strips leading UTF-8 BOM, whitespace, `//` line comments, and `/* */` block comments.
fn strip_leading_ws_and_comments(raw: &str) -> &str {
    let mut s = raw.trim_start_matches('\u{feff}').trim_start();
    loop {
        if let Some(rest) = s.strip_prefix("//") {
            match rest.find('\n') {
                Some(nl) => s = rest[nl + 1..].trim_start(),
                None => return "",
            }
        } else if let Some(rest) = s.strip_prefix("/*") {
            match rest.find("*/") {
                Some(end) => s = rest[end + 2..].trim_start(),
                None => return "",
            }
        } else {
            return s;
        }
    }
}

/// Returns `true` when `raw` looks like a JavaScript / ES Module plugin rather than JSON rules.
pub fn is_js_plugin_source(raw: &str) -> bool {
    let stripped = strip_leading_ws_and_comments(raw);
    if stripped.is_empty() || stripped.starts_with('{') || stripped.starts_with('[') {
        return false;
    }
    stripped.contains("definePlugin")
        || stripped.starts_with("export ")
        || stripped.contains("\nexport ")
        || stripped.contains("module.exports")
}

/// Merges schema `default_value` entries (including leaf fields inside `group` items)
/// with persisted user `runtime_state.settings`.
pub fn build_effective_settings(
    schema: &[PluginSettingFieldDto],
    persisted: &HashMap<String, serde_json::Value>,
) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    for field in flatten_setting_leaf_fields(schema) {
        let val = persisted
            .get(&field.key)
            .cloned()
            .unwrap_or_else(|| field.default_value.clone());
        map.insert(field.key.clone(), val);
    }
    for (k, v) in persisted {
        map.entry(k.clone()).or_insert_with(|| v.clone());
    }
    serde_json::Value::Object(map)
}

fn slugify_id(name: &str) -> String {
    let slug: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = slug.trim_matches('-');
    if trimmed.is_empty() {
        "custom-plugin".to_string()
    } else {
        trimmed.to_string()
    }
}

fn normalize_setting_fields(fields: &mut Vec<PluginSettingFieldDto>) {
    for field in fields.iter_mut() {
        if field.field_type == "group" {
            normalize_setting_fields(&mut field.items);
            continue;
        }
        if !matches!(
            field.field_type.as_str(),
            "select" | "switch" | "text" | "password"
        ) {
            field.field_type = "text".to_string();
        }
        if field.field_type == "select" && field.options.is_empty() {
            field.options.push(PluginSettingOptionDto {
                label: field.label.clone(),
                value: field.default_value.as_str().unwrap_or_default().to_string(),
            });
        }
    }
    fields.retain(|f| {
        if f.field_type == "group" {
            !f.items.is_empty()
        } else {
            !f.key.trim().is_empty()
        }
    });
}

fn normalize_filter_fields(filters: &mut Vec<PluginFilterFieldDto>) {
    filters.retain_mut(|f| {
        if f.key.trim().is_empty() || f.label.trim().is_empty() {
            return false;
        }
        if !matches!(f.filter_type.as_str(), "select" | "sort" | "check") {
            f.filter_type = "select".to_string();
        }
        !(matches!(f.filter_type.as_str(), "select" | "sort") && f.options.is_empty())
    });
}

pub const MAX_JS_PLUGIN_SOURCE_BYTES: usize = 2 * 1024 * 1024;
const MAX_MANIFEST_CACHE_ENTRIES: usize = 512;
const MAX_CONCURRENT_MANIFEST_INSPECTIONS: usize = 8;

static MANIFEST_CACHE: std::sync::LazyLock<Mutex<HashMap<[u8; 32], PluginV2Manifest>>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

static MANIFEST_INSPECT_SEMAPHORE: std::sync::LazyLock<tokio::sync::Semaphore> =
    std::sync::LazyLock::new(|| tokio::sync::Semaphore::new(MAX_CONCURRENT_MANIFEST_INSPECTIONS));

fn manifest_digest(trimmed_js: &str) -> [u8; 32] {
    Sha256::digest(trimmed_js.as_bytes()).into()
}

fn validate_plugin_source_size(trimmed_js: &str) -> Result<(), String> {
    if trimmed_js.len() > MAX_JS_PLUGIN_SOURCE_BYTES {
        return Err(format!(
            "插件脚本体积超过上限 ({} > {MAX_JS_PLUGIN_SOURCE_BYTES} bytes)",
            trimmed_js.len()
        ));
    }
    Ok(())
}

/// Evaluates a Plugin v2 JS file inside an isolated, zero-network QuickJS sandbox (3s timeout)
/// to extract and validate its [`PluginV2Manifest`].
pub fn inspect_js_plugin_manifest(js_code: &str) -> Result<PluginV2Manifest, String> {
    let trimmed = js_code.trim();
    validate_plugin_source_size(trimmed)?;
    let digest = manifest_digest(trimmed);
    {
        let guard = MANIFEST_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cached) = guard.get(&digest) {
            return Ok(cached.clone());
        }
    }
    let manifest = inspect_js_plugin_manifest_uncached(trimmed)?;
    let mut guard = MANIFEST_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if guard.len() >= MAX_MANIFEST_CACHE_ENTRIES {
        guard.clear();
    }
    guard.insert(digest, manifest.clone());
    Ok(manifest)
}

/// Async counterpart of [`inspect_js_plugin_manifest`]: returns cached manifests synchronously,
/// and offloads uncached QuickJS evaluations onto a bounded blocking worker pool.
pub async fn inspect_js_plugin_manifest_async(js_code: &str) -> Result<PluginV2Manifest, String> {
    let trimmed = js_code.trim();
    validate_plugin_source_size(trimmed)?;
    let digest = manifest_digest(trimmed);
    {
        let guard = MANIFEST_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cached) = guard.get(&digest) {
            return Ok(cached.clone());
        }
    }
    let _permit = MANIFEST_INSPECT_SEMAPHORE
        .acquire()
        .await
        .map_err(|_| "插件解析并发信号量已关闭".to_string())?;
    let owned = trimmed.to_string();
    tokio::task::spawn_blocking(move || inspect_js_plugin_manifest(&owned))
        .await
        .map_err(|e| format!("插件清单解析线程异常: {e}"))?
}

fn inspect_js_plugin_manifest_uncached(js_code: &str) -> Result<PluginV2Manifest, String> {
    let cookies = Arc::new(Mutex::new(HashMap::new()));
    let http = LegadoHttpClient::new_offline(cookies);
    let state = Arc::new(Mutex::new(SourceRuntimeState::default()));
    let diag = Arc::new(Mutex::new(ExecutionDiagnostics::default()));
    let mut cfg = JsSandboxConfig::with_timeout(Duration::from_secs(3));
    cfg.max_http_requests = 0;

    let mut js = JsExecutionContext::new(&SourceMetadata::default(), http, state, diag, cfg)?;
    js.load_v2_plugin(js_code, &serde_json::json!({}))?;

    let raw = js.eval_v2_json(
        r#"
        (function() {
            var p = globalThis.__x_v2_plugin || {};
            var a = p.auth || null;
            var hasPwdFn = Boolean(a && (typeof a.password === 'function' || (a.password && typeof a.password.login === 'function')));
            var hasPwdCaptcha = Boolean(a && a.password && typeof a.password === 'object' && typeof a.password.getCaptcha === 'function');
            var hasOauth = Boolean(a && a.oauth && typeof a.oauth === 'object' && (
                (typeof a.oauth.authUrl === 'string' && a.oauth.authUrl.trim() && typeof a.oauth.tokenUrl === 'string' && a.oauth.tokenUrl.trim()) ||
                (typeof a.oauth.authUrl === 'string' && a.oauth.authUrl.trim() && typeof a.oauth.clientId === 'string' && a.oauth.clientId.trim() && typeof a.oauth.exchange === 'function') ||
                (typeof a.oauth.buildAuthUrl === 'function' && typeof a.oauth.exchange === 'function') ||
                (typeof a.oauth.authorize === 'function' && typeof a.oauth.exchange === 'function')
            ));
            var authRefreshes = (a && Array.isArray(a.refreshes))
                ? a.refreshes.map(function(x) { return String(x || '').trim(); }).filter(Boolean)
                : [];
            var authCaps = {
                qr_code: Boolean(a && a.qrCode && typeof a.qrCode.create === 'function' && typeof a.qrCode.poll === 'function'),
                otp: Boolean(a && a.otp && typeof a.otp.send === 'function' && typeof a.otp.verify === 'function'),
                password: hasPwdFn,
                password_captcha: hasPwdFn && hasPwdCaptcha,
                oauth: hasOauth,
                cookie: Boolean(a && a.cookie),
                has_profile: Boolean(a && typeof a.getProfile === 'function'),
                has_logout: Boolean(a && typeof a.logout === 'function'),
                description: (a && typeof a.description === 'string' && a.description.trim()) ? a.description.trim() : null,
                cookie_hint: (a && a.cookie && typeof a.cookie.hint === 'string') ? a.cookie.hint : ((a && typeof a.cookieHint === 'string') ? a.cookieHint : null),
                refreshes: authRefreshes
            };
            function mapOptions(rawOpts) {
                return Array.isArray(rawOpts) ? rawOpts.map(function(o) {
                    if (o && typeof o === 'object') {
                        return { label: String(o.label != null ? o.label : o.value), value: String(o.value != null ? o.value : '') };
                    }
                    return { label: String(o != null ? o : ''), value: String(o != null ? o : '') };
                }) : [];
            }
            function mapSetting(s, idx) {
                if (!s || typeof s !== 'object') return null;
                var stype = String(s.type || 'text').trim().toLowerCase();
                if (stype === 'group') {
                    var childRaw = Array.isArray(s.items) ? s.items : [];
                    var childItems = childRaw.map(mapSetting).filter(Boolean);
                    return {
                        key: String(s.key || ('group_' + idx)).trim(),
                        label: String(s.label || s.title || '').trim(),
                        type: 'group',
                        default_value: null,
                        options: [],
                        description: typeof s.description === 'string' ? s.description : null,
                        placeholder: null,
                        footer: typeof s.footer === 'string' ? s.footer : null,
                        hide_when_logged_in: Boolean(s.hideWhenLoggedIn || s.hide_when_logged_in),
                        items: childItems
                    };
                }
                var key = String(s.key || '').trim();
                if (!key) return null;
                return {
                    key: key,
                    label: String(s.label || s.title || key).trim(),
                    type: stype,
                    default_value: s.default !== undefined ? s.default : (s.defaultValue !== undefined ? s.defaultValue : null),
                    options: mapOptions(s.options),
                    description: typeof s.description === 'string' ? s.description : null,
                    placeholder: typeof s.placeholder === 'string' ? s.placeholder : null,
                    footer: null,
                    hide_when_logged_in: Boolean(s.hideWhenLoggedIn || s.hide_when_logged_in),
                    items: []
                };
            }
            var rawSettings = Array.isArray(p.settings) ? p.settings : [];
            var settings = rawSettings.map(mapSetting).filter(Boolean);

            var rawFilters = Array.isArray(p.filters) ? p.filters : [];
            var filters = rawFilters.map(function(f) {
                if (!f || typeof f !== 'object') return null;
                var k = String(f.key || '').trim();
                var lbl = String(f.label || f.title || k).trim();
                if (!k || !lbl) return null;
                return {
                    key: k,
                    label: lbl,
                    type: String(f.type || 'select').trim().toLowerCase(),
                    options: mapOptions(f.options),
                    can_ascend: Boolean(f.canAscend || f.can_ascend),
                    can_exclude: Boolean(f.canExclude || f.can_exclude),
                    default_value: f.default !== undefined ? f.default : (f.defaultValue !== undefined ? f.defaultValue : null)
                };
            }).filter(Boolean);

            var rawCats = Array.isArray(p.exploreCategories) ? p.exploreCategories : [];
            var cats = rawCats.map(function(c) {
                return {
                    title: String(c.title || c.name || '').trim(),
                    id: String(c.id != null ? c.id : (c.url != null ? c.url : '')).trim()
                };
            }).filter(function(c) { return c.title.length > 0 && c.id.length > 0; });
            return {
                id: String(p.id || '').trim(),
                name: String(p.name || p.sourceName || '').trim(),
                version: String(p.version || '1.0.0').trim(),
                domain: String(p.domain || '').trim().toLowerCase(),
                baseUrl: String(p.baseUrl || p.sourceUrl || '').trim(),
                group: String(p.group || p.sourceGroup || '').trim(),
                description: typeof p.description === 'string' ? p.description.trim() : (typeof p.comment === 'string' ? p.comment.trim() : null),
                checkKeyword: typeof p.checkKeyword === 'string' ? p.checkKeyword.trim() : null,
                rateLimit: typeof p.rateLimit === 'string' ? p.rateLimit.trim() : null,
                headers: (p.headers && typeof p.headers === 'object' && !Array.isArray(p.headers)) ? p.headers : {},
                mediaHeaders: (p.mediaHeaders && typeof p.mediaHeaders === 'object' && !Array.isArray(p.mediaHeaders)) ? p.mediaHeaders : {},
                qualities: Array.isArray(p.qualities) ? p.qualities.map(String) : [],
                readingDirection: typeof p.readingDirection === 'string' ? p.readingDirection.trim() : null,
                coverAspect: typeof p.coverAspect === 'string'
                    ? p.coverAspect.trim()
                    : (typeof p.cover_aspect === 'string' ? p.cover_aspect.trim() : null),
                exploreCategories: cats,
                filters: filters,
                hasSearch: typeof p.search === 'function',
                hasCategories: typeof p.getCategories === 'function' || cats.length > 0,
                hasExplore: typeof p.explore === 'function' || typeof p.browse === 'function',
                hasHome: typeof p.getHome === 'function',
                hasUrlResolver: typeof p.resolveUrl === 'function',
                hasMediaModifier: typeof p.modifyMediaRequest === 'function',
                hasDetail: typeof p.getTrackInfo === 'function' || typeof p.getDetail === 'function' || typeof p.getBookInfo === 'function' || typeof p.getComicDetail === 'function',
                hasToc: typeof p.getToc === 'function' || typeof p.getChapters === 'function',
                hasContent: typeof p.getChapterContent === 'function' || typeof p.getContent === 'function' || typeof p.getPages === 'function',
                hasStream: typeof p.getStream === 'function' || typeof p.getPlayInfo === 'function',
                hasLyrics: typeof p.getLyrics === 'function' || typeof p.searchLyrics === 'function',
                hasLyricsSearch: typeof p.searchLyrics === 'function',
                hasCoverResolver: typeof p.getCover === 'function',
                hasComments: typeof p.getComments === 'function',
                hasDanmaku: typeof p.getDanmaku === 'function',
                hasDanmakuSearch: typeof p.searchDanmaku === 'function',
                auth: authCaps,
                settings: settings,
                enabled: p.enabled !== undefined ? Boolean(p.enabled) : true,
                weight: typeof p.weight === 'number' && isFinite(p.weight) ? Math.trunc(p.weight) : 0
            };
        })()
        "#,
    )?;

    let obj = raw
        .as_object()
        .ok_or_else(|| "解析插件元数据对象失败".to_string())?;
    let domain_str = obj
        .get("domain")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let domain = MediaKind::parse(domain_str).map_err(|_| {
        format!(
            "JS 插件缺少有效的 domain 字段（需为 book / comic / music / video，当前为 '{domain_str}'）"
        )
    })?;
    let name = obj
        .get("name")
        .and_then(|v| v.as_str())
        .map(crate::crud::clean_plugin_display_name)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "JS 插件缺少非空 name 字段".to_string())?;
    let base_url = obj
        .get("baseUrl")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "JS 插件缺少非空 baseUrl 字段".to_string())?
        .to_string();
    let parsed_base = url::Url::parse(&base_url)
        .map_err(|e| format!("JS 插件 baseUrl '{base_url}' 无效: {e}"))?;
    if !matches!(parsed_base.scheme(), "http" | "https") {
        return Err(format!("JS 插件 baseUrl 仅支持 http/https: '{base_url}'"));
    }

    let id = obj
        .get("id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| slugify_id(&name));
    let version = obj
        .get("version")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("1.0.0")
        .to_string();
    let group = obj
        .get("group")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .trim()
        .to_string();
    let description = obj
        .get("description")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let check_keyword = obj
        .get("checkKeyword")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let rate_limit = obj
        .get("rateLimit")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    let mut headers = HashMap::new();
    if let Some(hdr_obj) = obj.get("headers").and_then(|v| v.as_object()) {
        for (k, v) in hdr_obj {
            if let Some(s) = v.as_str() {
                headers.insert(k.clone(), s.to_string());
            }
        }
    }

    let mut media_headers = HashMap::new();
    if let Some(hdr_obj) = obj.get("mediaHeaders").and_then(|v| v.as_object()) {
        for (k, v) in hdr_obj {
            if let Some(s) = v.as_str() {
                media_headers.insert(k.clone(), s.to_string());
            }
        }
    }

    let qualities: Vec<String> = obj
        .get("qualities")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();

    let explore_categories: Vec<PluginExploreCategoryDto> = obj
        .get("exploreCategories")
        .cloned()
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();

    let mut filters: Vec<PluginFilterFieldDto> = obj
        .get("filters")
        .cloned()
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();
    normalize_filter_fields(&mut filters);

    let auth: PluginAuthCapsDto = obj
        .get("auth")
        .cloned()
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();

    let mut settings: Vec<PluginSettingFieldDto> = obj
        .get("settings")
        .cloned()
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();
    normalize_setting_fields(&mut settings);

    Ok(PluginV2Manifest {
        id,
        name,
        version,
        domain,
        base_url,
        group,
        description,
        check_keyword,
        rate_limit,
        reading_direction: obj
            .get("readingDirection")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string),
        cover_aspect: obj
            .get("coverAspect")
            .and_then(|v| v.as_str())
            .and_then(super::schema::normalize_cover_aspect),
        headers,
        media_headers,
        qualities,
        explore_categories,
        filters,
        has_search: obj
            .get("hasSearch")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        has_categories: obj
            .get("hasCategories")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        has_explore: obj
            .get("hasExplore")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        has_home: obj
            .get("hasHome")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        has_url_resolver: obj
            .get("hasUrlResolver")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        has_media_modifier: obj
            .get("hasMediaModifier")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        has_detail: obj
            .get("hasDetail")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        has_toc: obj.get("hasToc").and_then(|v| v.as_bool()).unwrap_or(false),
        has_content: obj
            .get("hasContent")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        has_stream: obj
            .get("hasStream")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        has_lyrics: obj
            .get("hasLyrics")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        has_lyrics_search: obj
            .get("hasLyricsSearch")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        has_cover_resolver: obj
            .get("hasCoverResolver")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        has_comments: obj
            .get("hasComments")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        has_danmaku: obj
            .get("hasDanmaku")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        has_danmaku_search: obj
            .get("hasDanmakuSearch")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        auth,
        settings,
        enabled: obj.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true),
        weight: obj.get("weight").and_then(|v| v.as_i64()).unwrap_or(0),
    })
}

fn val_opt_str(obj: &serde_json::Map<String, serde_json::Value>, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(v) = obj.get(*k) {
            match v {
                serde_json::Value::String(s) if !s.trim().is_empty() => {
                    return Some(s.trim().to_string());
                }
                serde_json::Value::Number(n) => return Some(n.to_string()),
                _ => {}
            }
        }
    }
    None
}

/// Stateless executor for Plugin v2 JS modules across all domains (`book`, `comic`, `music`, `video`).
pub struct PluginV2Runner;

impl PluginV2Runner {
    #[allow(clippy::too_many_arguments)]
    pub fn call_method_sync(
        js_code: &str,
        manifest: &PluginV2Manifest,
        initial_state: SourceRuntimeState,
        http_config: &HttpClientConfig,
        js_timeout: Duration,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
        method_path: &[&str],
        args: &[serde_json::Value],
    ) -> Result<SourceCallOutput<serde_json::Value>, SourceCallError> {
        Self::call_any_method_sync(
            js_code,
            manifest,
            initial_state,
            http_config,
            js_timeout,
            op_timeout,
            cancel_flag,
            &[method_path],
            args,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn call_any_method_sync(
        js_code: &str,
        manifest: &PluginV2Manifest,
        initial_state: SourceRuntimeState,
        http_config: &HttpClientConfig,
        js_timeout: Duration,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
        candidate_paths: &[&[&str]],
        args: &[serde_json::Value],
    ) -> Result<SourceCallOutput<serde_json::Value>, SourceCallError> {
        let effective_settings =
            build_effective_settings(&manifest.settings, &initial_state.settings);
        let cookies_arc = Arc::new(Mutex::new(initial_state.cookies.clone()));
        let state_arc = Arc::new(Mutex::new(initial_state));
        let diag_arc = Arc::new(Mutex::new(ExecutionDiagnostics::default()));

        let header_json = if manifest.headers.is_empty() {
            None
        } else {
            serde_json::to_string(&manifest.headers).ok()
        };
        let http = LegadoHttpClient::new(
            http_config.clone(),
            cookies_arc.clone(),
            header_json.as_deref(),
            true,
        )
        .map_err(|e| SourceCallError::new(e, ExecutionDiagnostics::default()))?;

        let meta = SourceMetadata {
            source_name: manifest.name.clone(),
            source_url: manifest.base_url.clone(),
            header: header_json,
            enabled_cookie_jar: true,
        };
        let op_deadline_ms = Arc::new(AtomicU64::new(
            now_mono_ms().saturating_add(op_timeout.as_millis() as u64),
        ));

        let mut js = JsExecutionContext::new_with_control(
            &meta,
            http,
            state_arc.clone(),
            diag_arc.clone(),
            JsSandboxConfig::with_timeout(js_timeout),
            op_deadline_ms,
            cancel_flag,
        )
        .map_err(|e| {
            let d = diag_arc.lock().unwrap_or_else(|e| e.into_inner()).clone();
            SourceCallError::new(e, d)
        })?;

        let exec_res = (|| -> Result<serde_json::Value, String> {
            js.load_v2_plugin(js_code, &effective_settings)?;
            let candidates_json =
                serde_json::to_string(candidate_paths).map_err(|e| e.to_string())?;
            let match_expr = format!(
                "(function() {{ var candidates = {candidates_json}; for (var c = 0; c < candidates.length; c++) {{ var p = candidates[c]; var t = globalThis.__x_v2_plugin; for (var i = 0; i < p.length; i++) {{ if (t == null) break; t = t[p[i]]; }} if (typeof t === 'function') return c; }} return -1; }})()"
            );
            let matched_idx = js.eval_v2_json(&match_expr)?.as_i64().unwrap_or(-1);
            if matched_idx < 0 {
                let names = candidate_paths
                    .iter()
                    .map(|p| p.join("."))
                    .collect::<Vec<_>>()
                    .join(" / ");
                return Err(format!("插件「{}」未实现方法: {names}", manifest.name));
            }
            js.call_v2_method(candidate_paths[matched_idx as usize], args)
        })();

        let mut final_state = state_arc.lock().unwrap_or_else(|e| e.into_inner()).clone();
        final_state.cookies = cookies_arc
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let diagnostics = diag_arc.lock().unwrap_or_else(|e| e.into_inner()).clone();

        match exec_res {
            Ok(data) => Ok(SourceCallOutput {
                data,
                state: final_state,
                diagnostics,
            }),
            Err(err) => Err(SourceCallError::new(err, diagnostics)),
        }
    }

    /// Evaluates optional `modifyMediaRequest(ctx, { url, kind })` hook.
    /// Fast-paths without QuickJS initialization when `manifest.has_media_modifier == false`.
    #[allow(clippy::type_complexity)]
    pub fn resolve_media_request_sync(
        js_code: &str,
        manifest: &PluginV2Manifest,
        initial_state: SourceRuntimeState,
        http_config: &HttpClientConfig,
        target_url: &str,
        kind: &str,
        timeout: Duration,
    ) -> Result<SourceCallOutput<(String, HashMap<String, String>)>, SourceCallError> {
        if !manifest.has_media_modifier {
            let headers =
                manifest.build_media_headers_with_cookies(&initial_state.cookies, target_url);
            return Ok(SourceCallOutput {
                data: (target_url.to_string(), headers),
                state: initial_state,
                diagnostics: ExecutionDiagnostics::default(),
            });
        }

        let out = Self::call_method_sync(
            js_code,
            manifest,
            initial_state,
            http_config,
            timeout,
            timeout,
            Arc::new(AtomicBool::new(false)),
            &["modifyMediaRequest"],
            &[serde_json::json!({
                "url": target_url,
                "kind": kind,
            })],
        )?;

        let mut resolved_url = target_url.to_string();
        if let Some(obj) = out.data.as_object()
            && let Some(u) = val_opt_str(obj, &["url"])
        {
            resolved_url = resolve_relative_url(&u, target_url);
        }

        let mut headers =
            manifest.build_media_headers_with_cookies(&out.state.cookies, &resolved_url);
        if let Some(obj) = out.data.as_object()
            && let Some(hdrs) = obj.get("headers").and_then(|v| v.as_object())
        {
            for (k, v) in hdrs {
                let k_trim = k.trim();
                if k_trim.is_empty()
                    || k_trim.eq_ignore_ascii_case("range")
                    || is_forbidden_custom_header(k_trim)
                {
                    continue;
                }
                if let Some(val_s) = v.as_str() {
                    headers.retain(|existing: &String, _| !existing.eq_ignore_ascii_case(k_trim));
                    headers.insert(k_trim.to_string(), val_s.to_string());
                }
            }
        }
        crate::http::strip_cross_origin_headers(&mut headers, &manifest.base_url, &resolved_url);

        Ok(SourceCallOutput {
            data: (resolved_url, headers),
            state: out.state,
            diagnostics: out.diagnostics,
        })
    }

    /// Evaluates optional `resolveUrl(ctx, { url })` deep-link handler.
    pub fn resolve_url_sync(
        js_code: &str,
        manifest: &PluginV2Manifest,
        initial_state: SourceRuntimeState,
        http_config: &HttpClientConfig,
        target_url: &str,
        timeout: Duration,
    ) -> Result<SourceCallOutput<Option<PluginResolvedUrlPayload>>, SourceCallError> {
        if !manifest.has_url_resolver {
            return Ok(SourceCallOutput {
                data: None,
                state: initial_state,
                diagnostics: ExecutionDiagnostics::default(),
            });
        }

        let out = Self::call_method_sync(
            js_code,
            manifest,
            initial_state,
            http_config,
            timeout,
            timeout,
            Arc::new(AtomicBool::new(false)),
            &["resolveUrl"],
            &[serde_json::json!({ "url": target_url })],
        )?;

        let Some(obj) = out.data.as_object() else {
            return Ok(SourceCallOutput {
                data: None,
                state: out.state,
                diagnostics: out.diagnostics,
            });
        };

        let item_url = val_opt_str(
            obj,
            &[
                "itemUrl",
                "item_url",
                "bookUrl",
                "comicUrl",
                "detailUrl",
                "url",
            ],
        )
        .map(|u| resolve_relative_url(&u, &manifest.base_url));
        let item_id = val_opt_str(obj, &["itemId", "item_id", "id", "vodId", "trackId"]);
        let toc_url = val_opt_str(obj, &["tocUrl", "toc_url"])
            .map(|u| resolve_relative_url(&u, &manifest.base_url));
        let chapter_url = val_opt_str(obj, &["chapterUrl", "chapter_url"])
            .map(|u| resolve_relative_url(&u, &manifest.base_url));
        let play_url = val_opt_str(obj, &["playUrl", "play_url"])
            .map(|u| resolve_relative_url(&u, &manifest.base_url));

        if item_url.is_none() && item_id.is_none() && chapter_url.is_none() && play_url.is_none() {
            return Ok(SourceCallOutput {
                data: None,
                state: out.state,
                diagnostics: out.diagnostics,
            });
        }

        let default_kind = if chapter_url.is_some() {
            "chapter"
        } else if play_url.is_some() {
            match manifest.domain {
                MediaKind::Music => "track",
                MediaKind::Video => "episode",
                _ => "item",
            }
        } else {
            "item"
        };
        let kind = val_opt_str(obj, &["kind", "type"]).unwrap_or_else(|| default_kind.to_string());

        let payload = PluginResolvedUrlPayload {
            kind,
            item_url,
            item_id,
            toc_url,
            chapter_url,
            play_url,
            title: val_opt_str(obj, &["title", "name"]),
            subtitle: val_opt_str(obj, &["subtitle", "author", "artist"]),
            cover_url: val_opt_str(obj, &["coverUrl", "cover_url"])
                .map(|u| resolve_relative_url(&u, &manifest.base_url)),
        };

        Ok(SourceCallOutput {
            data: Some(payload),
            state: out.state,
            diagnostics: out.diagnostics,
        })
    }

    pub fn has_method_sync(js_code: &str, method_path: &[&str]) -> bool {
        let cookies = Arc::new(Mutex::new(HashMap::new()));
        let http = LegadoHttpClient::new_offline(cookies);
        let state = Arc::new(Mutex::new(SourceRuntimeState::default()));
        let diag = Arc::new(Mutex::new(ExecutionDiagnostics::default()));
        let mut cfg = JsSandboxConfig::with_timeout(Duration::from_secs(2));
        cfg.max_http_requests = 0;
        let Ok(mut js) =
            JsExecutionContext::new(&SourceMetadata::default(), http, state, diag, cfg)
        else {
            return false;
        };
        if js.load_v2_plugin(js_code, &serde_json::json!({})).is_err() {
            return false;
        }
        let path_json = serde_json::to_string(method_path).unwrap_or_else(|_| "[]".into());
        let check_expr = format!(
            "(function() {{ var t = globalThis.__x_v2_plugin; var p = {path_json}; for (var i = 0; i < p.length; i++) {{ if (t == null) return false; t = t[p[i]]; }} return typeof t === 'function'; }})()"
        );
        js.eval_v2_json(&check_expr)
            .ok()
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    }

    /// Executes a structured Contract Auth action (`status`, `qr_create`, `qr_poll`, `otp_send`,
    /// `otp_verify`, `password_captcha`, `password_login`, `oauth_start`, `oauth_exchange`,
    /// `cookie_login`, `logout`) in a single QuickJS session.
    pub fn run_auth_action_sync(
        js_code: &str,
        manifest: &PluginV2Manifest,
        initial_state: SourceRuntimeState,
        req: PluginAuthActionRequest,
        http_config: &HttpClientConfig,
        op_timeout: Duration,
    ) -> Result<SourceCallOutput<PluginV2AuthExecResult>, SourceCallError> {
        let effective_settings =
            build_effective_settings(&manifest.settings, &initial_state.settings);
        let cookies_arc = Arc::new(Mutex::new(initial_state.cookies.clone()));
        let state_arc = Arc::new(Mutex::new(initial_state));
        let diag_arc = Arc::new(Mutex::new(ExecutionDiagnostics::default()));

        let header_json = if manifest.headers.is_empty() {
            None
        } else {
            serde_json::to_string(&manifest.headers).ok()
        };
        let http = LegadoHttpClient::new(
            http_config.clone(),
            cookies_arc.clone(),
            header_json.as_deref(),
            true,
        )
        .map_err(|e| SourceCallError::new(e, ExecutionDiagnostics::default()))?;

        let meta = SourceMetadata {
            source_name: manifest.name.clone(),
            source_url: manifest.base_url.clone(),
            header: header_json,
            enabled_cookie_jar: true,
        };
        let op_deadline_ms = Arc::new(AtomicU64::new(
            now_mono_ms().saturating_add(op_timeout.as_millis() as u64),
        ));
        let cancel_flag = Arc::new(AtomicBool::new(false));

        let mut js = JsExecutionContext::new_with_control(
            &meta,
            http.clone(),
            state_arc.clone(),
            diag_arc.clone(),
            JsSandboxConfig::with_timeout(op_timeout),
            op_deadline_ms,
            cancel_flag,
        )
        .map_err(|e| {
            let d = diag_arc.lock().unwrap_or_else(|e| e.into_inner()).clone();
            SourceCallError::new(e, d)
        })?;

        let parse_profile = |val: &serde_json::Value| -> Option<PluginProfileDto> {
            let obj = val.as_object()?;
            let logged_in = obj
                .get("loggedIn")
                .or_else(|| obj.get("logged_in"))
                .and_then(|v| v.as_bool())
                .unwrap_or_else(|| {
                    obj.get("nickname")
                        .or_else(|| obj.get("userId"))
                        .or_else(|| obj.get("user_id"))
                        .and_then(|v| v.as_str())
                        .is_some_and(|s| !s.trim().is_empty())
                });
            let str_field = |k1: &str, k2: &str| -> Option<String> {
                obj.get(k1).or_else(|| obj.get(k2)).and_then(|v| match v {
                    serde_json::Value::String(s) if !s.trim().is_empty() => {
                        Some(s.trim().to_string())
                    }
                    serde_json::Value::Number(n) => Some(n.to_string()),
                    _ => None,
                })
            };
            Some(PluginProfileDto {
                logged_in,
                user_id: str_field("userId", "user_id"),
                nickname: str_field("nickname", "name"),
                avatar_url: str_field("avatarUrl", "avatar_url"),
                vip_label: str_field("vipLabel", "vip_label"),
                message: str_field("message", "msg"),
            })
        };

        let exec_res = (|| -> Result<PluginV2AuthExecResult, String> {
            js.load_v2_plugin(js_code, &effective_settings)?;

            match req {
                PluginAuthActionRequest::Status => {
                    let profile = if manifest.auth.has_profile {
                        let raw = js.call_v2_method(&["auth", "getProfile"], &[])?;
                        parse_profile(&raw).unwrap_or_default()
                    } else {
                        let has_cookies = !cookies_arc
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .is_empty();
                        PluginProfileDto {
                            logged_in: has_cookies,
                            ..Default::default()
                        }
                    };
                    Ok(PluginV2AuthExecResult {
                        ok: true,
                        status: Some(if profile.logged_in {
                            "logged_in".into()
                        } else {
                            "logged_out".into()
                        }),
                        message: profile.message.clone(),
                        profile: Some(profile),
                        ..Default::default()
                    })
                }
                PluginAuthActionRequest::QrCreate => {
                    if !manifest.auth.qr_code {
                        return Err("该插件不支持扫码登录".into());
                    }
                    let raw = js.call_v2_method(&["auth", "qrCode", "create"], &[])?;
                    let obj = raw
                        .as_object()
                        .ok_or_else(|| "auth.qrCode.create 返回格式无效".to_string())?;
                    let key = obj
                        .get("key")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .ok_or_else(|| "auth.qrCode.create 未返回有效 key".to_string())?
                        .to_string();
                    let qr_url = obj
                        .get("qrUrl")
                        .or_else(|| obj.get("qr_url"))
                        .or_else(|| obj.get("url"))
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToString::to_string);
                    let qr_image = obj
                        .get("qrImage")
                        .or_else(|| obj.get("qr_image"))
                        .or_else(|| obj.get("image"))
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToString::to_string);
                    let message = obj
                        .get("message")
                        .and_then(|v| v.as_str())
                        .map(ToString::to_string);
                    Ok(PluginV2AuthExecResult {
                        ok: true,
                        status: Some("waiting".into()),
                        message,
                        qr_key: Some(key),
                        qr_url,
                        qr_image,
                        ..Default::default()
                    })
                }
                PluginAuthActionRequest::QrPoll { key } => {
                    if !manifest.auth.qr_code {
                        return Err("该插件不支持扫码登录".into());
                    }
                    let raw = js.call_v2_method(
                        &["auth", "qrCode", "poll"],
                        &[serde_json::json!({ "key": key })],
                    )?;
                    let obj = raw
                        .as_object()
                        .ok_or_else(|| "auth.qrCode.poll 返回格式无效".to_string())?;
                    let status = obj
                        .get("status")
                        .and_then(|v| v.as_str())
                        .unwrap_or("waiting")
                        .trim()
                        .to_ascii_lowercase();
                    let message = obj
                        .get("message")
                        .and_then(|v| v.as_str())
                        .map(ToString::to_string);
                    let mut profile = obj.get("profile").and_then(parse_profile);
                    if status == "confirmed"
                        && profile.is_none()
                        && manifest.auth.has_profile
                        && let Ok(p_raw) = js.call_v2_method(&["auth", "getProfile"], &[])
                    {
                        profile = parse_profile(&p_raw);
                    }
                    let refreshed_scopes = if status == "confirmed" {
                        default_refresh_scopes(manifest)
                    } else {
                        Vec::new()
                    };
                    Ok(PluginV2AuthExecResult {
                        ok: true,
                        status: Some(status),
                        message,
                        qr_key: Some(key),
                        profile,
                        refreshed_scopes,
                        ..Default::default()
                    })
                }
                PluginAuthActionRequest::OtpSend {
                    country_code,
                    phone,
                } => {
                    if !manifest.auth.otp {
                        return Err("该插件不支持短信验证码登录".into());
                    }
                    let trimmed_phone = phone.trim();
                    if trimmed_phone.is_empty() {
                        return Err("请输入手机号".into());
                    }
                    let raw = js.call_v2_method(
                        &["auth", "otp", "send"],
                        &[serde_json::json!({
                            "countryCode": country_code.trim(),
                            "phone": trimmed_phone,
                        })],
                    )?;
                    let obj = raw.as_object();
                    let ok = obj
                        .and_then(|o| o.get("ok"))
                        .and_then(|v| v.as_bool())
                        .unwrap_or(true);
                    let message = obj
                        .and_then(|o| o.get("message"))
                        .and_then(|v| v.as_str())
                        .map(ToString::to_string);
                    let cooldown = obj
                        .and_then(|o| o.get("cooldownSecs").or_else(|| o.get("cooldown_secs")))
                        .and_then(|v| v.as_u64())
                        .map(|n| n.clamp(1, 600) as u32)
                        .unwrap_or(60);
                    Ok(PluginV2AuthExecResult {
                        ok,
                        status: Some(if ok { "sent".into() } else { "failed".into() }),
                        message,
                        cooldown_secs: Some(cooldown),
                        ..Default::default()
                    })
                }
                PluginAuthActionRequest::OtpVerify {
                    country_code,
                    phone,
                    code,
                } => {
                    if !manifest.auth.otp {
                        return Err("该插件不支持短信验证码登录".into());
                    }
                    if phone.trim().is_empty() || code.trim().is_empty() {
                        return Err("请输入手机号和验证码".into());
                    }
                    let raw = js.call_v2_method(
                        &["auth", "otp", "verify"],
                        &[serde_json::json!({
                            "countryCode": country_code.trim(),
                            "phone": phone.trim(),
                            "code": code.trim(),
                        })],
                    )?;
                    let obj = raw.as_object();
                    let ok = obj
                        .and_then(|o| o.get("ok"))
                        .and_then(|v| v.as_bool())
                        .unwrap_or(true);
                    let message = obj
                        .and_then(|o| o.get("message"))
                        .and_then(|v| v.as_str())
                        .map(ToString::to_string);
                    let mut profile = obj.and_then(|o| o.get("profile")).and_then(parse_profile);
                    if ok
                        && profile.is_none()
                        && manifest.auth.has_profile
                        && let Ok(p_raw) = js.call_v2_method(&["auth", "getProfile"], &[])
                    {
                        profile = parse_profile(&p_raw);
                    }
                    Ok(PluginV2AuthExecResult {
                        ok,
                        status: Some(if ok {
                            "confirmed".into()
                        } else {
                            "failed".into()
                        }),
                        message,
                        profile,
                        refreshed_scopes: if ok {
                            default_refresh_scopes(manifest)
                        } else {
                            Vec::new()
                        },
                        ..Default::default()
                    })
                }
                PluginAuthActionRequest::PasswordCaptcha => {
                    if !manifest.auth.password_captcha {
                        return Err("该插件未声明密码图形验证码获取方法".into());
                    }
                    let raw = js.call_v2_method(&["auth", "password", "getCaptcha"], &[])?;
                    let obj = raw
                        .as_object()
                        .ok_or_else(|| "auth.password.getCaptcha 返回格式无效".to_string())?;
                    let captcha_id = val_opt_str(obj, &["captchaId", "captcha_id", "id", "key"]);
                    let captcha_image = val_opt_str(
                        obj,
                        &["captchaImage", "captcha_image", "image", "dataUrl", "url"],
                    )
                    .ok_or_else(|| "auth.password.getCaptcha 未返回有效验证码图片".to_string())?;
                    let message = val_opt_str(obj, &["message", "msg"]);
                    Ok(PluginV2AuthExecResult {
                        ok: true,
                        status: Some("captcha_ready".into()),
                        message,
                        captcha_id,
                        captcha_image: Some(captcha_image),
                        ..Default::default()
                    })
                }
                PluginAuthActionRequest::PasswordLogin {
                    username,
                    password,
                    captcha_id,
                    captcha_code,
                } => {
                    if !manifest.auth.password {
                        return Err("该插件不支持账号密码登录".into());
                    }
                    if username.trim().is_empty() || password.is_empty() {
                        return Err("请输入账号和密码".into());
                    }
                    let has_login_fn = js
                        .eval_v2_json(
                            "Boolean(globalThis.__x_v2_plugin.auth && globalThis.__x_v2_plugin.auth.password && typeof globalThis.__x_v2_plugin.auth.password.login === 'function')",
                        )?
                        .as_bool()
                        .unwrap_or(false);
                    let path: &[&str] = if has_login_fn {
                        &["auth", "password", "login"]
                    } else {
                        &["auth", "password"]
                    };
                    let raw = js.call_v2_method(
                        path,
                        &[serde_json::json!({
                            "username": username.trim(),
                            "password": password,
                            "captchaId": captcha_id.as_deref().map(str::trim).filter(|s| !s.is_empty()),
                            "captchaCode": captcha_code.as_deref().map(str::trim).filter(|s| !s.is_empty()),
                        })],
                    )?;
                    let obj = raw.as_object();
                    let ok = obj
                        .and_then(|o| o.get("ok"))
                        .and_then(|v| v.as_bool())
                        .unwrap_or(true);
                    let message = obj
                        .and_then(|o| o.get("message"))
                        .and_then(|v| v.as_str())
                        .map(ToString::to_string);
                    let mut profile = obj.and_then(|o| o.get("profile")).and_then(parse_profile);
                    if ok
                        && profile.is_none()
                        && manifest.auth.has_profile
                        && let Ok(p_raw) = js.call_v2_method(&["auth", "getProfile"], &[])
                    {
                        profile = parse_profile(&p_raw);
                    }
                    Ok(PluginV2AuthExecResult {
                        ok,
                        status: Some(if ok {
                            "confirmed".into()
                        } else {
                            "failed".into()
                        }),
                        message,
                        profile,
                        refreshed_scopes: if ok {
                            default_refresh_scopes(manifest)
                        } else {
                            Vec::new()
                        },
                        ..Default::default()
                    })
                }
                PluginAuthActionRequest::OAuthStart { redirect_uri } => {
                    if !manifest.auth.oauth {
                        return Err("该插件不支持 OAuth 授权登录".into());
                    }
                    let (mut state_val, verifier, challenge) = generate_pkce_pair()?;
                    let redirect_clean = redirect_uri
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToString::to_string);

                    let custom_auth_fn_name = js
                        .eval_v2_json(
                            "(function() { var o = globalThis.__x_v2_plugin.auth && globalThis.__x_v2_plugin.auth.oauth; if (!o) return ''; if (typeof o.buildAuthUrl === 'function') return 'buildAuthUrl'; if (typeof o.authorize === 'function') return 'authorize'; return ''; })()",
                        )?
                        .as_str()
                        .unwrap_or_default()
                        .to_string();

                    let oauth_url = if !custom_auth_fn_name.is_empty() {
                        let raw = js.call_v2_method(
                            &["auth", "oauth", custom_auth_fn_name.as_str()],
                            &[serde_json::json!({
                                "redirectUri": redirect_clean.clone().unwrap_or_default(),
                                "state": state_val,
                                "codeChallenge": challenge,
                                "codeChallengeMethod": "S256",
                            })],
                        )?;
                        if let Some(s) = raw.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                            s.to_string()
                        } else if let Some(obj) = raw.as_object() {
                            if let Some(st) = val_opt_str(obj, &["state"]) {
                                state_val = st;
                            }
                            val_opt_str(obj, &["url", "authUrl", "oauthUrl"]).ok_or_else(|| {
                                format!("auth.oauth.{custom_auth_fn_name} 未返回有效授权 URL")
                            })?
                        } else {
                            return Err(format!("auth.oauth.{custom_auth_fn_name} 返回格式无效"));
                        }
                    } else {
                        let spec = js.eval_v2_json(
                            "(function() { var o = (globalThis.__x_v2_plugin.auth && globalThis.__x_v2_plugin.auth.oauth) || {}; var ep = (o.extraParams && typeof o.extraParams === 'object') ? o.extraParams : {}; return { authUrl: String(o.authUrl || '').trim(), clientId: String(o.clientId || '').trim(), scope: typeof o.scope === 'string' ? o.scope.trim() : '', pkce: o.pkce !== false, extraParams: ep }; })()",
                        )?;
                        let sobj = spec
                            .as_object()
                            .ok_or_else(|| "读取 auth.oauth 配置失败".to_string())?;
                        let auth_url_raw = val_opt_str(sobj, &["authUrl"])
                            .ok_or_else(|| "auth.oauth 缺少 authUrl".to_string())?;
                        let client_id = val_opt_str(sobj, &["clientId"])
                            .ok_or_else(|| "auth.oauth 缺少 clientId".to_string())?;
                        let scope = val_opt_str(sobj, &["scope"]);
                        let use_pkce = sobj.get("pkce").and_then(|v| v.as_bool()).unwrap_or(true);

                        let mut parsed = url::Url::parse(&auth_url_raw)
                            .map_err(|e| format!("auth.oauth.authUrl 无效: {e}"))?;
                        {
                            let mut qp = parsed.query_pairs_mut();
                            qp.append_pair("response_type", "code");
                            qp.append_pair("client_id", &client_id);
                            qp.append_pair("state", &state_val);
                            if let Some(ref redir) = redirect_clean {
                                qp.append_pair("redirect_uri", redir);
                            }
                            if let Some(ref sc) = scope {
                                qp.append_pair("scope", sc);
                            }
                            if use_pkce {
                                qp.append_pair("code_challenge", &challenge);
                                qp.append_pair("code_challenge_method", "S256");
                            }
                            if let Some(extra_obj) =
                                sobj.get("extraParams").and_then(|v| v.as_object())
                            {
                                for (ek, ev) in extra_obj {
                                    let key_trimmed = ek.trim();
                                    if key_trimmed.is_empty() {
                                        continue;
                                    }
                                    let val_s = ev
                                        .as_str()
                                        .map(str::to_string)
                                        .unwrap_or_else(|| ev.to_string());
                                    qp.append_pair(key_trimmed, &val_s);
                                }
                            }
                        }
                        parsed.to_string()
                    };

                    let pending = PendingOAuthSession {
                        state: state_val.clone(),
                        code_verifier: verifier,
                        redirect_uri: redirect_clean,
                    };
                    if let Ok(serialized) = serde_json::to_string(&pending) {
                        let mut st = state_arc.lock().unwrap_or_else(|e| e.into_inner());
                        st.cache
                            .insert(OAUTH_PENDING_CACHE_KEY.to_string(), serialized);
                    }

                    Ok(PluginV2AuthExecResult {
                        ok: true,
                        status: Some("oauth_pending".into()),
                        oauth_url: Some(oauth_url),
                        oauth_state: Some(state_val),
                        ..Default::default()
                    })
                }
                PluginAuthActionRequest::OAuthExchange {
                    code,
                    state,
                    redirect_uri,
                } => {
                    if !manifest.auth.oauth {
                        return Err("该插件不支持 OAuth 授权登录".into());
                    }
                    let trimmed_code = code.trim();
                    if trimmed_code.is_empty() {
                        return Err("缺少有效的 OAuth 授权码 (code)".into());
                    }

                    let pending: PendingOAuthSession = {
                        let mut st = state_arc.lock().unwrap_or_else(|e| e.into_inner());
                        st.cache
                            .remove(OAUTH_PENDING_CACHE_KEY)
                            .and_then(|raw| serde_json::from_str(&raw).ok())
                            .ok_or_else(|| {
                                "未找到进行中的 OAuth 授权会话，请重新发起授权".to_string()
                            })?
                    };
                    let incoming_state = state
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .ok_or_else(|| {
                            "缺少 OAuth state 参数，已拦截潜在跨站绑定请求".to_string()
                        })?;
                    if incoming_state != pending.state {
                        return Err("OAuth state 校验不匹配，请重新发起授权".into());
                    }

                    let effective_redirect = redirect_uri
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToString::to_string)
                        .or_else(|| pending.redirect_uri.clone());
                    let code_verifier = pending.code_verifier.clone();

                    let oauth_meta = js.eval_v2_json(
                        "(function() { var o = (globalThis.__x_v2_plugin.auth && globalThis.__x_v2_plugin.auth.oauth) || {}; return { hasExchange: typeof o.exchange === 'function', tokenUrl: typeof o.tokenUrl === 'string' ? o.tokenUrl.trim() : '', clientId: typeof o.clientId === 'string' ? o.clientId.trim() : '', clientSecret: typeof o.clientSecret === 'string' ? o.clientSecret.trim() : '' }; })()",
                    )?;
                    let meta_obj = oauth_meta.as_object();
                    let has_exchange_fn = meta_obj
                        .and_then(|o| o.get("hasExchange"))
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    let meta_token_url = meta_obj.and_then(|o| val_opt_str(o, &["tokenUrl"]));
                    let meta_client_id = meta_obj
                        .and_then(|o| val_opt_str(o, &["clientId"]))
                        .unwrap_or_default();
                    let meta_client_secret =
                        meta_obj.and_then(|o| val_opt_str(o, &["clientSecret"]));

                    let mut ok = true;
                    let mut message = None;
                    let mut profile = None;

                    if has_exchange_fn {
                        let raw = js.call_v2_method(
                            &["auth", "oauth", "exchange"],
                            &[serde_json::json!({
                                "code": trimmed_code,
                                "state": incoming_state,
                                "codeVerifier": code_verifier,
                                "redirectUri": effective_redirect.clone().unwrap_or_default(),
                                "tokenUrl": meta_token_url,
                                "clientId": meta_client_id,
                                "clientSecret": meta_client_secret,
                            })],
                        )?;
                        if let Some(obj) = raw.as_object() {
                            ok = obj.get("ok").and_then(|v| v.as_bool()).unwrap_or(true);
                            message = val_opt_str(obj, &["message", "msg"]);
                            profile = obj.get("profile").and_then(parse_profile);
                        }
                    } else {
                        let exchange_helper = r#"
                            (async function(ctx, params) {
                                var o = (globalThis.__x_v2_plugin.auth && globalThis.__x_v2_plugin.auth.oauth) || {};
                                var form = {
                                    grant_type: 'authorization_code',
                                    code: params.code,
                                    client_id: String(o.clientId || '').trim()
                                };
                                if (typeof o.clientSecret === 'string' && o.clientSecret.trim()) {
                                    form.client_secret = o.clientSecret.trim();
                                }
                                if (params.redirectUri) {
                                    form.redirect_uri = params.redirectUri;
                                }
                                if (o.pkce !== false && params.codeVerifier) {
                                    form.code_verifier = params.codeVerifier;
                                }
                                var resp = ctx.http.post(String(o.tokenUrl || '').trim(), {
                                    form: form,
                                    headers: { Accept: 'application/json' }
                                });
                                var tokens = resp.json();
                                if (!resp.ok || !tokens || (!tokens.access_token && !tokens.accessToken)) {
                                    var errMsg = (tokens && (tokens.error_description || tokens.error || tokens.message)) || ('HTTP ' + resp.status);
                                    throw new Error('OAuth 换取 Token 失败: ' + errMsg);
                                }
                                ctx.storage.set('oauth_access_token', String(tokens.access_token || tokens.accessToken));
                                if (tokens.refresh_token || tokens.refreshToken) {
                                    ctx.storage.set('oauth_refresh_token', String(tokens.refresh_token || tokens.refreshToken));
                                }
                                if (typeof o.onTokens === 'function') {
                                    var hookRes = await o.onTokens(ctx, tokens);
                                    if (hookRes && typeof hookRes === 'object') return hookRes;
                                }
                                return { ok: true, message: 'OAuth 授权成功' };
                            })
                        "#;
                        js.eval_v2_json(&format!(
                            "(globalThis.__x_v2_plugin.__oauth_auto_exchange = {exchange_helper}, true)"
                        ))?;
                        let raw = js.call_v2_method(
                            &["__oauth_auto_exchange"],
                            &[serde_json::json!({
                                "code": trimmed_code,
                                "codeVerifier": code_verifier,
                                "redirectUri": effective_redirect,
                            })],
                        )?;
                        if let Some(obj) = raw.as_object() {
                            ok = obj.get("ok").and_then(|v| v.as_bool()).unwrap_or(true);
                            message = val_opt_str(obj, &["message", "msg"]);
                            profile = obj.get("profile").and_then(parse_profile);
                        }
                    }

                    if ok
                        && profile.is_none()
                        && manifest.auth.has_profile
                        && let Ok(p_raw) = js.call_v2_method(&["auth", "getProfile"], &[])
                    {
                        profile = parse_profile(&p_raw);
                    }

                    Ok(PluginV2AuthExecResult {
                        ok,
                        status: Some(if ok {
                            "confirmed".into()
                        } else {
                            "failed".into()
                        }),
                        message,
                        profile,
                        refreshed_scopes: if ok {
                            default_refresh_scopes(manifest)
                        } else {
                            Vec::new()
                        },
                        ..Default::default()
                    })
                }
                PluginAuthActionRequest::CookieLogin { cookie } => {
                    if !manifest.auth.cookie {
                        return Err("该插件不支持 Cookie 登录".into());
                    }
                    let trimmed_cookie = cookie.trim();
                    if trimmed_cookie.is_empty() {
                        return Err("请输入有效的 Cookie 字符串".into());
                    }
                    let has_cookie_fn = js
                        .eval_v2_json(
                            "Boolean(globalThis.__x_v2_plugin.auth && globalThis.__x_v2_plugin.auth.cookie && typeof globalThis.__x_v2_plugin.auth.cookie.login === 'function')",
                        )?
                        .as_bool()
                        .unwrap_or(false);
                    let mut message = None;
                    let mut profile = None;
                    let mut ok = true;
                    if has_cookie_fn {
                        let raw = js.call_v2_method(
                            &["auth", "cookie", "login"],
                            &[serde_json::json!({ "cookie": trimmed_cookie })],
                        )?;
                        if let Some(obj) = raw.as_object() {
                            ok = obj.get("ok").and_then(|v| v.as_bool()).unwrap_or(true);
                            message = obj
                                .get("message")
                                .and_then(|v| v.as_str())
                                .map(ToString::to_string);
                            profile = obj.get("profile").and_then(parse_profile);
                        }
                    } else if !http.set_cookie(&manifest.base_url, trimmed_cookie) {
                        return Err("写入 Cookie 失败（超出长度上限或格式无效）".into());
                    }
                    if ok
                        && profile.is_none()
                        && manifest.auth.has_profile
                        && let Ok(p_raw) = js.call_v2_method(&["auth", "getProfile"], &[])
                    {
                        let parsed = parse_profile(&p_raw);
                        if let Some(ref p) = parsed
                            && !p.logged_in
                        {
                            ok = false;
                            if message.is_none() {
                                message = Some(
                                    p.message
                                        .clone()
                                        .unwrap_or_else(|| "Cookie 未能通过登录态校验".into()),
                                );
                            }
                        }
                        profile = parsed;
                    }
                    Ok(PluginV2AuthExecResult {
                        ok,
                        status: Some(if ok {
                            "confirmed".into()
                        } else {
                            "failed".into()
                        }),
                        message,
                        profile,
                        refreshed_scopes: if ok {
                            default_refresh_scopes(manifest)
                        } else {
                            Vec::new()
                        },
                        ..Default::default()
                    })
                }
                PluginAuthActionRequest::Logout => {
                    if manifest.auth.has_logout {
                        let _ = js.call_v2_method(&["auth", "logout"], &[]);
                    }
                    http.clear_all_cookies();
                    {
                        let mut st = state_arc.lock().unwrap_or_else(|e| e.into_inner());
                        st.cookies.clear();
                        st.cache.remove("oauth_access_token");
                        st.cache.remove("oauth_refresh_token");
                        st.cache.remove(OAUTH_PENDING_CACHE_KEY);
                        for k in collect_login_hidden_setting_keys(&manifest.settings) {
                            st.settings.remove(&k);
                        }
                    }
                    Ok(PluginV2AuthExecResult {
                        ok: true,
                        status: Some("logged_out".into()),
                        message: Some("已退出登录并清除账号凭证".into()),
                        profile: Some(PluginProfileDto {
                            logged_in: false,
                            ..Default::default()
                        }),
                        refreshed_scopes: default_refresh_scopes(manifest),
                        ..Default::default()
                    })
                }
            }
        })();

        let mut final_state = state_arc.lock().unwrap_or_else(|e| e.into_inner()).clone();
        final_state.cookies = cookies_arc
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let diagnostics = diag_arc.lock().unwrap_or_else(|e| e.into_inner()).clone();

        match exec_res {
            Ok(data) => Ok(SourceCallOutput {
                data,
                state: final_state,
                diagnostics,
            }),
            Err(err) => Err(SourceCallError::new(err, diagnostics)),
        }
    }
}
