use serde_json::Value;
use url::Url;
use xmedia_core::domain::error::{DomainError, DomainResult};

use super::url_cookie::{LegadoUrlOptions, resolve_relative_url};

/// Percent-encodes a URL query/path component following RFC 3986 unreserved characters.
pub fn url_encode_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.as_bytes() {
        let is_unreserved =
            byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if is_unreserved {
            out.push(*byte as char);
        } else {
            out.push('%');
            out.push(hex_upper(byte >> 4));
            out.push(hex_upper(byte & 0x0F));
        }
    }
    out
}

fn hex_upper(nibble: u8) -> char {
    match nibble {
        0..=9 => (b'0' + nibble) as char,
        10..=15 => (b'A' + (nibble - 10)) as char,
        _ => '0',
    }
}

/// Splits a concrete URL and an optional trailing `,{"method":...}` JSON options object.
pub fn split_legado_url_and_raw_options(raw: &str) -> (&str, Option<&str>) {
    let trimmed = raw.trim();
    for (idx, ch) in trimmed.char_indices() {
        if ch != ',' {
            continue;
        }
        let after = trimmed[idx + 1..].trim();
        if !after.starts_with('{') || !after.ends_with('}') {
            continue;
        }
        if serde_json::from_str::<LegadoUrlOptions>(after).is_ok()
            || serde_json::from_str::<Value>(after).is_ok_and(|v| v.is_object())
        {
            return (trimmed[..idx].trim_end(), Some(after));
        }
    }
    (trimmed, None)
}

/// Validates and resolves a caller-supplied literal `http://` / `https://` URL.
/// Rejects `data:` URLs, non-HTTP(S) schemes, and any trailing `,{"method":...}` request options.
pub fn resolve_literal_http_url(raw: &str, base_url: Option<&str>) -> DomainResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(DomainError::Validation("URL 不能为空".to_string()));
    }
    if trimmed
        .get(..5)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("data:"))
    {
        return Err(DomainError::Validation(
            "该接口不接受 data: URL".to_string(),
        ));
    }
    let (_, options_part) = split_legado_url_and_raw_options(trimmed);
    if options_part.is_some() {
        return Err(DomainError::Validation(
            "该接口不接受带附加请求配置选项的 URL".to_string(),
        ));
    }

    let resolved = match base_url.map(str::trim).filter(|b| !b.is_empty()) {
        Some(base) => resolve_relative_url(trimmed, base),
        None => trimmed.to_string(),
    };

    let parsed = Url::parse(&resolved)
        .map_err(|e| DomainError::Validation(format!("URL 格式无效 '{trimmed}': {e}")))?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err(DomainError::Validation(format!(
            "仅支持 http/https URL: '{trimmed}'"
        )));
    }
    Ok(parsed.into())
}

/// Normalizes an opaque item reference (`book_url`, `toc_url`, `chapter_url`, `comic_url`,
/// `detail_url`, `play_url`) passed into a Plugin v2 method without restricting its URL scheme.
///
/// Plugin v2 scripts execute inside an isolated QuickJS sandbox whose outbound HTTP calls are
/// separately validated by `LegadoHttpClient`, and plugins commonly encode composite identifiers as
/// `data:application/json,...`, custom schemes, JSON strings, or plain IDs.
pub fn resolve_plugin_item_ref(raw: &str, base_url: Option<&str>) -> DomainResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(DomainError::Validation("URL 不能为空".to_string()));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(DomainError::Validation("URL 包含非法控制字符".to_string()));
    }
    if trimmed.starts_with('/')
        && !trimmed.starts_with("//")
        && let Some(base) = base_url.map(str::trim).filter(|b| !b.is_empty())
    {
        return Ok(resolve_relative_url(trimmed, base));
    }
    Ok(trimmed.to_string())
}
