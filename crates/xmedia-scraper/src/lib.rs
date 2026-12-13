pub mod audit;
pub mod builtin;
pub mod cache;
pub mod config;
pub mod engine;
pub mod js_plugin;
pub mod ports;
pub mod providers;
pub mod types;

pub use audit::{
    DomainScrapeApplyInput, FillPolicy, ScrapeApplyReport, ScrapeAuditItemDto,
    ScrapeCompletenessDto, ScrapeEntityKind, SeasonEpisodeMetadata, SidecarWriteOutcome,
    image_ext_for_mime, run_sidecar_write_blocking, write_file_atomic, write_file_atomic_mode,
};
pub use builtin::{
    BUILTIN_SCRAPERS, BuiltinScraperSpec, build_builtin_js_providers, find_builtin_scraper,
};
pub use cache::ScrapeMetadataCache;
pub use config::{
    DEFAULT_SCRAPE_CACHE_TTL_MS, FieldGroupPriorities, ProviderConfigOverride, ProviderCredentials,
    PublicScraperSettingsDto, ScraperPriorities, ScraperSettings, UpdateScraperSettingsInput,
    default_scrape_cache_ttl_ms, default_scrape_locale, is_adult_provider_id,
    is_webnovel_serial_only_provider, mask_secret,
};
pub use engine::{ScraperEngine, interleave_provider_candidates, select_best_provider_candidate};
pub use js_plugin::{
    JsScraperManifest, JsScraperProvider, MAX_SCRAPER_SCRIPT_BYTES, compute_script_sha256,
    inspect_js_scraper_manifest, validate_scraper_id,
};
pub use ports::{
    CacheProvider, ScrapeCacheLookup, ScrapeCachePort, ScrapeCacheValue, ScrapeCacheWrite,
    ScraperProviderPort, ScraperTransportPort,
};
pub use providers::artwork_downloader::ReqwestScraperTransport;
pub use providers::build_default_scraper_providers;
pub use types::{
    AggregateScrapeResponse, ArtworkCandidate, ConfidenceTier, FieldSourceBadge,
    MergedScrapedResult, ProviderBriefDto, ProviderDescriptor, ProviderStatusDto,
    ScrapeCacheEntryDto, ScrapeCacheEntryKind, ScrapeCacheStatsDto, ScrapeCandidate,
    ScrapeConfidence, ScrapeProviderCacheDto, ScrapeQuery, ScrapeTargetKind, ScrapedMetadata,
    compute_match_confidence, fallback_metadata_from_candidate, filter_scraped_metadata_by_groups,
    is_compatible_secondary_source, merge_scraped_by_priority, merge_scraped_with_field_priorities,
    promote_exact_match_anchor, score_candidate_relevance,
};
