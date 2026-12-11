mod bridge;
mod convert;

#[cfg(test)]
mod tests;

use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};

use lru::LruCache;
use rquickjs::{CatchResultExt, Context, Function, Module, Runtime, Value, WriteOptions};
use sha2::{Digest, Sha256};

use crate::http::LegadoHttpClient;
use crate::model::{ExecutionDiagnostics, SourceMetadata, SourceRuntimeState};

use self::convert::{js_value_to_json_strict, sloppy_eval_options};

pub const DEFAULT_JS_MEMORY_LIMIT_BYTES: usize = 64 * 1024 * 1024;
// Keep QuickJS stack cap well below Linux's default 2 MiB Rust/Tokio worker thread stack
// so deep JS recursion raises a catchable InternalError instead of triggering OS SIGSEGV.
pub const DEFAULT_JS_MAX_STACK_BYTES: usize = 384 * 1024;

pub const MAX_PERSISTENT_CACHE_ENTRIES: usize = 512;
pub const MAX_PERSISTENT_CACHE_BYTES: usize = 1024 * 1024;
pub const MAX_JS_HTTP_REQUESTS: usize = 32;

#[derive(Debug, Clone)]
pub struct JsSandboxConfig {
    pub memory_limit_bytes: usize,
    pub max_stack_bytes: usize,
    pub eval_timeout: Duration,
    pub max_http_requests: usize,
    pub max_persistent_cache_entries: usize,
    pub max_persistent_cache_bytes: usize,
}

impl Default for JsSandboxConfig {
    fn default() -> Self {
        Self {
            memory_limit_bytes: DEFAULT_JS_MEMORY_LIMIT_BYTES,
            max_stack_bytes: DEFAULT_JS_MAX_STACK_BYTES,
            eval_timeout: Duration::from_secs(45),
            max_http_requests: MAX_JS_HTTP_REQUESTS,
            max_persistent_cache_entries: MAX_PERSISTENT_CACHE_ENTRIES,
            max_persistent_cache_bytes: MAX_PERSISTENT_CACHE_BYTES,
        }
    }
}

impl JsSandboxConfig {
    pub fn with_timeout(eval_timeout: Duration) -> Self {
        Self {
            eval_timeout,
            ..Self::default()
        }
    }
}

static PROCESS_EPOCH: LazyLock<Instant> = LazyLock::new(Instant::now);

#[inline]
pub fn now_mono_ms() -> u64 {
    PROCESS_EPOCH.elapsed().as_millis() as u64
}

#[derive(Clone)]
pub(super) struct SharedBridgeState {
    pub(super) http: LegadoHttpClient,
    pub(super) runtime_state: Arc<Mutex<SourceRuntimeState>>,
    pub(super) diagnostics: Arc<Mutex<ExecutionDiagnostics>>,
    pub(super) source_url: String,
    pub(super) op_deadline_ms: Arc<AtomicU64>,
    pub(super) cancel_flag: Arc<AtomicBool>,
    pub(super) http_req_count: Arc<AtomicUsize>,
    pub(super) sandbox: JsSandboxConfig,
}

pub(super) fn format_caught_js_error(prefix: &str, err: rquickjs::CaughtError<'_>) -> String {
    match err {
        rquickjs::CaughtError::Exception(ex) => {
            let name = ex
                .as_object()
                .get::<_, Option<String>>("name")
                .ok()
                .flatten()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Error".to_string());
            let msg = ex.message().unwrap_or_default();
            let stack = ex.stack().unwrap_or_default();
            if stack.trim().is_empty() {
                format!("{prefix}: {name}: {msg}")
            } else {
                format!("{prefix}: {name}: {msg}\n{stack}")
            }
        }
        other => format!("{prefix}: {other}"),
    }
}

const MAX_CACHED_PLUGIN_BYTECODES: usize = 128;

type BytecodeBlob = Arc<Vec<u8>>;
type PluginBytecodeLru = LruCache<[u8; 32], BytecodeBlob>;

static V2_BOOTSTRAP_BYTECODE: OnceLock<Vec<u8>> = OnceLock::new();
static PLUGIN_BYTECODE_CACHE: LazyLock<Mutex<PluginBytecodeLru>> = LazyLock::new(|| {
    Mutex::new(LruCache::new(
        NonZeroUsize::new(MAX_CACHED_PLUGIN_BYTECODES).expect("MAX_CACHED_PLUGIN_BYTECODES > 0"),
    ))
});
static JS_BYTECODE_HITS: AtomicU64 = AtomicU64::new(0);
static JS_BYTECODE_MISSES: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct JsBytecodeCacheStats {
    pub cached_modules: usize,
    pub hits: u64,
    pub misses: u64,
}

pub fn js_bytecode_cache_stats() -> JsBytecodeCacheStats {
    JsBytecodeCacheStats {
        cached_modules: PLUGIN_BYTECODE_CACHE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len(),
        hits: JS_BYTECODE_HITS.load(Ordering::Relaxed),
        misses: JS_BYTECODE_MISSES.load(Ordering::Relaxed),
    }
}

const V2_BOOTSTRAP_JS: &str = r#"
globalThis.__x_v2_plugin = null;
globalThis.definePlugin = function(def) {
    globalThis.__x_v2_plugin = def;
    return def;
};
globalThis.defineScraper = globalThis.definePlugin;
(function() {
    var __srcUrl = String(globalThis.__x_v2_init_src_url || '');
    var settingsObj = Object.freeze(JSON.parse(String(globalThis.__x_v2_init_settings_json || '{}')));
    delete globalThis.__x_v2_init_src_url;
    delete globalThis.__x_v2_init_settings_json;

    function formatLogArgs(args) {
        var parts = [];
        for (var i = 0; i < args.length; i++) {
            var a = args[i];
            if (a == null) {
                parts.push(String(a));
            } else if (a instanceof Error) {
                parts.push(a.stack ? String(a.stack) : ((a.name || 'Error') + ': ' + (a.message || '')));
            } else if (typeof a === 'object') {
                try {
                    parts.push(JSON.stringify(a));
                } catch (_err) {
                    parts.push(Object.prototype.toString.call(a));
                }
            } else {
                parts.push(String(a));
            }
        }
        return parts.join(' ');
    }
    globalThis.console = {
        log: function() { __x_log(formatLogArgs(arguments)); },
        warn: function() { __x_log(formatLogArgs(arguments)); },
        error: function() { __x_log(formatLogArgs(arguments)); }
    };
    function buildQueryString(query) {
        if (!query || typeof query !== 'object') return '';
        var pairs = [];
        var keys = Object.keys(query);
        for (var i = 0; i < keys.length; i++) {
            var k = keys[i];
            var v = query[k];
            if (v === undefined || v === null) continue;
            pairs.push(encodeURIComponent(k) + '=' + encodeURIComponent(String(v)));
        }
        return pairs.join('&');
    }
    function appendQuery(url, query) {
        var qs = buildQueryString(query);
        if (!qs) return url;
        return url + (url.indexOf('?') >= 0 ? '&' : '?') + qs;
    }
    function findHeaderCaseInsensitive(headers, target) {
        var lower = target.toLowerCase();
        var keys = Object.keys(headers);
        for (var i = 0; i < keys.length; i++) {
            if (keys[i].toLowerCase() === lower) return keys[i];
        }
        return null;
    }
    var httpApi = {
        request: function(opts) {
            if (typeof opts === 'string') opts = { url: opts };
            opts = opts || {};
            var rawUrl = appendQuery(String(opts.url || ''), opts.query);
            var method = String(opts.method || 'GET').toUpperCase();
            var headers = Object.assign({}, opts.headers || {});
            var bodyStr = undefined;
            if (opts.form && typeof opts.form === 'object') {
                bodyStr = buildQueryString(opts.form);
                if (!findHeaderCaseInsensitive(headers, 'content-type')) {
                    headers['Content-Type'] = 'application/x-www-form-urlencoded; charset=UTF-8';
                }
            } else if (opts.json !== undefined) {
                bodyStr = JSON.stringify(opts.json);
                if (!findHeaderCaseInsensitive(headers, 'content-type')) {
                    headers['Content-Type'] = 'application/json; charset=UTF-8';
                }
            } else if (opts.body !== undefined && opts.body !== null) {
                bodyStr = typeof opts.body === 'string' ? opts.body : JSON.stringify(opts.body);
            }
            var reqSpec = { method: method, headers: headers };
            if (bodyStr !== undefined) reqSpec.body = bodyStr;
            if (opts.charset) reqSpec.charset = String(opts.charset);
            var combined = (method === 'GET' && bodyStr === undefined && !reqSpec.charset && Object.keys(headers).length === 0)
                ? rawUrl
                : (rawUrl + ',' + JSON.stringify(reqSpec));
            var resp = JSON.parse(__x_connect(combined));
            if (resp.error) {
                throw new Error(resp.error);
            }
            var status = Number(resp.code || 0);
            return {
                status: status,
                ok: status >= 200 && status < 300,
                url: resp.url || rawUrl,
                headers: resp.headers || {},
                setCookies: Array.isArray(resp.setCookies) ? resp.setCookies : [],
                text: resp.body || '',
                bodyBase64: resp.bodyBase64 || '',
                dataUrl: resp.dataUrl || '',
                json: function() {
                    return JSON.parse(resp.body || 'null');
                }
            };
        },
        get: function(url, opts) {
            return this.request(Object.assign({}, opts || {}, { url: url, method: 'GET' }));
        },
        post: function(url, bodyOrOpts, opts) {
            if (opts === undefined && bodyOrOpts && typeof bodyOrOpts === 'object' &&
                ('form' in bodyOrOpts || 'json' in bodyOrOpts || 'body' in bodyOrOpts || 'headers' in bodyOrOpts || 'query' in bodyOrOpts)) {
                return this.request(Object.assign({}, bodyOrOpts, { url: url, method: 'POST' }));
            }
            var merged = Object.assign({}, opts || {}, { url: url, method: 'POST' });
            if (typeof bodyOrOpts === 'string') merged.body = bodyOrOpts;
            else if (bodyOrOpts !== undefined && bodyOrOpts !== null) merged.json = bodyOrOpts;
            return this.request(merged);
        }
    };
    var cryptoApi = {
        md5: function(data, inEnc, outEnc) { return __x_crypto_hash('md5', String(data == null ? '' : data), inEnc, outEnc); },
        sha1: function(data, inEnc, outEnc) { return __x_crypto_hash('sha1', String(data == null ? '' : data), inEnc, outEnc); },
        sha256: function(data, inEnc, outEnc) { return __x_crypto_hash('sha256', String(data == null ? '' : data), inEnc, outEnc); },
        hmacSha1: function(key, data, opts) {
            var o = typeof opts === 'string' ? { outputEncoding: opts } : (opts || {});
            return __x_crypto_hmac('sha1', String(key || ''), String(data == null ? '' : data), JSON.stringify(o));
        },
        hmacSha256: function(key, data, opts) {
            var o = typeof opts === 'string' ? { outputEncoding: opts } : (opts || {});
            return __x_crypto_hmac('sha256', String(key || ''), String(data == null ? '' : data), JSON.stringify(o));
        },
        aesEncrypt: function(opts) { return __x_crypto_aes_enc(JSON.stringify(opts || {})); },
        aesDecrypt: function(opts) { return __x_crypto_aes_dec(JSON.stringify(opts || {})); },
        rsaEncrypt: function(opts) { return __x_crypto_rsa_enc(JSON.stringify(opts || {})); },
        randomBytes: function(len, outEnc) { return __x_crypto_rand(Number(len || 16), outEnc); },
        base64Encode: function(s) { return __x_b64_enc(String(s == null ? '' : s)); },
        base64Decode: function(s) { return __x_b64_dec(String(s == null ? '' : s)); },
        hexEncode: function(s) { return __x_hex_enc(String(s == null ? '' : s)); },
        hexDecode: function(s) { return __x_hex_dec(String(s == null ? '' : s)); },
        inflateRaw: function(data, inEnc, outEnc) { return __x_crypto_decompress('deflate-raw', String(data == null ? '' : data), inEnc, outEnc); },
        inflateZlib: function(data, inEnc, outEnc) { return __x_crypto_decompress('zlib', String(data == null ? '' : data), inEnc, outEnc); },
        inflate: function(data, inEnc, outEnc) { return __x_crypto_decompress('deflate', String(data == null ? '' : data), inEnc, outEnc); },
        gunzip: function(data, inEnc, outEnc) { return __x_crypto_decompress('gzip', String(data == null ? '' : data), inEnc, outEnc); }
    };
    var encodingApi = {
        decode: function(base64Data, charset) {
            return __x_encoding_decode(String(base64Data == null ? '' : base64Data), charset ? String(charset) : 'utf-8');
        },
        percentEncode: function(text, charset) {
            return __x_encoding_percent_encode(String(text == null ? '' : text), charset ? String(charset) : 'utf-8');
        }
    };
    var cookiesApi = {
        get: function(url, name) {
            var raw = __x_cookie_get(String(url || __srcUrl));
            if (!name) return raw;
            var parts = raw.split(';');
            for (var i = 0; i < parts.length; i++) {
                var p = parts[i].trim();
                var eq = p.indexOf('=');
                if (eq > 0 && p.slice(0, eq).trim() === String(name)) {
                    return p.slice(eq + 1).trim();
                }
            }
            return '';
        },
        getAll: function(url) {
            var raw = __x_cookie_get(String(url || __srcUrl));
            var map = {};
            if (!raw) return map;
            var parts = raw.split(';');
            for (var i = 0; i < parts.length; i++) {
                var p = parts[i].trim();
                var eq = p.indexOf('=');
                if (eq > 0) map[p.slice(0, eq).trim()] = p.slice(eq + 1).trim();
            }
            return map;
        },
        set: function(url, val) { __x_cookie_set(String(url || __srcUrl), String(val || '')); },
        remove: function(url) { __x_cookie_del(String(url || __srcUrl)); },
        clear: function() { __x_cookie_clear_all(); }
    };
    var storageApi = {
        get: function(k) {
            var v = __x_cache_get(String(k));
            return v === undefined || v === null ? '' : v;
        },
        set: function(k, v) { __x_cache_put(String(k), v == null ? '' : String(v)); },
        remove: function(k) { __x_cache_del(String(k)); },
        getJson: function(k) {
            var raw = __x_cache_get(String(k));
            if (!raw) return null;
            try { return JSON.parse(raw); } catch (e) { return null; }
        },
        setJson: function(k, v) { __x_cache_put(String(k), JSON.stringify(v)); },
        clear: function() { __x_cache_clear_all(); }
    };
    var htmlApi = {
        selectText: function(content, rule, baseUrl) {
            return __x_select_text(String(content == null ? '' : content), String(rule || ''), baseUrl ? String(baseUrl) : __srcUrl);
        },
        selectList: function(content, rule) {
            try { return JSON.parse(__x_select_list(String(content == null ? '' : content), String(rule || ''))); }
            catch (e) { return []; }
        }
    };
    globalThis.__x_v2_ctx = Object.freeze({
        http: Object.freeze(httpApi),
        crypto: Object.freeze(cryptoApi),
        encoding: Object.freeze(encodingApi),
        cookies: Object.freeze(cookiesApi),
        storage: Object.freeze(storageApi),
        settings: settingsObj,
        html: Object.freeze(htmlApi),
        log: function() { globalThis.console.log.apply(null, arguments); },
        toast: function(msg) { __x_toast(msg == null ? '' : String(msg)); }
    });
    globalThis.__x_v2_invoke = function(pathJson, argsJson) {
        globalThis.__x_v2_done = false;
        globalThis.__x_v2_res = null;
        globalThis.__x_v2_err = null;
        var path = JSON.parse(pathJson);
        var extraArgs = JSON.parse(argsJson);
        var owner = null;
        var target = globalThis.__x_v2_plugin;
        for (var i = 0; i < path.length; i++) {
            if (target == null) break;
            owner = target;
            target = target[path[i]];
        }
        if (typeof target !== 'function') {
            throw new Error('插件未实现方法: ' + path.join('.'));
        }
        var callArgs = [globalThis.__x_v2_ctx].concat(extraArgs);
        var out = target.apply(owner, callArgs);
        if (out && (typeof out === 'object' || typeof out === 'function') && typeof out.then === 'function') {
            out.then(
                function(v) { globalThis.__x_v2_done = true; globalThis.__x_v2_res = (v === undefined ? null : v); },
                function(e) {
                    globalThis.__x_v2_done = true;
                    globalThis.__x_v2_err = e instanceof Error ? (e.message + (e.stack ? '\n' + e.stack : '')) : String(e);
                }
            );
        } else {
            globalThis.__x_v2_done = true;
            globalThis.__x_v2_res = (out === undefined ? null : out);
        }
    };
})();
"#;

fn get_or_compile_bootstrap_bytecode<'js>(
    ctx: &rquickjs::Ctx<'js>,
) -> Result<&'static [u8], String> {
    if let Some(bytes) = V2_BOOTSTRAP_BYTECODE.get() {
        return Ok(bytes.as_slice());
    }
    let declared = Module::declare(ctx.clone(), "v2_bootstrap.mjs", V2_BOOTSTRAP_JS)
        .catch(ctx)
        .map_err(|e| format_caught_js_error("编译 Plugin v2 引导脚本失败", e))?;
    let bytes = declared
        .write(WriteOptions::default())
        .map_err(|e| format!("序列化 Plugin v2 引导字节码失败: {e}"))?;
    let _ = V2_BOOTSTRAP_BYTECODE.set(bytes);
    Ok(V2_BOOTSTRAP_BYTECODE
        .get()
        .expect("V2_BOOTSTRAP_BYTECODE initialized")
        .as_slice())
}

/// Isolated QuickJS sandbox session for executing a Plugin v2 module.
///
/// Field drop order is significant: `context` and `_runtime` MUST drop before
/// `_pinned_bytecodes` because `Module::load` uses `JS_READ_OBJ_ROM_DATA` and
/// borrows atom/string slices directly from the cached bytecode buffers.
pub struct JsExecutionContext {
    context: Context,
    _runtime: Runtime,
    _pinned_bytecodes: Vec<Arc<Vec<u8>>>,
    eval_deadline_ms: Arc<AtomicU64>,
    op_deadline_ms: Arc<AtomicU64>,
    cancel_flag: Arc<AtomicBool>,
    timeout: Duration,
    bridge: SharedBridgeState,
}

impl JsExecutionContext {
    pub fn new(
        source: &SourceMetadata,
        http: LegadoHttpClient,
        runtime_state: Arc<Mutex<SourceRuntimeState>>,
        diagnostics: Arc<Mutex<ExecutionDiagnostics>>,
        config: JsSandboxConfig,
    ) -> Result<Self, String> {
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let op_deadline_ms = Arc::new(AtomicU64::new(
            now_mono_ms().saturating_add(config.eval_timeout.as_millis() as u64),
        ));
        Self::new_with_control(
            source,
            http,
            runtime_state,
            diagnostics,
            config,
            op_deadline_ms,
            cancel_flag,
        )
    }

    pub fn new_with_control(
        source: &SourceMetadata,
        http: LegadoHttpClient,
        runtime_state: Arc<Mutex<SourceRuntimeState>>,
        diagnostics: Arc<Mutex<ExecutionDiagnostics>>,
        config: JsSandboxConfig,
        op_deadline_ms: Arc<AtomicU64>,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<Self, String> {
        let runtime = Runtime::new().map_err(|e| format!("初始化 QuickJS 运行时失败: {e}"))?;
        runtime.set_memory_limit(config.memory_limit_bytes);
        runtime.set_max_stack_size(config.max_stack_bytes);

        let timeout = config.eval_timeout;
        let now = now_mono_ms();
        let op_end = op_deadline_ms.load(Ordering::Relaxed);
        let eval_end = now.saturating_add(timeout.as_millis() as u64).min(op_end);
        let eval_deadline_ms = Arc::new(AtomicU64::new(eval_end));

        let eval_check = eval_deadline_ms.clone();
        let op_check = op_deadline_ms.clone();
        let cancel_check = cancel_flag.clone();
        runtime.set_interrupt_handler(Some(Box::new(move || {
            if cancel_check.load(Ordering::Relaxed) {
                return true;
            }
            let now = now_mono_ms();
            now > eval_check.load(Ordering::Relaxed) || now > op_check.load(Ordering::Relaxed)
        })));

        let context =
            Context::full(&runtime).map_err(|e| format!("初始化 QuickJS 上下文失败: {e}"))?;

        let bridge = SharedBridgeState {
            http,
            runtime_state,
            diagnostics,
            source_url: source.source_url.clone(),
            op_deadline_ms: op_deadline_ms.clone(),
            cancel_flag: cancel_flag.clone(),
            http_req_count: Arc::new(AtomicUsize::new(0)),
            sandbox: config,
        };

        let mut session = Self {
            context,
            _runtime: runtime,
            _pinned_bytecodes: Vec::new(),
            eval_deadline_ms,
            op_deadline_ms,
            cancel_flag,
            timeout,
            bridge,
        };

        session.install_bridges()?;
        Ok(session)
    }

    pub fn check_active(&self) -> Result<(), String> {
        if self.cancel_flag.load(Ordering::Relaxed) {
            return Err("执行已取消 (interrupted)".into());
        }
        if now_mono_ms() > self.op_deadline_ms.load(Ordering::Relaxed) {
            return Err("执行超过单次操作总超时上限 (interrupted)".into());
        }
        Ok(())
    }

    fn reset_deadline(&self) {
        let op_end = self.op_deadline_ms.load(Ordering::Relaxed);
        let eval_end = now_mono_ms()
            .saturating_add(self.timeout.as_millis() as u64)
            .min(op_end);
        self.eval_deadline_ms.store(eval_end, Ordering::Relaxed);
    }

    fn install_bridges(&mut self) -> Result<(), String> {
        self.reset_deadline();
        let b = self.bridge.clone();
        let eval_deadline_ms = self.eval_deadline_ms.clone();
        self.context
            .with(|ctx| bridge::install_native_bridges(&ctx, &b, &eval_deadline_ms))
    }

    /// Evaluates a Plugin v2 JS module (ESM `export default definePlugin(...)` or CommonJS)
    /// and binds `globalThis.__x_v2_plugin` plus `globalThis.__x_v2_ctx`.
    /// Uses precompiled QuickJS bytecode for both the bootstrap runtime and ESM plugins.
    pub fn load_v2_plugin(
        &mut self,
        js_code: &str,
        settings: &serde_json::Value,
    ) -> Result<(), String> {
        self.check_active()?;
        self.reset_deadline();
        let settings_json = serde_json::to_string(settings).unwrap_or_else(|_| "{}".into());
        let src_url = self.bridge.source_url.clone();

        let trimmed = js_code.trim().trim_start_matches('\u{feff}');
        let looks_like_esm = trimmed.lines().any(|line| {
            let l = line.trim_start();
            l.starts_with("export ") || l.starts_with("import ")
        });

        let cached_plugin_bc: Option<([u8; 32], Option<BytecodeBlob>)> = if looks_like_esm {
            let hash: [u8; 32] = Sha256::digest(trimmed.as_bytes()).into();
            let hit = PLUGIN_BYTECODE_CACHE
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(&hash)
                .cloned();
            if hit.is_some() {
                JS_BYTECODE_HITS.fetch_add(1, Ordering::Relaxed);
            } else {
                JS_BYTECODE_MISSES.fetch_add(1, Ordering::Relaxed);
            }
            Some((hash, hit))
        } else {
            None
        };

        let mut newly_pinned: Option<Arc<Vec<u8>>> = None;

        let res = self.context.with(|ctx| -> Result<(), String> {
            ctx.globals()
                .set("__x_v2_init_src_url", src_url.as_str())
                .map_err(|e| e.to_string())?;
            ctx.globals()
                .set("__x_v2_init_settings_json", settings_json.as_str())
                .map_err(|e| e.to_string())?;

            let bootstrap_bc = get_or_compile_bootstrap_bytecode(&ctx)?;
            // SAFETY: `bootstrap_bc` is a `'static` slice produced by `Module::write` in this
            // exact process and QuickJS build, and strictly outlives `ctx` and `_runtime`.
            let bootstrap_mod = unsafe { Module::load(ctx.clone(), bootstrap_bc) }
                .catch(&ctx)
                .map_err(|e| format_caught_js_error("加载 Plugin v2 引导字节码失败", e))?;
            let (_, boot_promise) = bootstrap_mod
                .eval()
                .catch(&ctx)
                .map_err(|e| format_caught_js_error("初始化 Plugin v2 运行环境失败", e))?;
            while ctx.execute_pending_job() {
                self.check_active()?;
            }
            boot_promise
                .finish::<()>()
                .catch(&ctx)
                .map_err(|e| format_caught_js_error("完成 Plugin v2 运行环境初始化失败", e))?;

            if let Some((hash, maybe_bc)) = cached_plugin_bc {
                let declared = if let Some(bc) = maybe_bc {
                    newly_pinned = Some(bc.clone());
                    // SAFETY: `bc` was produced by `Module::write` in this exact process and
                    // QuickJS build; `newly_pinned` is pushed into `self._pinned_bytecodes`
                    // (which drops strictly AFTER `self.context` and `self._runtime`).
                    unsafe { Module::load(ctx.clone(), bc.as_slice()) }
                        .catch(&ctx)
                        .map_err(|e| format_caught_js_error("加载 ES Module 插件字节码失败", e))?
                } else {
                    let declared = Module::declare(ctx.clone(), "plugin.mjs", trimmed)
                        .catch(&ctx)
                        .map_err(|e| format_caught_js_error("编译 ES Module 插件失败", e))?;
                    if let Ok(bytes) = declared.write(WriteOptions::default()) {
                        let arc_bytes = Arc::new(bytes);
                        PLUGIN_BYTECODE_CACHE
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .put(hash, arc_bytes);
                    }
                    declared
                };
                let (module, promise) = declared
                    .eval()
                    .catch(&ctx)
                    .map_err(|e| format_caught_js_error("执行 ES Module 插件失败", e))?;
                while ctx.execute_pending_job() {
                    self.check_active()?;
                }
                promise
                    .finish::<()>()
                    .catch(&ctx)
                    .map_err(|e| format_caught_js_error("完成 ES Module 初始化失败", e))?;
                if let Ok(def_val) = module.get::<_, Value<'_>>("default")
                    && def_val.is_object()
                {
                    ctx.globals()
                        .set("__x_v2_plugin", def_val)
                        .map_err(|e| e.to_string())?;
                }
            } else {
                let wrapped = format!(
                    "var module = {{ exports: {{}} }}; var exports = module.exports;\n{trimmed}\n\
                     if (!globalThis.__x_v2_plugin) {{\n\
                       var __exp = (module.exports && module.exports.default) ? module.exports.default : module.exports;\n\
                       if (__exp && typeof __exp === 'object' && Object.keys(__exp).length > 0) globalThis.__x_v2_plugin = __exp;\n\
                     }}"
                );
                let eval_val: Value<'_> = ctx
                    .eval_with_options(wrapped.as_str(), sloppy_eval_options())
                    .catch(&ctx)
                    .map_err(|e| format_caught_js_error("加载 JS 插件脚本失败", e))?;
                let has_global = ctx
                    .globals()
                    .get::<_, Value<'_>>("__x_v2_plugin")
                    .ok()
                    .is_some_and(|v| v.is_object());
                if !has_global && eval_val.is_object() {
                    ctx.globals()
                        .set("__x_v2_plugin", eval_val)
                        .map_err(|e| e.to_string())?;
                }
            }

            let plugin_val: Value<'_> = ctx
                .globals()
                .get("__x_v2_plugin")
                .map_err(|e| e.to_string())?;
            if !plugin_val.is_object() {
                return Err(
                    "JS 插件未导出有效的插件定义对象（请使用 export default definePlugin({ ... })）"
                        .into(),
                );
            }
            Ok(())
        });

        if let Some(bc) = newly_pinned {
            self._pinned_bytecodes.push(bc);
        }
        res
    }

    /// Resolves the first implemented candidate method path on `globalThis.__x_v2_plugin`
    /// directly via QuickJS object property traversal without compiling or evaluating JS.
    pub fn find_first_v2_method(
        &mut self,
        candidates: &[&[&str]],
    ) -> Result<Option<usize>, String> {
        self.check_active()?;
        self.context.with(|ctx| {
            let root: Value<'_> = ctx
                .globals()
                .get("__x_v2_plugin")
                .map_err(|e| e.to_string())?;
            for (idx, path) in candidates.iter().enumerate() {
                let mut cur = root.clone();
                let mut ok = true;
                for &seg in *path {
                    let Some(obj) = cur.as_object() else {
                        ok = false;
                        break;
                    };
                    match obj.get::<_, Value<'_>>(seg) {
                        Ok(next) => cur = next,
                        Err(_) => {
                            ok = false;
                            break;
                        }
                    }
                }
                if ok && cur.is_function() {
                    return Ok(Some(idx));
                }
            }
            Ok(None)
        })
    }

    /// Evaluates a JS expression against `globalThis.__x_v2_plugin` and returns JSON.
    pub fn eval_v2_json(&mut self, expr: &str) -> Result<serde_json::Value, String> {
        self.check_active()?;
        self.reset_deadline();
        self.context.with(|ctx| {
            let val: Value<'_> = ctx
                .eval_with_options(expr, sloppy_eval_options())
                .catch(&ctx)
                .map_err(|e| format_caught_js_error("读取插件元数据失败", e))?;
            js_value_to_json_strict(&ctx, val)
        })
    }

    /// Calls a method path (e.g. `&["search"]` or `&["auth", "qrCode", "create"]`) on
    /// `globalThis.__x_v2_plugin`, passing `(ctx, ...args)`, awaiting any returned Promise,
    /// and returning the resolved JSON value — without compiling any dynamic JS script.
    pub fn call_v2_method(
        &mut self,
        method_path: &[&str],
        args: &[serde_json::Value],
    ) -> Result<serde_json::Value, String> {
        self.check_active()?;
        self.reset_deadline();
        let path_json = serde_json::to_string(method_path).map_err(|e| e.to_string())?;
        let args_json = serde_json::to_string(args).map_err(|e| e.to_string())?;

        self.context
            .with(|ctx| -> Result<serde_json::Value, String> {
                let invoke_fn: Function<'_> = ctx
                    .globals()
                    .get("__x_v2_invoke")
                    .map_err(|e| format!("获取 Plugin v2 调用入口失败: {e}"))?;
                invoke_fn
                    .call::<_, ()>((path_json.as_str(), args_json.as_str()))
                    .catch(&ctx)
                    .map_err(|e| {
                        format_caught_js_error(
                            &format!("调用插件方法 {} 失败", method_path.join(".")),
                            e,
                        )
                    })?;

                while ctx.execute_pending_job() {
                    self.check_active()?;
                }

                let err_opt: Option<String> = ctx.globals().get("__x_v2_err").ok().flatten();
                if let Some(err_msg) = err_opt {
                    return Err(format!(
                        "调用插件方法 {} 失败: {err_msg}",
                        method_path.join(".")
                    ));
                }

                let done: bool = ctx.globals().get("__x_v2_done").unwrap_or(false);
                if !done {
                    return Err(format!(
                        "插件方法 {} 返回了未决的 Promise（不支持外部计时器挂起）",
                        method_path.join(".")
                    ));
                }

                let res_val: Value<'_> =
                    ctx.globals().get("__x_v2_res").map_err(|e| e.to_string())?;
                js_value_to_json_strict(&ctx, res_val)
            })
    }
}
