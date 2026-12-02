use std::collections::HashMap;

use jiff::Timestamp;
use uuid::Uuid;
use xmedia_core::domain::activity::UserActivityDaily;
use xmedia_core::domain::error::DomainResult;
use xmedia_core::domain::library::MediaKind;
use xmedia_core::domain::online_item::{OnlineItemSourceKind, OnlineLibraryItem};
use xmedia_core::domain::preferences::{
    BookReaderPreferences, ComicReaderPreferences, MusicPlaybackPreferences, UiPreferences,
    VideoPlaybackPreferences,
};
use xmedia_core::domain::repository::{
    OnlineItemDeleteScope, UserLookup, UserMutation, UserPluginRow,
};
use xmedia_core::domain::sync::{SyncRecord, SyncScope};
use xmedia_core::domain::user::UserId;

use super::payloads::{
    ActivityDailyPayload, OnlineItemPayload, PluginAuthPayload, PluginSpecPayload,
    activity_sync_key, online_item_sync_key, parse_activity_sync_key, plugin_stable_key,
};
use super::{ApplyOutcome, SnapshotEntry, SyncService};

const PREF_KEY_UI: &str = "ui";
const PREF_KEY_BOOK: &str = "book";
const PREF_KEY_COMIC: &str = "comic";
const PREF_KEY_MUSIC: &str = "music";
const PREF_KEY_VIDEO: &str = "video";
const PREF_KEY_PLUGIN_REPOS: &str = "plugin_repos";

pub async fn collect_core_entries(
    svc: &SyncService,
    user_id: UserId,
    local_device_id: &str,
    existing_records: &[SyncRecord],
) -> DomainResult<Vec<SnapshotEntry>> {
    let mut entries = Vec::new();

    // 1. User preferences (split by section so UI / per-domain reader prefs merge cleanly)
    if let Some(user) = svc.users.find(UserLookup::Id(user_id)).await? {
        let prefs = user.preferences;
        let defaults = xmedia_core::domain::user::UserPreferences::default();
        let ts = user.updated_at;
        let sections: [(&str, serde_json::Value, bool); 6] = [
            (
                PREF_KEY_UI,
                serde_json::to_value(prefs.ui()).unwrap_or_default(),
                prefs.ui() == defaults.ui(),
            ),
            (
                PREF_KEY_BOOK,
                serde_json::to_value(prefs.book()).unwrap_or_default(),
                prefs.book() == defaults.book(),
            ),
            (
                PREF_KEY_COMIC,
                serde_json::to_value(prefs.comic()).unwrap_or_default(),
                prefs.comic() == defaults.comic(),
            ),
            (
                PREF_KEY_MUSIC,
                serde_json::to_value(prefs.music()).unwrap_or_default(),
                prefs.music() == defaults.music(),
            ),
            (
                PREF_KEY_VIDEO,
                serde_json::to_value(prefs.video()).unwrap_or_default(),
                prefs.video() == defaults.video(),
            ),
            (
                PREF_KEY_PLUGIN_REPOS,
                serde_json::to_value(prefs.raw_plugin_repos()).unwrap_or_default(),
                prefs.raw_plugin_repos() == defaults.raw_plugin_repos(),
            ),
        ];
        for (key, payload, is_default) in sections {
            // Untouched default preferences on a freshly initialized client should yield to
            // real server preferences during first sync, while still capturing later edits.
            let entry_ts = if is_default {
                Timestamp::UNIX_EPOCH
            } else {
                ts
            };
            entries.push(SnapshotEntry {
                scope: SyncScope::UserPref,
                entity_key: key.to_string(),
                updated_at: entry_ts,
                payload,
            });
        }
    }

    // 2. Daily activity heatmap (bucketed by device_id so multi-device time sums accurately)
    let mut other_device_totals: HashMap<(MediaKind, String), (u64, u32)> = HashMap::new();
    for rec in existing_records
        .iter()
        .filter(|r| r.scope == SyncScope::ActivityDaily && !r.deleted)
    {
        if let Some((dev, kind, date)) = parse_activity_sync_key(&rec.entity_key)
            && dev != local_device_id
            && let Ok(p) = serde_json::from_value::<ActivityDailyPayload>(rec.payload.clone())
        {
            let agg = other_device_totals
                .entry((kind, date.to_string()))
                .or_insert((0, 0));
            agg.0 = agg.0.saturating_add(p.duration_secs);
            agg.1 = agg.1.saturating_add(p.active_sessions);
        }
    }

    for &kind in &[
        MediaKind::Book,
        MediaKind::Comic,
        MediaKind::Music,
        MediaKind::Video,
    ] {
        let rows = svc.activity.list_by_user_and_domain(user_id, kind).await?;
        for row in rows {
            let (other_dur, other_sess) = other_device_totals
                .get(&(kind, row.activity_date.clone()))
                .copied()
                .unwrap_or((0, 0));
            let local_dur = row.duration_secs.saturating_sub(other_dur);
            let local_sess = row.active_sessions.saturating_sub(other_sess);
            if local_dur == 0 && local_sess == 0 {
                continue;
            }
            let payload = ActivityDailyPayload {
                media_kind: kind,
                activity_date: row.activity_date.clone(),
                duration_secs: local_dur,
                active_sessions: local_sess,
                last_item_title: row.last_item_title.clone(),
            };
            entries.push(SnapshotEntry {
                scope: SyncScope::ActivityDaily,
                entity_key: activity_sync_key(local_device_id, kind, &row.activity_date),
                updated_at: row.updated_at,
                payload: serde_json::to_value(payload).unwrap_or_default(),
            });
        }
    }

    // 3. Plugins (split into PluginSpec and PluginAuth so login cookies never clobber config)
    let plugins = svc.plugins.list_by_user(user_id, None).await?;
    let mut plugin_key_by_uuid: HashMap<String, String> = HashMap::new();
    for plugin in &plugins {
        let stable_key =
            plugin_stable_key(plugin.media_kind, &plugin.source_url, &plugin.raw_source);
        plugin_key_by_uuid.insert(plugin.id.to_string(), stable_key.clone());

        let spec = PluginSpecPayload {
            media_kind: plugin.media_kind,
            name: plugin.name.clone(),
            source_url: plugin.source_url.clone(),
            group_name: plugin.group_name.clone(),
            enabled: plugin.enabled,
            weight: plugin.weight,
            raw_source: plugin.raw_source.clone(),
        };
        entries.push(SnapshotEntry {
            scope: SyncScope::PluginSpec,
            entity_key: stable_key.clone(),
            updated_at: plugin.updated_at,
            payload: serde_json::to_value(spec).unwrap_or_default(),
        });

        let auth = PluginAuthPayload {
            media_kind: plugin.media_kind,
            runtime_state: plugin.runtime_state.clone(),
        };
        entries.push(SnapshotEntry {
            scope: SyncScope::PluginAuth,
            entity_key: stable_key,
            updated_at: plugin.updated_at,
            payload: serde_json::to_value(auth).unwrap_or_default(),
        });
    }

    // 4. Online library items (progress + favorite across all 4 domains)
    for &kind in &[
        MediaKind::Book,
        MediaKind::Comic,
        MediaKind::Music,
        MediaKind::Video,
    ] {
        let items = svc.online_items.list_by_user(user_id, kind).await?;
        for item in items {
            let source_stable_key = match item.source_kind {
                OnlineItemSourceKind::Online => match plugin_key_by_uuid.get(&item.source_id) {
                    Some(k) => k.clone(),
                    None => continue,
                },
                OnlineItemSourceKind::Remote => item.source_id.clone(),
            };
            let entity_key = online_item_sync_key(
                item.media_kind,
                item.source_kind,
                &source_stable_key,
                &item.item_key,
            );
            let payload = OnlineItemPayload {
                media_kind: item.media_kind,
                source_kind: item.source_kind,
                source_stable_key,
                item_key: item.item_key,
                title: item.title,
                subtitle: item.subtitle,
                cover_url: item.cover_url,
                intro: item.intro,
                kind: item.kind,
                extra: item.extra,
                favorite: item.favorite,
                favorited_at: item.favorited_at,
                progress: item.progress,
                progress_at: item.progress_at,
            };
            entries.push(SnapshotEntry {
                scope: SyncScope::OnlineItem,
                entity_key,
                updated_at: item.updated_at,
                payload: serde_json::to_value(payload).unwrap_or_default(),
            });
        }
    }

    Ok(entries)
}

pub async fn apply_core_record(
    svc: &SyncService,
    user_id: UserId,
    record: &SyncRecord,
) -> DomainResult<ApplyOutcome> {
    match record.scope {
        SyncScope::UserPref => apply_user_pref(svc, user_id, record).await,
        SyncScope::ActivityDaily => {
            // Recomputed in bulk by `recompute_daily_activities` after journal update.
            Ok(ApplyOutcome::Applied)
        }
        SyncScope::PluginSpec => apply_plugin_spec(svc, user_id, record).await,
        SyncScope::PluginAuth => apply_plugin_auth(svc, user_id, record).await,
        SyncScope::OnlineItem => apply_online_item(svc, user_id, record).await,
        _ => Ok(ApplyOutcome::Applied),
    }
}

async fn apply_user_pref(
    svc: &SyncService,
    user_id: UserId,
    record: &SyncRecord,
) -> DomainResult<ApplyOutcome> {
    if record.deleted {
        return Ok(ApplyOutcome::Applied);
    }
    let Some(user) = svc.users.find(UserLookup::Id(user_id)).await? else {
        return Ok(ApplyOutcome::Deferred);
    };
    let mut prefs = user.preferences;
    match record.entity_key.as_str() {
        PREF_KEY_UI => {
            if let Ok(ui) = serde_json::from_value::<UiPreferences>(record.payload.clone()) {
                prefs.apply_ui(ui);
            }
        }
        PREF_KEY_BOOK => {
            if let Ok(book) =
                serde_json::from_value::<BookReaderPreferences>(record.payload.clone())
            {
                prefs.apply_book(book);
            }
        }
        PREF_KEY_COMIC => {
            if let Ok(comic) =
                serde_json::from_value::<ComicReaderPreferences>(record.payload.clone())
            {
                prefs.apply_comic(comic);
            }
        }
        PREF_KEY_MUSIC => {
            if let Ok(music) =
                serde_json::from_value::<MusicPlaybackPreferences>(record.payload.clone())
            {
                prefs.apply_music(music);
            }
        }
        PREF_KEY_VIDEO => {
            if let Ok(video) =
                serde_json::from_value::<VideoPlaybackPreferences>(record.payload.clone())
            {
                prefs.apply_video(video);
            }
        }
        PREF_KEY_PLUGIN_REPOS => {
            if let Ok(repos) = serde_json::from_value::<Option<Vec<String>>>(record.payload.clone())
            {
                prefs.apply_raw_plugin_repos(repos);
            }
        }
        _ => return Ok(ApplyOutcome::Applied),
    }
    svc.users
        .update(
            user_id,
            UserMutation::Preferences(&prefs),
            record.updated_at,
        )
        .await?;
    Ok(ApplyOutcome::Applied)
}

async fn find_plugin_by_stable_key(
    svc: &SyncService,
    user_id: UserId,
    stable_key: &str,
) -> DomainResult<Option<UserPluginRow>> {
    let all = svc.plugins.list_by_user(user_id, None).await?;
    Ok(all
        .into_iter()
        .find(|p| plugin_stable_key(p.media_kind, &p.source_url, &p.raw_source) == stable_key))
}

async fn apply_plugin_spec(
    svc: &SyncService,
    user_id: UserId,
    record: &SyncRecord,
) -> DomainResult<ApplyOutcome> {
    let existing = find_plugin_by_stable_key(svc, user_id, &record.entity_key).await?;
    if record.deleted {
        if let Some(row) = existing {
            svc.plugins.delete(row.id).await?;
        }
        return Ok(ApplyOutcome::Applied);
    }

    let Ok(spec) = serde_json::from_value::<PluginSpecPayload>(record.payload.clone()) else {
        return Ok(ApplyOutcome::Applied);
    };

    if let Some(mut row) = existing {
        // Preserve existing `runtime_state` (cookies/auth) — handled independently by PluginAuth.
        row.name = spec.name;
        row.source_url = spec.source_url;
        row.group_name = spec.group_name;
        row.enabled = spec.enabled;
        row.weight = spec.weight;
        row.raw_source = spec.raw_source;
        row.updated_at = record.updated_at;
        svc.plugins.save(&row).await?;
    } else {
        let row = UserPluginRow {
            id: Uuid::now_v7(),
            user_id: user_id.0,
            media_kind: spec.media_kind,
            name: spec.name,
            source_url: spec.source_url,
            group_name: spec.group_name,
            enabled: spec.enabled,
            weight: spec.weight,
            raw_source: spec.raw_source,
            runtime_state: serde_json::json!({}),
            last_test_ok: None,
            last_test_msg: None,
            created_at: record.updated_at,
            updated_at: record.updated_at,
        };
        svc.plugins.save(&row).await?;
    }
    Ok(ApplyOutcome::Applied)
}

async fn apply_plugin_auth(
    svc: &SyncService,
    user_id: UserId,
    record: &SyncRecord,
) -> DomainResult<ApplyOutcome> {
    let Some(mut row) = find_plugin_by_stable_key(svc, user_id, &record.entity_key).await? else {
        return Ok(if record.deleted {
            ApplyOutcome::Applied
        } else {
            ApplyOutcome::Deferred
        });
    };

    if record.deleted {
        row.runtime_state = serde_json::json!({});
        row.updated_at = record.updated_at;
        svc.plugins.save(&row).await?;
        return Ok(ApplyOutcome::Applied);
    }

    let Ok(auth) = serde_json::from_value::<PluginAuthPayload>(record.payload.clone()) else {
        return Ok(ApplyOutcome::Applied);
    };
    row.runtime_state = auth.runtime_state;
    row.updated_at = record.updated_at;
    svc.plugins.save(&row).await?;
    Ok(ApplyOutcome::Applied)
}

async fn apply_online_item(
    svc: &SyncService,
    user_id: UserId,
    record: &SyncRecord,
) -> DomainResult<ApplyOutcome> {
    if record.deleted {
        // Attempt to match existing item by recomputing keys across user's online items.
        let plugins = svc.plugins.list_by_user(user_id, None).await?;
        let plugin_key_by_uuid: HashMap<String, String> = plugins
            .into_iter()
            .map(|p| {
                (
                    p.id.to_string(),
                    plugin_stable_key(p.media_kind, &p.source_url, &p.raw_source),
                )
            })
            .collect();
        for &kind in &[
            MediaKind::Book,
            MediaKind::Comic,
            MediaKind::Music,
            MediaKind::Video,
        ] {
            for item in svc.online_items.list_by_user(user_id, kind).await? {
                let src_key = match item.source_kind {
                    OnlineItemSourceKind::Online => match plugin_key_by_uuid.get(&item.source_id) {
                        Some(k) => k.as_str(),
                        None => continue,
                    },
                    OnlineItemSourceKind::Remote => item.source_id.as_str(),
                };
                if online_item_sync_key(item.media_kind, item.source_kind, src_key, &item.item_key)
                    == record.entity_key
                {
                    svc.online_items
                        .delete_scope(OnlineItemDeleteScope::Id(item.id))
                        .await?;
                    return Ok(ApplyOutcome::Applied);
                }
            }
        }
        return Ok(ApplyOutcome::Applied);
    }

    let Ok(payload) = serde_json::from_value::<OnlineItemPayload>(record.payload.clone()) else {
        return Ok(ApplyOutcome::Applied);
    };

    let resolved_source_id = match payload.source_kind {
        OnlineItemSourceKind::Online => {
            match find_plugin_by_stable_key(svc, user_id, &payload.source_stable_key).await? {
                Some(plugin) => plugin.id.to_string(),
                None => return Ok(ApplyOutcome::Deferred),
            }
        }
        OnlineItemSourceKind::Remote => payload.source_stable_key.clone(),
    };

    let existing = svc
        .online_items
        .list_by_user(user_id, payload.media_kind)
        .await?
        .into_iter()
        .find(|item| {
            item.source_kind == payload.source_kind
                && item.source_id == resolved_source_id
                && item.item_key == payload.item_key
        });

    let item = OnlineLibraryItem {
        id: existing.as_ref().map(|e| e.id).unwrap_or_else(Uuid::now_v7),
        user_id,
        media_kind: payload.media_kind,
        source_kind: payload.source_kind,
        source_id: resolved_source_id,
        item_key: payload.item_key,
        title: payload.title,
        subtitle: payload.subtitle,
        cover_url: payload.cover_url,
        intro: payload.intro,
        kind: payload.kind,
        extra: payload.extra,
        favorite: payload.favorite,
        favorited_at: payload.favorited_at,
        progress: payload.progress,
        progress_at: payload.progress_at,
        created_at: existing
            .as_ref()
            .map(|e| e.created_at)
            .unwrap_or(record.updated_at),
        updated_at: record.updated_at,
    };
    svc.online_items.save(&item).await?;
    Ok(ApplyOutcome::Applied)
}

/// Recomputes `user_activity_daily` rows by summing all active per-device buckets in `sync_records`.
pub async fn recompute_daily_activities(
    svc: &SyncService,
    user_id: UserId,
    all_records: &[SyncRecord],
    touched_buckets: &[(MediaKind, String)],
) -> DomainResult<()> {
    if touched_buckets.is_empty() {
        return Ok(());
    }
    struct ActivityAgg {
        duration_secs: u64,
        active_sessions: u32,
        last_title: Option<(Timestamp, String)>,
        updated_at: Timestamp,
    }
    let mut agg: HashMap<(MediaKind, String), ActivityAgg> = HashMap::new();
    for rec in all_records
        .iter()
        .filter(|r| r.scope == SyncScope::ActivityDaily && !r.deleted)
    {
        if let Ok(p) = serde_json::from_value::<ActivityDailyPayload>(rec.payload.clone()) {
            let key = (p.media_kind, p.activity_date.clone());
            if !touched_buckets.contains(&key) {
                continue;
            }
            let entry = agg.entry(key).or_insert_with(|| ActivityAgg {
                duration_secs: 0,
                active_sessions: 0,
                last_title: None,
                updated_at: rec.updated_at,
            });
            entry.duration_secs = entry
                .duration_secs
                .saturating_add(p.duration_secs)
                .min(86_400);
            entry.active_sessions = entry.active_sessions.saturating_add(p.active_sessions);
            if rec.updated_at > entry.updated_at {
                entry.updated_at = rec.updated_at;
            }
            if let Some(title) = p.last_item_title {
                let replace = entry
                    .last_title
                    .as_ref()
                    .is_none_or(|(prev_ts, _)| rec.updated_at >= *prev_ts);
                if replace {
                    entry.last_title = Some((rec.updated_at, title));
                }
            }
        }
    }

    for (kind, date) in touched_buckets {
        let Some(entry) = agg.get(&(*kind, date.clone())) else {
            continue;
        };
        let existing = svc.activity.find_by_key(user_id, *kind, date).await?;
        let record = UserActivityDaily {
            id: existing.map(|e| e.id).unwrap_or_else(Uuid::now_v7),
            user_id,
            media_kind: *kind,
            activity_date: date.clone(),
            duration_secs: entry.duration_secs,
            active_sessions: entry.active_sessions,
            last_item_title: entry.last_title.as_ref().map(|(_, t)| t.clone()),
            updated_at: entry.updated_at,
        };
        svc.activity.save(&record).await?;
    }
    Ok(())
}
