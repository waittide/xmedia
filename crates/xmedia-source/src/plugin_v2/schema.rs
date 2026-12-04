use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use uuid::Uuid;
use xmedia_core::domain::library::MediaKind;

use crate::crud::SourceSummaryDto;
use crate::http::{is_forbidden_custom_header, lookup_cookie_in_jar};
use crate::model::{ConcurrentRateSpec, ExecutionDiagnostics, parse_concurrent_rate};
use crate::proxy::strip_cross_origin_headers;

fn default_true() -> bool {
    true
}

fn default_country_code() -> String {
    "86".to_string()
}

fn default_home_style() -> String {
    "scroller".to_string()
}

/// Normalizes and validates a plugin-declared cover aspect ratio string.
///
/// Accepts standard `"W:H"` or `"W/H"` ratios (e.g. `"16:9"`, `"9:16"`, `"4:3"`, `"3:4"`,
/// `"2:3"`, `"3:2"`, `"1:1"`, `"16:10"`) as well as semantic aliases (`"video"`, `"square"`,
/// `"poster"`). Rejects malformed inputs or extreme ratios outside `[0.4, 2.5]` and returns a
/// canonical `"W:H"` string safe for direct CSS `aspect-ratio` mapping.
pub fn normalize_cover_aspect(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 24 {
        return None;
    }
    match trimmed.to_ascii_lowercase().as_str() {
        "video" => return Some("16:9".to_string()),
        "square" => return Some("1:1".to_string()),
        "poster" => return Some("2:3".to_string()),
        _ => {}
    }

    let (w_raw, h_raw) = trimmed
        .split_once(':')
        .or_else(|| trimmed.split_once('/'))?;
    let w_str = w_raw.trim();
    let h_str = h_raw.trim();
    let is_clean_num = |s: &str| {
        !s.is_empty()
            && s.len() <= 10
            && s.bytes().all(|b| b.is_ascii_digit() || b == b'.')
            && s.bytes().filter(|&b| b == b'.').count() <= 1
    };
    if !is_clean_num(w_str) || !is_clean_num(h_str) {
        return None;
    }

    let w: f64 = w_str.parse().ok()?;
    let h: f64 = h_str.parse().ok()?;
    if !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 {
        return None;
    }
    let ratio = w / h;
    if !(0.4..=2.5).contains(&ratio) {
        return None;
    }

    let format_dim = |v: f64| -> String {
        if (v.round() - v).abs() < 1e-6 {
            format!("{}", v.round() as u64)
        } else {
            let s = format!("{v:.3}");
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        }
    };
    Some(format!("{}:{}", format_dim(w), format_dim(h)))
}

/// Declarative authentication capabilities exported by a Plugin v2 module (`plugin.auth`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginAuthCapsDto {
    #[serde(default)]
    pub qr_code: bool,
    #[serde(default)]
    pub otp: bool,
    #[serde(default)]
    pub password: bool,
    #[serde(default)]
    pub password_captcha: bool,
    #[serde(default)]
    pub oauth: bool,
    #[serde(default)]
    pub cookie: bool,
    #[serde(default)]
    pub has_profile: bool,
    #[serde(default)]
    pub has_logout: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cookie_hint: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refreshes: Vec<String>,
}

impl PluginAuthCapsDto {
    pub fn is_supported(&self) -> bool {
        self.qr_code
            || self.otp
            || self.password
            || self.oauth
            || self.cookie
            || self.has_profile
            || self.has_logout
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginSettingOptionDto {
    pub label: String,
    pub value: String,
}

/// Declarative user-configurable setting item exported by a Plugin v2 module (`plugin.settings`).
/// Supports `"select" | "switch" | "text" | "password" | "group"`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginSettingFieldDto {
    pub key: String,
    pub label: String,
    #[serde(rename = "type")]
    pub field_type: String,
    #[serde(default)]
    pub default_value: serde_json::Value,
    #[serde(default)]
    pub options: Vec<PluginSettingOptionDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub footer: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_when_logged_in: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<PluginSettingFieldDto>,
}

/// Collects keys of leaf setting fields marked `hide_when_logged_in` (directly or via parent group).
pub fn collect_login_hidden_setting_keys(schema: &[PluginSettingFieldDto]) -> Vec<String> {
    let mut out = Vec::new();
    fn visit(fields: &[PluginSettingFieldDto], inherited_hide: bool, out: &mut Vec<String>) {
        for f in fields {
            let hide = inherited_hide || f.hide_when_logged_in;
            if f.field_type == "group" {
                visit(&f.items, hide, out);
            } else if hide && !f.key.trim().is_empty() {
                out.push(f.key.clone());
            }
        }
    }
    visit(schema, false, &mut out);
    out
}

/// Recursively collects all leaf (non-`group`) setting fields in declaration order.
pub fn flatten_setting_leaf_fields(
    schema: &[PluginSettingFieldDto],
) -> Vec<&PluginSettingFieldDto> {
    let mut out = Vec::new();
    fn visit<'a>(fields: &'a [PluginSettingFieldDto], out: &mut Vec<&'a PluginSettingFieldDto>) {
        for f in fields {
            if f.field_type == "group" {
                visit(&f.items, out);
            } else if !f.key.trim().is_empty() {
                out.push(f);
            }
        }
    }
    visit(schema, &mut out);
    out
}

/// Declarative search filter field exported by a Plugin v2 module (`plugin.filters`).
/// Supports `"select" | "sort" | "check"`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginFilterFieldDto {
    pub key: String,
    pub label: String,
    #[serde(rename = "type")]
    pub filter_type: String,
    #[serde(default)]
    pub options: Vec<PluginSettingOptionDto>,
    #[serde(default)]
    pub can_ascend: bool,
    #[serde(default)]
    pub can_exclude: bool,
    #[serde(default)]
    pub default_value: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginExploreCategoryDto {
    pub title: String,
    pub id: String,
}

/// Componentized discovery section returned by `plugin.getHome(ctx)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(
    serialize = "T: Serialize",
    deserialize = "T: serde::de::DeserializeOwned"
))]
pub struct PluginHomeSectionDto<T = serde_json::Value> {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    #[serde(default = "default_home_style")]
    pub style: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_aspect: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub more_category_id: Option<String>,
    #[serde(default = "Vec::new")]
    pub items: Vec<T>,
}

/// Parses `getHome(ctx)` JSON output into normalized `PluginHomeSectionDto<T>` sections.
pub fn parse_home_sections<T>(
    raw: &serde_json::Value,
    mut map_items: impl FnMut(&serde_json::Value) -> Vec<T>,
) -> Vec<PluginHomeSectionDto<T>> {
    let arr = match raw {
        serde_json::Value::Array(a) => Some(a),
        serde_json::Value::Object(m) => m
            .get("sections")
            .or_else(|| m.get("items"))
            .and_then(|v| v.as_array()),
        _ => None,
    };
    let mut out = Vec::new();
    let Some(list) = arr else {
        return out;
    };
    for (idx, sec_val) in list.iter().enumerate() {
        let Some(obj) = sec_val.as_object() else {
            continue;
        };
        let Some(title) = obj
            .get("title")
            .or_else(|| obj.get("name"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
        else {
            continue;
        };
        let raw_items = obj
            .get("items")
            .or_else(|| obj.get("books"))
            .or_else(|| obj.get("comics"))
            .or_else(|| obj.get("tracks"))
            .or_else(|| obj.get("videos"))
            .unwrap_or(&serde_json::Value::Null);
        let mapped_items = map_items(raw_items);
        if mapped_items.is_empty() {
            continue;
        }
        let style_raw = obj
            .get("style")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_ascii_lowercase())
            .unwrap_or_else(default_home_style);
        let style = match style_raw.as_str() {
            "banner" | "scroller" | "list" | "grid" => style_raw,
            _ => default_home_style(),
        };
        let str_opt = |k1: &str, k2: &str| -> Option<String> {
            obj.get(k1)
                .or_else(|| obj.get(k2))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
        };
        out.push(PluginHomeSectionDto {
            id: str_opt("id", "key").or_else(|| Some(format!("sec_{idx}"))),
            title,
            subtitle: str_opt("subtitle", "description"),
            style,
            cover_aspect: str_opt("coverAspect", "cover_aspect")
                .as_deref()
                .and_then(normalize_cover_aspect),
            more_category_id: str_opt("moreCategoryId", "more_category_id"),
            items: mapped_items,
        });
    }
    out
}

/// Raw deep-link payload returned by `plugin.resolveUrl(ctx, { url })`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginResolvedUrlPayload {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toc_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chapter_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub play_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_url: Option<String>,
}

/// Enriched deep-link resolution response returned by `POST /api/v1/plugins/resolve-url`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginResolvedUrlDto {
    pub source_id: Uuid,
    pub source_name: String,
    pub domain: MediaKind,
    #[serde(flatten)]
    pub resolved: PluginResolvedUrlPayload,
}

/// Static manifest extracted safely (with 0 network access) from a Plugin v2 JS module.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginV2Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub domain: MediaKind,
    pub base_url: String,
    #[serde(default)]
    pub group: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_keyword: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate_limit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reading_direction: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_aspect: Option<String>,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    #[serde(default)]
    pub media_headers: HashMap<String, String>,
    #[serde(default)]
    pub qualities: Vec<String>,
    #[serde(default)]
    pub explore_categories: Vec<PluginExploreCategoryDto>,
    #[serde(default)]
    pub filters: Vec<PluginFilterFieldDto>,
    #[serde(default)]
    pub has_search: bool,
    #[serde(default)]
    pub has_categories: bool,
    #[serde(default)]
    pub has_explore: bool,
    #[serde(default)]
    pub has_home: bool,
    #[serde(default)]
    pub has_url_resolver: bool,
    #[serde(default)]
    pub has_media_modifier: bool,
    #[serde(default)]
    pub has_detail: bool,
    #[serde(default)]
    pub has_toc: bool,
    #[serde(default)]
    pub has_content: bool,
    #[serde(default)]
    pub has_stream: bool,
    #[serde(default)]
    pub has_lyrics: bool,
    #[serde(default)]
    pub has_lyrics_search: bool,
    #[serde(default)]
    pub has_cover_resolver: bool,
    #[serde(default)]
    pub has_comments: bool,
    #[serde(default)]
    pub has_danmaku: bool,
    #[serde(default)]
    pub has_danmaku_search: bool,
    #[serde(default)]
    pub auth: PluginAuthCapsDto,
    #[serde(default)]
    pub settings: Vec<PluginSettingFieldDto>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub weight: i64,
}

/// Authenticated upstream account profile returned by `plugin.auth.getProfile(ctx)`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginProfileDto {
    #[serde(default)]
    pub logged_in: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nickname: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vip_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// Request payload for `POST /api/v1/plugins/{id}/auth`.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum PluginAuthActionRequest {
    Status,
    QrCreate,
    QrPoll {
        key: String,
    },
    OtpSend {
        #[serde(default = "default_country_code")]
        country_code: String,
        phone: String,
    },
    OtpVerify {
        #[serde(default = "default_country_code")]
        country_code: String,
        phone: String,
        code: String,
    },
    PasswordCaptcha,
    PasswordLogin {
        username: String,
        password: String,
        #[serde(default)]
        captcha_id: Option<String>,
        #[serde(default)]
        captcha_code: Option<String>,
    },
    #[serde(rename = "oauth_start", alias = "o_auth_start")]
    OAuthStart {
        #[serde(default)]
        redirect_uri: Option<String>,
    },
    #[serde(rename = "oauth_exchange", alias = "o_auth_exchange")]
    OAuthExchange {
        code: String,
        #[serde(default)]
        state: Option<String>,
        #[serde(default)]
        redirect_uri: Option<String>,
    },
    CookieLogin {
        cookie: String,
    },
    Logout,
}

/// Unified response payload for `POST /api/v1/plugins/{id}/auth`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginAuthActionResponseDto<S = SourceSummaryDto> {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qr_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qr_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qr_image: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub captcha_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub captcha_image: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oauth_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oauth_state: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cooldown_secs: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<PluginProfileDto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refreshed_scopes: Vec<String>,
    pub diagnostics: ExecutionDiagnostics,
    pub source: S,
}

/// Request payload for `PUT /api/v1/plugins/{id}/settings`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct UpdatePluginSettingsRequest {
    pub values: HashMap<String, serde_json::Value>,
}

impl PluginV2Manifest {
    pub fn parse_rate_limit(&self) -> Option<ConcurrentRateSpec> {
        parse_concurrent_rate(self.rate_limit.as_deref())
    }

    pub fn default_test_keyword<'a>(&'a self, fallback: &'a str) -> &'a str {
        self.check_keyword
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(fallback)
    }

    /// Builds sanitized media/image headers for `target_url`, merging `headers` + `media_headers`
    /// (`media_headers` takes precedence), stripping forbidden/`Range`/cross-origin headers, and
    /// attaching matching cookie-jar entries.
    pub fn build_media_headers_with_cookies(
        &self,
        cookies: &HashMap<String, String>,
        target_url: &str,
    ) -> HashMap<String, String> {
        let mut out = HashMap::new();
        for map in [&self.headers, &self.media_headers] {
            for (k, v) in map {
                let k_trim = k.trim();
                if k_trim.is_empty()
                    || k_trim.eq_ignore_ascii_case("range")
                    || is_forbidden_custom_header(k_trim)
                {
                    continue;
                }
                out.retain(|existing: &String, _| !existing.eq_ignore_ascii_case(k_trim));
                out.insert(k_trim.to_string(), v.clone());
            }
        }
        strip_cross_origin_headers(&mut out, &self.base_url, target_url);
        if !out.keys().any(|k| k.eq_ignore_ascii_case("cookie")) {
            let ck = lookup_cookie_in_jar(cookies, target_url);
            if !ck.is_empty() {
                out.insert("Cookie".to_string(), ck);
            }
        }
        out
    }
}
