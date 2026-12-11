use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_source::http::{HttpClientConfig, LegadoHttpClient};
use xmedia_source::js_runtime::{JsExecutionContext, JsSandboxConfig};
use xmedia_source::model::{ExecutionDiagnostics, SourceMetadata, SourceRuntimeState};

use crate::audit::SeasonEpisodeMetadata;
use crate::config::ProviderCredentials;
use crate::ports::ScraperProviderPort;
use crate::types::{
    ProviderDescriptor, ScrapeCandidate, ScrapeQuery, ScrapeTargetKind, ScrapedMetadata,
};

const MAX_SCRAPER_SCRIPT_BYTES: usize = 512 * 1024;
const MANIFEST_EVAL_TIMEOUT_SECS: u64 = 2;
const DEFAULT_SCRAPER_TIMEOUT_SECS: u64 = 20;

/// Validated metadata extracted from a QuickJS `defineScraper({ ... })` plugin script.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsScraperManifest {
    pub id: String,
    pub name: String,
    pub description: String,
    pub website: String,
    pub version: String,
    pub supported_targets: Vec<ScrapeTargetKind>,
    pub requires_api_key: bool,
    pub adult: bool,
    pub webnovel_serial_only: bool,
    pub has_is_configured: bool,
    pub has_fetch_season_episodes: bool,
    pub sha256: String,
}

impl JsScraperManifest {
    pub fn to_descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            id: self.id.clone(),
            name: self.name.clone(),
            description: self.description.clone(),
            website: self.website.clone(),
            supported_targets: self.supported_targets.clone(),
            requires_api_key: self.requires_api_key,
        }
    }
}

pub fn compute_script_sha256(script: &str) -> String {
    hex::encode(Sha256::digest(script.as_bytes()))
}

pub fn validate_scraper_id(id: &str) -> DomainResult<()> {
    let trimmed = id.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err(DomainError::Validation(
            "刮削插件 id 不能为空且长度不能超过 64 个字符".into(),
        ));
    }
    if !trimmed
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
    {
        return Err(DomainError::Validation(format!(
            "刮削插件 id '{trimmed}' 仅支持小写字母、数字、下划线与连字符"
        )));
    }
    Ok(())
}

fn parse_target_kind(raw: &str) -> Option<ScrapeTargetKind> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "book" => Some(ScrapeTargetKind::Book),
        "comic" => Some(ScrapeTargetKind::Comic),
        "music_track" | "musictrack" | "track" => Some(ScrapeTargetKind::MusicTrack),
        "music_album" | "musicalbum" | "album" => Some(ScrapeTargetKind::MusicAlbum),
        "lyrics" => Some(ScrapeTargetKind::Lyrics),
        "movie" => Some(ScrapeTargetKind::Movie),
        "tv_show" | "tvshow" | "tv" | "show" => Some(ScrapeTargetKind::TvShow),
        _ => None,
    }
}

fn credentials_to_js_json(creds: &ProviderCredentials) -> serde_json::Value {
    serde_json::json!({
        "tmdbApiKey": creds.tmdb_api_key,
        "bangumiAccessToken": creds.bangumi_access_token,
        "httpProxy": creds.http_proxy,
        "userAgent": creds.user_agent,
        "timeoutSecs": creds.timeout_secs,
        "enableAdultScrapers": creds.enable_adult_scrapers,
        "extra": creds.extra,
    })
}

fn build_source_meta(
    id: &str,
    name: &str,
    website: &str,
    user_agent: Option<&str>,
) -> SourceMetadata {
    let header = user_agent
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|ua| serde_json::json!({ "User-Agent": ua }).to_string());
    SourceMetadata {
        source_name: name.to_string(),
        source_url: if website.trim().is_empty() {
            format!("scraper://{id}")
        } else {
            website.to_string()
        },
        header,
        enabled_cookie_jar: true,
    }
}

fn make_sandbox_ctx(
    source_meta: &SourceMetadata,
    script: &str,
    settings_json: &serde_json::Value,
    http_cfg: HttpClientConfig,
    sandbox_cfg: JsSandboxConfig,
) -> DomainResult<JsExecutionContext> {
    let runtime_state = Arc::new(Mutex::new(SourceRuntimeState::default()));
    let cookies = Arc::new(Mutex::new(HashMap::new()));
    let diagnostics = Arc::new(Mutex::new(ExecutionDiagnostics::default()));
    let http = LegadoHttpClient::new(
        http_cfg,
        cookies,
        source_meta.header.as_deref(),
        source_meta.enabled_cookie_jar,
    )
    .map_err(|e| DomainError::Storage(format!("初始化刮削插件 HTTP 客户端失败: {e}")))?;

    let mut js_ctx =
        JsExecutionContext::new(source_meta, http, runtime_state, diagnostics, sandbox_cfg)
            .map_err(|e| DomainError::Validation(format!("初始化刮削插件沙箱失败: {e}")))?;

    js_ctx
        .load_v2_plugin(script, settings_json)
        .map_err(|e| DomainError::Validation(format!("加载刮削插件脚本失败: {e}")))?;

    Ok(js_ctx)
}

/// Validates and extracts a QuickJS scraper plugin manifest completely offline (zero network access).
pub fn inspect_js_scraper_manifest(script: &str) -> DomainResult<JsScraperManifest> {
    if script.trim().is_empty() {
        return Err(DomainError::Validation("刮削插件脚本不能为空".into()));
    }
    if script.len() > MAX_SCRAPER_SCRIPT_BYTES {
        return Err(DomainError::Validation(format!(
            "刮削插件脚本超过大小限制（最大 {} KiB）",
            MAX_SCRAPER_SCRIPT_BYTES / 1024
        )));
    }

    let source_meta = build_source_meta("inspect", "inspect", "", None);
    let http_cfg = HttpClientConfig {
        timeout_secs: MANIFEST_EVAL_TIMEOUT_SECS,
        allow_private_ips: false,
        proxy_url: None,
    };
    let sandbox_cfg = JsSandboxConfig {
        eval_timeout: Duration::from_secs(MANIFEST_EVAL_TIMEOUT_SECS),
        max_http_requests: 0,
        ..JsSandboxConfig::default()
    };

    let mut js_ctx = make_sandbox_ctx(
        &source_meta,
        script,
        &serde_json::json!({}),
        http_cfg,
        sandbox_cfg,
    )?;

    let raw_meta = js_ctx
        .eval_v2_json(
            r#"(function(){
                var p = globalThis.__x_v2_plugin || {};
                return {
                    id: typeof p.id === 'string' ? p.id : '',
                    name: typeof p.name === 'string' ? p.name : '',
                    description: typeof p.description === 'string' ? p.description : '',
                    website: typeof p.website === 'string' ? p.website : '',
                    version: typeof p.version === 'string' ? p.version : '1.0.0',
                    supportedTargets: Array.isArray(p.supportedTargets) ? p.supportedTargets : (Array.isArray(p.supported_targets) ? p.supported_targets : []),
                    requiresApiKey: Boolean(p.requiresApiKey !== undefined ? p.requiresApiKey : p.requires_api_key),
                    adult: Boolean(p.adult),
                    webnovelSerialOnly: Boolean(p.webnovelSerialOnly !== undefined ? p.webnovelSerialOnly : p.webnovel_serial_only),
                    hasSearch: typeof p.search === 'function',
                    hasFetchDetail: typeof p.fetchDetail === 'function' || typeof p.fetch_detail === 'function',
                    hasIsConfigured: typeof p.isConfigured === 'function' || typeof p.is_configured === 'function',
                    hasFetchSeasonEpisodes: typeof p.fetchSeasonEpisodes === 'function' || typeof p.fetch_season_episodes === 'function'
                };
            })()"#,
        )
        .map_err(|e| DomainError::Validation(format!("读取刮削插件清单失败: {e}")))?;

    let id = raw_meta
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    validate_scraper_id(&id)?;

    let name = raw_meta
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if name.is_empty() {
        return Err(DomainError::Validation(format!(
            "刮削插件 '{id}' 缺少有效的 name 字段"
        )));
    }

    let has_search = raw_meta
        .get("hasSearch")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if !has_search {
        return Err(DomainError::Validation(format!(
            "刮削插件 '{id}' 必须实现 search(ctx, query) 方法"
        )));
    }

    let has_fetch_detail = raw_meta
        .get("hasFetchDetail")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if !has_fetch_detail {
        return Err(DomainError::Validation(format!(
            "刮削插件 '{id}' 必须实现 fetchDetail(ctx, req) 方法"
        )));
    }

    let raw_targets = raw_meta
        .get("supportedTargets")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let mut supported_targets = Vec::new();
    for item in raw_targets {
        let Some(s) = item.as_str() else {
            continue;
        };
        let target = parse_target_kind(s).ok_or_else(|| {
            DomainError::Validation(format!(
                "刮削插件 '{id}' 包含未知的 supportedTargets 类型 '{s}'"
            ))
        })?;
        if !supported_targets.contains(&target) {
            supported_targets.push(target);
        }
    }
    if supported_targets.is_empty() {
        return Err(DomainError::Validation(format!(
            "刮削插件 '{id}' 必须至少声明一个 supportedTargets"
        )));
    }

    let description = raw_meta
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let website = raw_meta
        .get("website")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let version = raw_meta
        .get("version")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("1.0.0")
        .to_string();

    Ok(JsScraperManifest {
        id,
        name,
        description,
        website,
        version,
        supported_targets,
        requires_api_key: raw_meta
            .get("requiresApiKey")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        adult: raw_meta
            .get("adult")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        webnovel_serial_only: raw_meta
            .get("webnovelSerialOnly")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        has_is_configured: raw_meta
            .get("hasIsConfigured")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        has_fetch_season_episodes: raw_meta
            .get("hasFetchSeasonEpisodes")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        sha256: compute_script_sha256(script),
    })
}

fn pick_str(obj: &serde_json::Map<String, serde_json::Value>, keys: &[&str]) -> Option<String> {
    for &k in keys {
        if let Some(v) = obj.get(k) {
            match v {
                serde_json::Value::String(s) => {
                    let t = s.trim();
                    if !t.is_empty() {
                        return Some(t.to_string());
                    }
                }
                serde_json::Value::Number(n) => return Some(n.to_string()),
                _ => {}
            }
        }
    }
    None
}

fn pick_str_preserve_newlines(
    obj: &serde_json::Map<String, serde_json::Value>,
    keys: &[&str],
) -> Option<String> {
    for &k in keys {
        if let Some(serde_json::Value::String(s)) = obj.get(k) {
            let t = s.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }
    None
}

fn pick_i32(obj: &serde_json::Map<String, serde_json::Value>, keys: &[&str]) -> Option<i32> {
    for &k in keys {
        if let Some(v) = obj.get(k) {
            if let Some(n) = v.as_i64() {
                return i32::try_from(n).ok();
            }
            if let Some(f) = v.as_f64()
                && f.is_finite()
            {
                return Some(f as i32);
            }
            if let Some(s) = v.as_str()
                && let Ok(n) = s.trim().parse::<i32>()
            {
                return Some(n);
            }
        }
    }
    None
}

fn pick_u32(obj: &serde_json::Map<String, serde_json::Value>, keys: &[&str]) -> Option<u32> {
    for &k in keys {
        if let Some(v) = obj.get(k) {
            if let Some(n) = v.as_u64() {
                return u32::try_from(n).ok();
            }
            if let Some(n) = v.as_i64()
                && n >= 0
            {
                return u32::try_from(n).ok();
            }
            if let Some(s) = v.as_str()
                && let Ok(n) = s.trim().parse::<u32>()
            {
                return Some(n);
            }
        }
    }
    None
}

fn pick_f32(obj: &serde_json::Map<String, serde_json::Value>, keys: &[&str]) -> Option<f32> {
    for &k in keys {
        if let Some(v) = obj.get(k) {
            if let Some(f) = v.as_f64()
                && f.is_finite()
            {
                return Some(f as f32);
            }
            if let Some(s) = v.as_str()
                && let Ok(f) = s.trim().parse::<f32>()
                && f.is_finite()
            {
                return Some(f);
            }
        }
    }
    None
}

fn pick_string_vec(obj: &serde_json::Map<String, serde_json::Value>, keys: &[&str]) -> Vec<String> {
    for &k in keys {
        if let Some(serde_json::Value::Array(arr)) = obj.get(k) {
            let mut out = Vec::new();
            for item in arr {
                if let Some(s) = item.as_str() {
                    let t = s.trim();
                    if !t.is_empty() && !out.iter().any(|x| x == t) {
                        out.push(t.to_string());
                    }
                }
            }
            return out;
        }
    }
    Vec::new()
}

fn pick_string_map(
    obj: &serde_json::Map<String, serde_json::Value>,
    keys: &[&str],
) -> BTreeMap<String, String> {
    for &k in keys {
        if let Some(serde_json::Value::Object(map)) = obj.get(k) {
            let mut out = BTreeMap::new();
            for (mk, mv) in map {
                let k_trim = mk.trim();
                if k_trim.is_empty() {
                    continue;
                }
                let val_str = match mv {
                    serde_json::Value::String(s) => s.trim().to_string(),
                    serde_json::Value::Number(n) => n.to_string(),
                    _ => continue,
                };
                if !val_str.is_empty() {
                    out.insert(k_trim.to_string(), val_str);
                }
            }
            return out;
        }
    }
    BTreeMap::new()
}

fn parse_candidates_json(
    value: serde_json::Value,
    manifest: &JsScraperManifest,
    default_target: ScrapeTargetKind,
) -> Vec<ScrapeCandidate> {
    let Some(arr) = value.as_array() else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let Some(external_id) = pick_str(obj, &["externalId", "external_id", "id"]) else {
            continue;
        };
        let Some(title) = pick_str(obj, &["title", "name"]) else {
            continue;
        };
        let target = pick_str(obj, &["target"])
            .and_then(|s| parse_target_kind(&s))
            .unwrap_or(default_target);
        out.push(ScrapeCandidate {
            provider_id: pick_str(obj, &["providerId", "provider_id"])
                .unwrap_or_else(|| manifest.id.clone()),
            provider_name: pick_str(obj, &["providerName", "provider_name"])
                .unwrap_or_else(|| manifest.name.clone()),
            external_id,
            target,
            title,
            subtitle: pick_str(obj, &["subtitle"]),
            year: pick_i32(obj, &["year"]),
            summary: pick_str_preserve_newlines(obj, &["summary", "description"]),
            cover_url: pick_str(obj, &["coverUrl", "cover_url", "cover"]),
            synced_lyrics: pick_str_preserve_newlines(obj, &["syncedLyrics", "synced_lyrics"]),
            plain_lyrics: pick_str_preserve_newlines(obj, &["plainLyrics", "plain_lyrics"]),
        });
    }
    out
}

fn parse_detail_json(
    value: serde_json::Value,
    manifest: &JsScraperManifest,
    external_id: &str,
    target: ScrapeTargetKind,
) -> DomainResult<ScrapedMetadata> {
    let Some(obj) = value.as_object() else {
        return Err(DomainError::Storage(format!(
            "刮削插件 '{}' fetchDetail 返回了非对象结果",
            manifest.id
        )));
    };
    let parsed_target = pick_str(obj, &["target"])
        .and_then(|s| parse_target_kind(&s))
        .or(Some(target));

    Ok(ScrapedMetadata {
        provider_id: pick_str(obj, &["providerId", "provider_id"])
            .unwrap_or_else(|| manifest.id.clone()),
        external_id: pick_str(obj, &["externalId", "external_id"])
            .unwrap_or_else(|| external_id.to_string()),
        target: parsed_target,
        title: pick_str(obj, &["title"]),
        original_title: pick_str(obj, &["originalTitle", "original_title"]),
        series_or_album: pick_str(obj, &["seriesOrAlbum", "series_or_album"]),
        creators: pick_string_vec(obj, &["creators", "authors", "artists"]),
        illustrators_or_directors: pick_string_vec(
            obj,
            &["illustratorsOrDirectors", "illustrators_or_directors"],
        ),
        cast: pick_string_vec(obj, &["cast"]),
        publisher_or_studio: pick_str(obj, &["publisherOrStudio", "publisher_or_studio"]),
        year: pick_i32(obj, &["year"]),
        published_date: pick_str(obj, &["publishedDate", "published_date"]),
        language: pick_str(obj, &["language"]),
        isbn: pick_str(obj, &["isbn"]),
        rating: pick_f32(obj, &["rating"]),
        track_or_episode_number: pick_u32(
            obj,
            &["trackOrEpisodeNumber", "track_or_episode_number"],
        ),
        disc_or_season_number: pick_u32(obj, &["discOrSeasonNumber", "disc_or_season_number"]),
        summary: pick_str_preserve_newlines(obj, &["summary", "description"]),
        show_summary: pick_str_preserve_newlines(obj, &["showSummary", "show_summary"]),
        season_title: pick_str(obj, &["seasonTitle", "season_title"]),
        season_summary: pick_str_preserve_newlines(obj, &["seasonSummary", "season_summary"]),
        season_poster_url: pick_str(obj, &["seasonPosterUrl", "season_poster_url"]),
        episode_still_url: pick_str(obj, &["episodeStillUrl", "episode_still_url"]),
        genres: pick_string_vec(obj, &["genres"]),
        tags: pick_string_vec(obj, &["tags"]),
        cover_url: pick_str(obj, &["coverUrl", "cover_url", "cover"]),
        backdrop_url: pick_str(obj, &["backdropUrl", "backdrop_url"]),
        synced_lyrics: pick_str_preserve_newlines(obj, &["syncedLyrics", "synced_lyrics"]),
        plain_lyrics: pick_str_preserve_newlines(obj, &["plainLyrics", "plain_lyrics"]),
        external_ids: pick_string_map(obj, &["externalIds", "external_ids"]),
    })
}

fn parse_season_episodes_json(
    value: serde_json::Value,
    default_season: u32,
) -> Vec<SeasonEpisodeMetadata> {
    let Some(arr) = value.as_array() else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let Some(episode_number) = pick_u32(obj, &["episodeNumber", "episode_number"]) else {
            continue;
        };
        let season_number =
            pick_u32(obj, &["seasonNumber", "season_number"]).unwrap_or(default_season);
        out.push(SeasonEpisodeMetadata {
            season_number,
            episode_number,
            title: pick_str(obj, &["title", "name"]),
            summary: pick_str_preserve_newlines(obj, &["summary", "overview"]),
            air_date: pick_str(obj, &["airDate", "air_date"]),
            still_url: pick_str(obj, &["stillUrl", "still_url"]),
            rating: pick_f32(obj, &["rating"]),
            external_id: pick_str(obj, &["externalId", "external_id", "id"]),
        });
    }
    out
}

/// QuickJS-backed implementation of [`ScraperProviderPort`].
#[derive(Clone)]
pub struct JsScraperProvider {
    manifest: Arc<JsScraperManifest>,
    script: Arc<String>,
    allow_private_ips: bool,
}

impl JsScraperProvider {
    pub fn new(script: impl Into<String>) -> DomainResult<Self> {
        Self::new_with_private_ips(script, false)
    }

    pub fn new_with_private_ips(
        script: impl Into<String>,
        allow_private_ips: bool,
    ) -> DomainResult<Self> {
        let script = script.into();
        let manifest = inspect_js_scraper_manifest(&script)?;
        Ok(Self {
            manifest: Arc::new(manifest),
            script: Arc::new(script),
            allow_private_ips,
        })
    }

    pub fn manifest(&self) -> &JsScraperManifest {
        &self.manifest
    }

    pub fn script(&self) -> &str {
        &self.script
    }

    pub fn sha256(&self) -> &str {
        &self.manifest.sha256
    }

    fn execute_method_blocking(
        &self,
        candidates: &[&[&str]],
        args: &[serde_json::Value],
        creds: &ProviderCredentials,
        max_http_requests: usize,
    ) -> DomainResult<serde_json::Value> {
        let timeout_secs = creds
            .timeout_secs
            .unwrap_or(DEFAULT_SCRAPER_TIMEOUT_SECS)
            .clamp(5, 120);
        let source_meta = build_source_meta(
            &self.manifest.id,
            &self.manifest.name,
            &self.manifest.website,
            creds.user_agent.as_deref(),
        );
        let http_cfg = HttpClientConfig {
            timeout_secs,
            allow_private_ips: self.allow_private_ips,
            proxy_url: creds
                .http_proxy
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
        };
        let sandbox_cfg = JsSandboxConfig {
            eval_timeout: Duration::from_secs(timeout_secs),
            max_http_requests,
            ..JsSandboxConfig::default()
        };
        let settings_json = credentials_to_js_json(creds);
        let mut js_ctx = make_sandbox_ctx(
            &source_meta,
            &self.script,
            &settings_json,
            http_cfg,
            sandbox_cfg,
        )?;

        let idx = js_ctx
            .find_first_v2_method(candidates)
            .map_err(|e| DomainError::Storage(format!("查询刮削插件方法失败: {e}")))?
            .ok_or_else(|| {
                DomainError::Validation(format!("刮削插件 '{}' 未实现所需方法", self.manifest.id))
            })?;

        js_ctx.call_v2_method(candidates[idx], args).map_err(|e| {
            DomainError::Storage(format!("刮削插件 '{}' 执行失败: {e}", self.manifest.id))
        })
    }
}

#[async_trait]
impl ScraperProviderPort for JsScraperProvider {
    fn descriptor(&self) -> ProviderDescriptor {
        self.manifest.to_descriptor()
    }

    fn version(&self) -> &str {
        &self.manifest.version
    }

    fn is_adult(&self) -> bool {
        self.manifest.adult || crate::config::is_adult_provider_id(&self.manifest.id)
    }

    fn is_webnovel_serial_only(&self) -> bool {
        self.manifest.webnovel_serial_only
            || crate::config::is_webnovel_serial_only_provider(&self.manifest.id)
    }

    fn is_configured(&self, creds: &ProviderCredentials) -> bool {
        if self.is_adult() && !creds.adult_scrapers_enabled() {
            return false;
        }
        if !self.manifest.has_is_configured {
            return !self.manifest.requires_api_key;
        }
        let creds_json = credentials_to_js_json(creds);
        match self.execute_method_blocking(
            &[&["isConfigured"], &["is_configured"]],
            &[creds_json],
            creds,
            0,
        ) {
            Ok(v) => v.as_bool().unwrap_or(false),
            Err(_) => false,
        }
    }

    async fn search(
        &self,
        query: &ScrapeQuery,
        creds: &ProviderCredentials,
    ) -> DomainResult<Vec<ScrapeCandidate>> {
        let this = self.clone();
        let default_target = query
            .target
            .or_else(|| self.manifest.supported_targets.first().copied())
            .unwrap_or(ScrapeTargetKind::Book);
        let creds_clone = creds.clone();
        let query_json = serde_json::json!({
            "target": query.target,
            "keyword": query.keyword,
            "artistOrAuthor": query.artist_or_author,
            "albumOrSeries": query.album_or_series,
            "year": query.year,
            "season": query.season,
            "episode": query.episode,
            "durationSecs": query.duration_secs,
            "isbn": query.isbn,
            "locale": query.locale,
            "creds": credentials_to_js_json(creds),
        });

        let raw = tokio::task::spawn_blocking(move || {
            this.execute_method_blocking(&[&["search"]], &[query_json], &creds_clone, 24)
        })
        .await
        .map_err(|e| DomainError::Storage(format!("刮削插件 search 任务异常: {e}")))??;

        Ok(parse_candidates_json(raw, &self.manifest, default_target))
    }

    async fn fetch_detail(
        &self,
        external_id: &str,
        target: ScrapeTargetKind,
        locale: &str,
        creds: &ProviderCredentials,
    ) -> DomainResult<ScrapedMetadata> {
        let this = self.clone();
        let ext_owned = external_id.to_string();
        let creds_clone = creds.clone();
        let req_json = serde_json::json!({
            "externalId": external_id,
            "target": target,
            "locale": locale,
            "creds": credentials_to_js_json(creds),
        });

        let raw = tokio::task::spawn_blocking(move || {
            this.execute_method_blocking(
                &[&["fetchDetail"], &["fetch_detail"]],
                &[req_json],
                &creds_clone,
                24,
            )
        })
        .await
        .map_err(|e| DomainError::Storage(format!("刮削插件 fetchDetail 任务异常: {e}")))??;

        parse_detail_json(raw, &self.manifest, &ext_owned, target)
    }

    async fn fetch_season_episodes(
        &self,
        external_id: &str,
        season: u32,
        locale: &str,
        creds: &ProviderCredentials,
    ) -> DomainResult<Vec<SeasonEpisodeMetadata>> {
        if !self.manifest.has_fetch_season_episodes {
            return Ok(Vec::new());
        }
        let this = self.clone();
        let creds_clone = creds.clone();
        let req_json = serde_json::json!({
            "externalId": external_id,
            "season": season,
            "locale": locale,
            "creds": credentials_to_js_json(creds),
        });

        let raw = tokio::task::spawn_blocking(move || {
            this.execute_method_blocking(
                &[&["fetchSeasonEpisodes"], &["fetch_season_episodes"]],
                &[req_json],
                &creds_clone,
                24,
            )
        })
        .await
        .map_err(|e| {
            DomainError::Storage(format!("刮削插件 fetchSeasonEpisodes 任务异常: {e}"))
        })??;

        Ok(parse_season_episodes_json(raw, season))
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use super::*;

    fn spawn_single_http_server(content_type: &'static str, body: Vec<u8>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().expect("local addr");
        std::thread::spawn(move || {
            for _ in 0..4 {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut buf = [0u8; 2048];
                let _ = stream.read(&mut buf);
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(header.as_bytes());
                let _ = stream.write_all(&body);
                let _ = stream.flush();
            }
        });
        format!("http://{addr}")
    }

    #[test]
    fn inspects_valid_and_rejects_invalid_scraper_manifests() {
        let valid = r#"
            export default defineScraper({
                id: 'demo_book',
                name: 'Demo Book',
                description: 'A demo scraper',
                website: 'https://example.com',
                version: '1.2.0',
                supportedTargets: ['book', 'comic'],
                requiresApiKey: true,
                adult: false,
                webnovelSerialOnly: true,
                isConfigured(ctx, creds) { return Boolean(creds.tmdbApiKey); },
                search(ctx, query) { return []; },
                fetchDetail(ctx, req) { return { title: 'Demo' }; },
                fetchSeasonEpisodes(ctx, req) { return []; }
            });
        "#;

        let manifest = inspect_js_scraper_manifest(valid).expect("valid manifest");
        assert_eq!(manifest.id, "demo_book");
        assert_eq!(manifest.name, "Demo Book");
        assert_eq!(manifest.version, "1.2.0");
        assert_eq!(
            manifest.supported_targets,
            vec![ScrapeTargetKind::Book, ScrapeTargetKind::Comic]
        );
        assert!(manifest.requires_api_key);
        assert!(manifest.webnovel_serial_only);
        assert!(manifest.has_is_configured);
        assert!(manifest.has_fetch_season_episodes);

        let missing_detail = r#"
            export default defineScraper({
                id: 'broken',
                name: 'Broken',
                supportedTargets: ['book'],
                search() { return []; }
            });
        "#;
        assert!(inspect_js_scraper_manifest(missing_detail).is_err());

        let bad_id = r#"
            export default defineScraper({
                id: 'Bad ID!',
                name: 'Bad',
                supportedTargets: ['book'],
                search() { return []; },
                fetchDetail() { return {}; }
            });
        "#;
        assert!(inspect_js_scraper_manifest(bad_id).is_err());
    }

    #[tokio::test]
    async fn js_scraper_executes_search_detail_episodes_and_encoding_bridges() {
        let payload = serde_json::json!({
            "id": "42",
            "title": "三体",
            "author": "刘慈欣",
            "year": 2008,
            "rating": 9.1
        });
        let base_url = spawn_single_http_server(
            "application/json; charset=utf-8",
            serde_json::to_vec(&payload).unwrap(),
        );

        let script = format!(
            r#"
            export default defineScraper({{
                id: 'mock_source',
                name: 'Mock Source',
                description: 'Loopback test scraper',
                website: '{base_url}',
                version: '2.0.0',
                supportedTargets: ['book', 'tv_show'],
                requiresApiKey: true,
                isConfigured(ctx, creds) {{
                    return Boolean(creds.extra && creds.extra.demoKey);
                }},
                search(ctx, query) {{
                    const encoded = ctx.encoding.percentEncode(query.keyword, 'gb18030');
                    const resp = ctx.http.get('{base_url}/search?q=' + encoded);
                    const data = resp.json();
                    return [{{
                        externalId: data.id,
                        target: query.target || 'book',
                        title: data.title,
                        subtitle: data.author,
                        year: data.year,
                    }}];
                }},
                fetchDetail(ctx, req) {{
                    const resp = ctx.http.get('{base_url}/detail/' + req.externalId);
                    const data = resp.json();
                    return {{
                        title: data.title,
                        creators: [data.author],
                        year: data.year,
                        rating: data.rating,
                        externalIds: {{ mock: data.id }},
                    }};
                }},
                fetchSeasonEpisodes(ctx, req) {{
                    return [{{
                        seasonNumber: req.season,
                        episodeNumber: 1,
                        title: 'Pilot',
                        airDate: '2024-01-01',
                    }}];
                }}
            }});
            "#
        );

        let provider =
            JsScraperProvider::new_with_private_ips(script, true).expect("compile js scraper");
        assert_eq!(provider.version(), "2.0.0");

        let empty_creds = ProviderCredentials::default();
        assert!(!provider.is_configured(&empty_creds));

        let mut creds = ProviderCredentials::default();
        creds.extra.insert("demoKey".into(), "secret".into());
        assert!(provider.is_configured(&creds));

        let query = ScrapeQuery {
            target: Some(ScrapeTargetKind::Book),
            keyword: "三体".into(),
            ..Default::default()
        };
        let cands = provider.search(&query, &creds).await.expect("search ok");
        assert_eq!(cands.len(), 1);
        assert_eq!(cands[0].provider_id, "mock_source");
        assert_eq!(cands[0].external_id, "42");
        assert_eq!(cands[0].title, "三体");
        assert_eq!(cands[0].year, Some(2008));

        let detail = provider
            .fetch_detail("42", ScrapeTargetKind::Book, "zh-CN", &creds)
            .await
            .expect("detail ok");
        assert_eq!(detail.title.as_deref(), Some("三体"));
        assert_eq!(detail.creators, vec!["刘慈欣"]);
        assert_eq!(
            detail.external_ids.get("mock").map(String::as_str),
            Some("42")
        );

        let eps = provider
            .fetch_season_episodes("42", 1, "zh-CN", &creds)
            .await
            .expect("episodes ok");
        assert_eq!(eps.len(), 1);
        assert_eq!(eps[0].season_number, 1);
        assert_eq!(eps[0].episode_number, 1);
        assert_eq!(eps[0].title.as_deref(), Some("Pilot"));
    }
}
