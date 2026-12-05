use std::collections::HashMap;
use std::io::Read;
use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use encoding_rs::Encoding;
use lru::LruCache;
use regex::Regex;
use reqwest::header::{COOKIE, HeaderMap, HeaderName, HeaderValue, SET_COOKIE, USER_AGENT};

use super::proxy::{filter_headers_for_target_origin, registrable_domain};
use super::ssrf::{
    SsrfSafeResolver, has_ssrf_io_error_in_chain, ssrf_blocking_redirect_policy,
    ssrf_redirect_policy, validate_target_url, validate_target_url_static,
};
use super::url_cookie::{
    HttpClientConfig, HttpFetchResult, merge_cookie_string, normalize_cookie_key, parse_legado_url,
    resolve_relative_url, try_resolve_data_url,
};
use super::{
    DEFAULT_WEBVIEW_UA, MAX_COOKIE_ENTRIES, MAX_COOKIE_TOTAL_BYTES, MAX_REDIRECT_HOPS,
    MAX_RESPONSE_BODY_BYTES,
};

fn is_timeout_error_chain(err: &std::io::Error) -> bool {
    if err.kind() == std::io::ErrorKind::TimedOut {
        return true;
    }
    let mut stack: Vec<&(dyn std::error::Error + 'static)> = Vec::new();
    if let Some(inner) = err.get_ref() {
        stack.push(inner);
    }
    if let Some(src) = std::error::Error::source(err) {
        stack.push(src);
    }
    let mut visited = 0usize;
    while let Some(cur) = stack.pop() {
        visited += 1;
        if visited > 32 {
            break;
        }
        if let Some(req_err) = cur.downcast_ref::<reqwest::Error>()
            && req_err.is_timeout()
        {
            return true;
        }
        if let Some(io_err) = cur.downcast_ref::<std::io::Error>() {
            if io_err.kind() == std::io::ErrorKind::TimedOut {
                return true;
            }
            if let Some(inner) = io_err.get_ref() {
                stack.push(inner);
            }
        }
        if let Some(src) = cur.source() {
            stack.push(src);
        }
    }
    false
}

pub fn is_forbidden_custom_header(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "host"
            | "connection"
            | "keep-alive"
            | "proxy-authenticate"
            | "proxy-authorization"
            | "te"
            | "trailer"
            | "transfer-encoding"
            | "upgrade"
            | "content-length"
    )
}

pub fn build_sanitized_headers(headers: &HashMap<String, String>) -> HeaderMap {
    let mut header_map = HeaderMap::new();
    for (k, v) in headers {
        if is_forbidden_custom_header(k) {
            continue;
        }
        if let (Ok(hn), Ok(hv)) = (
            HeaderName::from_bytes(k.as_bytes()),
            HeaderValue::from_str(v),
        ) {
            header_map.insert(hn, hv);
        }
    }
    header_map
}

pub fn decode_response_bytes(
    bytes: &[u8],
    explicit_charset: Option<&str>,
    content_type_header: Option<&str>,
) -> String {
    if let Some(cs) = explicit_charset.and_then(|s| Encoding::for_label(s.trim().as_bytes())) {
        let (cow, _, _) = cs.decode(bytes);
        return cow.into_owned();
    }

    if let Some(ct) = content_type_header
        && let Some(cs_name) = extract_charset_from_content_type(ct)
        && let Some(enc) = Encoding::for_label(cs_name.as_bytes())
    {
        let (cow, _, _) = enc.decode(bytes);
        return cow.into_owned();
    }

    // Sniff HTML <meta ... charset=...> in first 2 KiB only for absent or HTML/XML Content-Type
    if should_sniff_html_meta(content_type_header) {
        let sniff_len = bytes.len().min(2048);
        let head_ascii = String::from_utf8_lossy(&bytes[..sniff_len]).to_ascii_lowercase();
        if let Some(meta_cs) = extract_meta_charset(&head_ascii)
            && let Some(enc) = Encoding::for_label(meta_cs.as_bytes())
        {
            let (cow, _, _) = enc.decode(bytes);
            return cow.into_owned();
        }
    }

    if let Ok(utf8) = std::str::from_utf8(bytes) {
        return utf8.to_string();
    }

    let mut detector = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Allow);
    detector.feed(bytes, true);
    let enc = detector.guess(None, chardetng::Utf8Detection::Allow);
    let (cow, _, _) = enc.decode(bytes);
    cow.into_owned()
}

fn extract_charset_from_content_type(ct: &str) -> Option<String> {
    for part in ct.split(';') {
        let trimmed = part.trim();
        if let Some((k, v)) = trimmed.split_once('=')
            && k.trim().eq_ignore_ascii_case("charset")
        {
            let clean = v.trim().trim_matches(|c| c == '"' || c == '\'');
            if !clean.is_empty() {
                return Some(clean.to_string());
            }
        }
    }
    None
}

static META_CHARSET_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?is)<meta(?:\s[^>]*?)?[\s;]charset\s*=\s*['"]?\s*([a-z0-9_-]+)"#)
        .expect("valid meta charset regex")
});

fn should_sniff_html_meta(content_type_header: Option<&str>) -> bool {
    let Some(ct) = content_type_header else {
        return true;
    };
    let mime = ct
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if mime.is_empty() {
        return true;
    }
    matches!(
        mime.as_str(),
        "text/html" | "application/xhtml+xml" | "application/xml" | "text/xml"
    )
}

fn extract_meta_charset(head_lower: &str) -> Option<String> {
    for caps in META_CHARSET_RE.captures_iter(head_lower) {
        if let Some(m) = caps.get(1) {
            let label = m.as_str().trim();
            if !label.is_empty() && Encoding::for_label(label.as_bytes()).is_some() {
                return Some(label.to_string());
            }
        }
    }
    None
}

const MAX_CACHED_CLIENTS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ClientCacheKey {
    timeout_secs: u64,
    allow_private_ips: bool,
    proxy_url: Option<String>,
}

impl ClientCacheKey {
    fn from_config(config: &HttpClientConfig) -> Self {
        Self {
            timeout_secs: config.timeout_secs.max(3),
            allow_private_ips: config.allow_private_ips,
            proxy_url: config
                .proxy_url
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
        }
    }
}

static BLOCKING_CLIENT_CACHE: LazyLock<Mutex<LruCache<ClientCacheKey, reqwest::blocking::Client>>> =
    LazyLock::new(|| {
        Mutex::new(LruCache::new(
            NonZeroUsize::new(MAX_CACHED_CLIENTS).expect("MAX_CACHED_CLIENTS > 0"),
        ))
    });

static NO_REDIRECT_BLOCKING_CLIENT_CACHE: LazyLock<
    Mutex<LruCache<ClientCacheKey, reqwest::blocking::Client>>,
> = LazyLock::new(|| {
    Mutex::new(LruCache::new(
        NonZeroUsize::new(MAX_CACHED_CLIENTS).expect("MAX_CACHED_CLIENTS > 0"),
    ))
});

static ASYNC_CLIENT_CACHE: LazyLock<Mutex<LruCache<ClientCacheKey, reqwest::Client>>> =
    LazyLock::new(|| {
        Mutex::new(LruCache::new(
            NonZeroUsize::new(MAX_CACHED_CLIENTS).expect("MAX_CACHED_CLIENTS > 0"),
        ))
    });

static HTTP_CLIENT_CACHE_HITS: AtomicU64 = AtomicU64::new(0);
static HTTP_CLIENT_CACHE_MISSES: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct HttpClientCacheStats {
    pub blocking_entries: usize,
    pub no_redirect_blocking_entries: usize,
    pub async_entries: usize,
    pub hits: u64,
    pub misses: u64,
}

pub fn http_client_cache_stats() -> HttpClientCacheStats {
    HttpClientCacheStats {
        blocking_entries: BLOCKING_CLIENT_CACHE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len(),
        no_redirect_blocking_entries: NO_REDIRECT_BLOCKING_CLIENT_CACHE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len(),
        async_entries: ASYNC_CLIENT_CACHE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len(),
        hits: HTTP_CLIENT_CACHE_HITS.load(Ordering::Relaxed),
        misses: HTTP_CLIENT_CACHE_MISSES.load(Ordering::Relaxed),
    }
}

/// Returns a pooled, cached `reqwest::blocking::Client` shared across calls with identical config.
pub fn get_or_build_blocking_client(
    config: &HttpClientConfig,
) -> Result<reqwest::blocking::Client, String> {
    let key = ClientCacheKey::from_config(config);
    {
        let mut guard = BLOCKING_CLIENT_CACHE
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(client) = guard.get(&key) {
            HTTP_CLIENT_CACHE_HITS.fetch_add(1, Ordering::Relaxed);
            return Ok(client.clone());
        }
    }
    HTTP_CLIENT_CACHE_MISSES.fetch_add(1, Ordering::Relaxed);

    let has_proxy = key.proxy_url.is_some();
    let mut builder = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(key.timeout_secs))
        .connect_timeout(Duration::from_secs(key.timeout_secs.min(10)))
        .pool_max_idle_per_host(16)
        .pool_idle_timeout(Duration::from_secs(90))
        .redirect(ssrf_blocking_redirect_policy(
            key.allow_private_ips,
            has_proxy,
            MAX_REDIRECT_HOPS,
        ));
    if let Some(ref proxy) = key.proxy_url {
        let p = reqwest::Proxy::all(proxy.as_str()).map_err(|e| format!("代理配置无效: {e}"))?;
        builder = builder.proxy(p);
    } else {
        builder = builder.no_proxy();
        if !key.allow_private_ips {
            builder = builder.dns_resolver(Arc::new(SsrfSafeResolver));
        }
    }
    let client = builder
        .build()
        .map_err(|e| format!("创建 HTTP 客户端失败: {e}"))?;

    let mut guard = BLOCKING_CLIENT_CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = guard.get(&key) {
        return Ok(existing.clone());
    }
    guard.put(key, client.clone());
    Ok(client)
}

fn get_or_build_no_redirect_blocking_client(
    config: &HttpClientConfig,
) -> Result<reqwest::blocking::Client, String> {
    let key = ClientCacheKey::from_config(config);
    {
        let mut guard = NO_REDIRECT_BLOCKING_CLIENT_CACHE
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(client) = guard.get(&key) {
            HTTP_CLIENT_CACHE_HITS.fetch_add(1, Ordering::Relaxed);
            return Ok(client.clone());
        }
    }
    HTTP_CLIENT_CACHE_MISSES.fetch_add(1, Ordering::Relaxed);

    let mut builder = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(key.timeout_secs))
        .connect_timeout(Duration::from_secs(key.timeout_secs.min(10)))
        .pool_max_idle_per_host(16)
        .pool_idle_timeout(Duration::from_secs(90))
        .redirect(reqwest::redirect::Policy::none());
    if let Some(ref proxy) = key.proxy_url {
        let p = reqwest::Proxy::all(proxy.as_str()).map_err(|e| format!("代理配置无效: {e}"))?;
        builder = builder.proxy(p);
    } else {
        builder = builder.no_proxy();
        if !key.allow_private_ips {
            builder = builder.dns_resolver(Arc::new(SsrfSafeResolver));
        }
    }
    let client = builder
        .build()
        .map_err(|e| format!("创建 HTTP 客户端失败: {e}"))?;

    let mut guard = NO_REDIRECT_BLOCKING_CLIENT_CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = guard.get(&key) {
        return Ok(existing.clone());
    }
    guard.put(key, client.clone());
    Ok(client)
}

/// Returns a pooled, cached async `reqwest::Client` for cover proxy & async fetches.
pub fn get_or_build_async_client(
    timeout_secs: u64,
    allow_private_ips: bool,
    proxy_url: Option<&str>,
) -> Result<reqwest::Client, String> {
    let key = ClientCacheKey {
        timeout_secs: timeout_secs.max(3),
        allow_private_ips,
        proxy_url: proxy_url
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
    };
    {
        let mut guard = ASYNC_CLIENT_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(client) = guard.get(&key) {
            HTTP_CLIENT_CACHE_HITS.fetch_add(1, Ordering::Relaxed);
            return Ok(client.clone());
        }
    }
    HTTP_CLIENT_CACHE_MISSES.fetch_add(1, Ordering::Relaxed);

    let has_proxy = key.proxy_url.is_some();
    // When an outbound proxy is configured, `SsrfSafeResolver` cannot intercept proxy-side DNS;
    // enforce DNS-resolving SSRF validation on every redirect hop to prevent proxied redirect SSRF.
    let redirect_policy = if has_proxy {
        ssrf_blocking_redirect_policy(key.allow_private_ips, true, MAX_REDIRECT_HOPS)
    } else {
        ssrf_redirect_policy(key.allow_private_ips, MAX_REDIRECT_HOPS)
    };
    let mut builder = reqwest::Client::builder()
        .timeout(Duration::from_secs(key.timeout_secs))
        .connect_timeout(Duration::from_secs(key.timeout_secs.min(10)))
        .user_agent(DEFAULT_WEBVIEW_UA)
        .pool_max_idle_per_host(16)
        .pool_idle_timeout(Duration::from_secs(90))
        .redirect(redirect_policy);
    if let Some(ref proxy) = key.proxy_url {
        let p = reqwest::Proxy::all(proxy.as_str()).map_err(|e| format!("代理配置无效: {e}"))?;
        builder = builder.proxy(p);
    } else {
        builder = builder.no_proxy();
        if !key.allow_private_ips {
            builder = builder.dns_resolver(Arc::new(SsrfSafeResolver));
        }
    }
    let client = builder
        .build()
        .map_err(|e| format!("创建异步 HTTP 客户端失败: {e}"))?;

    let mut guard = ASYNC_CLIENT_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = guard.get(&key) {
        return Ok(existing.clone());
    }
    guard.put(key, client.clone());
    Ok(client)
}

#[derive(Debug, Clone)]
enum BlockingClientMode {
    LazyPool,
    Offline,
    #[cfg(test)]
    Fixed(reqwest::blocking::Client),
}

#[derive(Clone)]
pub struct LegadoHttpClient {
    mode: BlockingClientMode,
    config: HttpClientConfig,
    cookies: Arc<Mutex<HashMap<String, String>>>,
    default_headers: HashMap<String, String>,
    enabled_cookie_jar: bool,
}

impl LegadoHttpClient {
    /// Creates a zero-network `LegadoHttpClient` safe to construct and drop inside async contexts.
    pub fn new_offline(cookies: Arc<Mutex<HashMap<String, String>>>) -> Self {
        Self {
            mode: BlockingClientMode::Offline,
            config: HttpClientConfig::default(),
            cookies,
            default_headers: HashMap::new(),
            enabled_cookie_jar: false,
        }
    }

    pub fn new(
        config: HttpClientConfig,
        cookies: Arc<Mutex<HashMap<String, String>>>,
        default_header_json: Option<&str>,
        enabled_cookie_jar: bool,
    ) -> Result<Self, String> {
        if let Some(proxy) = config
            .proxy_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            reqwest::Proxy::all(proxy).map_err(|e| format!("代理配置无效: {e}"))?;
        }

        let mut default_headers = HashMap::new();
        if let Some(raw) = default_header_json
            && let Ok(serde_json::Value::Object(map)) = serde_json::from_str(raw.trim())
        {
            for (k, v) in map {
                if let Some(s) = v.as_str() {
                    default_headers.insert(k, s.to_string());
                } else {
                    default_headers.insert(k, v.to_string());
                }
            }
        }

        Ok(Self {
            mode: BlockingClientMode::LazyPool,
            config,
            cookies,
            default_headers,
            enabled_cookie_jar,
        })
    }

    #[cfg(test)]
    pub(super) fn with_blocking_client_for_test(
        client: reqwest::blocking::Client,
        config: HttpClientConfig,
    ) -> Self {
        Self {
            mode: BlockingClientMode::Fixed(client),
            config,
            cookies: Arc::new(Mutex::new(HashMap::new())),
            default_headers: HashMap::new(),
            enabled_cookie_jar: false,
        }
    }

    pub fn get_cookie_header(&self, url_or_domain: &str) -> String {
        let guard = self.cookies.lock().unwrap_or_else(|e| e.into_inner());
        lookup_cookie_in_jar(&guard, url_or_domain)
    }

    pub fn set_cookie(&self, url_or_domain: &str, cookie_val: &str) -> bool {
        let req_host = normalize_cookie_key(url_or_domain);
        if req_host.is_empty() {
            return false;
        }
        let Some((target_domain, updates)) = parse_cookie_mutations(&req_host, cookie_val) else {
            return true;
        };
        let mut guard = self.cookies.lock().unwrap_or_else(|e| e.into_inner());
        apply_cookie_mutations_to_jar(&mut guard, &target_domain, &updates)
    }

    pub fn apply_set_cookie_header(&self, request_url: &str, raw_set_cookie: &str) -> bool {
        let req_host = normalize_cookie_key(request_url);
        if req_host.is_empty() {
            return false;
        }
        let Some((target_domain, mutation)) =
            parse_single_set_cookie_header(&req_host, raw_set_cookie)
        else {
            return false;
        };
        let mut guard = self.cookies.lock().unwrap_or_else(|e| e.into_inner());
        apply_cookie_mutations_to_jar(&mut guard, &target_domain, std::slice::from_ref(&mutation))
    }

    pub fn remove_cookie(&self, url_or_domain: &str) {
        let key = normalize_cookie_key(url_or_domain);
        let mut guard = self.cookies.lock().unwrap_or_else(|e| e.into_inner());
        guard.remove(&key);
    }

    pub fn clear_all_cookies(&self) {
        let mut guard = self.cookies.lock().unwrap_or_else(|e| e.into_inner());
        guard.clear();
    }

    pub fn fetch(&self, raw_url: &str, base_url: &str) -> Result<HttpFetchResult, String> {
        self.fetch_with_timeout(raw_url, base_url, None)
    }

    pub fn fetch_with_timeout(
        &self,
        raw_url: &str,
        base_url: &str,
        timeout_override: Option<Duration>,
    ) -> Result<HttpFetchResult, String> {
        self.fetch_once(raw_url, base_url, timeout_override)
            .map_err(|(msg, _)| msg)
    }

    pub fn fetch_with_timeout_resilient(
        &self,
        raw_url: &str,
        base_url: &str,
        timeout_override: Option<Duration>,
        max_retries: usize,
        cancel_flag: Option<&AtomicBool>,
    ) -> Result<HttpFetchResult, String> {
        let parsed = parse_legado_url(raw_url);
        let method_str = parsed
            .options
            .method
            .as_deref()
            .unwrap_or("GET")
            .trim()
            .to_ascii_uppercase();
        let is_idempotent = matches!(method_str.as_str(), "GET" | "HEAD")
            && !parsed.url.trim().starts_with("data:");
        let allowed_retries = if is_idempotent { max_retries } else { 0 };
        let start = Instant::now();

        let mut attempt = 0usize;
        loop {
            if cancel_flag.is_some_and(|f| f.load(Ordering::Relaxed)) {
                return Err("执行已取消 (interrupted)".into());
            }
            let remaining_override = timeout_override.map(|t| t.saturating_sub(start.elapsed()));
            if let Some(rem) = remaining_override
                && rem.is_zero()
            {
                return Err("执行超过单次操作总超时上限 (interrupted)".into());
            }

            match self.fetch_once(raw_url, base_url, remaining_override) {
                Ok(res) => {
                    let transient_status = matches!(res.status, 408 | 429 | 500 | 502 | 503 | 504);
                    if transient_status && attempt < allowed_retries {
                        let post_remaining =
                            timeout_override.map(|t| t.saturating_sub(start.elapsed()));
                        let has_budget =
                            post_remaining.is_none_or(|rem| rem >= Duration::from_secs(4));
                        if has_budget {
                            attempt += 1;
                            if !sleep_with_cancel(Duration::from_millis(300), cancel_flag) {
                                return Err("执行已取消 (interrupted)".into());
                            }
                            continue;
                        }
                    }
                    return Ok(res);
                }
                Err((msg, retriable)) => {
                    if retriable && attempt < allowed_retries {
                        let post_remaining =
                            timeout_override.map(|t| t.saturating_sub(start.elapsed()));
                        let has_budget =
                            post_remaining.is_none_or(|rem| rem >= Duration::from_secs(4));
                        if has_budget {
                            attempt += 1;
                            if !sleep_with_cancel(Duration::from_millis(300), cancel_flag) {
                                return Err("执行已取消 (interrupted)".into());
                            }
                            continue;
                        }
                    }
                    return Err(msg);
                }
            }
        }
    }

    fn fetch_once(
        &self,
        raw_url: &str,
        base_url: &str,
        timeout_override: Option<Duration>,
    ) -> Result<HttpFetchResult, (String, bool)> {
        let parsed = parse_legado_url(raw_url);
        if let Some(res) = try_resolve_data_url(&parsed) {
            return res.map_err(|m| (m, false));
        }

        let resolved_url = resolve_relative_url(&parsed.url, base_url);
        let has_proxy = self
            .config
            .proxy_url
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty());
        // When no proxy is configured, static validation runs upfront and DNS resolution & IP
        // checks execute once inside `SsrfSafeResolver` to prevent DNS rebinding TOCTOU.
        // When `proxy_url` is configured, `reqwest` delegates connection setup to the proxy, so
        // full DNS-resolving SSRF validation must run upfront before dispatching to the proxy.
        let validated = if has_proxy {
            validate_target_url(&resolved_url, self.config.allow_private_ips)
        } else {
            validate_target_url_static(&resolved_url, self.config.allow_private_ips)
        }
        .map_err(|m| (m, false))?;

        let method_str = parsed
            .options
            .method
            .as_deref()
            .unwrap_or("GET")
            .trim()
            .to_ascii_uppercase();
        let method =
            reqwest::Method::from_bytes(method_str.as_bytes()).unwrap_or(reqwest::Method::GET);

        let mut base_headers = build_sanitized_headers(&self.default_headers);
        let mut has_ua = base_headers.contains_key(USER_AGENT);
        let mut has_explicit_cookie = base_headers.contains_key(COOKIE);

        if let Some(serde_json::Value::Object(map)) = &parsed.options.headers {
            for (k, v) in map {
                if is_forbidden_custom_header(k) {
                    continue;
                }
                let val_str = match v {
                    serde_json::Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                if let (Ok(hn), Ok(hv)) = (
                    HeaderName::from_bytes(k.as_bytes()),
                    HeaderValue::from_str(&val_str),
                ) {
                    if hn == USER_AGENT {
                        has_ua = true;
                    }
                    if hn == COOKIE {
                        has_explicit_cookie = true;
                    }
                    base_headers.insert(hn, hv);
                }
            }
        }

        if !has_ua {
            base_headers.insert(USER_AGENT, HeaderValue::from_static(DEFAULT_WEBVIEW_UA));
        }

        let initial_body: Option<String> =
            if method != reqwest::Method::GET && method != reqwest::Method::HEAD {
                match parsed.options.body.as_ref() {
                    Some(serde_json::Value::String(s)) => Some(s.clone()),
                    Some(serde_json::Value::Null) | None => None,
                    Some(other) => Some(other.to_string()),
                }
            } else {
                None
            };

        let (client, manual_redirects) = match &self.mode {
            BlockingClientMode::LazyPool => (
                get_or_build_no_redirect_blocking_client(&self.config).map_err(|m| (m, false))?,
                true,
            ),
            BlockingClientMode::Offline => {
                return Err(("当前处于零网络校验模式，禁止发起 HTTP 请求".into(), false));
            }
            #[cfg(test)]
            BlockingClientMode::Fixed(c) => (c.clone(), false),
        };

        let start = Instant::now();
        let initial_url = validated.clone();
        let mut cur_url = validated;
        let mut cur_method = method;
        let mut cur_body = initial_body;
        let mut collected_set_cookies: Vec<String> = Vec::new();
        let mut hop = 0usize;

        let mut resp = loop {
            if hop > 0 {
                cur_url = if has_proxy {
                    validate_target_url(cur_url.as_str(), self.config.allow_private_ips)
                } else {
                    validate_target_url_static(cur_url.as_str(), self.config.allow_private_ips)
                }
                .map_err(|m| (m, false))?;
            }

            let mut hop_headers = if hop == 0 {
                base_headers.clone()
            } else {
                let mut filtered = filter_headers_for_target_origin(
                    initial_url.as_str(),
                    cur_url.as_str(),
                    &base_headers,
                );
                if cur_body.is_none() {
                    filtered.remove(reqwest::header::CONTENT_TYPE);
                }
                filtered
            };

            let hop_has_cookie = if hop == 0 {
                has_explicit_cookie
            } else {
                hop_headers.contains_key(COOKIE)
            };
            if self.enabled_cookie_jar && !hop_has_cookie {
                let ck = self.get_cookie_header(cur_url.as_str());
                if !ck.is_empty()
                    && let Ok(hv) = HeaderValue::from_str(&ck)
                {
                    hop_headers.insert(COOKIE, hv);
                }
            }

            let mut req = client
                .request(cur_method.clone(), cur_url.clone())
                .headers(hop_headers);
            if let Some(override_timeout) = timeout_override {
                let rem = override_timeout.saturating_sub(start.elapsed());
                if rem.is_zero() {
                    return Err((format!("请求 '{resolved_url}' 超时"), true));
                }
                let clamped = rem
                    .min(Duration::from_secs(self.config.timeout_secs.max(1)))
                    .max(Duration::from_millis(100));
                req = req.timeout(clamped);
            }
            if let Some(ref body_str) = cur_body {
                req = req.body(body_str.clone());
            }

            let hop_resp = req.send().map_err(|e| {
                let retriable = is_transient_blocking_send_error(&e);
                let msg = if e.is_timeout() {
                    format!("请求 '{resolved_url}' 超时: {e}")
                } else {
                    format!("请求 '{resolved_url}' 失败: {e}")
                };
                (msg, retriable)
            })?;

            for val in hop_resp.headers().get_all(SET_COOKIE) {
                if let Ok(raw_sc) = val.to_str() {
                    collected_set_cookies.push(raw_sc.to_string());
                    if self.enabled_cookie_jar {
                        self.apply_set_cookie_header(cur_url.as_str(), raw_sc);
                    }
                }
            }

            let status_u16 = hop_resp.status().as_u16();
            if manual_redirects
                && matches!(status_u16, 301 | 302 | 303 | 307 | 308)
                && let Some(loc_val) = hop_resp.headers().get(reqwest::header::LOCATION)
                && let Ok(loc_str) = loc_val.to_str()
                && !loc_str.trim().is_empty()
            {
                if hop >= MAX_REDIRECT_HOPS {
                    return Err((
                        format!("重定向次数超过上限 ({MAX_REDIRECT_HOPS}): '{resolved_url}'"),
                        false,
                    ));
                }
                let next_url = cur_url
                    .join(loc_str.trim())
                    .map_err(|e| (format!("无效的重定向地址 '{loc_str}': {e}"), false))?;
                if cur_url.scheme().eq_ignore_ascii_case("https")
                    && next_url.scheme().eq_ignore_ascii_case("http")
                {
                    return Err(("禁止从 HTTPS 降级重定向至 HTTP".into(), false));
                }
                if status_u16 == 303
                    || (matches!(status_u16, 301 | 302)
                        && cur_method != reqwest::Method::GET
                        && cur_method != reqwest::Method::HEAD)
                {
                    cur_method = reqwest::Method::GET;
                    cur_body = None;
                }
                cur_url = next_url;
                hop += 1;
                continue;
            }

            break hop_resp;
        };

        let final_url = resp.url().to_string();
        let status = resp.status().as_u16();
        let ct_header = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);

        let mut resp_headers = HashMap::new();
        for (k, v) in resp.headers() {
            if let Ok(s) = v.to_str() {
                if k == SET_COOKIE {
                    resp_headers.insert(k.as_str().to_ascii_lowercase(), s.to_string());
                } else {
                    let key_lower = k.as_str().to_ascii_lowercase();
                    resp_headers
                        .entry(key_lower)
                        .and_modify(|existing| {
                            existing.push_str(", ");
                            existing.push_str(s);
                        })
                        .or_insert_with(|| s.to_string());
                }
            }
        }

        if let Some(content_len) = resp.content_length()
            && content_len > MAX_RESPONSE_BODY_BYTES as u64
        {
            return Err((
                format!(
                    "响应体超过最大限制 ({}MB): '{resolved_url}'",
                    MAX_RESPONSE_BODY_BYTES / (1024 * 1024)
                ),
                false,
            ));
        }

        let mut raw_bytes = Vec::new();
        resp.by_ref()
            .take((MAX_RESPONSE_BODY_BYTES as u64) + 1)
            .read_to_end(&mut raw_bytes)
            .map_err(|e| {
                let retriable = !has_ssrf_io_error_in_chain(&e);
                let msg = if is_timeout_error_chain(&e) {
                    format!("读取响应体超时 '{resolved_url}': {e}")
                } else {
                    format!("读取响应体失败 '{resolved_url}': {e}")
                };
                (msg, retriable)
            })?;
        if raw_bytes.len() > MAX_RESPONSE_BODY_BYTES {
            return Err((
                format!(
                    "响应体超过最大限制 ({}MB): '{resolved_url}'",
                    MAX_RESPONSE_BODY_BYTES / (1024 * 1024)
                ),
                false,
            ));
        }

        if let Some(enc) = resp_headers
            .get("content-encoding")
            .map(|s| s.trim().to_ascii_lowercase())
            && matches!(enc.as_str(), "gzip" | "x-gzip" | "deflate")
            && !raw_bytes.is_empty()
            && let Ok(decompressed) =
                crate::plugin_v2::decompress_bounded(&raw_bytes, &enc, MAX_RESPONSE_BODY_BYTES)
        {
            raw_bytes = decompressed;
        }

        let body = decode_response_bytes(
            &raw_bytes,
            parsed.options.charset.as_deref(),
            ct_header.as_deref(),
        );

        Ok(HttpFetchResult {
            final_url,
            status,
            body,
            raw_bytes,
            headers: resp_headers,
            set_cookies: collected_set_cookies,
        })
    }
}

#[derive(Debug, Clone)]
enum CookieMutation {
    Upsert(String, String),
    Delete(String),
}

fn is_cookie_attribute_name(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "domain"
            | "path"
            | "expires"
            | "max-age"
            | "samesite"
            | "priority"
            | "partitioned"
            | "httponly"
            | "secure"
    )
}

fn validate_cookie_domain_override(req_host: &str, raw_domain_attr: &str) -> Option<String> {
    let clean = raw_domain_attr
        .trim()
        .trim_start_matches('.')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if clean.is_empty() {
        return None;
    }
    if clean == req_host {
        return Some(clean);
    }
    // Reject bare public suffixes (e.g. `co.uk`, `github.io`, `com`) and IP literals.
    registrable_domain(&clean)?;
    if req_host.len() > clean.len()
        && req_host.ends_with(&clean)
        && req_host.as_bytes()[req_host.len() - clean.len() - 1] == b'.'
    {
        Some(clean)
    } else {
        None
    }
}

fn is_expired_cookie_date(raw_expires: &str) -> bool {
    let trimmed = raw_expires.trim();
    if trimmed.is_empty() {
        return false;
    }
    if let Ok(ts) = jiff::fmt::rfc2822::parse(trimmed) {
        return ts.timestamp() <= jiff::Timestamp::now();
    }
    // Common HTTP-date epoch tombstones (`Thu, 01-Jan-1970 00:00:00 GMT` with hyphenated date)
    let lower = trimmed.to_ascii_lowercase();
    lower.contains("1970") || lower.contains("1969") || lower.contains("-70 ")
}

fn parse_single_set_cookie_header(
    req_host: &str,
    raw_set_cookie: &str,
) -> Option<(String, CookieMutation)> {
    let mut parts = raw_set_cookie.split(';');
    let first = parts.next()?.trim();
    let (raw_name, raw_val) = first.split_once('=')?;
    let name = raw_name.trim();
    if name.is_empty() || is_cookie_attribute_name(name) {
        return None;
    }
    let val = raw_val.trim();

    let mut target_domain = req_host.to_string();
    let mut expired = false;

    for attr in parts {
        let trimmed = attr.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some((ak, av)) = trimmed.split_once('=') {
            let attr_key = ak.trim().to_ascii_lowercase();
            let attr_val = av.trim();
            match attr_key.as_str() {
                "domain" => {
                    target_domain = validate_cookie_domain_override(req_host, attr_val)?;
                }
                "max-age" if attr_val.parse::<i64>().is_ok_and(|secs| secs <= 0) => {
                    expired = true;
                }
                "expires" if is_expired_cookie_date(attr_val) => {
                    expired = true;
                }
                _ => {}
            }
        }
    }

    let mutation = if expired {
        CookieMutation::Delete(name.to_string())
    } else {
        CookieMutation::Upsert(name.to_string(), val.to_string())
    };
    Some((target_domain, mutation))
}

fn parse_cookie_mutations(
    req_host: &str,
    cookie_val: &str,
) -> Option<(String, Vec<CookieMutation>)> {
    let mut target_domain = req_host.to_string();
    let mut pairs: Vec<(String, String)> = Vec::new();
    let mut expired = false;

    for seg in cookie_val.split(';') {
        let trimmed = seg.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim();
            let val = v.trim();
            if key.is_empty() {
                continue;
            }
            let lower = key.to_ascii_lowercase();
            match lower.as_str() {
                "domain" => {
                    target_domain = validate_cookie_domain_override(req_host, val)?;
                }
                "max-age" if val.parse::<i64>().is_ok_and(|secs| secs <= 0) => {
                    expired = true;
                }
                "expires" if is_expired_cookie_date(val) => {
                    expired = true;
                }
                _ if is_cookie_attribute_name(&lower) => {}
                _ => {
                    if let Some(slot) = pairs.iter_mut().find(|(ek, _)| ek == key) {
                        slot.1 = val.to_string();
                    } else {
                        pairs.push((key.to_string(), val.to_string()));
                    }
                }
            }
        }
    }

    if pairs.is_empty() {
        return None;
    }

    let mutations = if expired && pairs.len() == 1 {
        vec![CookieMutation::Delete(pairs.remove(0).0)]
    } else {
        pairs
            .into_iter()
            .map(|(k, v)| CookieMutation::Upsert(k, v))
            .collect()
    };
    Some((target_domain, mutations))
}

fn apply_cookie_mutations_to_jar(
    jar: &mut HashMap<String, String>,
    domain: &str,
    mutations: &[CookieMutation],
) -> bool {
    let existing = jar.get(domain).cloned().unwrap_or_default();
    let mut pairs: Vec<(String, String)> = Vec::new();
    for part in existing.split(';') {
        if let Some((k, v)) = part.trim().split_once('=') {
            let kt = k.trim();
            if !kt.is_empty() {
                pairs.push((kt.to_string(), v.trim().to_string()));
            }
        }
    }

    for m in mutations {
        match m {
            CookieMutation::Upsert(k, v) => {
                if let Some(slot) = pairs.iter_mut().find(|(ek, _)| ek == k) {
                    slot.1 = v.clone();
                } else {
                    pairs.push((k.clone(), v.clone()));
                }
            }
            CookieMutation::Delete(k) => {
                pairs.retain(|(ek, _)| ek != k);
            }
        }
    }

    if pairs.is_empty() {
        jar.remove(domain);
        return true;
    }

    let merged = pairs
        .into_iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("; ");

    let is_new = !jar.contains_key(domain);
    if is_new && jar.len() >= MAX_COOKIE_ENTRIES {
        return false;
    }
    let current_bytes: usize = jar.iter().map(|(k, v)| k.len() + v.len()).sum();
    let old_entry_bytes = if is_new {
        0
    } else {
        domain.len() + existing.len()
    };
    let new_total = current_bytes
        .saturating_sub(old_entry_bytes)
        .saturating_add(domain.len())
        .saturating_add(merged.len());
    if new_total > MAX_COOKIE_TOTAL_BYTES {
        return false;
    }

    jar.insert(domain.to_string(), merged);
    true
}

pub fn lookup_cookie_in_jar(cookies: &HashMap<String, String>, url_or_domain: &str) -> String {
    let key = normalize_cookie_key(url_or_domain);
    if key.is_empty() {
        return String::new();
    }

    // Collect parent-domain and exact-host matches (never child -> parent), ordered from
    // least-specific parent to most-specific host so subdomain cookies override same-name
    // parent cookies while preserving non-overlapping parent session cookies.
    let mut matched_entries: Vec<(&str, &str)> = Vec::new();
    for (stored_host, val) in cookies.iter() {
        let clean_stored = stored_host.trim_start_matches('.');
        if clean_stored.is_empty() || val.trim().is_empty() {
            continue;
        }
        let is_match = clean_stored == key
            || (key.len() > clean_stored.len()
                && key.ends_with(clean_stored)
                && key.as_bytes()[key.len() - clean_stored.len() - 1] == b'.');
        if is_match {
            matched_entries.push((clean_stored, val.as_str()));
        }
    }

    if matched_entries.is_empty() {
        return String::new();
    }

    matched_entries.sort_by(|(a_host, _), (b_host, _)| {
        a_host
            .len()
            .cmp(&b_host.len())
            .then_with(|| a_host.cmp(b_host))
    });

    let mut merged = String::new();
    for (_, val) in matched_entries {
        merged = merge_cookie_string(&merged, val);
    }
    merged
}

fn is_transient_blocking_send_error(err: &reqwest::Error) -> bool {
    if err.is_redirect() || err.is_builder() {
        return false;
    }
    if has_ssrf_io_error_in_chain(err) {
        return false;
    }
    err.is_timeout() || err.is_connect() || err.is_body() || err.is_request()
}

fn sleep_with_cancel(total: Duration, cancel_flag: Option<&AtomicBool>) -> bool {
    let step = Duration::from_millis(50);
    let mut elapsed = Duration::ZERO;
    while elapsed < total {
        if cancel_flag.is_some_and(|f| f.load(Ordering::Relaxed)) {
            return false;
        }
        let d = step.min(total - elapsed);
        std::thread::sleep(d);
        elapsed += d;
    }
    !cancel_flag.is_some_and(|f| f.load(Ordering::Relaxed))
}
