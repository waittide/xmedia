use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use rquickjs::context::EvalOptions;
use rquickjs::{CatchResultExt, Ctx, Function, Value};

use crate::model::ExecutionDiagnostics;

pub(super) fn push_diag_log(diag: &Arc<Mutex<ExecutionDiagnostics>>, msg: impl Into<String>) {
    let clean = msg.into();
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        return;
    }
    let mut g = diag.lock().unwrap_or_else(|e| e.into_inner());
    if g.logs.len() < 100 {
        g.logs.push(trimmed.to_string());
    }
}

pub(super) fn map_total_bytes(map: &HashMap<String, String>) -> usize {
    map.iter().map(|(k, v)| k.len() + v.len()).sum()
}

pub(super) fn insert_bounded_map(
    map: &mut HashMap<String, String>,
    key: String,
    val: String,
    max_entries: usize,
    max_bytes: usize,
) -> bool {
    let is_new = !map.contains_key(&key);
    if is_new && map.len() >= max_entries {
        return false;
    }
    let current = map_total_bytes(map);
    let old_bytes = map.get(&key).map(|v| key.len() + v.len()).unwrap_or(0);
    let next = current
        .saturating_sub(old_bytes)
        .saturating_add(key.len())
        .saturating_add(val.len());
    if next > max_bytes {
        return false;
    }
    map.insert(key, val);
    true
}

pub(super) fn sloppy_eval_options() -> EvalOptions {
    let mut opts = EvalOptions::default();
    opts.global = true;
    opts.strict = false;
    opts
}

pub(super) fn js_value_to_json_strict<'js>(
    ctx: &Ctx<'js>,
    val: Value<'js>,
) -> Result<serde_json::Value, String> {
    if val.is_null() || val.is_undefined() {
        return Ok(serde_json::Value::Null);
    }
    if let Some(b) = val.as_bool() {
        return Ok(serde_json::Value::Bool(b));
    }
    if let Some(i) = val.as_int() {
        return Ok(serde_json::Value::from(i));
    }
    if let Some(f) = val.as_float() {
        return Ok(serde_json::Number::from_f64(f)
            .map(serde_json::Value::Number)
            .unwrap_or(serde_json::Value::Null));
    }
    if val.is_string() {
        let s: String = val.get().map_err(|e| e.to_string())?;
        return Ok(serde_json::Value::String(s));
    }

    let json_obj: rquickjs::Object<'js> = ctx
        .globals()
        .get("JSON")
        .catch(ctx)
        .map_err(|e| super::format_caught_js_error("获取 JSON 对象失败", e))?;
    let stringify: Function<'js> = json_obj
        .get("stringify")
        .catch(ctx)
        .map_err(|e| super::format_caught_js_error("获取 JSON.stringify 失败", e))?;
    let serialized: Option<String> = stringify
        .call((val,))
        .catch(ctx)
        .map_err(|e| super::format_caught_js_error("序列化 JS 返回值失败", e))?;
    match serialized {
        Some(s) => serde_json::from_str(&s).map_err(|e| format!("解析序列化 JSON 失败: {e}")),
        None => Ok(serde_json::Value::Null),
    }
}
