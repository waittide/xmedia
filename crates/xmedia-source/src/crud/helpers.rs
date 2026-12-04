use std::collections::{HashMap, HashSet};

use jiff::Timestamp;
use uuid::Uuid;
use xmedia_core::domain::library::MediaKind;

use super::dto::{MASKED_SECRET_PLACEHOLDER, SourceSummaryDto};
use crate::model::SourceRuntimeState;
use crate::plugin_v2::{
    PluginAuthCapsDto, PluginExploreCategoryDto, PluginFilterFieldDto, PluginSettingFieldDto,
    flatten_setting_leaf_fields,
};

pub struct SourceRecordSnapshot<'a> {
    pub id: Uuid,
    pub domain: MediaKind,
    pub name: &'a str,
    pub source_url: &'a str,
    pub group_name: &'a str,
    pub enabled: bool,
    pub weight: i64,
    pub runtime_state: &'a SourceRuntimeState,
    pub last_test_ok: Option<bool>,
    pub last_test_msg: Option<&'a str>,
    pub updated_at: Timestamp,
}

#[derive(Debug, Clone, Default)]
pub struct ParsedSourceSummaryMeta {
    pub plugin_id: Option<String>,
    pub version: Option<String>,
    pub comment: Option<String>,
    pub check_keyword: Option<String>,
    pub auth: Option<PluginAuthCapsDto>,
    pub settings_schema: Vec<PluginSettingFieldDto>,
    pub filters_schema: Vec<PluginFilterFieldDto>,
    pub explore_categories: Vec<PluginExploreCategoryDto>,
    pub has_explore: bool,
    pub has_home: bool,
    pub has_url_resolver: bool,
    pub has_media_modifier: bool,
    pub has_comments: bool,
    pub has_danmaku: bool,
    pub has_danmaku_search: bool,
    pub cover_aspect: Option<String>,
}

pub fn build_source_summary(
    rec: SourceRecordSnapshot<'_>,
    meta: ParsedSourceSummaryMeta,
) -> SourceSummaryDto {
    let mut cookie_hosts: Vec<String> = rec.runtime_state.cookies.keys().cloned().collect();
    cookie_hosts.sort();

    let mut settings_values = HashMap::new();
    for field in flatten_setting_leaf_fields(&meta.settings_schema) {
        let raw_val = rec
            .runtime_state
            .settings
            .get(&field.key)
            .cloned()
            .unwrap_or_else(|| field.default_value.clone());
        let masked_val = if field.field_type == "password" {
            match raw_val.as_str() {
                Some(s) if !s.is_empty() => {
                    serde_json::Value::String(MASKED_SECRET_PLACEHOLDER.to_string())
                }
                _ => serde_json::Value::String(String::new()),
            }
        } else {
            raw_val
        };
        settings_values.insert(field.key.clone(), masked_val);
    }

    SourceSummaryDto {
        id: rec.id,
        domain: rec.domain,
        plugin_id: meta.plugin_id,
        name: clean_plugin_display_name(rec.name),
        version: meta.version,
        source_url: rec.source_url.to_string(),
        group_name: rec.group_name.to_string(),
        comment: meta.comment,
        check_keyword: meta.check_keyword,
        enabled: rec.enabled,
        weight: rec.weight,
        auth: meta.auth.filter(|a| a.is_supported()),
        settings_schema: meta.settings_schema,
        filters_schema: meta.filters_schema,
        explore_categories: meta.explore_categories,
        has_explore: meta.has_explore,
        has_home: meta.has_home,
        has_url_resolver: meta.has_url_resolver,
        has_media_modifier: meta.has_media_modifier,
        has_comments: meta.has_comments,
        has_danmaku: meta.has_danmaku,
        has_danmaku_search: meta.has_danmaku_search,
        cover_aspect: meta.cover_aspect,
        settings_values,
        cookie_hosts,
        last_test_ok: rec.last_test_ok,
        last_test_msg: rec.last_test_msg.map(ToString::to_string),
        updated_at: rec.updated_at,
    }
}

/// Strips parenthesized annotations (`(...)` and `（...）`) from plugin display names,
/// collapsing extra whitespace and falling back to the trimmed original if stripping empties it.
pub fn clean_plugin_display_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(trimmed.len());
    let mut depth: usize = 0;
    for ch in trimmed.chars() {
        match ch {
            '(' | '（' => {
                depth += 1;
            }
            ')' | '）' => {
                depth = depth.saturating_sub(1);
            }
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    let collapsed = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        trimmed.to_string()
    } else {
        collapsed
    }
}

pub fn dedup_preserve_order_uuids(ids: Vec<Uuid>) -> Vec<Uuid> {
    let mut seen = HashSet::with_capacity(ids.len());
    ids.into_iter().filter(|id| seen.insert(*id)).collect()
}

/// Computes descending `weight = (total - idx) * 10` for `ordered_ids` followed by
/// remaining items sorted by `(weight DESC, name ASC)`. Returns `(item, target_weight)` pairs.
pub fn compute_reorder_targets<T>(
    mut rows: Vec<T>,
    ordered_ids: &[Uuid],
    id_fn: impl Fn(&T) -> Uuid,
    weight_fn: impl Fn(&T) -> i64,
    name_fn: impl Fn(&T) -> &str,
) -> Vec<(T, i64)> {
    rows.sort_by(|a, b| {
        weight_fn(b)
            .cmp(&weight_fn(a))
            .then_with(|| name_fn(a).cmp(name_fn(b)))
    });

    let mut by_id: HashMap<Uuid, T> = rows.into_iter().map(|r| (id_fn(&r), r)).collect();

    let mut final_order: Vec<T> = Vec::with_capacity(by_id.len());
    for id in ordered_ids {
        if let Some(rec) = by_id.remove(id) {
            final_order.push(rec);
        }
    }
    if !by_id.is_empty() {
        let mut rest: Vec<T> = by_id.into_values().collect();
        rest.sort_by(|a, b| {
            weight_fn(b)
                .cmp(&weight_fn(a))
                .then_with(|| name_fn(a).cmp(name_fn(b)))
        });
        final_order.extend(rest);
    }

    let total = final_order.len() as i64;
    final_order
        .into_iter()
        .enumerate()
        .map(|(idx, rec)| (rec, (total - idx as i64) * 10))
        .collect()
}

pub fn merge_runtime_state(
    existing: Option<SourceRuntimeState>,
    new_state: SourceRuntimeState,
) -> SourceRuntimeState {
    let Some(mut merged) = existing else {
        return new_state;
    };
    merged.cookies.extend(new_state.cookies);
    merged.cache.extend(new_state.cache);
    merged.settings.extend(new_state.settings);
    merged.auth_epoch = merged.auth_epoch.max(new_state.auth_epoch);
    merged.logout_epoch = merged.logout_epoch.max(new_state.logout_epoch);
    merged
}

fn parse_cookie_pairs(raw: &str) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = Vec::new();
    for part in raw.split(';') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim().to_string();
            let val = v.trim().to_string();
            if key.is_empty() {
                continue;
            }
            if let Some(slot) = pairs.iter_mut().find(|(ek, _)| ek == &key) {
                slot.1 = val;
            } else {
                pairs.push((key, val));
            }
        }
    }
    pairs
}

fn serialize_cookie_pairs(pairs: Vec<(String, String)>) -> String {
    pairs
        .into_iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("; ")
}

fn merge_cookie_string_with_base(
    base_str: Option<&str>,
    cur_str: Option<&str>,
    upd_str: Option<&str>,
    prefer_current_on_conflict: bool,
) -> Option<String> {
    let has_pairs = [base_str, cur_str, upd_str]
        .into_iter()
        .flatten()
        .any(|s| !parse_cookie_pairs(s).is_empty());
    if !has_pairs {
        if prefer_current_on_conflict && cur_str != base_str {
            return cur_str.map(ToString::to_string);
        }
        return match upd_str {
            None => {
                if cur_str == base_str {
                    None
                } else {
                    cur_str.map(ToString::to_string)
                }
            }
            Some(u) => {
                if base_str == Some(u) {
                    cur_str.map(ToString::to_string)
                } else {
                    Some(u.to_string())
                }
            }
        };
    }

    let base_pairs = base_str.map(parse_cookie_pairs).unwrap_or_default();
    let mut cur_pairs = cur_str.map(parse_cookie_pairs).unwrap_or_default();
    let upd_pairs = upd_str.map(parse_cookie_pairs).unwrap_or_default();

    let base_map: HashMap<&str, &str> = base_pairs
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    let upd_map: HashMap<&str, &str> = upd_pairs
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();

    cur_pairs.retain(|(name, cur_val)| {
        if upd_map.contains_key(name.as_str()) {
            true
        } else {
            base_map.get(name.as_str()) != Some(&cur_val.as_str())
        }
    });

    for (name, upd_val) in upd_pairs {
        if base_map.get(name.as_str()) != Some(&upd_val.as_str()) {
            if let Some(slot) = cur_pairs.iter_mut().find(|(cn, _)| cn == &name) {
                let cur_changed = base_map.get(name.as_str()) != Some(&slot.1.as_str());
                if !(prefer_current_on_conflict && cur_changed) {
                    slot.1 = upd_val;
                }
            } else {
                cur_pairs.push((name, upd_val));
            }
        }
    }

    if cur_pairs.is_empty() {
        if let Some("") = upd_str
            && base_str != Some("")
        {
            Some(String::new())
        } else {
            None
        }
    } else {
        Some(serialize_cookie_pairs(cur_pairs))
    }
}

fn merge_cookies_with_base(
    base: &HashMap<String, String>,
    merged: &mut HashMap<String, String>,
    updated: HashMap<String, String>,
    prefer_current_on_conflict: bool,
) {
    let mut hosts: HashSet<String> = base.keys().cloned().collect();
    hosts.extend(merged.keys().cloned());
    hosts.extend(updated.keys().cloned());

    for host in hosts {
        let b = base.get(&host).map(String::as_str);
        let c = merged.get(&host).map(String::as_str);
        let u = updated.get(&host).map(String::as_str);
        match merge_cookie_string_with_base(b, c, u, prefer_current_on_conflict) {
            Some(val) => {
                merged.insert(host, val);
            }
            None => {
                merged.remove(&host);
            }
        }
    }
}

fn merge_map_with_base(
    base: &HashMap<String, String>,
    merged: &mut HashMap<String, String>,
    updated: HashMap<String, String>,
) {
    for key in base.keys() {
        if !updated.contains_key(key) && merged.get(key) == base.get(key) {
            merged.remove(key);
        }
    }
    for (key, value) in updated {
        if base.get(&key) != Some(&value) {
            merged.insert(key, value);
        }
    }
}

fn is_oauth_session_cache_key(key: &str) -> bool {
    matches!(
        key,
        "oauth_access_token" | "oauth_refresh_token" | "__x_oauth_pending"
    )
}

pub fn merge_runtime_state_with_base(
    base: &SourceRuntimeState,
    current: Option<SourceRuntimeState>,
    mut updated: SourceRuntimeState,
) -> SourceRuntimeState {
    let Some(mut merged) = current else {
        return updated;
    };

    if merged.logout_epoch > base.logout_epoch {
        // An explicit Logout occurred while this request was in flight: drop all stale
        // cookies and OAuth session tokens so logged-out state cannot be resurrected.
        updated.cache.retain(|k, _| !is_oauth_session_cache_key(k));
        let mut non_oauth_base = base.cache.clone();
        non_oauth_base.retain(|k, _| !is_oauth_session_cache_key(k));
        merge_map_with_base(&non_oauth_base, &mut merged.cache, updated.cache);
    } else if merged.auth_epoch > base.auth_epoch {
        // A login committed while this request was in flight: preserve non-conflicting
        // cookies set by the in-flight request while protecting freshly committed login
        // cookies and OAuth tokens on any conflicting keys.
        merge_cookies_with_base(&base.cookies, &mut merged.cookies, updated.cookies, true);
        updated.cache.retain(|k, _| !is_oauth_session_cache_key(k));
        let mut non_oauth_base = base.cache.clone();
        non_oauth_base.retain(|k, _| !is_oauth_session_cache_key(k));
        merge_map_with_base(&non_oauth_base, &mut merged.cache, updated.cache);
    } else {
        merged.auth_epoch = merged.auth_epoch.max(updated.auth_epoch);
        merged.logout_epoch = merged.logout_epoch.max(updated.logout_epoch);
        merge_cookies_with_base(&base.cookies, &mut merged.cookies, updated.cookies, false);
        merge_map_with_base(&base.cache, &mut merged.cache, updated.cache);
    }

    for key in base.settings.keys() {
        if !updated.settings.contains_key(key) && merged.settings.get(key) == base.settings.get(key)
        {
            merged.settings.remove(key);
        }
    }
    for (key, value) in updated.settings {
        if base.settings.get(&key) != Some(&value) {
            merged.settings.insert(key, value);
        }
    }
    merged
}

/// Merges an explicit authentication commit (`CookieLogin`, `PasswordLogin`, `QrPoll`, `OtpVerify`,
/// `OAuthExchange`) onto `current`, allowing concurrent login commits to merge additively while
/// still respecting an intervening `Logout` (`current.logout_epoch > base.logout_epoch`).
pub fn merge_auth_commit_state_with_base(
    base: &SourceRuntimeState,
    current: Option<SourceRuntimeState>,
    mut updated: SourceRuntimeState,
) -> SourceRuntimeState {
    let next_auth_epoch = current
        .as_ref()
        .map(|c| c.auth_epoch)
        .unwrap_or(base.auth_epoch)
        .saturating_add(1);
    let Some(mut merged) = current else {
        updated.auth_epoch = next_auth_epoch;
        return updated;
    };

    if merged.logout_epoch > base.logout_epoch {
        updated.cache.retain(|k, _| !is_oauth_session_cache_key(k));
        let mut non_oauth_base = base.cache.clone();
        non_oauth_base.retain(|k, _| !is_oauth_session_cache_key(k));
        merge_map_with_base(&non_oauth_base, &mut merged.cache, updated.cache);
    } else {
        merge_cookies_with_base(&base.cookies, &mut merged.cookies, updated.cookies, false);
        merge_map_with_base(&base.cache, &mut merged.cache, updated.cache);
        merged.auth_epoch = next_auth_epoch;
    }

    for key in base.settings.keys() {
        if !updated.settings.contains_key(key) && merged.settings.get(key) == base.settings.get(key)
        {
            merged.settings.remove(key);
        }
    }
    for (key, value) in updated.settings {
        if base.settings.get(&key) != Some(&value) {
            merged.settings.insert(key, value);
        }
    }

    merged
}
