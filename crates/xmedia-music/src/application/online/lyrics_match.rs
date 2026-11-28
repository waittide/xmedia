use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::user::{User, UserId};

use crate::domain::online::{
    LyricsLookupQuery, MusicRuleKind, MusicSourceSpec, parse_concurrent_rate,
};

use super::dto::{MatchOnlineLyricsInput, MatchedOnlineLyricsDto};
use super::{CancelOnDrop, MusicOnlineService};

pub(super) const LYRICS_NEGATIVE_CACHE_TTL: Duration = Duration::from_secs(24 * 60 * 60);
pub(super) const LYRICS_NEGATIVE_CACHE_MAX_ENTRIES: usize = 2048;
pub(super) const LYRICS_POSITIVE_CACHE_TTL: Duration = Duration::from_secs(30 * 60);
pub(super) const LYRICS_POSITIVE_CACHE_MAX_ENTRIES: usize = 512;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct LyricsMatchCacheKey {
    user_id: UserId,
    sources_fingerprint: u64,
    lookup_key: String,
}

fn normalize_lookup_segment(raw: &str) -> String {
    raw.trim().to_lowercase()
}

fn build_lookup_key(query: &LyricsLookupQuery) -> String {
    let dur_bucket = query.duration_secs.map(|d| d / 2).unwrap_or(0);
    format!(
        "{}|{}|{}|{}",
        normalize_lookup_segment(&query.title),
        normalize_lookup_segment(&query.artist),
        normalize_lookup_segment(query.album.as_deref().unwrap_or("")),
        dur_bucket
    )
}

fn compute_sources_fingerprint(sources: &[(u8, &xmedia_source::crud::SourceRecord)]) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for (tier, rec) in sources {
        rec.id.hash(&mut hasher);
        tier.hash(&mut hasher);
        rec.weight.hash(&mut hasher);
        rec.raw_source.hash(&mut hasher);
        rec.runtime_state.auth_epoch.hash(&mut hasher);
        rec.runtime_state.logout_epoch.hash(&mut hasher);
        let mut settings_pairs: Vec<_> = rec
            .runtime_state
            .settings
            .iter()
            .map(|(k, v)| (k.as_str(), v.to_string()))
            .collect();
        settings_pairs.sort_by(|a, b| a.0.cmp(b.0));
        settings_pairs.hash(&mut hasher);
    }
    hasher.finish()
}

fn insert_bounded_cache<K: Eq + Hash + Clone, V>(
    map: &mut HashMap<K, (V, Instant)>,
    max_entries: usize,
    key: K,
    val: V,
    ttl: Duration,
) {
    let now = Instant::now();
    if map.len() >= max_entries {
        map.retain(|_, (_, exp)| *exp > now);
    }
    if map.len() >= max_entries
        && let Some(oldest_key) = map
            .iter()
            .min_by_key(|(_, (_, exp))| *exp)
            .map(|(k, _)| k.clone())
    {
        map.remove(&oldest_key);
    }
    map.insert(key, (val, now + ttl));
}

impl MusicOnlineService {
    /// Resolves synced or plain lyrics across enabled lyrics-capable music plugins (prioritizing
    /// dedicated lyrics-only `searchLyrics` plugins first), with a 24-hour bounded negative cache
    /// for clean misses and automatic invalidation when enabled plugins change.
    pub async fn match_lyrics(
        &self,
        actor: &User,
        input: MatchOnlineLyricsInput,
    ) -> DomainResult<MatchedOnlineLyricsDto> {
        let title = input.title.trim().to_string();
        if title.is_empty() {
            return Err(DomainError::Validation("缺少歌曲标题".into()));
        }
        let query = LyricsLookupQuery {
            title,
            artist: input.artist.unwrap_or_default().trim().to_string(),
            album: input
                .album
                .map(|a| a.trim().to_string())
                .filter(|a| !a.is_empty()),
            duration_secs: input.duration_secs.filter(|&d| d > 0),
        };

        let enabled_records = self.sources.select_sources(actor, None).await?;
        let mut capable = Vec::new();
        for rec in enabled_records {
            let Ok(spec) =
                <MusicSourceSpec as xmedia_source::crud::SourceSpecAdapter>::parse_single(
                    &rec.raw_source,
                )
            else {
                continue;
            };
            if !spec.has_rule(MusicRuleKind::Lyric) && !spec.has_rule(MusicRuleKind::LyricSearch) {
                continue;
            }
            // Tier 0: pure lyrics plugins (`searchLyrics` without `getStream`)
            // Tier 1: hybrid plugins with dedicated `searchLyrics`
            // Tier 2: general music plugins with `search` + `getLyrics`
            let tier: u8 = if spec.has_rule(MusicRuleKind::LyricSearch)
                && !spec.has_rule(MusicRuleKind::Stream)
            {
                0
            } else if spec.has_rule(MusicRuleKind::LyricSearch) {
                1
            } else if spec.has_rule(MusicRuleKind::Search) && spec.has_rule(MusicRuleKind::Lyric) {
                2
            } else {
                continue;
            };
            capable.push((tier, rec, spec));
        }

        if capable.is_empty() {
            return Ok(MatchedOnlineLyricsDto::default());
        }

        capable.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| b.1.weight.cmp(&a.1.weight))
                .then_with(|| a.1.name.cmp(&b.1.name))
        });

        let fp_items: Vec<(u8, &xmedia_source::crud::SourceRecord)> =
            capable.iter().map(|(tier, rec, _)| (*tier, rec)).collect();
        let cache_key = LyricsMatchCacheKey {
            user_id: actor.id,
            sources_fingerprint: compute_sources_fingerprint(&fp_items),
            lookup_key: build_lookup_key(&query),
        };

        if input.force_refresh {
            self.lyrics_positive_cache
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&cache_key);
            self.lyrics_negative_cache
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&cache_key);
        } else {
            let now = Instant::now();
            {
                let mut pos_guard = self
                    .lyrics_positive_cache
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                if let Some((dto, exp)) = pos_guard.get(&cache_key) {
                    if *exp > now {
                        return Ok(dto.clone());
                    }
                    pos_guard.remove(&cache_key);
                }
            }
            {
                let mut neg_guard = self
                    .lyrics_negative_cache
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                if let Some(((), exp)) = neg_guard.get(&cache_key) {
                    if *exp > now {
                        return Ok(MatchedOnlineLyricsDto {
                            matched: false,
                            cached_miss: true,
                            ..Default::default()
                        });
                    }
                    neg_guard.remove(&cache_key);
                }
            }
        }

        let op_timeout = self.op_timeout;
        let mut checked_any_cleanly = false;
        let mut encountered_transient_error = false;

        for (_, rec, spec) in capable {
            let sid = rec.id;
            let sname = rec.name.clone();
            if self
                .acquire_rate_slot(
                    sid,
                    parse_concurrent_rate(spec.concurrent_rate.as_deref()),
                    op_timeout,
                )
                .await
                .is_err()
            {
                encountered_transient_error = true;
                continue;
            }

            let engine = self.engine.clone();
            let prev_state = rec.runtime_state.clone();
            let prev_state_cmp = prev_state.clone();
            let query_clone = query.clone();
            let cancel_flag = Arc::new(AtomicBool::new(false));
            let cancel_worker = cancel_flag.clone();
            let mut cancel_guard = CancelOnDrop::new(cancel_flag.clone());

            let timed = tokio::time::timeout(
                op_timeout,
                tokio::task::spawn_blocking(move || {
                    engine.match_lyrics_sync_with_control(
                        &spec,
                        prev_state,
                        &query_clone,
                        op_timeout,
                        cancel_worker,
                    )
                }),
            )
            .await;

            let out = match timed {
                Ok(Ok(Ok(res))) => {
                    cancel_guard.disarm();
                    res
                }
                Ok(Ok(Err(_))) | Ok(Err(_)) => {
                    cancel_guard.disarm();
                    encountered_transient_error = true;
                    continue;
                }
                Err(_) => {
                    cancel_flag.store(true, Ordering::Relaxed);
                    encountered_transient_error = true;
                    continue;
                }
            };

            checked_any_cleanly = true;
            if out.state != prev_state_cmp {
                let _ = self
                    .sources
                    .persist_runtime_state_with_base(sid, &prev_state_cmp, out.state)
                    .await;
            }

            if let Some(found) = out.data
                && !found.lyrics.is_empty()
            {
                let dto = MatchedOnlineLyricsDto {
                    matched: true,
                    source_id: Some(sid),
                    source_name: Some(sname),
                    lyrics: Some(found.lyrics),
                    translated_lyrics: found.translated_lyrics,
                    cached_miss: false,
                };
                let mut pos_guard = self
                    .lyrics_positive_cache
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                insert_bounded_cache(
                    &mut pos_guard,
                    LYRICS_POSITIVE_CACHE_MAX_ENTRIES,
                    cache_key,
                    dto.clone(),
                    LYRICS_POSITIVE_CACHE_TTL,
                );
                return Ok(dto);
            }
        }

        // Only cache a 24h negative miss when all queried plugins completed cleanly without errors
        if checked_any_cleanly && !encountered_transient_error {
            let mut neg_guard = self
                .lyrics_negative_cache
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            insert_bounded_cache(
                &mut neg_guard,
                LYRICS_NEGATIVE_CACHE_MAX_ENTRIES,
                cache_key,
                (),
                LYRICS_NEGATIVE_CACHE_TTL,
            );
        }

        Ok(MatchedOnlineLyricsDto::default())
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use jiff::Timestamp;
    use uuid::Uuid;
    use xmedia_core::domain::user::UserRole;
    use xmedia_source::crud::{
        SourceCrudService, SourceMetadataUpdate, SourceRecord, SourceRepository,
    };
    use xmedia_source::http::HttpClientConfig;
    use xmedia_source::model::SourceRuntimeState;

    use super::*;
    use crate::application::ports::{
        AudioProxyResponse, DownloadedTempAudio, MusicMediaProxyPort, UpstreamAudioProxyRequest,
    };
    use crate::infra::source::MusicSourceEngine;

    #[derive(Default)]
    struct MemSourceRepo {
        records: std::sync::Mutex<Vec<SourceRecord>>,
    }

    #[async_trait]
    impl SourceRepository for MemSourceRepo {
        async fn list_all(&self) -> DomainResult<Vec<SourceRecord>> {
            Ok(self.records.lock().unwrap().clone())
        }

        async fn find_by_id(&self, id: Uuid) -> DomainResult<Option<SourceRecord>> {
            Ok(self
                .records
                .lock()
                .unwrap()
                .iter()
                .find(|r| r.id == id)
                .cloned())
        }

        async fn save(&self, record: &SourceRecord) -> DomainResult<()> {
            let mut g = self.records.lock().unwrap();
            if let Some(existing) = g.iter_mut().find(|r| r.id == record.id) {
                *existing = record.clone();
            } else {
                g.push(record.clone());
            }
            Ok(())
        }

        async fn update_metadata_if_exists(
            &self,
            id: Uuid,
            patch: SourceMetadataUpdate,
        ) -> DomainResult<Option<SourceRecord>> {
            let mut g = self.records.lock().unwrap();
            let Some(rec) = g.iter_mut().find(|r| r.id == id) else {
                return Ok(None);
            };
            rec.name = patch.name;
            rec.source_url = patch.source_url;
            rec.group_name = patch.group_name;
            rec.enabled = patch.enabled;
            rec.weight = patch.weight;
            rec.raw_source = patch.raw_source;
            rec.updated_at = patch.updated_at;
            Ok(Some(rec.clone()))
        }

        async fn update_runtime_state(
            &self,
            id: Uuid,
            runtime_state: SourceRuntimeState,
            updated_at: Timestamp,
        ) -> DomainResult<()> {
            let mut g = self.records.lock().unwrap();
            if let Some(rec) = g.iter_mut().find(|r| r.id == id) {
                rec.runtime_state = runtime_state;
                rec.updated_at = updated_at;
            }
            Ok(())
        }

        async fn update_test_result(
            &self,
            id: Uuid,
            ok: bool,
            message: String,
            updated_at: Timestamp,
        ) -> DomainResult<()> {
            let mut g = self.records.lock().unwrap();
            if let Some(rec) = g.iter_mut().find(|r| r.id == id) {
                rec.last_test_ok = Some(ok);
                rec.last_test_msg = Some(message);
                rec.updated_at = updated_at;
            }
            Ok(())
        }

        async fn update_weight_if_exists(
            &self,
            id: Uuid,
            weight: i64,
            updated_at: Timestamp,
        ) -> DomainResult<Option<SourceRecord>> {
            let mut g = self.records.lock().unwrap();
            let Some(rec) = g.iter_mut().find(|r| r.id == id) else {
                return Ok(None);
            };
            rec.weight = weight;
            rec.updated_at = updated_at;
            Ok(Some(rec.clone()))
        }

        async fn update_batch_fields_if_exists(
            &self,
            id: Uuid,
            enabled: Option<bool>,
            group_name: Option<String>,
            updated_at: Timestamp,
        ) -> DomainResult<bool> {
            let mut g = self.records.lock().unwrap();
            let Some(rec) = g.iter_mut().find(|r| r.id == id) else {
                return Ok(false);
            };
            if let Some(en) = enabled {
                rec.enabled = en;
            }
            if let Some(gn) = group_name {
                rec.group_name = gn;
            }
            rec.updated_at = updated_at;
            Ok(true)
        }

        async fn delete(&self, id: Uuid) -> DomainResult<()> {
            let mut g = self.records.lock().unwrap();
            g.retain(|r| r.id != id);
            Ok(())
        }
    }

    struct DummyMusicProxy;

    #[async_trait]
    impl MusicMediaProxyPort for DummyMusicProxy {
        fn has_effective_proxy_headers(&self, _spec: &MusicSourceSpec) -> bool {
            false
        }
        async fn fetch_cover_image(
            &self,
            _url: &str,
            _headers: Option<&HashMap<String, String>>,
        ) -> DomainResult<(Vec<u8>, &'static str)> {
            unreachable!()
        }
        async fn open_audio_proxy_stream(
            &self,
            _req: UpstreamAudioProxyRequest<'_>,
        ) -> DomainResult<AudioProxyResponse> {
            unreachable!()
        }
        async fn download_audio_to_temp_file(
            &self,
            _url: &str,
            _headers: &HashMap<String, String>,
            _ext_hint: &str,
            _max_bytes: u64,
        ) -> DomainResult<DownloadedTempAudio> {
            unreachable!()
        }
    }

    #[tokio::test]
    async fn lyrics_only_plugin_matches_bilingual_lrc_and_enforces_24h_negative_cache() {
        let user = User::new(
            "listener",
            "Listener",
            "hash",
            "enc",
            "xmk_test",
            UserRole::Member,
        )
        .unwrap();

        let repo = Arc::new(MemSourceRepo::default());
        let crud = Arc::new(SourceCrudService::<MusicSourceSpec>::new(repo));
        let engine = Arc::new(MusicSourceEngine::new(
            HttpClientConfig::default(),
            Duration::from_secs(5),
        ));
        let svc = MusicOnlineService::with_ports(crud.clone(), engine, Arc::new(DummyMusicProxy));

        // Import a pure lyrics-only plugin (NO `search` and NO `getStream`!) that counts calls in `ctx.storage`
        let lyrics_only_js = r#"
export default definePlugin({
  id: "pure-lrc-test",
  name: "Pure Lyrics Resolver",
  version: "1.0.0",
  domain: "music",
  baseUrl: "https://lyrics.example.com",
  async searchLyrics(ctx, { title, artist, durationSecs }) {
    const prev = Number(ctx.storage.get("calls") || "0");
    ctx.storage.set("calls", String(prev + 1));
    if (title.toLowerCase().includes("nocturne")) {
      return [
        {
          lyricId: "lrc-nocturne-1",
          title: "Nocturne",
          artist: artist || "Jay",
          durationSecs: durationSecs || 226
        }
      ];
    }
    return [];
  },
  async getLyrics(ctx, { lyricId }) {
    if (lyricId === "lrc-nocturne-1") {
      return {
        lyric: "[00:01.00]一群嗜血的蚂蚁\n[00:05.50]被腐肉所吸引",
        translatedLyric: "[00:01.00]Swarm of bloodthirsty ants\n[00:05.50]Drawn to decaying flesh"
      };
    }
    return null;
  }
});
"#;
        let created = crud
            .create_or_upsert_source(&user, lyrics_only_js)
            .await
            .unwrap();
        let plugin_id = created.id;

        // 1. Aggregate audio search skips lyrics-only plugin cleanly without errors
        let audio_search = svc.search(&user, "Nocturne", None, 1, 10).await.unwrap();
        assert!(audio_search.results.is_empty());
        assert!(audio_search.errors.is_empty());

        // 2. Bilingual lyrics match succeeds via searchLyrics -> getLyrics
        let hit = svc
            .match_lyrics(
                &user,
                MatchOnlineLyricsInput {
                    title: "Nocturne".into(),
                    artist: Some("Jay".into()),
                    album: None,
                    duration_secs: Some(226),
                    force_refresh: false,
                },
            )
            .await
            .unwrap();
        assert!(hit.matched);
        assert!(!hit.cached_miss);
        assert_eq!(hit.source_id, Some(plugin_id));
        assert_eq!(hit.lyrics.as_ref().unwrap().lines.len(), 2);
        assert_eq!(hit.translated_lyrics.as_ref().unwrap().lines.len(), 2);

        // 3. Unknown track records 24h negative cache miss on first lookup, and hits cache on second
        let miss_1 = svc
            .match_lyrics(
                &user,
                MatchOnlineLyricsInput {
                    title: "Nonexistent Instrumental 999".into(),
                    artist: Some("Nobody".into()),
                    album: None,
                    duration_secs: Some(180),
                    force_refresh: false,
                },
            )
            .await
            .unwrap();
        assert!(!miss_1.matched);
        assert!(!miss_1.cached_miss);

        let calls_after_miss_1 = crud
            .load_owned_source(&user, plugin_id)
            .await
            .unwrap()
            .runtime_state
            .cache
            .get("calls")
            .cloned();
        assert_eq!(calls_after_miss_1.as_deref(), Some("2"));

        let miss_2 = svc
            .match_lyrics(
                &user,
                MatchOnlineLyricsInput {
                    title: "Nonexistent Instrumental 999".into(),
                    artist: Some("Nobody".into()),
                    album: None,
                    duration_secs: Some(180),
                    force_refresh: false,
                },
            )
            .await
            .unwrap();
        assert!(!miss_2.matched);
        assert!(
            miss_2.cached_miss,
            "second miss within 24h must short-circuit via negative cache"
        );
        let calls_after_miss_2 = crud
            .load_owned_source(&user, plugin_id)
            .await
            .unwrap()
            .runtime_state
            .cache
            .get("calls")
            .cloned();
        assert_eq!(
            calls_after_miss_2.as_deref(),
            Some("2"),
            "negative cache hit must not invoke QuickJS plugin again"
        );

        // 4. `force_refresh: true` bypasses negative cache and re-queries plugin
        let forced = svc
            .match_lyrics(
                &user,
                MatchOnlineLyricsInput {
                    title: "Nonexistent Instrumental 999".into(),
                    artist: Some("Nobody".into()),
                    album: None,
                    duration_secs: Some(180),
                    force_refresh: true,
                },
            )
            .await
            .unwrap();
        assert!(!forced.matched);
        assert!(!forced.cached_miss);
        let calls_after_forced = crud
            .load_owned_source(&user, plugin_id)
            .await
            .unwrap()
            .runtime_state
            .cache
            .get("calls")
            .cloned();
        assert_eq!(calls_after_forced.as_deref(), Some("3"));

        // 5. Installing a new lyrics plugin automatically invalidates negative cache via `sources_fingerprint`
        let second_plugin_js = r#"
export default definePlugin({
  id: "backup-lrc-test",
  name: "Backup Lyrics Resolver",
  version: "1.0.0",
  domain: "music",
  baseUrl: "https://backup-lyrics.example.com",
  async searchLyrics() {
    return [{ lyricId: "found-999", title: "Nonexistent Instrumental 999", artist: "Nobody" }];
  },
  async getLyrics() {
    return { lyric: "[00:00.00]Finally found" };
  }
});
"#;
        let second_created = crud
            .create_or_upsert_source(&user, second_plugin_js)
            .await
            .unwrap();
        let after_install = svc
            .match_lyrics(
                &user,
                MatchOnlineLyricsInput {
                    title: "Nonexistent Instrumental 999".into(),
                    artist: Some("Nobody".into()),
                    album: None,
                    duration_secs: Some(180),
                    force_refresh: false,
                },
            )
            .await
            .unwrap();
        assert!(after_install.matched);
        assert_eq!(after_install.source_id, Some(second_created.id));
    }
}
