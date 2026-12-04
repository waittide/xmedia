pub mod http;
mod service;
#[cfg(all(
    test,
    feature = "book",
    feature = "comic",
    feature = "music",
    feature = "video"
))]
mod tests;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, RwLock};
use uuid::Uuid;
use xmedia_core::application::ports::RealtimeEventPort;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::library::{LibraryId, MediaKind};
use xmedia_core::domain::repository::{LibraryRepository, UserRepository};
use xmedia_scraper::{
    ArtworkCandidate, ConfidenceTier, FieldSourceBadge, ProviderStatusDto,
    PublicScraperSettingsDto, ReqwestScraperTransport, ScrapeAuditItemDto, ScrapeCachePort,
    ScrapeConfidence, ScrapeEntityKind, ScrapeMetadataCache, ScrapeQuery, ScrapeTargetKind,
    ScrapedMetadata, ScraperEngine, ScraperProviderPort, ScraperSettings, ScraperTransportPort,
    UpdateScraperSettingsInput, build_default_scraper_providers, write_file_atomic,
};

pub struct ServerScraperDeps {
    pub data_dir: PathBuf,
    pub users_repo: Arc<dyn UserRepository>,
    pub libraries_repo: Arc<dyn LibraryRepository>,
    pub events: Arc<dyn RealtimeEventPort>,
    pub allow_private_ips: bool,
    pub providers: Option<Vec<Arc<dyn ScraperProviderPort>>>,
    #[cfg(feature = "book")]
    pub book_catalog: Arc<xmedia_book::application::catalog::BookCatalogService>,
    #[cfg(feature = "comic")]
    pub comic_catalog: Arc<xmedia_comic::application::catalog::ComicCatalogService>,
    #[cfg(feature = "music")]
    pub music_ingest: Arc<xmedia_music::application::ingest::MusicIngestService>,
    #[cfg(feature = "video")]
    pub video_ingest: Arc<xmedia_video::application::ingest::VideoIngestService>,
}

/// Completeness summary counts across all audited entities.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ScrapeAuditCountsDto {
    pub total: usize,
    pub complete: usize,
    pub incomplete: usize,
    pub missing_cover: usize,
    pub missing_summary: usize,
    pub review_pending: usize,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ScrapeAuditQuery {
    pub media_kind: Option<String>,
    pub library_id: Option<Uuid>,
    /// `"all"` | `"incomplete"` (default) | `"missing_cover"` | `"missing_summary"` | `"complete"`
    pub filter: Option<String>,
    pub search: Option<String>,
    pub page: Option<usize>,
    pub page_size: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScrapeAuditResponseDto {
    pub counts: ScrapeAuditCountsDto,
    pub items: Vec<ScrapeAuditItemDto>,
    pub total: usize,
    pub page: usize,
    pub page_size: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntityScrapeQueryDto {
    pub entity_kind: ScrapeEntityKind,
    pub entity_id: Uuid,
    pub library_id: LibraryId,
    pub library_name: String,
    pub write_sidecar_default: bool,
    pub query: ScrapeQuery,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ServerApplyScrapeInput {
    pub entity_kind: ScrapeEntityKind,
    pub entity_id: Uuid,
    pub metadata: ScrapedMetadata,
    #[serde(default)]
    pub only_fill_missing: bool,
    #[serde(default = "default_true")]
    pub apply_cover: bool,
    /// Optional explicit cover URL chosen from the artwork candidate pool.
    #[serde(default)]
    pub selected_cover_url: Option<String>,
    /// Optional explicit backdrop URL chosen from the artwork candidate pool.
    #[serde(default)]
    pub selected_backdrop_url: Option<String>,
    /// `None` inherits `library.settings.write_sidecar_on_scrape` (default true).
    #[serde(default)]
    pub write_sidecar: Option<bool>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct BatchScrapeInput {
    pub media_kind: Option<String>,
    pub library_id: Option<Uuid>,
    /// Optional explicit entity targets. When empty, scrapes incomplete items matching `media_kind`/`library_id`.
    pub targets: Vec<BatchScrapeTarget>,
    /// Minimum confidence score (default 82 = High tier) required for silent auto-apply.
    pub min_auto_apply_confidence: Option<u8>,
    pub only_fill_missing: Option<bool>,
    pub apply_cover: Option<bool>,
    pub write_sidecar: Option<bool>,
    /// Max items to process in one batch (default 100, max 500).
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchScrapeTarget {
    pub entity_kind: ScrapeEntityKind,
    pub entity_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScrapeJobDto {
    pub id: String,
    pub status: String, // "running" | "completed" | "failed"
    pub total: usize,
    pub completed: usize,
    pub applied: usize,
    pub review_queued: usize,
    pub skipped: usize,
    pub failed: usize,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub message: Option<String>,
}

/// Persistent pending-review entry for Medium/Low confidence matches discovered during batch/auto-scrape.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScrapeReviewItemDto {
    pub id: Uuid,
    pub media_kind: MediaKind,
    pub entity_kind: ScrapeEntityKind,
    pub entity_id: Uuid,
    pub library_id: LibraryId,
    pub library_name: String,
    pub current_title: String,
    pub current_subtitle: Option<String>,
    pub query: ScrapeQuery,
    pub proposed: ScrapedMetadata,
    #[serde(default)]
    pub field_sources: std::collections::BTreeMap<String, FieldSourceBadge>,
    #[serde(default)]
    pub artwork_candidates: Vec<ArtworkCandidate>,
    pub confidence: ScrapeConfidence,
    pub write_sidecar_default: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ApproveReviewInput {
    pub metadata: Option<ScrapedMetadata>,
    pub only_fill_missing: Option<bool>,
    pub apply_cover: Option<bool>,
    pub selected_cover_url: Option<String>,
    pub write_sidecar: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetailFetchInput {
    pub provider_id: String,
    pub external_id: String,
    pub target: ScrapeTargetKind,
    #[serde(default)]
    pub locale: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScraperOverviewDto {
    pub settings: PublicScraperSettingsDto,
    pub providers: Vec<ProviderStatusDto>,
}

pub struct ServerScraperService {
    settings_path: PathBuf,
    review_queue_path: PathBuf,
    settings: RwLock<ScraperSettings>,
    settings_write_lock: Mutex<()>,
    review_queue: RwLock<Vec<ScrapeReviewItemDto>>,
    review_write_lock: Mutex<()>,
    jobs: RwLock<VecDeque<ScrapeJobDto>>,
    engine: ScraperEngine,
    users_repo: Arc<dyn UserRepository>,
    libraries_repo: Arc<dyn LibraryRepository>,
    events: Arc<dyn RealtimeEventPort>,
    allow_private_ips: bool,
    #[cfg(feature = "book")]
    book_catalog: Arc<xmedia_book::application::catalog::BookCatalogService>,
    #[cfg(feature = "comic")]
    comic_catalog: Arc<xmedia_comic::application::catalog::ComicCatalogService>,
    #[cfg(feature = "music")]
    music_ingest: Arc<xmedia_music::application::ingest::MusicIngestService>,
    #[cfg(feature = "video")]
    video_ingest: Arc<xmedia_video::application::ingest::VideoIngestService>,
}

impl ServerScraperService {
    pub fn new(deps: ServerScraperDeps) -> Self {
        let settings_path = deps.data_dir.join("scraper-settings.json");
        let review_queue_path = deps.data_dir.join("scrape-review-queue.json");

        let mut loaded_settings: ScraperSettings = std::fs::read_to_string(&settings_path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        if loaded_settings.scraper_priorities.upgrade_legacy_defaults() {
            let _ = persist_json(&settings_path, &loaded_settings);
        }

        let loaded_reviews: Vec<ScrapeReviewItemDto> = std::fs::read_to_string(&review_queue_path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();

        let providers = deps
            .providers
            .unwrap_or_else(build_default_scraper_providers);
        let cache: Arc<dyn ScrapeCachePort> = Arc::new(ScrapeMetadataCache::new(Some(
            deps.data_dir.join("scrape-cache"),
        )));
        let transport: Arc<dyn ScraperTransportPort> = Arc::new(ReqwestScraperTransport);
        let engine = ScraperEngine::new(providers, cache, transport);

        Self {
            settings_path,
            review_queue_path,
            settings: RwLock::new(loaded_settings),
            settings_write_lock: Mutex::new(()),
            review_queue: RwLock::new(loaded_reviews),
            review_write_lock: Mutex::new(()),
            jobs: RwLock::new(VecDeque::with_capacity(16)),
            engine,
            users_repo: deps.users_repo,
            libraries_repo: deps.libraries_repo,
            events: deps.events,
            allow_private_ips: deps.allow_private_ips,
            #[cfg(feature = "book")]
            book_catalog: deps.book_catalog,
            #[cfg(feature = "comic")]
            comic_catalog: deps.comic_catalog,
            #[cfg(feature = "music")]
            music_ingest: deps.music_ingest,
            #[cfg(feature = "video")]
            video_ingest: deps.video_ingest,
        }
    }

    pub async fn get_settings(&self) -> PublicScraperSettingsDto {
        self.settings.read().await.to_public_dto()
    }

    pub async fn update_settings(
        &self,
        input: UpdateScraperSettingsInput,
    ) -> DomainResult<PublicScraperSettingsDto> {
        let _guard = self.settings_write_lock.lock().await;
        let mut cfg = self.settings.write().await;
        cfg.apply_update(input);
        persist_json(&self.settings_path, &*cfg)?;
        Ok(cfg.to_public_dto())
    }

    pub async fn list_providers(
        &self,
        target_filter: Option<ScrapeTargetKind>,
        domain_hint: Option<MediaKind>,
    ) -> Vec<ProviderStatusDto> {
        let cfg = self.settings.read().await.clone();
        self.engine.list_providers(&cfg, target_filter, domain_hint)
    }

    pub async fn cache_stats(&self) -> xmedia_scraper::ScrapeCacheStatsDto {
        let ttl = self.settings.read().await.scrape_cache_ttl_ms;
        self.engine.cache_stats(ttl)
    }

    pub fn clear_cache(&self) -> DomainResult<usize> {
        self.engine.clear_cache()
    }

    pub async fn proxy_image(&self, url: &str) -> DomainResult<(Vec<u8>, String)> {
        let cfg = self.settings.read().await.clone();
        self.engine.proxy_image(&cfg, url).await
    }

    pub async fn list_jobs(&self) -> Vec<ScrapeJobDto> {
        self.jobs.read().await.iter().cloned().collect()
    }

    pub async fn list_review_queue(&self) -> Vec<ScrapeReviewItemDto> {
        self.review_queue.read().await.clone()
    }

    pub async fn dismiss_review_item(&self, id: Uuid) -> DomainResult<bool> {
        let _guard = self.review_write_lock.lock().await;
        let mut list = self.review_queue.write().await;
        let before = list.len();
        list.retain(|item| item.id != id);
        let removed = list.len() < before;
        if removed {
            persist_json(&self.review_queue_path, &*list)?;
        }
        Ok(removed)
    }

    async fn remove_review_for_entity(&self, entity_kind: ScrapeEntityKind, entity_id: Uuid) {
        let _guard = self.review_write_lock.lock().await;
        let mut list = self.review_queue.write().await;
        let before = list.len();
        list.retain(|i| !(i.entity_kind == entity_kind && i.entity_id == entity_id));
        if list.len() < before {
            let _ = persist_json(&self.review_queue_path, &*list);
        }
    }

    async fn upsert_review_item(&self, item: ScrapeReviewItemDto) {
        let _guard = self.review_write_lock.lock().await;
        let mut list = self.review_queue.write().await;
        list.retain(|existing| {
            !(existing.entity_kind == item.entity_kind && existing.entity_id == item.entity_id)
        });
        list.insert(0, item);
        if list.len() > 500 {
            list.truncate(500);
        }
        let _ = persist_json(&self.review_queue_path, &*list);
    }

    async fn upsert_job(&self, job: ScrapeJobDto) {
        let mut jobs = self.jobs.write().await;
        if let Some(existing) = jobs.iter_mut().find(|j| j.id == job.id) {
            *existing = job;
        } else {
            jobs.push_front(job);
            while jobs.len() > 20 {
                jobs.pop_back();
            }
        }
    }

    pub(super) async fn resolve_system_admin(
        &self,
    ) -> DomainResult<xmedia_core::domain::user::User> {
        let users = self.users_repo.list_all().await?;
        users
            .into_iter()
            .find(|u| u.is_active && u.role.is_admin())
            .ok_or_else(|| DomainError::NotFound("no active admin user for auto-scrape".into()))
    }
}

fn persist_json<T: Serialize>(path: &Path, value: &T) -> DomainResult<()> {
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|e| DomainError::Storage(format!("serialize scraper state failed: {e}")))?;
    write_file_atomic(path, &bytes).map_err(DomainError::Storage)
}

pub(super) fn now_iso() -> String {
    Timestamp::now().to_string()
}

pub(super) fn should_auto_apply(confidence: &ScrapeConfidence, threshold: u8) -> bool {
    confidence.score >= threshold && confidence.tier != ConfidenceTier::Low
}
