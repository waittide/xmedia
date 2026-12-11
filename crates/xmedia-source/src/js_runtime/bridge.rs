use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::{STANDARD as BASE64_STD, STANDARD_NO_PAD as BASE64_NO_PAD};
use rquickjs::{Ctx, Exception, Function};

use xmedia_core::infra::thumbnail::sniff_raster_image_mime;

use crate::crypto::{
    AesRequest, HmacOptions, RsaEncryptRequest, aes_decrypt, aes_encrypt, decompress_encoded,
    hash_digest, hmac_digest, random_bytes_encoded, rsa_encrypt,
};
use crate::html::{select_list_bounded, select_text_bounded};
use crate::http::{HttpFetchResult, LegadoHttpClient};
use crate::model::ExecutionDiagnostics;
use crate::proxy::DEFAULT_IMAGE_PROXY_MAX_BYTES;

use super::convert::{insert_bounded_map, push_diag_log};
use super::{SharedBridgeState, now_mono_ms};

#[derive(Clone)]
struct JsHttpCallCtx {
    http: LegadoHttpClient,
    base_url: String,
    diag: Arc<Mutex<ExecutionDiagnostics>>,
    op_dl: Arc<AtomicU64>,
    eval_dl: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
    req_cnt: Arc<AtomicUsize>,
    max_http_requests: usize,
}

impl JsHttpCallCtx {
    fn from_bridge(b: &SharedBridgeState, eval_deadline_ms: &Arc<AtomicU64>) -> Self {
        Self {
            http: b.http.clone(),
            base_url: b.source_url.clone(),
            diag: b.diagnostics.clone(),
            op_dl: b.op_deadline_ms.clone(),
            eval_dl: eval_deadline_ms.clone(),
            cancel: b.cancel_flag.clone(),
            req_cnt: b.http_req_count.clone(),
            max_http_requests: b.sandbox.max_http_requests,
        }
    }

    fn execute<'js>(
        &self,
        ctx_js: &Ctx<'js>,
        api_name: &str,
        raw_url: &str,
    ) -> rquickjs::Result<Result<HttpFetchResult, String>> {
        let now = now_mono_ms();
        let deadline = self
            .op_dl
            .load(Ordering::Relaxed)
            .min(self.eval_dl.load(Ordering::Relaxed));
        if self.cancel.load(Ordering::Relaxed) || now >= deadline {
            let msg = format!("{api_name} 已中断：超过操作超时或已取消");
            push_diag_log(&self.diag, msg.clone());
            return Err(Exception::throw_message(ctx_js, &msg));
        }
        let count = self.req_cnt.fetch_add(1, Ordering::Relaxed) + 1;
        if count > self.max_http_requests {
            let msg = format!(
                "{api_name} 请求被拒：超过单次操作 HTTP 请求上限 ({})",
                self.max_http_requests
            );
            push_diag_log(&self.diag, msg.clone());
            return Err(Exception::throw_message(ctx_js, &msg));
        }
        let remaining = Duration::from_millis(deadline.saturating_sub(now));
        Ok(self
            .http
            .fetch_with_timeout(raw_url, &self.base_url, Some(remaining)))
    }
}

fn encode_safe_image_data_url(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() || bytes.len() > DEFAULT_IMAGE_PROXY_MAX_BYTES {
        return None;
    }
    let mime = sniff_raster_image_mime(bytes)?;
    Some(format!("data:{mime};base64,{}", BASE64_STD.encode(bytes)))
}

pub(super) fn install_native_bridges(
    ctx: &Ctx<'_>,
    b: &SharedBridgeState,
    eval_deadline_ms: &Arc<AtomicU64>,
) -> Result<(), String> {
    let globals = ctx.globals();
    let cfg = &b.sandbox;

    // 1. HTTP bridge (`__x_connect`)
    {
        let call = JsHttpCallCtx::from_bridge(b, eval_deadline_ms);
        let f = Function::new(
            ctx.clone(),
            move |ctx_js: Ctx<'_>, raw_url: String| -> rquickjs::Result<String> {
                match call.execute(&ctx_js, "ctx.http", &raw_url)? {
                    Ok(res) => {
                        let data_url = encode_safe_image_data_url(&res.raw_bytes);
                        let body_b64 = if res.raw_bytes.len() <= DEFAULT_IMAGE_PROXY_MAX_BYTES {
                            BASE64_STD.encode(&res.raw_bytes)
                        } else {
                            String::new()
                        };
                        Ok(serde_json::json!({
                            "body": res.body,
                            "bodyBase64": body_b64,
                            "dataUrl": data_url.unwrap_or_default(),
                            "code": res.status,
                            "url": res.final_url,
                            "headers": res.headers,
                            "setCookies": res.set_cookies,
                        })
                        .to_string())
                    }
                    Err(err) => {
                        push_diag_log(&call.diag, format!("ctx.http 请求失败: {err}"));
                        Ok(serde_json::json!({
                            "body": "",
                            "bodyBase64": "",
                            "dataUrl": "",
                            "code": 0,
                            "url": raw_url,
                            "headers": {},
                            "error": err,
                        })
                        .to_string())
                    }
                }
            },
        )
        .map_err(|e| e.to_string())?;
        globals.set("__x_connect", f).map_err(|e| e.to_string())?;
    }

    // 2. Encoding & crypto bridges
    {
        let f = Function::new(ctx.clone(), |s: String| -> String {
            BASE64_STD.encode(s.as_bytes())
        })
        .map_err(|e| e.to_string())?;
        globals.set("__x_b64_enc", f).map_err(|e| e.to_string())?;
    }

    {
        let f = Function::new(ctx.clone(), |s: String| -> String {
            let cleaned: String = s.chars().filter(|c| !c.is_whitespace()).collect();
            let decoded = BASE64_STD
                .decode(&cleaned)
                .or_else(|_| BASE64_NO_PAD.decode(cleaned.trim_end_matches('=')))
                .unwrap_or_default();
            String::from_utf8_lossy(&decoded).into_owned()
        })
        .map_err(|e| e.to_string())?;
        globals.set("__x_b64_dec", f).map_err(|e| e.to_string())?;
    }

    {
        let f = Function::new(ctx.clone(), |hex_str: String| -> String {
            let cleaned: String = hex_str.chars().filter(|c| !c.is_whitespace()).collect();
            match hex::decode(&cleaned) {
                Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
                Err(_) => hex_str,
            }
        })
        .map_err(|e| e.to_string())?;
        globals.set("__x_hex_dec", f).map_err(|e| e.to_string())?;
    }

    {
        let f = Function::new(ctx.clone(), |s: String| -> String {
            hex::encode(s.as_bytes())
        })
        .map_err(|e| e.to_string())?;
        globals.set("__x_hex_enc", f).map_err(|e| e.to_string())?;
    }

    {
        let f = Function::new(
            ctx.clone(),
            |ctx_js: Ctx<'_>,
             alg: String,
             data: String,
             in_enc: Option<String>,
             out_enc: Option<String>|
             -> rquickjs::Result<String> {
                hash_digest(&alg, &data, in_enc.as_deref(), out_enc.as_deref())
                    .map_err(|e| Exception::throw_message(&ctx_js, &e))
            },
        )
        .map_err(|e| e.to_string())?;
        globals
            .set("__x_crypto_hash", f)
            .map_err(|e| e.to_string())?;
    }

    {
        let f = Function::new(
            ctx.clone(),
            |ctx_js: Ctx<'_>,
             alg: String,
             key: String,
             data: String,
             opts_json: Option<String>|
             -> rquickjs::Result<String> {
                let opts: HmacOptions = match opts_json {
                    Some(ref s) if !s.trim().is_empty() => serde_json::from_str(s)
                        .map_err(|e| Exception::throw_message(&ctx_js, &e.to_string()))?,
                    _ => HmacOptions::default(),
                };
                hmac_digest(&alg, &key, &data, opts)
                    .map_err(|e| Exception::throw_message(&ctx_js, &e))
            },
        )
        .map_err(|e| e.to_string())?;
        globals
            .set("__x_crypto_hmac", f)
            .map_err(|e| e.to_string())?;
    }

    {
        let f = Function::new(
            ctx.clone(),
            |ctx_js: Ctx<'_>, req_json: String| -> rquickjs::Result<String> {
                let req: AesRequest = serde_json::from_str(&req_json)
                    .map_err(|e| Exception::throw_message(&ctx_js, &e.to_string()))?;
                aes_encrypt(req).map_err(|e| Exception::throw_message(&ctx_js, &e))
            },
        )
        .map_err(|e| e.to_string())?;
        globals
            .set("__x_crypto_aes_enc", f)
            .map_err(|e| e.to_string())?;
    }

    {
        let f = Function::new(
            ctx.clone(),
            |ctx_js: Ctx<'_>, req_json: String| -> rquickjs::Result<String> {
                let req: AesRequest = serde_json::from_str(&req_json)
                    .map_err(|e| Exception::throw_message(&ctx_js, &e.to_string()))?;
                aes_decrypt(req).map_err(|e| Exception::throw_message(&ctx_js, &e))
            },
        )
        .map_err(|e| e.to_string())?;
        globals
            .set("__x_crypto_aes_dec", f)
            .map_err(|e| e.to_string())?;
    }

    {
        let f = Function::new(
            ctx.clone(),
            |ctx_js: Ctx<'_>, req_json: String| -> rquickjs::Result<String> {
                let req: RsaEncryptRequest = serde_json::from_str(&req_json)
                    .map_err(|e| Exception::throw_message(&ctx_js, &e.to_string()))?;
                rsa_encrypt(req).map_err(|e| Exception::throw_message(&ctx_js, &e))
            },
        )
        .map_err(|e| e.to_string())?;
        globals
            .set("__x_crypto_rsa_enc", f)
            .map_err(|e| e.to_string())?;
    }

    {
        let f = Function::new(
            ctx.clone(),
            |ctx_js: Ctx<'_>, len: usize, out_enc: Option<String>| -> rquickjs::Result<String> {
                random_bytes_encoded(len, out_enc.as_deref())
                    .map_err(|e| Exception::throw_message(&ctx_js, &e))
            },
        )
        .map_err(|e| e.to_string())?;
        globals
            .set("__x_crypto_rand", f)
            .map_err(|e| e.to_string())?;
    }

    {
        let f = Function::new(
            ctx.clone(),
            |ctx_js: Ctx<'_>,
             alg: String,
             data: String,
             in_enc: Option<String>,
             out_enc: Option<String>|
             -> rquickjs::Result<String> {
                decompress_encoded(&alg, &data, in_enc.as_deref(), out_enc.as_deref())
                    .map_err(|e| Exception::throw_message(&ctx_js, &e))
            },
        )
        .map_err(|e| e.to_string())?;
        globals
            .set("__x_crypto_decompress", f)
            .map_err(|e| e.to_string())?;
    }

    {
        let f = Function::new(
            ctx.clone(),
            |ctx_js: Ctx<'_>,
             b64_data: String,
             charset: Option<String>|
             -> rquickjs::Result<String> {
                let cleaned: String = b64_data.chars().filter(|c| !c.is_whitespace()).collect();
                let bytes = BASE64_STD
                    .decode(&cleaned)
                    .or_else(|_| BASE64_NO_PAD.decode(cleaned.trim_end_matches('=')))
                    .map_err(|e| {
                        Exception::throw_message(&ctx_js, &format!("Base64 解码失败: {e}"))
                    })?;
                let label = charset
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("utf-8");
                let enc = encoding_rs::Encoding::for_label(label.as_bytes()).ok_or_else(|| {
                    Exception::throw_message(&ctx_js, &format!("不支持的字符编码: '{label}'"))
                })?;
                let (cow, _, _) = enc.decode(&bytes);
                Ok(cow.into_owned())
            },
        )
        .map_err(|e| e.to_string())?;
        globals
            .set("__x_encoding_decode", f)
            .map_err(|e| e.to_string())?;
    }

    {
        let f = Function::new(
            ctx.clone(),
            |ctx_js: Ctx<'_>, text: String, charset: Option<String>| -> rquickjs::Result<String> {
                let label = charset
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("utf-8");
                let enc = encoding_rs::Encoding::for_label(label.as_bytes()).ok_or_else(|| {
                    Exception::throw_message(&ctx_js, &format!("不支持的字符编码: '{label}'"))
                })?;
                let (encoded, _, _) = enc.encode(&text);
                let mut out = String::with_capacity(encoded.len() * 3);
                for &b in encoded.as_ref() {
                    if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                        out.push(b as char);
                    } else {
                        out.push_str(&format!("%{b:02X}"));
                    }
                }
                Ok(out)
            },
        )
        .map_err(|e| e.to_string())?;
        globals
            .set("__x_encoding_percent_encode", f)
            .map_err(|e| e.to_string())?;
    }

    // 3. Diagnostics (`ctx.log`, `ctx.toast`)
    {
        let diag = b.diagnostics.clone();
        let f = Function::new(ctx.clone(), move |msg: String| {
            push_diag_log(&diag, msg);
        })
        .map_err(|e| e.to_string())?;
        globals.set("__x_log", f).map_err(|e| e.to_string())?;
    }

    {
        let diag = b.diagnostics.clone();
        let f = Function::new(ctx.clone(), move |msg: String| {
            let trimmed = msg.trim().to_string();
            if !trimmed.is_empty() {
                let mut g = diag.lock().unwrap_or_else(|e| e.into_inner());
                if g.toasts.len() < 32 {
                    g.toasts.push(trimmed);
                }
            }
        })
        .map_err(|e| e.to_string())?;
        globals.set("__x_toast", f).map_err(|e| e.to_string())?;
    }

    // 4. Cookies (`ctx.cookies`)
    {
        let http = b.http.clone();
        let f = Function::new(ctx.clone(), move |url: String| -> String {
            http.get_cookie_header(&url)
        })
        .map_err(|e| e.to_string())?;
        globals
            .set("__x_cookie_get", f)
            .map_err(|e| e.to_string())?;
    }

    {
        let http = b.http.clone();
        let diag = b.diagnostics.clone();
        let f = Function::new(ctx.clone(), move |url: String, val: String| {
            if !http.set_cookie(&url, &val) {
                push_diag_log(&diag, "ctx.cookies.set 写入被拒：Cookie 存储超过配额上限");
            }
        })
        .map_err(|e| e.to_string())?;
        globals
            .set("__x_cookie_set", f)
            .map_err(|e| e.to_string())?;
    }

    {
        let http = b.http.clone();
        let f = Function::new(ctx.clone(), move |url: String| {
            http.remove_cookie(&url);
        })
        .map_err(|e| e.to_string())?;
        globals
            .set("__x_cookie_del", f)
            .map_err(|e| e.to_string())?;
    }

    {
        let http = b.http.clone();
        let f = Function::new(ctx.clone(), move || {
            http.clear_all_cookies();
        })
        .map_err(|e| e.to_string())?;
        globals
            .set("__x_cookie_clear_all", f)
            .map_err(|e| e.to_string())?;
    }

    // 5. HTML CSS selector helpers (`ctx.html`)
    {
        let op_dl = b.op_deadline_ms.clone();
        let eval_dl = eval_deadline_ms.clone();
        let cancel = b.cancel_flag.clone();
        let f = Function::new(
            ctx.clone(),
            move |ctx_js: Ctx<'_>,
                  content: String,
                  rule: String,
                  base_url: Option<String>|
                  -> rquickjs::Result<String> {
                let should_abort = || {
                    if cancel.load(Ordering::Relaxed) {
                        return true;
                    }
                    let now = now_mono_ms();
                    let dl = op_dl
                        .load(Ordering::Relaxed)
                        .min(eval_dl.load(Ordering::Relaxed));
                    now >= dl
                };
                select_text_bounded(
                    &content,
                    &rule,
                    base_url.as_deref().unwrap_or(""),
                    should_abort,
                )
                .map_err(|e| Exception::throw_message(&ctx_js, &e))
            },
        )
        .map_err(|e| e.to_string())?;
        globals
            .set("__x_select_text", f)
            .map_err(|e| e.to_string())?;
    }

    {
        let op_dl = b.op_deadline_ms.clone();
        let eval_dl = eval_deadline_ms.clone();
        let cancel = b.cancel_flag.clone();
        let f = Function::new(
            ctx.clone(),
            move |ctx_js: Ctx<'_>, content: String, rule: String| -> rquickjs::Result<String> {
                let should_abort = || {
                    if cancel.load(Ordering::Relaxed) {
                        return true;
                    }
                    let now = now_mono_ms();
                    let dl = op_dl
                        .load(Ordering::Relaxed)
                        .min(eval_dl.load(Ordering::Relaxed));
                    now >= dl
                };
                let list = select_list_bounded(&content, &rule, should_abort)
                    .map_err(|e| Exception::throw_message(&ctx_js, &e))?;
                Ok(serde_json::to_string(&list).unwrap_or_else(|_| "[]".into()))
            },
        )
        .map_err(|e| e.to_string())?;
        globals
            .set("__x_select_list", f)
            .map_err(|e| e.to_string())?;
    }

    // 6. Persistent KV storage (`ctx.storage`)
    {
        let st = b.runtime_state.clone();
        let f = Function::new(ctx.clone(), move |k: String| -> Option<String> {
            st.lock()
                .unwrap_or_else(|e| e.into_inner())
                .cache
                .get(&k)
                .cloned()
        })
        .map_err(|e| e.to_string())?;
        globals.set("__x_cache_get", f).map_err(|e| e.to_string())?;
    }

    {
        let st = b.runtime_state.clone();
        let diag = b.diagnostics.clone();
        let max_entries = cfg.max_persistent_cache_entries;
        let max_bytes = cfg.max_persistent_cache_bytes;
        let f = Function::new(ctx.clone(), move |k: String, v: String| {
            let mut g = st.lock().unwrap_or_else(|e| e.into_inner());
            if !insert_bounded_map(&mut g.cache, k, v, max_entries, max_bytes) {
                push_diag_log(&diag, "ctx.storage.set 写入被拒：持久化存储超过配额上限");
            }
        })
        .map_err(|e| e.to_string())?;
        globals.set("__x_cache_put", f).map_err(|e| e.to_string())?;
    }

    {
        let st = b.runtime_state.clone();
        let f = Function::new(ctx.clone(), move |k: String| {
            st.lock()
                .unwrap_or_else(|e| e.into_inner())
                .cache
                .remove(&k);
        })
        .map_err(|e| e.to_string())?;
        globals.set("__x_cache_del", f).map_err(|e| e.to_string())?;
    }

    {
        let st = b.runtime_state.clone();
        let f = Function::new(ctx.clone(), move || {
            st.lock().unwrap_or_else(|e| e.into_inner()).cache.clear();
        })
        .map_err(|e| e.to_string())?;
        globals
            .set("__x_cache_clear_all", f)
            .map_err(|e| e.to_string())?;
    }

    Ok(())
}
