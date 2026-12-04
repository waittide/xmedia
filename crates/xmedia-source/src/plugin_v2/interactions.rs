use std::collections::HashMap;
use std::future::Future;
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use flate2::read::{DeflateDecoder, GzDecoder, ZlibDecoder};
use jiff::Timestamp;
use quick_xml::Reader;
use quick_xml::events::Event;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::user::User;

use crate::concurrency::CancelOnDrop;
use crate::http::{HttpClientConfig, resolve_relative_url};
use crate::model::{ExecutionDiagnostics, SourceCallError, SourceCallOutput, SourceRuntimeState};

use super::runtime::PluginV2Runner;
use super::schema::PluginV2Manifest;

pub const MAX_DANMAKU_XML_DECOMPRESSED_BYTES: usize = 12 * 1024 * 1024;
pub const MAX_DANMAKU_ITEMS: usize = 20_000;
const MAX_DANMAKU_TIME_MS: i64 = 86_400_000;
const MAX_COMMENT_ITEMS_PER_PAGE: usize = 100;
const MAX_REPLIES_PER_COMMENT: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginCommentItem {
    pub id: String,
    pub author: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy_avatar_url: Option<String>,
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    #[serde(default)]
    pub likes: u64,
    #[serde(default)]
    pub reply_count: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replies: Vec<PluginCommentItem>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginCommentsPage {
    #[serde(default)]
    pub items: Vec<PluginCommentItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<u64>,
    #[serde(default)]
    pub page: u32,
    #[serde(default)]
    pub has_more: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginDanmakuItem {
    pub id: String,
    pub time_ms: i64,
    pub mode: String,
    pub color: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default = "default_plugin_source")]
    pub source: String,
}

fn default_plugin_source() -> String {
    "plugin".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginDanmakuCandidate {
    pub danmaku_id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub episode_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub episode_number: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub danmaku_count: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginDanmakuResult {
    #[serde(default)]
    pub items: Vec<PluginDanmakuItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_label: Option<String>,
}

fn read_bounded<R: Read>(mut reader: R, max_bytes: usize) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    reader
        .by_ref()
        .take((max_bytes as u64) + 1)
        .read_to_end(&mut out)
        .map_err(|e| format!("解压数据失败: {e}"))?;
    if out.len() > max_bytes {
        return Err(format!("解压后体积超过最大限制 ({max_bytes} bytes)"));
    }
    Ok(out)
}

/// Decompresses gzip / zlib / deflate-raw payloads with strict output size limits against zip bombs.
pub fn decompress_bounded(raw: &[u8], encoding: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    match encoding.trim().to_ascii_lowercase().as_str() {
        "gzip" | "x-gzip" => read_bounded(GzDecoder::new(raw), max_bytes),
        "deflate" => {
            // Standard HTTP "deflate" is zlib-wrapped, but many sites (notably Bilibili dm/list.so)
            // return raw RFC 1951 deflate streams without the 2-byte zlib header.
            read_bounded(ZlibDecoder::new(raw), max_bytes)
                .or_else(|_| read_bounded(DeflateDecoder::new(raw), max_bytes))
        }
        "deflate-raw" | "raw" => read_bounded(DeflateDecoder::new(raw), max_bytes),
        "zlib" => read_bounded(ZlibDecoder::new(raw), max_bytes),
        other => Err(format!("不支持的压缩格式: '{other}'")),
    }
}

fn sanitize_single_line(raw: &str, max_chars: usize) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return None;
    }
    Some(collapsed.chars().take(max_chars).collect())
}

fn sanitize_multiline(raw: &str, max_chars: usize) -> Option<String> {
    let cleaned: String = raw
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .filter(|&c| c == '\n' || c == '\t' || !c.is_control())
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(max_chars).collect())
}

pub fn normalize_danmaku_color_value(val: Option<&serde_json::Value>) -> String {
    let Some(v) = val else {
        return "#FFFFFF".to_string();
    };
    if let Some(num) = v.as_u64() {
        return format!("#{:06X}", num & 0x00FF_FFFF);
    }
    if let Some(s) = v.as_str() {
        return normalize_danmaku_color_str(s);
    }
    "#FFFFFF".to_string()
}

pub fn normalize_danmaku_color_str(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "#FFFFFF".to_string();
    }
    if let Some(hex) = trimmed
        .strip_prefix('#')
        .or_else(|| trimmed.strip_prefix("0x"))
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return format!("#{}", hex.to_ascii_uppercase());
        }
        if hex.len() == 3 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            let b = hex.as_bytes();
            return format!(
                "#{}{}{}{}{}{}",
                (b[0] as char).to_ascii_uppercase(),
                (b[0] as char).to_ascii_uppercase(),
                (b[1] as char).to_ascii_uppercase(),
                (b[1] as char).to_ascii_uppercase(),
                (b[2] as char).to_ascii_uppercase(),
                (b[2] as char).to_ascii_uppercase(),
            );
        }
    }
    if let Ok(dec) = trimmed.parse::<u32>() {
        return format!("#{:06X}", dec & 0x00FF_FFFF);
    }
    "#FFFFFF".to_string()
}

pub fn normalize_danmaku_mode_value(val: Option<&serde_json::Value>) -> Option<&'static str> {
    let Some(v) = val else {
        return Some("scroll");
    };
    if let Some(n) = v.as_u64() {
        return match n {
            1..=3 => Some("scroll"),
            4 => Some("bottom"),
            5 => Some("top"),
            _ => None, // Skip advanced scripted danmaku modes (7/8/9)
        };
    }
    if let Some(s) = v.as_str() {
        return match s.trim().to_ascii_lowercase().as_str() {
            "" | "scroll" | "rtl" | "1" | "2" | "3" => Some("scroll"),
            "bottom" | "4" => Some("bottom"),
            "top" | "5" => Some("top"),
            _ => None,
        };
    }
    Some("scroll")
}

/// Parses standard Bilibili / DandanPlay XML danmaku (`<i...><d p="sec,mode,size,color,...">text</d></i>`).
/// Accepts plain UTF-8 XML as well as gzip/zlib/raw-deflate compressed XML payloads.
pub fn parse_bilibili_xml_danmaku(raw: &[u8]) -> Result<Vec<PluginDanmakuItem>, String> {
    if raw.is_empty() {
        return Ok(Vec::new());
    }
    let decoded_bytes: Vec<u8> = if raw.starts_with(&[0x1F, 0x8B]) {
        decompress_bounded(raw, "gzip", MAX_DANMAKU_XML_DECOMPRESSED_BYTES)?
    } else if raw.iter().take(64).any(|&b| b == b'<') {
        if raw.len() > MAX_DANMAKU_XML_DECOMPRESSED_BYTES {
            return Err("弹幕 XML 文件超过体积上限 (12MB)".into());
        }
        raw.to_vec()
    } else {
        decompress_bounded(raw, "deflate", MAX_DANMAKU_XML_DECOMPRESSED_BYTES)
            .map_err(|_| "无法识别的弹幕 XML 格式".to_string())?
    };

    let xml_str = String::from_utf8_lossy(&decoded_bytes);
    let mut reader = Reader::from_str(&xml_str);
    reader.config_mut().trim_text(false);

    let mut items = Vec::new();
    let mut current_p: Option<String> = None;
    let mut current_text = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) if e.name().as_ref().eq_ignore_ascii_case("d") => {
                current_p = e.attributes().flatten().find_map(|attr| {
                    if attr.key.as_ref().eq_ignore_ascii_case("p") {
                        attr.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                            .ok()
                            .map(|v| v.into_owned())
                    } else {
                        None
                    }
                });
                current_text.clear();
            }
            Ok(Event::Text(e)) if current_p.is_some() => {
                current_text.push_str(&e.xml10_content());
            }
            Ok(Event::GeneralRef(e)) if current_p.is_some() => {
                let raw_ref = e.as_ref();
                if let Some(ch) = quick_xml::escape::resolve_xml_entity(raw_ref) {
                    current_text.push_str(ch);
                } else if let Some(num_str) = raw_ref.strip_prefix('#') {
                    let code = if let Some(hex) = num_str
                        .strip_prefix('x')
                        .or_else(|| num_str.strip_prefix('X'))
                    {
                        u32::from_str_radix(hex, 16).ok()
                    } else {
                        num_str.parse::<u32>().ok()
                    };
                    if let Some(c) = code.and_then(char::from_u32) {
                        current_text.push(c);
                    }
                }
            }
            Ok(Event::CData(e)) if current_p.is_some() => {
                current_text.push_str(e.as_ref());
            }
            Ok(Event::End(e)) if e.name().as_ref().eq_ignore_ascii_case("d") => {
                if let Some(p_attr) = current_p.take()
                    && let Some(item) = parse_xml_d_entry(&p_attr, &current_text, items.len())
                {
                    items.push(item);
                    if items.len() >= MAX_DANMAKU_ITEMS {
                        break;
                    }
                }
                current_text.clear();
            }
            Ok(Event::Eof) => break,
            Err(err) => {
                if !items.is_empty() {
                    break;
                }
                return Err(format!("解析弹幕 XML 失败: {err}"));
            }
            _ => {}
        }
    }

    items.sort_by_key(|d| d.time_ms);
    Ok(items)
}

fn parse_xml_d_entry(p_attr: &str, raw_text: &str, idx: usize) -> Option<PluginDanmakuItem> {
    let text = sanitize_single_line(raw_text, 200)?;
    let mut parts = p_attr.split(',');
    let time_secs = parts.next()?.trim().parse::<f64>().ok()?;
    if !time_secs.is_finite() || time_secs < 0.0 {
        return None;
    }
    let time_ms = ((time_secs * 1000.0).round() as i64).clamp(0, MAX_DANMAKU_TIME_MS);
    let mode_raw = parts.next().unwrap_or("1").trim();
    let mode = match mode_raw {
        "1" | "2" | "3" => "scroll",
        "4" => "bottom",
        "5" => "top",
        _ => return None,
    };
    let _font_size = parts.next();
    let color = parts
        .next()
        .map(normalize_danmaku_color_str)
        .unwrap_or_else(|| "#FFFFFF".to_string());
    // Skip timestamp (4), pool (5), sender hash (6) to reach dmid (7)
    let id = parts
        .nth(3)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("xml-{idx}-{time_ms}"));
    Some(PluginDanmakuItem {
        id,
        time_ms,
        mode: mode.to_string(),
        color,
        text,
        author: None,
        source: "plugin".to_string(),
    })
}

fn json_opt_str(obj: &serde_json::Map<String, serde_json::Value>, keys: &[&str]) -> Option<String> {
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

fn json_opt_u64(obj: &serde_json::Map<String, serde_json::Value>, keys: &[&str]) -> Option<u64> {
    for k in keys {
        if let Some(v) = obj.get(*k) {
            if let Some(n) = v.as_u64() {
                return Some(n);
            }
            if let Some(f) = v.as_f64()
                && f.is_finite()
                && f >= 0.0
            {
                return Some(f as u64);
            }
            if let Some(s) = v.as_str()
                && let Ok(n) = s.trim().parse::<u64>()
            {
                return Some(n);
            }
        }
    }
    None
}

fn normalize_timestamp_value(v: &serde_json::Value) -> Option<String> {
    match v {
        serde_json::Value::Number(n) => {
            let raw = n.as_i64()?;
            if raw <= 0 {
                return None;
            }
            let ts = if raw > 10_000_000_000 {
                Timestamp::from_millisecond(raw).ok()?
            } else {
                Timestamp::from_second(raw).ok()?
            };
            Some(ts.to_string())
        }
        serde_json::Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                return None;
            }
            if let Ok(raw) = t.parse::<i64>()
                && raw > 0
            {
                let ts = if raw > 10_000_000_000 {
                    Timestamp::from_millisecond(raw).ok()
                } else {
                    Timestamp::from_second(raw).ok()
                };
                if let Some(ts) = ts {
                    return Some(ts.to_string());
                }
            }
            Some(t.chars().take(64).collect())
        }
        _ => None,
    }
}

fn parse_comment_item(
    val: &serde_json::Value,
    base_url: &str,
    idx: usize,
    depth: usize,
) -> Option<PluginCommentItem> {
    let obj = val.as_object()?;
    let raw_content = json_opt_str(obj, &["content", "text", "message", "body"])?;
    let content = sanitize_multiline(&raw_content, 4000)?;
    let author = json_opt_str(obj, &["author", "userName", "username", "nickname", "user"])
        .and_then(|s| sanitize_single_line(&s, 80))
        .unwrap_or_else(|| "匿名用户".to_string());
    let id = json_opt_str(obj, &["id", "commentId", "rpid"])
        .unwrap_or_else(|| format!("c-{depth}-{idx}"));
    let avatar_url = json_opt_str(obj, &["avatarUrl", "avatar", "avatar_url"])
        .map(|u| resolve_relative_url(&u, base_url))
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"));
    let created_at = obj
        .get("createdAt")
        .or_else(|| obj.get("created_at"))
        .or_else(|| obj.get("time"))
        .or_else(|| obj.get("ctime"))
        .and_then(normalize_timestamp_value);
    let likes = json_opt_u64(obj, &["likes", "likeCount", "likedCount", "like"]).unwrap_or(0);
    let location = json_opt_str(obj, &["location", "ipLocation", "badge"])
        .and_then(|s| sanitize_single_line(&s, 48));
    let reply_to = json_opt_str(obj, &["replyTo", "reply_to", "replyToUser"])
        .and_then(|s| sanitize_single_line(&s, 80));

    let replies: Vec<PluginCommentItem> = if depth == 0 {
        obj.get("replies")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .take(MAX_REPLIES_PER_COMMENT)
                    .enumerate()
                    .filter_map(|(ridx, rv)| parse_comment_item(rv, base_url, ridx, 1))
                    .collect()
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let reply_count =
        json_opt_u64(obj, &["replyCount", "reply_count", "rcount"]).unwrap_or(replies.len() as u64);

    Some(PluginCommentItem {
        id,
        author,
        avatar_url,
        proxy_avatar_url: None,
        content,
        created_at,
        likes,
        reply_count,
        location,
        reply_to,
        replies,
    })
}

pub fn parse_plugin_comments_page(
    raw: &serde_json::Value,
    base_url: &str,
    page: u32,
) -> PluginCommentsPage {
    let (arr, total, has_more) = match raw {
        serde_json::Value::Array(a) => (Some(a), None, false),
        serde_json::Value::Object(m) => {
            let a = m
                .get("items")
                .or_else(|| m.get("comments"))
                .or_else(|| m.get("replies"))
                .and_then(|v| v.as_array());
            let total = json_opt_u64(m, &["total", "count"]);
            let has_more = m
                .get("hasMore")
                .or_else(|| m.get("has_more"))
                .or_else(|| m.get("more"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            (a, total, has_more)
        }
        _ => (None, None, false),
    };
    let items: Vec<PluginCommentItem> = arr
        .map(|list| {
            list.iter()
                .take(MAX_COMMENT_ITEMS_PER_PAGE)
                .enumerate()
                .filter_map(|(idx, v)| parse_comment_item(v, base_url, idx, 0))
                .collect()
        })
        .unwrap_or_default();
    PluginCommentsPage {
        items,
        total,
        page: page.max(1),
        has_more,
    }
}

pub fn parse_plugin_danmaku_result(raw: &serde_json::Value) -> Result<PluginDanmakuResult, String> {
    if let Some(xml_str) = raw.as_str() {
        let items = parse_bilibili_xml_danmaku(xml_str.as_bytes())?;
        return Ok(PluginDanmakuResult {
            items,
            source_label: None,
        });
    }
    if let Some(obj) = raw.as_object() {
        let source_label = json_opt_str(obj, &["sourceLabel", "source_label", "source"]);
        if let Some(xml_str) = obj.get("xml").and_then(|v| v.as_str()) {
            let items = parse_bilibili_xml_danmaku(xml_str.as_bytes())?;
            return Ok(PluginDanmakuResult {
                items,
                source_label,
            });
        }
        let arr = obj
            .get("items")
            .or_else(|| obj.get("danmaku"))
            .or_else(|| obj.get("comments"))
            .and_then(|v| v.as_array());
        let mut items = parse_danmaku_json_array(arr);
        items.sort_by_key(|d| d.time_ms);
        return Ok(PluginDanmakuResult {
            items,
            source_label,
        });
    }
    if let Some(arr) = raw.as_array() {
        let mut items = parse_danmaku_json_array(Some(arr));
        items.sort_by_key(|d| d.time_ms);
        return Ok(PluginDanmakuResult {
            items,
            source_label: None,
        });
    }
    Ok(PluginDanmakuResult::default())
}

fn parse_danmaku_json_array(arr: Option<&Vec<serde_json::Value>>) -> Vec<PluginDanmakuItem> {
    let Some(list) = arr else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(list.len().min(MAX_DANMAKU_ITEMS));
    for (idx, val) in list.iter().take(MAX_DANMAKU_ITEMS).enumerate() {
        let Some(obj) = val.as_object() else {
            continue;
        };
        let Some(raw_text) = json_opt_str(obj, &["text", "content", "m", "message"]) else {
            continue;
        };
        let Some(text) = sanitize_single_line(&raw_text, 200) else {
            continue;
        };
        // Support timeMs/time_ms (ms), time/timeSecs (secs), or DandanPlay `p` string.
        let mut time_ms: Option<i64> = obj
            .get("timeMs")
            .or_else(|| obj.get("time_ms"))
            .and_then(|v| v.as_f64())
            .filter(|f| f.is_finite() && *f >= 0.0)
            .map(|f| f.round() as i64);
        let mut mode_val = obj.get("mode").or_else(|| obj.get("type"));
        let mut color_val = obj.get("color");

        if time_ms.is_none()
            && let Some(secs) = obj
                .get("time")
                .or_else(|| obj.get("timeSecs"))
                .or_else(|| obj.get("time_secs"))
                .and_then(|v| v.as_f64())
                .filter(|f| f.is_finite() && *f >= 0.0)
        {
            time_ms = Some((secs * 1000.0).round() as i64);
        }

        let mut parsed_p_mode: Option<&'static str> = None;
        let mut parsed_p_color: Option<String> = None;
        if let Some(p_str) = obj.get("p").and_then(|v| v.as_str()) {
            let parts: Vec<&str> = p_str.split(',').collect();
            if time_ms.is_none()
                && let Some(sec) = parts.first().and_then(|s| s.trim().parse::<f64>().ok())
                && sec.is_finite()
                && sec >= 0.0
            {
                time_ms = Some((sec * 1000.0).round() as i64);
            }
            if mode_val.is_none()
                && let Some(m) = parts.get(1).map(|s| s.trim())
            {
                parsed_p_mode = match m {
                    "1" | "2" | "3" => Some("scroll"),
                    "4" => Some("bottom"),
                    "5" => Some("top"),
                    _ => None,
                };
            }
            if color_val.is_none()
                && let Some(c) = parts.get(2)
            {
                parsed_p_color = Some(normalize_danmaku_color_str(c));
            }
        }

        let Some(ms) = time_ms else {
            continue;
        };
        let mode = if let Some(mv) = mode_val.take() {
            let Some(m) = normalize_danmaku_mode_value(Some(mv)) else {
                continue;
            };
            m
        } else {
            parsed_p_mode.unwrap_or("scroll")
        };
        let color = if let Some(cv) = color_val.take() {
            normalize_danmaku_color_value(Some(cv))
        } else {
            parsed_p_color.unwrap_or_else(|| "#FFFFFF".to_string())
        };
        let id = json_opt_str(obj, &["id", "cid"]).unwrap_or_else(|| format!("dm-{idx}-{ms}"));
        let author =
            json_opt_str(obj, &["author", "user"]).and_then(|s| sanitize_single_line(&s, 64));

        out.push(PluginDanmakuItem {
            id,
            time_ms: ms.clamp(0, MAX_DANMAKU_TIME_MS),
            mode: mode.to_string(),
            color,
            text,
            author,
            source: "plugin".to_string(),
        });
    }
    out
}

pub fn parse_plugin_danmaku_candidates(raw: &serde_json::Value) -> Vec<PluginDanmakuCandidate> {
    let arr = match raw {
        serde_json::Value::Array(a) => Some(a),
        serde_json::Value::Object(m) => m
            .get("items")
            .or_else(|| m.get("candidates"))
            .or_else(|| m.get("matches"))
            .and_then(|v| v.as_array()),
        _ => None,
    };
    let Some(list) = arr else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for val in list.iter().take(50) {
        let Some(obj) = val.as_object() else {
            continue;
        };
        let Some(danmaku_id) = json_opt_str(obj, &["danmakuId", "danmaku_id", "episodeId", "id"])
        else {
            continue;
        };
        let Some(title) = json_opt_str(obj, &["title", "animeTitle", "name"])
            .and_then(|s| sanitize_single_line(&s, 180))
        else {
            continue;
        };
        let episode_title = json_opt_str(obj, &["episodeTitle", "episode_title", "subtitle"])
            .and_then(|s| sanitize_single_line(&s, 160));
        let episode_number = json_opt_u64(obj, &["episodeNumber", "episode_number", "episode"])
            .and_then(|n| u32::try_from(n).ok());
        let source_name = json_opt_str(obj, &["sourceName", "source_name", "provider"])
            .and_then(|s| sanitize_single_line(&s, 80));
        let danmaku_count = json_opt_u64(obj, &["danmakuCount", "danmaku_count", "count"]);
        out.push(PluginDanmakuCandidate {
            danmaku_id,
            title,
            episode_title,
            episode_number,
            source_name,
            danmaku_count,
        });
    }
    out
}

impl PluginV2Runner {
    /// Executes optional `getComments(ctx, params)` on any Plugin v2 module.
    #[allow(clippy::too_many_arguments)]
    pub fn fetch_comments_sync(
        js_code: &str,
        manifest: &PluginV2Manifest,
        initial_state: SourceRuntimeState,
        http_config: &HttpClientConfig,
        params: serde_json::Value,
        page: u32,
        op_timeout: Duration,
        js_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<PluginCommentsPage>, SourceCallError> {
        if !manifest.has_comments {
            return Ok(SourceCallOutput {
                data: PluginCommentsPage {
                    page: page.max(1),
                    ..Default::default()
                },
                state: initial_state,
                diagnostics: Default::default(),
            });
        }
        let out = Self::call_method_sync(
            js_code,
            manifest,
            initial_state,
            http_config,
            op_timeout,
            js_timeout,
            cancel_flag,
            &["getComments"],
            &[params],
        )?;
        let parsed = parse_plugin_comments_page(&out.data, &manifest.base_url, page);
        Ok(SourceCallOutput {
            data: parsed,
            state: out.state,
            diagnostics: out.diagnostics,
        })
    }

    /// Executes optional `getDanmaku(ctx, params)` on any Plugin v2 module.
    #[allow(clippy::too_many_arguments)]
    pub fn fetch_danmaku_sync(
        js_code: &str,
        manifest: &PluginV2Manifest,
        initial_state: SourceRuntimeState,
        http_config: &HttpClientConfig,
        params: serde_json::Value,
        op_timeout: Duration,
        js_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<PluginDanmakuResult>, SourceCallError> {
        if !manifest.has_danmaku {
            return Ok(SourceCallOutput {
                data: PluginDanmakuResult::default(),
                state: initial_state,
                diagnostics: Default::default(),
            });
        }
        let out = Self::call_method_sync(
            js_code,
            manifest,
            initial_state,
            http_config,
            op_timeout,
            js_timeout,
            cancel_flag,
            &["getDanmaku"],
            &[params],
        )?;
        let parsed = parse_plugin_danmaku_result(&out.data)
            .map_err(|msg| SourceCallError::new(msg, out.diagnostics.clone()))?;
        Ok(SourceCallOutput {
            data: parsed,
            state: out.state,
            diagnostics: out.diagnostics,
        })
    }

    /// Executes optional `searchDanmaku(ctx, params)` on a video / danmaku-provider plugin.
    #[allow(clippy::too_many_arguments)]
    pub fn search_danmaku_sync(
        js_code: &str,
        manifest: &PluginV2Manifest,
        initial_state: SourceRuntimeState,
        http_config: &HttpClientConfig,
        params: serde_json::Value,
        op_timeout: Duration,
        js_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Vec<PluginDanmakuCandidate>>, SourceCallError> {
        if !manifest.has_danmaku_search {
            return Ok(SourceCallOutput {
                data: Vec::new(),
                state: initial_state,
                diagnostics: Default::default(),
            });
        }
        let out = Self::call_method_sync(
            js_code,
            manifest,
            initial_state,
            http_config,
            op_timeout,
            js_timeout,
            cancel_flag,
            &["searchDanmaku"],
            &[params],
        )?;
        let parsed = parse_plugin_danmaku_candidates(&out.data);
        Ok(SourceCallOutput {
            data: parsed,
            state: out.state,
            diagnostics: out.diagnostics,
        })
    }
}

/// Unified online plugin comments response DTO shared by all four media domains.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineCommentsResponseDto {
    pub source_id: Uuid,
    pub source_name: String,
    pub supported: bool,
    #[serde(flatten)]
    pub page: PluginCommentsPage,
    #[serde(default)]
    pub diagnostics: ExecutionDiagnostics,
}

/// Unified online plugin danmaku response DTO shared by media domains.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineDanmakuResponseDto {
    pub source_id: Uuid,
    pub source_name: String,
    pub supported: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_label: Option<String>,
    pub items: Vec<PluginDanmakuItem>,
    pub total: usize,
    #[serde(default)]
    pub diagnostics: ExecutionDiagnostics,
}

pub fn rewrite_comment_avatars<F>(items: &mut [PluginCommentItem], build_proxy: &F)
where
    F: Fn(&str) -> Option<String>,
{
    for item in items {
        if let Some(ref raw) = item.avatar_url {
            let trimmed = raw.trim();
            if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
                item.proxy_avatar_url = build_proxy(trimmed);
            }
        }
        if !item.replies.is_empty() {
            rewrite_comment_avatars(&mut item.replies, build_proxy);
        }
    }
}

struct TtlCache<V> {
    entries: Mutex<HashMap<String, (Instant, V)>>,
    max_entries: usize,
    ttl: Duration,
}

impl<V: Clone> TtlCache<V> {
    fn new(max_entries: usize, ttl: Duration) -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            max_entries,
            ttl,
        }
    }

    fn get(&self, key: &str) -> Option<V> {
        let now = Instant::now();
        let mut map = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((exp, val)) = map.get(key) {
            if *exp > now {
                return Some(val.clone());
            }
            map.remove(key);
        }
        None
    }

    fn insert(&self, key: String, value: V) {
        let now = Instant::now();
        let mut map = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if map.len() >= self.max_entries && !map.contains_key(&key) {
            map.retain(|_, (exp, _)| *exp > now);
            if map.len() >= self.max_entries
                && let Some(oldest_key) = map
                    .iter()
                    .min_by_key(|(_, (exp, _))| *exp)
                    .map(|(k, _)| k.clone())
            {
                map.remove(&oldest_key);
            }
        }
        map.insert(key, (now + self.ttl, value));
    }
}

fn comments_cache() -> &'static TtlCache<PluginCommentsPage> {
    static CACHE: OnceLock<TtlCache<PluginCommentsPage>> = OnceLock::new();
    CACHE.get_or_init(|| TtlCache::new(256, Duration::from_secs(180)))
}

fn danmaku_cache() -> &'static TtlCache<PluginDanmakuResult> {
    static CACHE: OnceLock<TtlCache<PluginDanmakuResult>> = OnceLock::new();
    CACHE.get_or_init(|| TtlCache::new(128, Duration::from_secs(300)))
}

/// Generic async executor for upstream plugin `getComments` shared across Video, Music, Comic, and Book.
/// Eliminates duplicated timeout/cancel/state-persistence/log-stripping/caching plumbing.
#[allow(clippy::too_many_arguments)]
pub async fn execute_plugin_comments<RunFn, PersistFn, PersistFut, AvatarFn>(
    domain_label: &'static str,
    actor: &User,
    source_id: Uuid,
    source_name: String,
    supported: bool,
    effective_page: u32,
    cache_key: Option<String>,
    prev_state: SourceRuntimeState,
    op_timeout: Duration,
    run_blocking: RunFn,
    persist_state: PersistFn,
    build_avatar_proxy: AvatarFn,
) -> DomainResult<OnlineCommentsResponseDto>
where
    RunFn: FnOnce(
            SourceRuntimeState,
            Arc<AtomicBool>,
        ) -> Result<SourceCallOutput<PluginCommentsPage>, SourceCallError>
        + Send
        + 'static,
    PersistFn: FnOnce(SourceRuntimeState, SourceRuntimeState) -> PersistFut,
    PersistFut: Future<Output = Result<(), String>>,
    AvatarFn: Fn(&str) -> Option<String>,
{
    if !supported {
        return Ok(OnlineCommentsResponseDto {
            source_id,
            source_name,
            supported: false,
            page: PluginCommentsPage {
                page: effective_page,
                ..Default::default()
            },
            diagnostics: ExecutionDiagnostics::default(),
        });
    }

    if let Some(ref ck) = cache_key
        && let Some(mut cached) = comments_cache().get(ck)
    {
        rewrite_comment_avatars(&mut cached.items, &build_avatar_proxy);
        return Ok(OnlineCommentsResponseDto {
            source_id,
            source_name,
            supported: true,
            page: cached,
            diagnostics: ExecutionDiagnostics::default(),
        });
    }

    let prev_state_cmp = prev_state.clone();
    let cancel_flag = Arc::new(AtomicBool::new(false));
    let cancel_worker = cancel_flag.clone();
    let mut cancel_guard = CancelOnDrop::new(cancel_flag.clone());

    let timed = tokio::time::timeout(
        op_timeout,
        tokio::task::spawn_blocking(move || {
            run_blocking(prev_state, cancel_worker).map_err(|e| e.message)
        }),
    )
    .await;

    let mut out = match timed {
        Ok(Ok(Ok(res))) => {
            cancel_guard.disarm();
            res
        }
        Ok(Ok(Err(err))) => {
            cancel_guard.disarm();
            return Err(DomainError::Validation(err));
        }
        Ok(Err(e)) => {
            cancel_guard.disarm();
            return Err(DomainError::Storage(format!(
                "拉取在线{domain_label}评论任务失败: {e}"
            )));
        }
        Err(_) => {
            cancel_flag.store(true, Ordering::Relaxed);
            return Err(DomainError::Validation(format!(
                "拉取在线{domain_label}评论超时（超过 {} 秒）",
                op_timeout.as_secs()
            )));
        }
    };

    if out.state != prev_state_cmp
        && let Err(err) = persist_state(prev_state_cmp, out.state).await
    {
        tracing::warn!(source_id = %source_id, domain = domain_label, error = %err, "failed to persist runtime state after comments");
    }
    if !actor.role.is_admin() {
        out.diagnostics.logs.clear();
    }
    if let Some(ck) = cache_key
        && !out.data.items.is_empty()
    {
        comments_cache().insert(ck, out.data.clone());
    }
    rewrite_comment_avatars(&mut out.data.items, &build_avatar_proxy);

    Ok(OnlineCommentsResponseDto {
        source_id,
        source_name,
        supported: true,
        page: out.data,
        diagnostics: out.diagnostics,
    })
}

/// Generic async executor for upstream plugin `getDanmaku` shared across Video, Music, and Comic.
#[allow(clippy::too_many_arguments)]
pub async fn execute_plugin_danmaku<RunFn, PersistFn, PersistFut>(
    domain_label: &'static str,
    actor: &User,
    source_id: Uuid,
    source_name: String,
    supported: bool,
    override_source_kind: Option<&'static str>,
    cache_key: Option<String>,
    prev_state: SourceRuntimeState,
    op_timeout: Duration,
    run_blocking: RunFn,
    persist_state: PersistFn,
) -> DomainResult<OnlineDanmakuResponseDto>
where
    RunFn: FnOnce(
            SourceRuntimeState,
            Arc<AtomicBool>,
        ) -> Result<SourceCallOutput<PluginDanmakuResult>, SourceCallError>
        + Send
        + 'static,
    PersistFn: FnOnce(SourceRuntimeState, SourceRuntimeState) -> PersistFut,
    PersistFut: Future<Output = Result<(), String>>,
{
    if !supported {
        return Ok(OnlineDanmakuResponseDto {
            source_id,
            source_name,
            supported: false,
            source_label: None,
            items: Vec::new(),
            total: 0,
            diagnostics: ExecutionDiagnostics::default(),
        });
    }

    if let Some(ref ck) = cache_key
        && let Some(mut cached) = danmaku_cache().get(ck)
    {
        if let Some(kind) = override_source_kind {
            for item in &mut cached.items {
                item.source = kind.to_string();
            }
        }
        let total = cached.items.len();
        return Ok(OnlineDanmakuResponseDto {
            source_id,
            source_name,
            supported: true,
            source_label: cached.source_label,
            items: cached.items,
            total,
            diagnostics: ExecutionDiagnostics::default(),
        });
    }

    let prev_state_cmp = prev_state.clone();
    let cancel_flag = Arc::new(AtomicBool::new(false));
    let cancel_worker = cancel_flag.clone();
    let mut cancel_guard = CancelOnDrop::new(cancel_flag.clone());

    let timed = tokio::time::timeout(
        op_timeout,
        tokio::task::spawn_blocking(move || {
            run_blocking(prev_state, cancel_worker).map_err(|e| e.message)
        }),
    )
    .await;

    let mut out = match timed {
        Ok(Ok(Ok(res))) => {
            cancel_guard.disarm();
            res
        }
        Ok(Ok(Err(err))) => {
            cancel_guard.disarm();
            return Err(DomainError::Validation(err));
        }
        Ok(Err(e)) => {
            cancel_guard.disarm();
            return Err(DomainError::Storage(format!(
                "拉取在线{domain_label}弹幕任务失败: {e}"
            )));
        }
        Err(_) => {
            cancel_flag.store(true, Ordering::Relaxed);
            return Err(DomainError::Validation(format!(
                "拉取在线{domain_label}弹幕超时（超过 {} 秒）",
                op_timeout.as_secs()
            )));
        }
    };

    if out.state != prev_state_cmp
        && let Err(err) = persist_state(prev_state_cmp, out.state).await
    {
        tracing::warn!(source_id = %source_id, domain = domain_label, error = %err, "failed to persist runtime state after danmaku");
    }
    if !actor.role.is_admin() {
        out.diagnostics.logs.clear();
    }
    if let Some(ck) = cache_key
        && !out.data.items.is_empty()
    {
        danmaku_cache().insert(ck, out.data.clone());
    }
    if let Some(kind) = override_source_kind {
        for item in &mut out.data.items {
            item.source = kind.to_string();
        }
    }
    let total = out.data.items.len();

    Ok(OnlineDanmakuResponseDto {
        source_id,
        source_name,
        supported: true,
        source_label: out.data.source_label,
        items: out.data.items,
        total,
        diagnostics: out.diagnostics,
    })
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use flate2::Compression;
    use flate2::write::{DeflateEncoder, GzEncoder};

    use super::*;
    use crate::plugin_v2::inspect_js_plugin_manifest;

    #[test]
    fn parses_plain_raw_deflate_and_gzip_bilibili_xml_danmaku() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?><i>
            <d p="12.500,1,25,16777215,1700000000,0,abc,9001">前方高能 &amp; 核能</d>
            <d p="3.2,5,25,16711680,1700000001,0,def,9002">顶部红字</d>
            <d p="8.0,4,25,255,1700000002,0,ghi,9003">底部蓝字</d>
            <d p="9.0,7,25,16777215,1700000003,0,jkl,9004">skip-advanced</d>
        </i>"#;

        let plain = parse_bilibili_xml_danmaku(xml.as_bytes()).unwrap();
        assert_eq!(plain.len(), 3);
        assert_eq!(plain[0].time_ms, 3200);
        assert_eq!(plain[0].mode, "top");
        assert_eq!(plain[0].color, "#FF0000");
        assert_eq!(plain[0].text, "顶部红字");
        assert_eq!(plain[1].time_ms, 8000);
        assert_eq!(plain[1].mode, "bottom");
        assert_eq!(plain[1].color, "#0000FF");
        assert_eq!(plain[2].time_ms, 12500);
        assert_eq!(plain[2].mode, "scroll");
        assert_eq!(plain[2].color, "#FFFFFF");
        assert_eq!(plain[2].text, "前方高能 & 核能");

        let mut raw_enc = DeflateEncoder::new(Vec::new(), Compression::default());
        raw_enc.write_all(xml.as_bytes()).unwrap();
        let raw_bytes = raw_enc.finish().unwrap();
        let from_raw = parse_bilibili_xml_danmaku(&raw_bytes).unwrap();
        assert_eq!(from_raw, plain);

        let mut gz_enc = GzEncoder::new(Vec::new(), Compression::default());
        gz_enc.write_all(xml.as_bytes()).unwrap();
        let gz_bytes = gz_enc.finish().unwrap();
        let from_gz = parse_bilibili_xml_danmaku(&gz_bytes).unwrap();
        assert_eq!(from_gz, plain);
    }

    #[test]
    fn xml_danmaku_parser_stops_at_max_items() {
        let mut xml = String::with_capacity(MAX_DANMAKU_ITEMS * 40);
        xml.push_str("<i>");
        for i in 0..(MAX_DANMAKU_ITEMS + 25) {
            use std::fmt::Write;
            let _ = write!(xml, r#"<d p="{i}.0,1,25,16777215,0,0,u,{i}">m{i}</d>"#);
        }
        xml.push_str("</i>");
        let parsed = parse_bilibili_xml_danmaku(xml.as_bytes()).unwrap();
        assert_eq!(parsed.len(), MAX_DANMAKU_ITEMS);
        assert_eq!(parsed[0].id, "0");
        assert_eq!(
            parsed[MAX_DANMAKU_ITEMS - 1].id,
            (MAX_DANMAKU_ITEMS - 1).to_string()
        );
    }

    #[test]
    fn danmaku_only_video_plugin_manifest_and_execution() {
        let js = r##"
export default definePlugin({
  id: "danmaku-only-test",
  name: "Test Danmaku Provider",
  version: "1.0.0",
  domain: "video",
  baseUrl: "https://danmaku.example.com",
  searchDanmaku(_ctx, { title }) {
    return [{ danmakuId: "ep-101", title, episodeTitle: "第1集", danmakuCount: 2 }];
  },
  getDanmaku(_ctx, { danmakuId }) {
    return {
      sourceLabel: "TestAPI",
      items: [
        { id: "1", time: 5.5, mode: "scroll", color: 16776960, text: "hello " + danmakuId },
        { id: "2", timeMs: 1200, mode: "top", color: "#00ffcc", text: "first!" },
      ],
    };
  },
  getComments(_ctx, { page }) {
    return {
      total: 1,
      hasMore: false,
      items: [{
        id: "c1",
        author: "Alice",
        avatarUrl: "/avatar.jpg",
        content: "Nice episode (page " + page + ")",
        likes: 42,
        replies: [{ id: "r1", author: "Bob", content: "Agreed" }],
      }],
    };
  },
});
"##;
        let manifest = inspect_js_plugin_manifest(js).unwrap();
        assert!(!manifest.has_search);
        assert!(!manifest.has_detail);
        assert!(!manifest.has_stream);
        assert!(manifest.has_comments);
        assert!(manifest.has_danmaku);
        assert!(manifest.has_danmaku_search);

        let cfg = HttpClientConfig::default();
        let cancel = Arc::new(AtomicBool::new(false));

        let cands = PluginV2Runner::search_danmaku_sync(
            js,
            &manifest,
            SourceRuntimeState::default(),
            &cfg,
            serde_json::json!({ "title": "Frieren" }),
            Duration::from_secs(5),
            Duration::from_secs(5),
            cancel.clone(),
        )
        .unwrap();
        assert_eq!(cands.data.len(), 1);
        assert_eq!(cands.data[0].danmaku_id, "ep-101");

        let dm = PluginV2Runner::fetch_danmaku_sync(
            js,
            &manifest,
            SourceRuntimeState::default(),
            &cfg,
            serde_json::json!({ "danmakuId": "ep-101" }),
            Duration::from_secs(5),
            Duration::from_secs(5),
            cancel.clone(),
        )
        .unwrap();
        assert_eq!(dm.data.items.len(), 2);
        assert_eq!(dm.data.items[0].time_ms, 1200);
        assert_eq!(dm.data.items[0].color, "#00FFCC");
        assert_eq!(dm.data.items[1].time_ms, 5500);
        assert_eq!(dm.data.items[1].color, "#FFFF00");
        assert_eq!(dm.data.items[1].text, "hello ep-101");

        let comments = PluginV2Runner::fetch_comments_sync(
            js,
            &manifest,
            SourceRuntimeState::default(),
            &cfg,
            serde_json::json!({ "page": 1, "sort": "hot" }),
            1,
            Duration::from_secs(5),
            Duration::from_secs(5),
            cancel,
        )
        .unwrap();
        assert_eq!(comments.data.items.len(), 1);
        assert_eq!(
            comments.data.items[0].avatar_url.as_deref(),
            Some("https://danmaku.example.com/avatar.jpg")
        );
        assert_eq!(comments.data.items[0].replies.len(), 1);
    }
}
