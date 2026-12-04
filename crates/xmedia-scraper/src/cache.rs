use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use xmedia_core::domain::error::{DomainError, DomainResult};

use crate::ports::{ScrapeCacheLookup, ScrapeCachePort, ScrapeCacheValue, ScrapeCacheWrite};
use crate::types::{
    ScrapeCacheStatsDto, ScrapeCandidate, ScrapeQuery, ScrapeTargetKind, ScrapedMetadata,
};

const DEFAULT_MAX_MEMORY_ENTRIES: usize = 2048;
const MAX_DISK_ENTRIES: usize = 2048;

static TMP_FILE_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedEnvelope<T> {
    created_at_ms: u64,
    value: T,
}

#[derive(Clone)]
enum MemoryPayload {
    Search(Arc<Vec<ScrapeCandidate>>),
    Detail(Arc<ScrapedMetadata>),
}

struct MemorySlot {
    created_at_ms: u64,
    seq: u64,
    payload: MemoryPayload,
}

/// Bounded O(1) amortized FIFO/LRU in-memory table storing typed `Arc` payloads (zero JSON deser on hit).
struct MemoryCacheState {
    entries: HashMap<String, MemorySlot>,
    order: VecDeque<(String, u64)>,
    next_seq: u64,
}

impl MemoryCacheState {
    fn new() -> Self {
        Self {
            entries: HashMap::new(),
            order: VecDeque::new(),
            next_seq: 0,
        }
    }

    fn insert(
        &mut self,
        max_entries: usize,
        digest: String,
        created_at_ms: u64,
        payload: MemoryPayload,
    ) {
        self.next_seq = self.next_seq.wrapping_add(1);
        let seq = self.next_seq;

        if !self.entries.contains_key(&digest) {
            while self.entries.len() >= max_entries {
                let Some((old_key, old_seq)) = self.order.pop_front() else {
                    break;
                };
                if self.entries.get(&old_key).is_some_and(|s| s.seq == old_seq) {
                    self.entries.remove(&old_key);
                }
            }
        }
        self.entries.insert(
            digest.clone(),
            MemorySlot {
                created_at_ms,
                seq,
                payload,
            },
        );
        self.order.push_back((digest, seq));
        if self.order.len() > max_entries.saturating_mul(4).max(64) {
            self.order
                .retain(|(k, g)| self.entries.get(k).is_some_and(|s| s.seq == *g));
        }
    }

    fn remove(&mut self, digest: &str) {
        self.entries.remove(digest);
    }

    fn clear(&mut self) -> usize {
        let len = self.entries.len();
        self.entries.clear();
        self.order.clear();
        len
    }
}

/// In-memory index of disk cache entries (`digest -> (created_at_ms, bytes)`) so `stats()` is O(1)
/// with zero file reads or JSON parsing.
struct DiskIndexState {
    initialized: bool,
    entries: HashMap<String, (u64, u64)>,
    total_bytes: u64,
}

impl DiskIndexState {
    fn new() -> Self {
        Self {
            initialized: false,
            entries: HashMap::new(),
            total_bytes: 0,
        }
    }

    fn ensure_seeded(&mut self, dir: &Path) {
        if self.initialized {
            return;
        }
        self.initialized = true;
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            let created_ms = meta
                .modified()
                .ok()
                .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            let len = meta.len();
            self.entries.insert(stem.to_string(), (created_ms, len));
            self.total_bytes = self.total_bytes.saturating_add(len);
        }
    }

    fn record_put(&mut self, digest: String, created_at_ms: u64, bytes: u64) {
        if let Some((_, old_len)) = self.entries.insert(digest, (created_at_ms, bytes)) {
            self.total_bytes = self.total_bytes.saturating_sub(old_len);
        }
        self.total_bytes = self.total_bytes.saturating_add(bytes);
    }

    fn record_remove(&mut self, digest: &str) {
        if let Some((_, old_len)) = self.entries.remove(digest) {
            self.total_bytes = self.total_bytes.saturating_sub(old_len);
        }
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.total_bytes = 0;
        self.initialized = true;
    }
}

fn current_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn hash_cache_key(raw_key: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(raw_key.as_bytes());
    hex::encode(hasher.finalize())
}

#[derive(Clone)]
pub struct ScrapeMetadataCache {
    cache_dir: Option<PathBuf>,
    memory: Arc<RwLock<MemoryCacheState>>,
    disk_index: Arc<RwLock<DiskIndexState>>,
    max_memory_entries: usize,
}

impl ScrapeMetadataCache {
    pub fn new(cache_dir: Option<PathBuf>) -> Self {
        Self::with_capacity(cache_dir, DEFAULT_MAX_MEMORY_ENTRIES)
    }

    pub fn with_capacity(cache_dir: Option<PathBuf>, max_memory_entries: usize) -> Self {
        if let Some(ref dir) = cache_dir {
            let _ = std::fs::create_dir_all(dir);
        }
        Self {
            cache_dir,
            memory: Arc::new(RwLock::new(MemoryCacheState::new())),
            disk_index: Arc::new(RwLock::new(DiskIndexState::new())),
            max_memory_entries: max_memory_entries.max(1),
        }
    }

    pub fn build_search_key(provider_id: &str, query: &ScrapeQuery, locale: &str) -> String {
        let target_str = serde_json::to_string(&query.target).unwrap_or_default();
        format!(
            "search|v1|{provider_id}|{target_str}|kw={}|art={}|alb={}|isbn={}|yr={}|s={}|e={}|dur={}|loc={}",
            query.keyword.trim().to_lowercase(),
            query
                .artist_or_author
                .as_deref()
                .unwrap_or("")
                .trim()
                .to_lowercase(),
            query
                .album_or_series
                .as_deref()
                .unwrap_or("")
                .trim()
                .to_lowercase(),
            query.isbn.as_deref().unwrap_or("").trim().to_lowercase(),
            query.year.map(|v| v.to_string()).unwrap_or_default(),
            query.season.map(|v| v.to_string()).unwrap_or_default(),
            query.episode.map(|v| v.to_string()).unwrap_or_default(),
            query
                .duration_secs
                .map(|v| v.to_string())
                .unwrap_or_default(),
            locale.trim().to_lowercase(),
        )
    }

    pub fn build_detail_key(
        provider_id: &str,
        target: ScrapeTargetKind,
        external_id: &str,
        locale: &str,
    ) -> String {
        let target_str = serde_json::to_string(&target).unwrap_or_default();
        format!(
            "detail|v1|{provider_id}|{target_str}|ext={}|loc={}",
            external_id.trim(),
            locale.trim().to_lowercase(),
        )
    }

    fn lookup_memory(&self, digest: &str, ttl_ms: u64) -> Option<MemoryPayload> {
        if ttl_ms == 0 {
            return None;
        }
        let now = current_epoch_ms();
        let guard = self.memory.read().ok()?;
        let slot = guard.entries.get(digest)?;
        if now.saturating_sub(slot.created_at_ms) < ttl_ms {
            Some(slot.payload.clone())
        } else {
            None
        }
    }

    fn load_from_disk<T: DeserializeOwned>(&self, digest: &str, ttl_ms: u64) -> Option<(u64, T)> {
        if ttl_ms == 0 {
            return None;
        }
        let dir = self.cache_dir.as_ref()?;
        let path = dir.join(format!("{digest}.json"));
        let bytes = std::fs::read(&path).ok()?;
        let env: CachedEnvelope<T> = serde_json::from_slice(&bytes).ok()?;
        let now = current_epoch_ms();
        if now.saturating_sub(env.created_at_ms) >= ttl_ms {
            let _ = std::fs::remove_file(&path);
            if let Ok(mut g) = self.memory.write() {
                g.remove(digest);
            }
            if let Ok(mut idx) = self.disk_index.write() {
                idx.record_remove(digest);
            }
            return None;
        }
        Some((env.created_at_ms, env.value))
    }

    fn persist_disk_async<T: Serialize>(&self, digest: String, created_at_ms: u64, value: &T) {
        let Some(ref dir) = self.cache_dir else {
            return;
        };
        let env = CachedEnvelope {
            created_at_ms,
            value,
        };
        let Ok(bytes) = serde_json::to_vec(&env) else {
            return;
        };
        let byte_len = bytes.len() as u64;
        if let Ok(mut idx) = self.disk_index.write() {
            idx.ensure_seeded(dir);
            idx.record_put(digest.clone(), created_at_ms, byte_len);
        }

        let dir_owned = dir.clone();
        let disk_index = Arc::clone(&self.disk_index);
        let write_job = move || {
            let _ = std::fs::create_dir_all(&dir_owned);
            let seq = TMP_FILE_SEQ.fetch_add(1, Ordering::Relaxed);
            let pid = std::process::id();
            let tmp_path = dir_owned.join(format!("{digest}.{pid}.{seq}.tmp"));
            let final_path = dir_owned.join(format!("{digest}.json"));
            if std::fs::write(&tmp_path, &bytes).is_ok() {
                if std::fs::rename(&tmp_path, &final_path).is_err() {
                    let _ = std::fs::remove_file(&tmp_path);
                } else if seq.is_multiple_of(64) {
                    Self::prune_disk_cache(&dir_owned, &disk_index, MAX_DISK_ENTRIES);
                }
            } else {
                let _ = std::fs::remove_file(&tmp_path);
            }
        };

        // Never block Tokio async workers on NAS/disk writes; run synchronously only outside a runtime (unit tests).
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn_blocking(write_job);
        } else {
            write_job();
        }
    }

    pub fn get_search(
        &self,
        provider_id: &str,
        query: &ScrapeQuery,
        locale: &str,
        ttl_ms: u64,
    ) -> Option<Arc<Vec<ScrapeCandidate>>> {
        let digest = hash_cache_key(&Self::build_search_key(provider_id, query, locale));
        if let Some(MemoryPayload::Search(arc)) = self.lookup_memory(&digest, ttl_ms) {
            return Some(arc);
        }
        let (ts, items) = self.load_from_disk::<Vec<ScrapeCandidate>>(&digest, ttl_ms)?;
        let arc = Arc::new(items);
        if let Ok(mut g) = self.memory.write() {
            g.insert(
                self.max_memory_entries,
                digest,
                ts,
                MemoryPayload::Search(Arc::clone(&arc)),
            );
        }
        Some(arc)
    }

    pub fn put_search(
        &self,
        provider_id: &str,
        query: &ScrapeQuery,
        locale: &str,
        ttl_ms: u64,
        items: &[ScrapeCandidate],
    ) {
        if ttl_ms == 0 || items.is_empty() {
            return;
        }
        let digest = hash_cache_key(&Self::build_search_key(provider_id, query, locale));
        let now = current_epoch_ms();
        let arc = Arc::new(items.to_vec());
        if let Ok(mut g) = self.memory.write() {
            g.insert(
                self.max_memory_entries,
                digest.clone(),
                now,
                MemoryPayload::Search(arc),
            );
        }
        self.persist_disk_async(digest, now, &items);
    }

    pub fn get_detail(
        &self,
        provider_id: &str,
        target: ScrapeTargetKind,
        external_id: &str,
        locale: &str,
        ttl_ms: u64,
    ) -> Option<Arc<ScrapedMetadata>> {
        let digest = hash_cache_key(&Self::build_detail_key(
            provider_id,
            target,
            external_id,
            locale,
        ));
        if let Some(MemoryPayload::Detail(arc)) = self.lookup_memory(&digest, ttl_ms) {
            return Some(arc);
        }
        let (ts, detail) = self.load_from_disk::<ScrapedMetadata>(&digest, ttl_ms)?;
        let arc = Arc::new(detail);
        if let Ok(mut g) = self.memory.write() {
            g.insert(
                self.max_memory_entries,
                digest,
                ts,
                MemoryPayload::Detail(Arc::clone(&arc)),
            );
        }
        Some(arc)
    }

    pub fn put_detail(
        &self,
        provider_id: &str,
        target: ScrapeTargetKind,
        external_id: &str,
        locale: &str,
        ttl_ms: u64,
        detail: &ScrapedMetadata,
    ) {
        if ttl_ms == 0 {
            return;
        }
        let digest = hash_cache_key(&Self::build_detail_key(
            provider_id,
            target,
            external_id,
            locale,
        ));
        let now = current_epoch_ms();
        let arc = Arc::new(detail.clone());
        if let Ok(mut g) = self.memory.write() {
            g.insert(
                self.max_memory_entries,
                digest.clone(),
                now,
                MemoryPayload::Detail(arc),
            );
        }
        self.persist_disk_async(digest, now, detail);
    }

    fn prune_disk_cache(dir: &Path, disk_index: &Arc<RwLock<DiskIndexState>>, max_entries: usize) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        let mut files: Vec<(PathBuf, String, SystemTime)> = Vec::new();
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            let Some(stem) = p.file_stem().and_then(|s| s.to_str()).map(str::to_string) else {
                continue;
            };
            if let Ok(meta) = entry.metadata()
                && meta.is_file()
            {
                let mtime = meta.modified().unwrap_or(UNIX_EPOCH);
                files.push((p, stem, mtime));
            }
        }
        if files.len() <= max_entries {
            return;
        }
        files.sort_by_key(|(_, _, mtime)| *mtime);
        let remove_count = files.len().saturating_sub(max_entries);
        let mut removed_digests = Vec::with_capacity(remove_count);
        for (path, stem, _) in files.into_iter().take(remove_count) {
            if std::fs::remove_file(path).is_ok() {
                removed_digests.push(stem);
            }
        }
        if !removed_digests.is_empty()
            && let Ok(mut idx) = disk_index.write()
        {
            for d in removed_digests {
                idx.record_remove(&d);
            }
        }
    }

    /// O(1) cache stats backed by in-memory disk index (never reads/parses cached JSON files).
    pub fn stats(&self, ttl_ms: u64) -> ScrapeCacheStatsDto {
        let now = current_epoch_ms();
        let Some(ref dir) = self.cache_dir else {
            let guard = self.memory.read().ok();
            let total_entries = guard.as_ref().map(|g| g.entries.len()).unwrap_or(0);
            let valid_entries = guard
                .as_ref()
                .map(|g| {
                    g.entries
                        .values()
                        .filter(|s| ttl_ms > 0 && now.saturating_sub(s.created_at_ms) < ttl_ms)
                        .count()
                })
                .unwrap_or(0);
            return ScrapeCacheStatsDto {
                total_entries,
                valid_entries,
                total_bytes: 0,
            };
        };

        if let Ok(mut idx) = self.disk_index.write() {
            idx.ensure_seeded(dir);
            let total_entries = idx.entries.len();
            let valid_entries = if ttl_ms > 0 {
                idx.entries
                    .values()
                    .filter(|(ts, _)| now.saturating_sub(*ts) < ttl_ms)
                    .count()
            } else {
                0
            };
            return ScrapeCacheStatsDto {
                total_entries,
                valid_entries,
                total_bytes: idx.total_bytes,
            };
        }

        ScrapeCacheStatsDto::default()
    }

    pub fn clear(&self) -> DomainResult<usize> {
        let mut removed = 0usize;
        if let Ok(mut guard) = self.memory.write() {
            removed = guard.clear();
        }
        if let Ok(mut idx) = self.disk_index.write() {
            idx.clear();
        }
        if let Some(ref dir) = self.cache_dir
            && dir.is_dir()
        {
            let mut disk_removed = 0usize;
            let rd = std::fs::read_dir(dir).map_err(|e| {
                DomainError::Storage(format!("failed reading scrape cache dir: {e}"))
            })?;
            for entry in rd.flatten() {
                let p = entry.path();
                if p.extension().and_then(|s| s.to_str()) == Some("json")
                    && std::fs::remove_file(&p).is_ok()
                {
                    disk_removed += 1;
                }
            }
            removed = removed.max(disk_removed);
        }
        Ok(removed)
    }
}

impl ScrapeCachePort for ScrapeMetadataCache {
    fn get_memory(&self, key: ScrapeCacheLookup<'_>, ttl_ms: u64) -> Option<ScrapeCacheValue> {
        match key {
            ScrapeCacheLookup::Search {
                provider_id,
                query,
                locale,
            } => {
                let digest = hash_cache_key(&Self::build_search_key(provider_id, query, locale));
                match self.lookup_memory(&digest, ttl_ms)? {
                    MemoryPayload::Search(arc) => Some(ScrapeCacheValue::Search(arc)),
                    _ => None,
                }
            }
            ScrapeCacheLookup::Detail {
                provider_id,
                target,
                external_id,
                locale,
            } => {
                let digest = hash_cache_key(&Self::build_detail_key(
                    provider_id,
                    target,
                    external_id,
                    locale,
                ));
                match self.lookup_memory(&digest, ttl_ms)? {
                    MemoryPayload::Detail(arc) => Some(ScrapeCacheValue::Detail(arc)),
                    _ => None,
                }
            }
        }
    }

    fn get(&self, key: ScrapeCacheLookup<'_>, ttl_ms: u64) -> Option<ScrapeCacheValue> {
        match key {
            ScrapeCacheLookup::Search {
                provider_id,
                query,
                locale,
            } => self
                .get_search(provider_id, query, locale, ttl_ms)
                .map(ScrapeCacheValue::Search),
            ScrapeCacheLookup::Detail {
                provider_id,
                target,
                external_id,
                locale,
            } => self
                .get_detail(provider_id, target, external_id, locale, ttl_ms)
                .map(ScrapeCacheValue::Detail),
        }
    }

    fn put(&self, entry: ScrapeCacheWrite<'_>, ttl_ms: u64) {
        match entry {
            ScrapeCacheWrite::Search {
                provider_id,
                query,
                locale,
                items,
            } => self.put_search(provider_id, query, locale, ttl_ms, items),
            ScrapeCacheWrite::Detail {
                provider_id,
                target,
                external_id,
                locale,
                detail,
            } => self.put_detail(provider_id, target, external_id, locale, ttl_ms, detail),
        }
    }

    fn stats(&self, ttl_ms: u64) -> ScrapeCacheStatsDto {
        Self::stats(self, ttl_ms)
    }

    fn clear(&self) -> DomainResult<usize> {
        Self::clear(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrape_cache_respects_ms_ttl_and_clear() {
        let tmp = tempfile::tempdir().unwrap();
        let cache = ScrapeMetadataCache::new(Some(tmp.path().to_path_buf()));
        let meta = ScrapedMetadata {
            provider_id: "tmdb".into(),
            external_id: "123".into(),
            target: Some(ScrapeTargetKind::Movie),
            title: Some("Interstellar".into()),
            year: Some(2014),
            ..Default::default()
        };

        cache.put_detail("tmdb", ScrapeTargetKind::Movie, "123", "zh-CN", 0, &meta);
        assert!(
            cache
                .get_detail("tmdb", ScrapeTargetKind::Movie, "123", "zh-CN", 60_000)
                .is_none()
        );

        cache.put_detail(
            "tmdb",
            ScrapeTargetKind::Movie,
            "123",
            "zh-CN",
            60_000,
            &meta,
        );
        let hit = cache
            .get_detail("tmdb", ScrapeTargetKind::Movie, "123", "zh-CN", 60_000)
            .expect("should hit within 60_000 ms");
        assert_eq!(hit.title.as_deref(), Some("Interstellar"));

        std::thread::sleep(std::time::Duration::from_millis(25));
        assert!(
            cache
                .get_detail("tmdb", ScrapeTargetKind::Movie, "123", "zh-CN", 10)
                .is_none()
        );

        cache.put_detail(
            "tmdb",
            ScrapeTargetKind::Movie,
            "456",
            "zh-CN",
            60_000,
            &meta,
        );
        let st = cache.stats(60_000);
        assert_eq!(st.valid_entries, 1);
        assert!(st.total_bytes > 0);
        let removed = cache.clear().unwrap();
        assert_eq!(removed, 1);
        assert_eq!(cache.stats(60_000).total_entries, 0);
    }

    #[test]
    fn scrape_cache_evicts_oldest_memory_entry_o1_when_capacity_exceeded() {
        let cache = ScrapeMetadataCache::with_capacity(None, 2);
        let make_meta = |id: &str| ScrapedMetadata {
            provider_id: "tmdb".into(),
            external_id: id.into(),
            target: Some(ScrapeTargetKind::Movie),
            title: Some(format!("Title {id}")),
            ..Default::default()
        };

        cache.put_detail(
            "tmdb",
            ScrapeTargetKind::Movie,
            "old",
            "zh-CN",
            60_000,
            &make_meta("old"),
        );
        cache.put_detail(
            "tmdb",
            ScrapeTargetKind::Movie,
            "mid",
            "zh-CN",
            60_000,
            &make_meta("mid"),
        );
        cache.put_detail(
            "tmdb",
            ScrapeTargetKind::Movie,
            "new",
            "zh-CN",
            60_000,
            &make_meta("new"),
        );

        assert_eq!(cache.stats(60_000).total_entries, 2);
        assert!(
            cache
                .get_detail("tmdb", ScrapeTargetKind::Movie, "old", "zh-CN", 60_000)
                .is_none(),
            "oldest entry should be evicted in O(1)"
        );
        assert!(
            cache
                .get_detail("tmdb", ScrapeTargetKind::Movie, "mid", "zh-CN", 60_000)
                .is_some()
        );
        assert!(
            cache
                .get_detail("tmdb", ScrapeTargetKind::Movie, "new", "zh-CN", 60_000)
                .is_some()
        );
    }
}
