use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use tokio::sync::Notify;
use tokio::task::JoinSet;
use tracing::warn;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::library::MediaKind;

use crate::audit::SeasonEpisodeMetadata;
use crate::cache::ScrapeMetadataCache;
use crate::config::{ScraperPriorities, ScraperSettings};
use crate::ports::{
    CacheProvider, ScrapeCacheLookup, ScrapeCachePort, ScrapeCacheValue, ScrapeCacheWrite,
    ScraperProviderPort, ScraperTransportPort,
};
use crate::types::{
    AggregateScrapeResponse, FieldSourceBadge, ProviderBriefDto, ProviderStatusDto,
    ScrapeCacheStatsDto, ScrapeCandidate, ScrapeProviderCacheDto, ScrapeQuery, ScrapeTargetKind,
    ScrapedMetadata, compute_match_confidence, fallback_metadata_from_candidate,
    is_compatible_secondary_source, merge_scraped_with_field_priorities, normalize_title_for_match,
    promote_exact_match_anchor, score_candidate_relevance,
};

const PROVIDER_SOFT_TIMEOUT: Duration = Duration::from_secs(12);
const IMAGE_PROXY_CACHE_MAX_ENTRIES: usize = 128;
const IMAGE_PROXY_CACHE_MAX_BYTES: usize = 32 * 1024 * 1024;
const IMAGE_PROXY_CACHE_TTL: Duration = Duration::from_secs(600);

struct ImageProxyEntry {
    created_at: Instant,
    payload: Arc<(Vec<u8>, String)>,
    seq: u64,
}

/// Bounded O(1) in-memory byte cache for proxied preview artwork.
#[derive(Default)]
struct ImageProxyCache {
    entries: HashMap<String, ImageProxyEntry>,
    order: VecDeque<(String, u64)>,
    total_bytes: usize,
    next_seq: u64,
}

impl ImageProxyCache {
    fn get(&self, key: &str) -> Option<(Vec<u8>, String)> {
        let entry = self.entries.get(key)?;
        if entry.created_at.elapsed() < IMAGE_PROXY_CACHE_TTL {
            Some((entry.payload.0.clone(), entry.payload.1.clone()))
        } else {
            None
        }
    }

    fn put(&mut self, key: String, bytes: Vec<u8>, mime: String) {
        let len = bytes.len();
        if len > 4 * 1024 * 1024 {
            return;
        }
        self.next_seq = self.next_seq.wrapping_add(1);
        let seq = self.next_seq;
        if let Some(old) = self.entries.remove(&key) {
            self.total_bytes = self.total_bytes.saturating_sub(old.payload.0.len());
        }
        while self.entries.len() >= IMAGE_PROXY_CACHE_MAX_ENTRIES
            || self.total_bytes.saturating_add(len) > IMAGE_PROXY_CACHE_MAX_BYTES
        {
            let Some((old_key, old_seq)) = self.order.pop_front() else {
                break;
            };
            if self.entries.get(&old_key).is_some_and(|e| e.seq == old_seq)
                && let Some(old) = self.entries.remove(&old_key)
            {
                self.total_bytes = self.total_bytes.saturating_sub(old.payload.0.len());
            }
        }
        self.total_bytes = self.total_bytes.saturating_add(len);
        self.entries.insert(
            key.clone(),
            ImageProxyEntry {
                created_at: Instant::now(),
                payload: Arc::new((bytes, mime)),
                seq,
            },
        );
        self.order.push_back((key, seq));
    }
}

/// Lightweight in-flight Singleflight coordinator preventing thundering-herd duplicate upstream requests.
#[derive(Default)]
struct SingleflightTable {
    inflight: Mutex<HashMap<String, Arc<Notify>>>,
}

struct SingleflightLeader<'a> {
    table: &'a SingleflightTable,
    key: String,
    notify: Arc<Notify>,
}

impl Drop for SingleflightLeader<'_> {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.table.inflight.lock() {
            guard.remove(&self.key);
        }
        self.notify.notify_waiters();
    }
}

enum FlightRole<'a> {
    Leader(SingleflightLeader<'a>),
    Follower(Arc<Notify>),
}

impl SingleflightTable {
    fn enter(&self, key: String) -> FlightRole<'_> {
        let mut guard = self.inflight.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = guard.get(&key) {
            FlightRole::Follower(Arc::clone(existing))
        } else {
            let notify = Arc::new(Notify::new());
            guard.insert(key.clone(), Arc::clone(&notify));
            FlightRole::Leader(SingleflightLeader {
                table: self,
                key,
                notify,
            })
        }
    }
}

fn is_safe_raster_mime(mime: &str) -> bool {
    matches!(
        mime.trim().to_ascii_lowercase().as_str(),
        "image/jpeg" | "image/jpg" | "image/png" | "image/webp" | "image/gif" | "image/avif"
    )
}

/// Non-blocking cache lookup: hits RAM directly (~100ns), falls back to disk on `spawn_blocking`.
async fn cache_get_nonblocking(
    cache: &Arc<dyn ScrapeCachePort>,
    key: ScrapeCacheLookup<'_>,
    ttl_ms: u64,
) -> Option<ScrapeCacheValue> {
    if ttl_ms == 0 {
        return None;
    }
    if let Some(v) = cache.get_memory(key, ttl_ms) {
        return Some(v);
    }
    let cache_clone = Arc::clone(cache);
    let owned = OwnedCacheLookup::from_ref(key);
    tokio::task::spawn_blocking(move || owned.lookup(&*cache_clone, ttl_ms))
        .await
        .ok()
        .flatten()
}

enum OwnedCacheLookup {
    Search {
        provider_id: String,
        revision: String,
        query: ScrapeQuery,
        locale: String,
    },
    Detail {
        provider_id: String,
        revision: String,
        target: ScrapeTargetKind,
        external_id: String,
        locale: String,
    },
}

impl OwnedCacheLookup {
    fn from_ref(k: ScrapeCacheLookup<'_>) -> Self {
        match k {
            ScrapeCacheLookup::Search {
                provider:
                    CacheProvider {
                        id: provider_id,
                        revision,
                    },
                query,
                locale,
            } => Self::Search {
                provider_id: provider_id.to_string(),
                revision: revision.to_string(),
                query: query.clone(),
                locale: locale.to_string(),
            },
            ScrapeCacheLookup::Detail {
                provider:
                    CacheProvider {
                        id: provider_id,
                        revision,
                    },
                target,
                external_id,
                locale,
            } => Self::Detail {
                provider_id: provider_id.to_string(),
                revision: revision.to_string(),
                target,
                external_id: external_id.to_string(),
                locale: locale.to_string(),
            },
        }
    }

    fn lookup(&self, cache: &dyn ScrapeCachePort, ttl_ms: u64) -> Option<ScrapeCacheValue> {
        match self {
            Self::Search {
                provider_id,
                revision,
                query,
                locale,
            } => cache.get(
                ScrapeCacheLookup::Search {
                    provider: CacheProvider {
                        id: provider_id,
                        revision,
                    },
                    query,
                    locale,
                },
                ttl_ms,
            ),
            Self::Detail {
                provider_id,
                revision,
                target,
                external_id,
                locale,
            } => cache.get(
                ScrapeCacheLookup::Detail {
                    provider: CacheProvider {
                        id: provider_id,
                        revision,
                    },
                    target: *target,
                    external_id,
                    locale,
                },
                ttl_ms,
            ),
        }
    }
}

/// Domain-neutral scraping engine for `xmedia`.
#[derive(Clone)]
pub struct ScraperEngine {
    providers: Arc<RwLock<Vec<Arc<dyn ScraperProviderPort>>>>,
    cache: Arc<dyn ScrapeCachePort>,
    transport: Arc<dyn ScraperTransportPort>,
    singleflight: Arc<SingleflightTable>,
    image_proxy_cache: Arc<Mutex<ImageProxyCache>>,
}

impl ScraperEngine {
    pub fn new(
        providers: Vec<Arc<dyn ScraperProviderPort>>,
        cache: Arc<dyn ScrapeCachePort>,
        transport: Arc<dyn ScraperTransportPort>,
    ) -> Self {
        Self {
            providers: Arc::new(RwLock::new(providers)),
            cache,
            transport,
            singleflight: Arc::new(SingleflightTable::default()),
            image_proxy_cache: Arc::new(Mutex::new(ImageProxyCache::default())),
        }
    }

    pub fn providers_snapshot(&self) -> Vec<Arc<dyn ScraperProviderPort>> {
        self.providers
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn replace_providers(&self, providers: Vec<Arc<dyn ScraperProviderPort>>) {
        let mut guard = self.providers.write().unwrap_or_else(|e| e.into_inner());
        *guard = providers;
    }

    pub fn upsert_provider(&self, provider: Arc<dyn ScraperProviderPort>) {
        let id = provider.descriptor().id;
        let mut guard = self.providers.write().unwrap_or_else(|e| e.into_inner());
        if let Some(slot) = guard.iter_mut().find(|p| p.descriptor().id == id) {
            *slot = provider;
        } else {
            guard.push(provider);
        }
    }

    pub fn remove_provider(&self, provider_id: &str) -> bool {
        let mut guard = self.providers.write().unwrap_or_else(|e| e.into_inner());
        let before = guard.len();
        guard.retain(|p| p.descriptor().id != provider_id);
        guard.len() != before
    }

    pub fn cache_stats(&self, ttl_ms: u64) -> ScrapeCacheStatsDto {
        self.cache.stats(ttl_ms)
    }

    pub fn provider_cache(&self, provider_id: &str, ttl_ms: u64) -> ScrapeProviderCacheDto {
        self.cache.list_provider_cache(provider_id, ttl_ms)
    }

    pub fn clear_cache(&self) -> DomainResult<usize> {
        if let Ok(mut guard) = self.image_proxy_cache.lock() {
            *guard = ImageProxyCache::default();
        }
        self.cache.clear()
    }

    pub fn clear_provider_cache(&self, provider_id: &str) -> DomainResult<usize> {
        self.cache.clear_provider(provider_id)
    }

    pub fn delete_cache_entry(&self, digest: &str) -> DomainResult<bool> {
        self.cache.delete_entry(digest)
    }

    pub async fn download_artwork(
        &self,
        settings: &ScraperSettings,
        provider_id: Option<&str>,
        url: &str,
        allow_private_ips: bool,
    ) -> DomainResult<(Vec<u8>, String)> {
        let creds = match provider_id {
            Some(pid) if !pid.trim().is_empty() => settings.credentials_for_provider(pid.trim()),
            _ => settings.credentials.clone(),
        };
        let (bytes, mime) = self
            .transport
            .download_artwork(&creds, url, allow_private_ips)
            .await?;
        if !is_safe_raster_mime(&mime) {
            return Err(DomainError::Validation(format!(
                "disallowed artwork MIME type '{mime}'"
            )));
        }
        Ok((bytes, mime))
    }

    pub async fn proxy_image(
        &self,
        settings: &ScraperSettings,
        raw_url: &str,
    ) -> DomainResult<(Vec<u8>, String)> {
        let parsed = reqwest::Url::parse(raw_url.trim())
            .map_err(|_| DomainError::Validation("invalid image URL".into()))?;
        if parsed.scheme() != "https" || !parsed.username().is_empty() || parsed.port().is_some() {
            return Err(DomainError::Validation(
                "disallowed image URL scheme or port".into(),
            ));
        }
        let host = parsed.host_str().unwrap_or_default().to_ascii_lowercase();
        let allowed_domain = host.ends_with(".doubanio.com")
            || host == "xinhuashudian.com"
            || host.ends_with(".xinhuashudian.com")
            || host == "nhentai.net"
            || host.ends_with(".nhentai.net")
            || host == "hanime1.me"
            || host.ends_with(".hanime1.me")
            || host == "hembed.com"
            || host.ends_with(".hembed.com")
            || host.ends_with(".hanime1.com");
        let allowed = allowed_domain
            && host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
        if !allowed {
            return Err(DomainError::Validation(format!(
                "host '{host}' is not on the scraper image proxy allowlist"
            )));
        }
        let key = parsed.as_str().to_string();
        if let Ok(guard) = self.image_proxy_cache.lock()
            && let Some(hit) = guard.get(&key)
        {
            return Ok(hit);
        }
        let (bytes, mime) = self
            .transport
            .download_artwork(&settings.credentials, &key, false)
            .await?;
        if !is_safe_raster_mime(&mime) {
            return Err(DomainError::Validation(format!(
                "disallowed proxied image MIME type '{mime}'"
            )));
        }
        if let Ok(mut guard) = self.image_proxy_cache.lock() {
            guard.put(key, bytes.clone(), mime.clone());
        }
        Ok((bytes, mime))
    }

    fn sort_providers_by_priority(
        &self,
        domain: Option<MediaKind>,
        priorities: &ScraperPriorities,
        explicit_order: &[String],
    ) -> Vec<Arc<dyn ScraperProviderPort>> {
        let mut list: Vec<(usize, Arc<dyn ScraperProviderPort>)> =
            self.providers_snapshot().into_iter().enumerate().collect();

        let ref_order: &[String] = if !explicit_order.is_empty() {
            explicit_order
        } else if let Some(dom) = domain {
            priorities.order_for(dom)
        } else {
            &[]
        };

        if !ref_order.is_empty() {
            list.sort_by_key(|(reg_idx, p)| {
                let id = p.descriptor().id;
                let prio_pos = ref_order
                    .iter()
                    .position(|x| x == &id)
                    .unwrap_or(usize::MAX);
                (prio_pos, *reg_idx)
            });
        }

        list.into_iter().map(|(_, p)| p).collect()
    }

    pub fn list_providers(
        &self,
        settings: &ScraperSettings,
        target_filter: Option<ScrapeTargetKind>,
        domain_hint: Option<MediaKind>,
    ) -> Vec<ProviderStatusDto> {
        let effective_domain =
            domain_hint.or_else(|| target_filter.map(ScrapeTargetKind::media_kind));
        let ordered =
            self.sort_providers_by_priority(effective_domain, &settings.scraper_priorities, &[]);

        let mut out = Vec::new();
        for p in ordered {
            let desc = p.descriptor();
            if let Some(target) = target_filter
                && !desc.supported_targets.contains(&target)
            {
                continue;
            }
            if let Some(dom) = domain_hint
                && target_filter.is_none()
                && !desc.supported_targets.iter().any(|t| t.media_kind() == dom)
            {
                continue;
            }
            let enabled = settings.is_provider_enabled(&desc.id);
            let prov_creds = settings.credentials_for_provider(&desc.id);
            let credentials_ready = p.is_configured(&prov_creds);
            out.push(ProviderStatusDto {
                enabled,
                credentials_ready,
                configured: enabled && credentials_ready,
                descriptor: desc,
            });
        }
        out
    }

    fn select_providers_for_query(
        &self,
        settings: &ScraperSettings,
        query: &ScrapeQuery,
    ) -> Vec<Arc<dyn ScraperProviderPort>> {
        let domain = query.target.map(ScrapeTargetKind::media_kind);
        let ordered =
            self.sort_providers_by_priority(domain, &settings.scraper_priorities, &query.providers);
        let has_isbn_hint = query.isbn.as_deref().is_some_and(|s| !s.trim().is_empty());

        ordered
            .into_iter()
            .filter(|p| {
                let desc = p.descriptor();
                if let Some(target) = query.target
                    && !desc.supported_targets.contains(&target)
                {
                    return false;
                }
                if has_isbn_hint && p.is_webnovel_serial_only() && query.providers.is_empty() {
                    return false;
                }
                if !query.providers.is_empty() && !query.providers.iter().any(|id| id == &desc.id) {
                    return false;
                }
                if !settings.is_provider_enabled(&desc.id) {
                    return false;
                }
                let prov_creds = settings.credentials_for_provider(&desc.id);
                p.is_configured(&prov_creds)
            })
            .collect()
    }

    async fn search_selected_providers(
        &self,
        selected: &[Arc<dyn ScraperProviderPort>],
        settings: &ScraperSettings,
        query: &ScrapeQuery,
        effective_locale: &str,
    ) -> Vec<Vec<ScrapeCandidate>> {
        let ttl_ms = settings.scrape_cache_ttl_ms;
        let provider_count = selected.len();
        let mut set = JoinSet::new();

        for (order_idx, provider) in selected.iter().cloned().enumerate() {
            let id = provider.descriptor().id;
            let loc = settings.locale_for_provider(&id, effective_locale);
            let mut q = query.clone();
            q.locale = Some(loc.clone());
            let c = settings.credentials_for_provider(&id);
            let cache = self.cache.clone();
            let transport = self.transport.clone();
            let sf = self.singleflight.clone();

            set.spawn(async move {
                let cache_provider = CacheProvider {
                    id: &id,
                    revision: provider.cache_revision(),
                };
                let sf_key = ScrapeMetadataCache::build_search_key(cache_provider, &q, &loc);
                if let Some(ScrapeCacheValue::Search(cached)) = cache_get_nonblocking(
                    &cache,
                    ScrapeCacheLookup::Search {
                        provider: cache_provider,
                        query: &q,
                        locale: &loc,
                    },
                    ttl_ms,
                )
                .await
                {
                    return (order_idx, (*cached).clone());
                }

                // Singleflight deduplication: wait if an identical upstream call is already running
                let _leader_guard = match sf.enter(sf_key) {
                    FlightRole::Leader(guard) => Some(guard),
                    FlightRole::Follower(notify) => {
                        let _ =
                            tokio::time::timeout(PROVIDER_SOFT_TIMEOUT, notify.notified()).await;
                        if let Some(ScrapeCacheValue::Search(cached)) = cache_get_nonblocking(
                            &cache,
                            ScrapeCacheLookup::Search {
                                provider: cache_provider,
                                query: &q,
                                locale: &loc,
                            },
                            ttl_ms,
                        )
                        .await
                        {
                            return (order_idx, (*cached).clone());
                        }
                        None
                    }
                };

                transport.acquire_rate_slot(&id).await;
                let items = match tokio::time::timeout(
                    PROVIDER_SOFT_TIMEOUT,
                    provider.search(&q, &c),
                )
                .await
                {
                    Ok(Ok(items)) => {
                        cache.put(
                            ScrapeCacheWrite::Search {
                                provider: cache_provider,
                                query: &q,
                                locale: &loc,
                                items: &items,
                            },
                            ttl_ms,
                        );
                        items
                    }
                    Ok(Err(err)) => {
                        warn!("scraper provider '{id}' search failed: {err}");
                        Vec::new()
                    }
                    Err(_) => {
                        warn!(
                            "scraper provider '{id}' search timed out after {}s",
                            PROVIDER_SOFT_TIMEOUT.as_secs()
                        );
                        Vec::new()
                    }
                };
                (order_idx, items)
            });
        }

        let mut per_provider: Vec<Vec<ScrapeCandidate>> = vec![Vec::new(); provider_count];
        while let Some(res) = set.join_next().await {
            if let Ok((idx, items)) = res
                && let Some(slot) = per_provider.get_mut(idx)
            {
                *slot = items;
            }
        }
        per_provider
    }

    pub async fn search(
        &self,
        settings: &ScraperSettings,
        mut query: ScrapeQuery,
    ) -> DomainResult<Vec<ScrapeCandidate>> {
        if query.keyword.trim().is_empty() && query.isbn.as_deref().unwrap_or("").trim().is_empty()
        {
            return Ok(Vec::new());
        }
        let effective_locale = query
            .locale
            .clone()
            .filter(|l| !l.trim().is_empty())
            .unwrap_or_else(|| settings.default_scrape_locale.clone());
        query.locale = Some(effective_locale.clone());

        let selected = self.select_providers_for_query(settings, &query);
        if selected.is_empty() {
            return Ok(Vec::new());
        }

        let per_provider = self
            .search_selected_providers(&selected, settings, &query, &effective_locale)
            .await;
        Ok(interleave_provider_candidates(&per_provider))
    }

    pub async fn aggregate(
        &self,
        settings: &ScraperSettings,
        mut query: ScrapeQuery,
    ) -> DomainResult<AggregateScrapeResponse> {
        if query.keyword.trim().is_empty() && query.isbn.as_deref().unwrap_or("").trim().is_empty()
        {
            return Ok(AggregateScrapeResponse::default());
        }
        let effective_locale = query
            .locale
            .clone()
            .filter(|l| !l.trim().is_empty())
            .unwrap_or_else(|| settings.default_scrape_locale.clone());
        query.locale = Some(effective_locale.clone());
        let ttl_ms = settings.scrape_cache_ttl_ms;

        let selected = self.select_providers_for_query(settings, &query);
        if selected.is_empty() {
            return Ok(AggregateScrapeResponse::default());
        }

        let provider_order: Vec<ProviderBriefDto> = selected
            .iter()
            .map(|p| {
                let d = p.descriptor();
                ProviderBriefDto {
                    id: d.id,
                    name: d.name,
                }
            })
            .collect();

        let provider_count = selected.len();
        let per_provider = self
            .search_selected_providers(&selected, settings, &query, &effective_locale)
            .await;

        let mut selected_by_provider: BTreeMap<String, ScrapeCandidate> = BTreeMap::new();
        let mut chosen_tops: Vec<(usize, ScrapeCandidate)> = Vec::new();
        for (order_idx, items) in per_provider.iter().enumerate() {
            if let Some(top_cand) = select_best_provider_candidate(items, &query) {
                let id = selected[order_idx].descriptor().id;
                selected_by_provider.insert(id, top_cand.clone());
                chosen_tops.push((order_idx, top_cand));
            }
        }

        // Pre-fetch candidate pruning: if the best candidate has an exact title match and a secondary
        // provider's top candidate has grossly incompatible year (>3y) with zero title overlap, skip
        // wasting an upstream detail call and waiting on tail latency.
        let primary_hint = chosen_tops.first().map(|(_, c)| c.clone());
        let kw_norm = normalize_title_for_match(&query.keyword);

        let mut detail_set = JoinSet::new();
        for (pos, (order_idx, top_cand)) in chosen_tops.into_iter().enumerate() {
            if pos > 0
                && let Some(ref primary) = primary_hint
                && !is_candidate_worth_detail_fetch(&kw_norm, query.year, primary, &top_cand)
            {
                continue;
            }
            let provider = Arc::clone(&selected[order_idx]);
            let prov_desc = provider.descriptor();
            let loc = settings.locale_for_provider(&prov_desc.id, &effective_locale);
            let c = settings.credentials_for_provider(&prov_desc.id);
            let cache = self.cache.clone();
            let transport = self.transport.clone();
            let sf = self.singleflight.clone();

            detail_set.spawn(async move {
                let id = prov_desc.id.clone();
                let cache_provider = CacheProvider { id: &id, revision: provider.cache_revision() };
                if let Some(ScrapeCacheValue::Detail(cached)) = cache_get_nonblocking(
                    &cache,
                    ScrapeCacheLookup::Detail {
                        provider: cache_provider,
                        target: top_cand.target,
                        external_id: &top_cand.external_id,
                        locale: &loc,
                    },
                    ttl_ms,
                )
                .await
                {
                    return (order_idx, id, prov_desc.name, (*cached).clone());
                }

                let sf_key = ScrapeMetadataCache::build_detail_key(
                    cache_provider,
                    top_cand.target,
                    &top_cand.external_id,
                    &loc,
                );
                let _leader_guard = match sf.enter(sf_key) {
                    FlightRole::Leader(guard) => Some(guard),
                    FlightRole::Follower(notify) => {
                        let _ = tokio::time::timeout(PROVIDER_SOFT_TIMEOUT, notify.notified()).await;
                        if let Some(ScrapeCacheValue::Detail(cached)) = cache_get_nonblocking(
                            &cache,
                            ScrapeCacheLookup::Detail {
                                provider: cache_provider,
                                target: top_cand.target,
                                external_id: &top_cand.external_id,
                                locale: &loc,
                            },
                            ttl_ms,
                        )
                        .await
                        {
                            return (order_idx, id, prov_desc.name, (*cached).clone());
                        }
                        None
                    }
                };

                transport.acquire_rate_slot(&id).await;
                let detail = match tokio::time::timeout(
                    PROVIDER_SOFT_TIMEOUT,
                    provider.fetch_detail(&top_cand.external_id, top_cand.target, &loc, &c),
                )
                .await
                {
                    Ok(Ok(d)) => {
                        cache.put(
                            ScrapeCacheWrite::Detail {
                                provider: cache_provider,
                                target: top_cand.target,
                                external_id: &top_cand.external_id,
                                locale: &loc,
                                detail: &d,
                            },
                            ttl_ms,
                        );
                        d
                    }
                    Ok(Err(err)) => {
                        warn!("scraper provider '{id}' top detail failed (falling back to search candidate): {err}");
                        fallback_metadata_from_candidate(&top_cand)
                    }
                    Err(_) => {
                        warn!("scraper provider '{id}' top detail timed out (falling back to search candidate)");
                        fallback_metadata_from_candidate(&top_cand)
                    }
                };
                (order_idx, id, prov_desc.name, detail)
            });
        }

        let mut ordered_details: Vec<Option<(FieldSourceBadge, ScrapedMetadata)>> =
            vec![None; provider_count];
        let mut details_by_provider: BTreeMap<String, ScrapedMetadata> = BTreeMap::new();

        while let Some(res) = detail_set.join_next().await {
            if let Ok((idx, prov_id, prov_name, detail)) = res {
                details_by_provider.insert(prov_id.clone(), detail.clone());
                if let Some(slot) = ordered_details.get_mut(idx) {
                    *slot = Some((
                        FieldSourceBadge {
                            provider_id: prov_id,
                            provider_name: prov_name,
                        },
                        detail,
                    ));
                }
            }
        }

        let mut raw_active: Vec<(FieldSourceBadge, ScrapedMetadata)> =
            ordered_details.into_iter().flatten().collect();
        promote_exact_match_anchor(&mut raw_active, &query);
        let active_sources: Vec<(FieldSourceBadge, ScrapedMetadata)> = if raw_active.len() > 1 {
            let primary_meta = raw_active[0].1.clone();
            let target_hint = query.target;
            raw_active
                .into_iter()
                .enumerate()
                .filter(|(idx, (_, sec))| {
                    *idx == 0 || is_compatible_secondary_source(&primary_meta, sec, target_hint)
                })
                .map(|(_, pair)| pair)
                .collect()
        } else {
            raw_active
        };

        let fg_prios = (!settings.field_group_priorities.is_empty())
            .then_some(&settings.field_group_priorities);
        let mut merged =
            merge_scraped_with_field_priorities(&active_sources, query.target, fg_prios);
        merged.confidence = Some(compute_match_confidence(
            &query,
            &merged.metadata,
            active_sources.len(),
        ));
        let combined = interleave_provider_candidates(&per_provider);

        Ok(AggregateScrapeResponse {
            provider_order,
            candidates: combined,
            selected_by_provider,
            details_by_provider,
            merged,
        })
    }

    pub async fn fetch_detail(
        &self,
        settings: &ScraperSettings,
        provider_id: &str,
        external_id: &str,
        target: ScrapeTargetKind,
        locale: Option<&str>,
    ) -> DomainResult<ScrapedMetadata> {
        let base_locale = locale
            .filter(|l| !l.trim().is_empty())
            .unwrap_or(&settings.default_scrape_locale);
        let effective_locale = settings.locale_for_provider(provider_id, base_locale);

        let provider = self
            .providers_snapshot()
            .into_iter()
            .find(|p| p.descriptor().id == provider_id)
            .ok_or_else(|| {
                DomainError::NotFound(format!("scraper provider '{provider_id}' not registered"))
            })?;

        if !settings.is_provider_enabled(provider_id) {
            return Err(DomainError::Validation(format!(
                "刮削源 '{}' 已禁用，请在设置中启用后重试",
                provider.descriptor().name
            )));
        }

        let creds = settings.credentials_for_provider(provider_id);
        if !provider.is_configured(&creds) {
            return Err(DomainError::Validation(format!(
                "provider '{}' requires API credentials in Settings",
                provider.descriptor().name
            )));
        }

        let cache_provider = CacheProvider {
            id: provider_id,
            revision: provider.cache_revision(),
        };
        let ttl_ms = settings.scrape_cache_ttl_ms;
        if let Some(ScrapeCacheValue::Detail(cached)) = cache_get_nonblocking(
            &self.cache,
            ScrapeCacheLookup::Detail {
                provider: cache_provider,
                target,
                external_id,
                locale: &effective_locale,
            },
            ttl_ms,
        )
        .await
        {
            return Ok((*cached).clone());
        }

        let sf_key = ScrapeMetadataCache::build_detail_key(
            cache_provider,
            target,
            external_id,
            &effective_locale,
        );
        let _leader_guard = match self.singleflight.enter(sf_key) {
            FlightRole::Leader(guard) => Some(guard),
            FlightRole::Follower(notify) => {
                let _ = tokio::time::timeout(PROVIDER_SOFT_TIMEOUT, notify.notified()).await;
                if let Some(ScrapeCacheValue::Detail(cached)) = cache_get_nonblocking(
                    &self.cache,
                    ScrapeCacheLookup::Detail {
                        provider: cache_provider,
                        target,
                        external_id,
                        locale: &effective_locale,
                    },
                    ttl_ms,
                )
                .await
                {
                    return Ok((*cached).clone());
                }
                None
            }
        };

        self.transport.acquire_rate_slot(provider_id).await;
        let detail = provider
            .fetch_detail(external_id, target, &effective_locale, &creds)
            .await?;
        self.cache.put(
            ScrapeCacheWrite::Detail {
                provider: cache_provider,
                target,
                external_id,
                locale: &effective_locale,
                detail: &detail,
            },
            ttl_ms,
        );
        Ok(detail)
    }

    /// Fetches all episodes for one TV season in a single upstream API request (e.g. TMDB `/tv/{id}/season/{n}`).
    pub async fn fetch_season_episodes(
        &self,
        settings: &ScraperSettings,
        provider_id: &str,
        external_id: &str,
        season: u32,
        locale: Option<&str>,
    ) -> DomainResult<Vec<SeasonEpisodeMetadata>> {
        let base_locale = locale
            .filter(|l| !l.trim().is_empty())
            .unwrap_or(&settings.default_scrape_locale);
        let effective_locale = settings.locale_for_provider(provider_id, base_locale);

        let provider = self
            .providers_snapshot()
            .into_iter()
            .find(|p| p.descriptor().id == provider_id)
            .ok_or_else(|| {
                DomainError::NotFound(format!("scraper provider '{provider_id}' not registered"))
            })?;
        if !settings.is_provider_enabled(provider_id) {
            return Err(DomainError::Validation(format!(
                "刮削源 '{}' 已禁用",
                provider.descriptor().name
            )));
        }
        let creds = settings.credentials_for_provider(provider_id);
        if !provider.is_configured(&creds) {
            return Err(DomainError::Validation(format!(
                "provider '{}' requires API credentials in Settings",
                provider.descriptor().name
            )));
        }
        self.transport.acquire_rate_slot(provider_id).await;
        provider
            .fetch_season_episodes(external_id, season, &effective_locale, &creds)
            .await
    }
}

/// Fast pre-fetch pruning: skips `fetch_detail` on secondary candidates that obviously clash on year
/// (diff > 3) while sharing zero normalized title overlap with either the query or the primary anchor.
fn is_candidate_worth_detail_fetch(
    kw_norm: &str,
    query_year: Option<i32>,
    primary: &ScrapeCandidate,
    secondary: &ScrapeCandidate,
) -> bool {
    let ref_year = query_year.or(primary.year);
    if let (Some(y1), Some(y2)) = (ref_year, secondary.year)
        && (y1 - y2).abs() > 3
    {
        let s_norm = normalize_title_for_match(&secondary.title);
        let p_norm = normalize_title_for_match(&primary.title);
        let same_script = s_norm.is_ascii() == p_norm.is_ascii();
        if same_script
            && !s_norm.is_empty()
            && !kw_norm.is_empty()
            && !s_norm.contains(kw_norm)
            && !kw_norm.contains(&s_norm)
            && !s_norm.contains(&p_norm)
            && !p_norm.contains(&s_norm)
        {
            return false;
        }
    }
    true
}

pub fn select_best_provider_candidate(
    items: &[ScrapeCandidate],
    query: &ScrapeQuery,
) -> Option<ScrapeCandidate> {
    if items.is_empty() {
        return None;
    }
    if items.len() == 1 || query.keyword.trim().is_empty() {
        return items.first().cloned();
    }
    let author_hint = query
        .artist_or_author
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase);
    let series_hint = query
        .album_or_series
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase);

    items
        .iter()
        .take(5)
        .enumerate()
        .max_by_key(|(idx, cand)| {
            let mut score = score_candidate_relevance(
                &query.keyword,
                query.year,
                &cand.title,
                cand.subtitle.as_deref(),
                cand.year,
                0,
            );
            let sub_lower = cand
                .subtitle
                .as_deref()
                .map(str::to_lowercase)
                .unwrap_or_default();
            if let Some(ref want_author) = author_hint
                && !sub_lower.is_empty()
                && sub_lower.contains(want_author)
            {
                score += 240;
            }
            if let Some(ref want_series) = series_hint
                && !sub_lower.is_empty()
                && sub_lower.contains(want_series)
            {
                score += 140;
            }
            score -= (*idx as i32) * 15;
            score
        })
        .map(|(_, cand)| cand.clone())
}

pub fn interleave_provider_candidates(
    per_provider: &[Vec<ScrapeCandidate>],
) -> Vec<ScrapeCandidate> {
    let max_len = per_provider.iter().map(Vec::len).max().unwrap_or(0);
    let mut combined = Vec::new();
    for round in 0..max_len {
        for bucket in per_provider {
            if let Some(item) = bucket.get(round) {
                combined.push(item.clone());
            }
        }
    }
    combined
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use async_trait::async_trait;

    use super::*;
    use crate::config::ProviderCredentials;
    use crate::types::ProviderDescriptor;

    struct CountingProvider {
        calls: Arc<AtomicUsize>,
    }

    #[async_trait]
    impl ScraperProviderPort for CountingProvider {
        fn descriptor(&self) -> ProviderDescriptor {
            ProviderDescriptor {
                id: "counting".into(),
                name: "Counting".into(),
                description: "test".into(),
                website: "https://example.test".into(),
                supported_targets: vec![ScrapeTargetKind::Movie],
                requires_api_key: false,
            }
        }

        async fn search(
            &self,
            query: &ScrapeQuery,
            _creds: &ProviderCredentials,
        ) -> DomainResult<Vec<ScrapeCandidate>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(60)).await;
            Ok(vec![ScrapeCandidate {
                provider_id: "counting".into(),
                provider_name: "Counting".into(),
                external_id: "m1".into(),
                target: ScrapeTargetKind::Movie,
                title: query.keyword.clone(),
                subtitle: None,
                year: Some(2024),
                summary: None,
                cover_url: None,
                synced_lyrics: None,
                plain_lyrics: None,
            }])
        }

        async fn fetch_detail(
            &self,
            external_id: &str,
            target: ScrapeTargetKind,
            _locale: &str,
            _creds: &ProviderCredentials,
        ) -> DomainResult<ScrapedMetadata> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(60)).await;
            Ok(ScrapedMetadata {
                provider_id: "counting".into(),
                external_id: external_id.into(),
                target: Some(target),
                title: Some("Dune".into()),
                year: Some(2024),
                ..Default::default()
            })
        }
    }

    struct NoopTransport;
    #[async_trait]
    impl ScraperTransportPort for NoopTransport {
        async fn acquire_rate_slot(&self, _provider_id: &str) {}
        async fn download_artwork(
            &self,
            _creds: &ProviderCredentials,
            _url: &str,
            _allow_private_ips: bool,
        ) -> DomainResult<(Vec<u8>, String)> {
            Ok((Vec::new(), "image/png".into()))
        }
    }

    #[tokio::test]
    async fn hot_reload_separates_in_flight_search_and_detail_for_same_version() {
        // Hold the first call after its cache miss and before plugin invocation.
        #[derive(Default)]
        struct Gate {
            calls: AtomicUsize,
            entered: Notify,
            release: Notify,
        }
        #[async_trait]
        impl ScraperTransportPort for Gate {
            async fn acquire_rate_slot(&self, _: &str) {
                if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
                    self.entered.notify_one();
                    self.release.notified().await;
                }
            }
            async fn download_artwork(
                &self,
                _: &ProviderCredentials,
                _: &str,
                _: bool,
            ) -> DomainResult<(Vec<u8>, String)> {
                unreachable!()
            }
        }
        fn provider(title: &str) -> Arc<dyn ScraperProviderPort> {
            let script = r#"export default defineScraper({
                id: 'revision_test', name: 'Revision test', version: '1.0', supportedTargets: ['book'],
                search() { return [{externalId:'a', target:'book', title:'TITLE'}] },
                fetchDetail() { return {title:'TITLE'} }
            })"#.replace("TITLE", title);
            Arc::new(crate::JsScraperProvider::new(script).unwrap())
        }
        async fn request(engine: ScraperEngine, detail: bool) -> String {
            let settings = ScraperSettings::default();
            if detail {
                engine
                    .fetch_detail(
                        &settings,
                        "revision_test",
                        "a",
                        ScrapeTargetKind::Book,
                        None,
                    )
                    .await
                    .unwrap()
                    .title
                    .unwrap()
            } else {
                engine
                    .search(
                        &settings,
                        ScrapeQuery {
                            target: Some(ScrapeTargetKind::Book),
                            keyword: "test".into(),
                            ..Default::default()
                        },
                    )
                    .await
                    .unwrap()[0]
                    .title
                    .clone()
            }
        }
        for detail in [false, true] {
            let gate = Arc::new(Gate::default());
            let engine = ScraperEngine::new(
                vec![provider("old")],
                Arc::new(ScrapeMetadataCache::new(None)),
                gate.clone(),
            );
            let old = tokio::spawn(request(engine.clone(), detail));
            tokio::time::timeout(Duration::from_secs(3), gate.entered.notified())
                .await
                .unwrap();
            engine.replace_providers(vec![provider("new")]);
            engine.clear_provider_cache("revision_test").unwrap();
            let fresh =
                tokio::time::timeout(Duration::from_secs(3), request(engine.clone(), detail))
                    .await
                    .unwrap();
            assert_eq!(fresh, "new");
            gate.release.notify_one();
            assert_eq!(old.await.unwrap(), "old");
            assert_eq!(request(engine, detail).await, "new");
            assert_eq!(gate.calls.load(Ordering::SeqCst), 2);
        }
    }

    #[tokio::test]
    async fn singleflight_coalesces_concurrent_identical_searches() {
        let calls = Arc::new(AtomicUsize::new(0));
        let engine = ScraperEngine::new(
            vec![Arc::new(CountingProvider {
                calls: Arc::clone(&calls),
            })],
            Arc::new(ScrapeMetadataCache::new(None)),
            Arc::new(NoopTransport),
        );
        let settings = ScraperSettings::default();
        let q = ScrapeQuery {
            target: Some(ScrapeTargetKind::Movie),
            keyword: "Dune".into(),
            ..Default::default()
        };

        let (r1, r2, r3) = tokio::join!(
            engine.search(&settings, q.clone()),
            engine.search(&settings, q.clone()),
            engine.search(&settings, q.clone()),
        );
        assert_eq!(r1.unwrap().len(), 1);
        assert_eq!(r2.unwrap().len(), 1);
        assert_eq!(r3.unwrap().len(), 1);
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "3 concurrent identical searches should coalesce into 1 upstream call"
        );
    }
}
