use std::collections::BTreeMap;
use std::sync::Arc;

use tokio::task::JoinSet;
use tracing::warn;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::library::MediaKind;

use crate::config::{ScraperPriorities, ScraperSettings, is_webnovel_serial_only_provider};
use crate::ports::{
    ScrapeCacheLookup, ScrapeCachePort, ScrapeCacheValue, ScrapeCacheWrite, ScraperProviderPort,
    ScraperTransportPort,
};
use crate::types::{
    AggregateScrapeResponse, FieldSourceBadge, ProviderBriefDto, ProviderStatusDto,
    ScrapeCacheStatsDto, ScrapeCandidate, ScrapeQuery, ScrapeTargetKind, ScrapedMetadata,
    compute_match_confidence, fallback_metadata_from_candidate, is_compatible_secondary_source,
    merge_scraped_with_field_priorities, promote_exact_match_anchor, score_candidate_relevance,
};

/// Domain-neutral scraping engine shared by `xmedia-server` and `xmedia-tool`.
#[derive(Clone)]
pub struct ScraperEngine {
    providers: Arc<Vec<Arc<dyn ScraperProviderPort>>>,
    cache: Arc<dyn ScrapeCachePort>,
    transport: Arc<dyn ScraperTransportPort>,
}

impl ScraperEngine {
    pub fn new(
        providers: Vec<Arc<dyn ScraperProviderPort>>,
        cache: Arc<dyn ScrapeCachePort>,
        transport: Arc<dyn ScraperTransportPort>,
    ) -> Self {
        Self {
            providers: Arc::new(providers),
            cache,
            transport,
        }
    }

    pub fn providers(&self) -> &[Arc<dyn ScraperProviderPort>] {
        &self.providers
    }

    pub fn cache_stats(&self, ttl_ms: u64) -> ScrapeCacheStatsDto {
        self.cache.stats(ttl_ms)
    }

    pub fn clear_cache(&self) -> DomainResult<usize> {
        self.cache.clear()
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
        self.transport
            .download_artwork(&creds, url, allow_private_ips)
            .await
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
        self.transport
            .download_artwork(&settings.credentials, parsed.as_str(), false)
            .await
    }

    fn sort_providers_by_priority(
        &self,
        domain: Option<MediaKind>,
        priorities: &ScraperPriorities,
        explicit_order: &[String],
    ) -> Vec<Arc<dyn ScraperProviderPort>> {
        let mut list: Vec<(usize, Arc<dyn ScraperProviderPort>)> =
            self.providers.iter().cloned().enumerate().collect();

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
                if has_isbn_hint
                    && is_webnovel_serial_only_provider(&desc.id)
                    && query.providers.is_empty()
                {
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
            set.spawn(async move {
                if let Some(ScrapeCacheValue::Search(cached)) = cache.get(
                    ScrapeCacheLookup::Search {
                        provider_id: &id,
                        query: &q,
                        locale: &loc,
                    },
                    ttl_ms,
                ) {
                    return (order_idx, cached);
                }
                transport.acquire_rate_slot(&id).await;
                let items = match provider.search(&q, &c).await {
                    Ok(items) => {
                        cache.put(
                            ScrapeCacheWrite::Search {
                                provider_id: &id,
                                query: &q,
                                locale: &loc,
                                items: &items,
                            },
                            ttl_ms,
                        );
                        items
                    }
                    Err(err) => {
                        warn!("scraper provider '{id}' search failed: {err}");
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
        let mut detail_set = JoinSet::new();

        for (order_idx, items) in per_provider.iter().enumerate() {
            let Some(top_cand) = select_best_provider_candidate(items, &query) else {
                continue;
            };
            let provider = Arc::clone(&selected[order_idx]);
            let prov_desc = provider.descriptor();
            selected_by_provider.insert(prov_desc.id.clone(), top_cand.clone());

            let loc = settings.locale_for_provider(&prov_desc.id, &effective_locale);
            let c = settings.credentials_for_provider(&prov_desc.id);
            let cache = self.cache.clone();
            let transport = self.transport.clone();
            detail_set.spawn(async move {
                let id = prov_desc.id.clone();
                if let Some(ScrapeCacheValue::Detail(cached)) = cache.get(
                    ScrapeCacheLookup::Detail {
                        provider_id: &id,
                        target: top_cand.target,
                        external_id: &top_cand.external_id,
                        locale: &loc,
                    },
                    ttl_ms,
                ) {
                    return (order_idx, id, prov_desc.name, *cached);
                }
                transport.acquire_rate_slot(&id).await;
                let detail = match provider
                    .fetch_detail(&top_cand.external_id, top_cand.target, &loc, &c)
                    .await
                {
                    Ok(d) => {
                        cache.put(
                            ScrapeCacheWrite::Detail {
                                provider_id: &id,
                                target: top_cand.target,
                                external_id: &top_cand.external_id,
                                locale: &loc,
                                detail: &d,
                            },
                            ttl_ms,
                        );
                        d
                    }
                    Err(err) => {
                        warn!("scraper provider '{id}' top detail failed (falling back to search candidate): {err}");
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
            .providers
            .iter()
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

        let ttl_ms = settings.scrape_cache_ttl_ms;
        if let Some(ScrapeCacheValue::Detail(cached)) = self.cache.get(
            ScrapeCacheLookup::Detail {
                provider_id,
                target,
                external_id,
                locale: &effective_locale,
            },
            ttl_ms,
        ) {
            return Ok(*cached);
        }

        self.transport.acquire_rate_slot(provider_id).await;
        let detail = provider
            .fetch_detail(external_id, target, &effective_locale, &creds)
            .await?;
        self.cache.put(
            ScrapeCacheWrite::Detail {
                provider_id,
                target,
                external_id,
                locale: &effective_locale,
                detail: &detail,
            },
            ttl_ms,
        );
        Ok(detail)
    }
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
