use std::sync::Arc;

use async_trait::async_trait;
use xmedia_core::domain::error::DomainResult;

use crate::audit::SeasonEpisodeMetadata;
use crate::config::ProviderCredentials;
use crate::types::{
    ProviderDescriptor, ScrapeCacheStatsDto, ScrapeCandidate, ScrapeProviderCacheDto, ScrapeQuery,
    ScrapeTargetKind, ScrapedMetadata,
};

/// Identity of the implementation that produced a cached result. Keep the logical
/// id separate so listing and clearing a provider includes all revisions.
#[derive(Clone, Copy)]
pub struct CacheProvider<'a> {
    pub id: &'a str,
    pub revision: &'a str,
}

#[derive(Clone, Copy)]
pub enum ScrapeCacheLookup<'a> {
    Search {
        provider: CacheProvider<'a>,
        query: &'a ScrapeQuery,
        locale: &'a str,
    },
    Detail {
        provider: CacheProvider<'a>,
        target: ScrapeTargetKind,
        external_id: &'a str,
        locale: &'a str,
    },
}

pub enum ScrapeCacheValue {
    Search(Arc<Vec<ScrapeCandidate>>),
    Detail(Arc<ScrapedMetadata>),
}

pub enum ScrapeCacheWrite<'a> {
    Search {
        provider: CacheProvider<'a>,
        query: &'a ScrapeQuery,
        locale: &'a str,
        items: &'a [ScrapeCandidate],
    },
    Detail {
        provider: CacheProvider<'a>,
        target: ScrapeTargetKind,
        external_id: &'a str,
        locale: &'a str,
        detail: &'a ScrapedMetadata,
    },
}

/// Port for persistent/in-memory scraper response caching.
pub trait ScrapeCachePort: Send + Sync {
    /// Non-blocking RAM-only fast path (never touches disk).
    fn get_memory(&self, key: ScrapeCacheLookup<'_>, ttl_ms: u64) -> Option<ScrapeCacheValue> {
        let _ = (key, ttl_ms);
        None
    }
    fn get(&self, key: ScrapeCacheLookup<'_>, ttl_ms: u64) -> Option<ScrapeCacheValue>;
    fn put(&self, entry: ScrapeCacheWrite<'_>, ttl_ms: u64);
    fn stats(&self, ttl_ms: u64) -> ScrapeCacheStatsDto;
    fn list_provider_cache(&self, provider_id: &str, ttl_ms: u64) -> ScrapeProviderCacheDto {
        let _ = ttl_ms;
        ScrapeProviderCacheDto {
            provider_id: provider_id.to_string(),
            ..Default::default()
        }
    }
    fn clear(&self) -> DomainResult<usize>;
    fn clear_provider(&self, provider_id: &str) -> DomainResult<usize> {
        let _ = provider_id;
        Ok(0)
    }
    fn delete_entry(&self, digest: &str) -> DomainResult<bool> {
        let _ = digest;
        Ok(false)
    }
}

/// Port for rate-limited outbound scraper HTTP transport & SSRF-guarded artwork downloads.
#[async_trait]
pub trait ScraperTransportPort: Send + Sync {
    async fn acquire_rate_slot(&self, provider_id: &str);

    async fn download_artwork(
        &self,
        creds: &ProviderCredentials,
        url: &str,
        allow_private_ips: bool,
    ) -> DomainResult<(Vec<u8>, String)>;
}

/// Pluggable Scraper Provider Port (Hexagonal Architecture).
#[async_trait]
pub trait ScraperProviderPort: Send + Sync {
    fn descriptor(&self) -> ProviderDescriptor;

    fn version(&self) -> &str {
        "1.0.0"
    }

    fn cache_revision(&self) -> &str {
        self.version()
    }

    fn is_adult(&self) -> bool {
        crate::config::is_adult_provider_id(&self.descriptor().id)
    }

    fn is_webnovel_serial_only(&self) -> bool {
        crate::config::is_webnovel_serial_only_provider(&self.descriptor().id)
    }

    fn is_configured(&self, creds: &ProviderCredentials) -> bool {
        let _ = creds;
        !self.descriptor().requires_api_key
    }

    async fn search(
        &self,
        query: &ScrapeQuery,
        creds: &ProviderCredentials,
    ) -> DomainResult<Vec<ScrapeCandidate>>;

    async fn fetch_detail(
        &self,
        external_id: &str,
        target: ScrapeTargetKind,
        locale: &str,
        creds: &ProviderCredentials,
    ) -> DomainResult<ScrapedMetadata>;

    /// Optional batch fetch of all episodes for one TV season in a single upstream API request.
    async fn fetch_season_episodes(
        &self,
        external_id: &str,
        season: u32,
        locale: &str,
        creds: &ProviderCredentials,
    ) -> DomainResult<Vec<SeasonEpisodeMetadata>> {
        let _ = (external_id, season, locale, creds);
        Ok(Vec::new())
    }
}
