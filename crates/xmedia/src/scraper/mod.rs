pub mod http;
mod plugins;
mod service;
#[cfg(all(
    test,
    feature = "book",
    feature = "comic",
    feature = "music",
    feature = "video"
))]
mod tests;

pub use plugins::{
    InstallMarketScraperPluginInput, ScraperMarketCatalogDto, ScraperMarketEntryDto,
    ScraperPluginDeleteOutcomeDto, ScraperPluginDetailDto, ScraperPluginSummaryDto,
    UpsertScraperPluginInput,
};

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, RwLock, watch};
use tracing::warn;
use uuid::Uuid;
use xmedia_core::application::ports::RealtimeEventPort;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::library::{Library, LibraryId, MediaKind};
use xmedia_core::domain::repository::{LibraryRepository, UserRepository};
use xmedia_core::domain::scrape_state::{
    MediaScrapeState, ScrapeReviewRecord, ScrapeStoreRepository, media_scrape_entity_key,
};
use xmedia_core::domain::user::User;
use xmedia_core::infra::fs_filter::WriteSuppressionTracker;
use xmedia_core::infra::security::SecurityManager;
use xmedia_scraper::{
    ArtworkCandidate, ConfidenceTier, DomainScrapeApplyInput, FieldSourceBadge, ProviderStatusDto,
    PublicScraperSettingsDto, ReqwestScraperTransport, ScrapeApplyReport, ScrapeAuditItemDto,
    ScrapeCachePort, ScrapeConfidence, ScrapeEntityKind, ScrapeMetadataCache, ScrapeQuery,
    ScrapeTargetKind, ScrapedMetadata, ScraperEngine, ScraperProviderPort, ScraperSettings,
    ScraperTransportPort, UpdateScraperSettingsInput, build_default_scraper_providers,
    write_file_atomic_mode,
};

const AUDIT_CACHE_TTL: Duration = Duration::from_secs(30);
pub(crate) const SELF_WRITE_SUPPRESS_TTL: Duration = Duration::from_secs(90);

/// Polymorphic domain scrape adapter eliminating per-domain `#[cfg]` switch duplication.
#[async_trait]
pub trait DomainScrapeAdapter: Send + Sync {
    fn media_kind(&self) -> MediaKind;
    fn supports(&self, entity_kind: ScrapeEntityKind) -> bool;
    async fn audit(&self, library_id: Option<LibraryId>) -> DomainResult<Vec<ScrapeAuditItemDto>>;
    async fn resolve_query(
        &self,
        entity_kind: ScrapeEntityKind,
        entity_id: Uuid,
    ) -> DomainResult<(Library, ScrapeQuery)>;
    async fn apply(
        &self,
        actor: &User,
        req: DomainScrapeApplyInput,
    ) -> DomainResult<ScrapeApplyReport>;
}

#[cfg(feature = "book")]
struct BookScrapeAdapter(Arc<xmedia_book::application::catalog::BookCatalogService>);

#[cfg(feature = "book")]
#[async_trait]
impl DomainScrapeAdapter for BookScrapeAdapter {
    fn media_kind(&self) -> MediaKind {
        MediaKind::Book
    }
    fn supports(&self, kind: ScrapeEntityKind) -> bool {
        kind == ScrapeEntityKind::Book
    }
    async fn audit(&self, library_id: Option<LibraryId>) -> DomainResult<Vec<ScrapeAuditItemDto>> {
        self.0.audit_scrape_candidates(library_id).await
    }
    async fn resolve_query(
        &self,
        _kind: ScrapeEntityKind,
        entity_id: Uuid,
    ) -> DomainResult<(Library, ScrapeQuery)> {
        self.0.resolve_scrape_query(entity_id).await
    }
    async fn apply(
        &self,
        actor: &User,
        req: DomainScrapeApplyInput,
    ) -> DomainResult<ScrapeApplyReport> {
        self.0.apply_scraped_metadata(actor, req).await
    }
}

#[cfg(feature = "comic")]
struct ComicScrapeAdapter(Arc<xmedia_comic::application::catalog::ComicCatalogService>);

#[cfg(feature = "comic")]
#[async_trait]
impl DomainScrapeAdapter for ComicScrapeAdapter {
    fn media_kind(&self) -> MediaKind {
        MediaKind::Comic
    }
    fn supports(&self, kind: ScrapeEntityKind) -> bool {
        kind == ScrapeEntityKind::ComicSeries
    }
    async fn audit(&self, library_id: Option<LibraryId>) -> DomainResult<Vec<ScrapeAuditItemDto>> {
        self.0.audit_scrape_candidates(library_id).await
    }
    async fn resolve_query(
        &self,
        _kind: ScrapeEntityKind,
        entity_id: Uuid,
    ) -> DomainResult<(Library, ScrapeQuery)> {
        self.0.resolve_scrape_query(entity_id).await
    }
    async fn apply(
        &self,
        actor: &User,
        req: DomainScrapeApplyInput,
    ) -> DomainResult<ScrapeApplyReport> {
        self.0.apply_scraped_metadata(actor, req).await
    }
}

#[cfg(feature = "music")]
struct MusicScrapeAdapter(Arc<xmedia_music::application::ingest::MusicIngestService>);

#[cfg(feature = "music")]
#[async_trait]
impl DomainScrapeAdapter for MusicScrapeAdapter {
    fn media_kind(&self) -> MediaKind {
        MediaKind::Music
    }
    fn supports(&self, kind: ScrapeEntityKind) -> bool {
        matches!(
            kind,
            ScrapeEntityKind::MusicAlbum | ScrapeEntityKind::MusicTrack
        )
    }
    async fn audit(&self, library_id: Option<LibraryId>) -> DomainResult<Vec<ScrapeAuditItemDto>> {
        self.0.audit_scrape_candidates(library_id).await
    }
    async fn resolve_query(
        &self,
        kind: ScrapeEntityKind,
        entity_id: Uuid,
    ) -> DomainResult<(Library, ScrapeQuery)> {
        self.0.resolve_scrape_query(kind, entity_id).await
    }
    async fn apply(
        &self,
        actor: &User,
        req: DomainScrapeApplyInput,
    ) -> DomainResult<ScrapeApplyReport> {
        self.0.apply_scraped_metadata(actor, req).await
    }
}

#[cfg(feature = "video")]
struct VideoScrapeAdapter(Arc<xmedia_video::application::ingest::VideoIngestService>);

#[cfg(feature = "video")]
#[async_trait]
impl DomainScrapeAdapter for VideoScrapeAdapter {
    fn media_kind(&self) -> MediaKind {
        MediaKind::Video
    }
    fn supports(&self, kind: ScrapeEntityKind) -> bool {
        matches!(
            kind,
            ScrapeEntityKind::VideoMovie
                | ScrapeEntityKind::VideoShow
                | ScrapeEntityKind::VideoEpisode
        )
    }
    async fn audit(&self, library_id: Option<LibraryId>) -> DomainResult<Vec<ScrapeAuditItemDto>> {
        self.0.audit_scrape_candidates(library_id).await
    }
    async fn resolve_query(
        &self,
        kind: ScrapeEntityKind,
        entity_id: Uuid,
    ) -> DomainResult<(Library, ScrapeQuery)> {
        self.0.resolve_scrape_query(kind, entity_id).await
    }
    async fn apply(
        &self,
        actor: &User,
        req: DomainScrapeApplyInput,
    ) -> DomainResult<ScrapeApplyReport> {
        self.0.apply_scraped_metadata(actor, req).await
    }
}

type EntityLockMap = HashMap<(ScrapeEntityKind, Uuid), Arc<Mutex<()>>>;

/// Per-entity async mutex table preventing concurrent DB/file corruption on the same media item.
#[derive(Default)]
pub(super) struct EntityLockTable {
    locks: StdMutex<EntityLockMap>,
}

impl EntityLockTable {
    pub(super) fn lock_for(&self, kind: ScrapeEntityKind, id: Uuid) -> Arc<Mutex<()>> {
        let mut guard = self.locks.lock().unwrap_or_else(|e| e.into_inner());
        if guard.len() > 2048 {
            guard.retain(|_, v| Arc::strong_count(v) > 1);
        }
        Arc::clone(
            guard
                .entry((kind, id))
                .or_insert_with(|| Arc::new(Mutex::new(()))),
        )
    }
}

pub struct ServerScraperDeps {
    pub data_dir: PathBuf,
    pub security: Arc<SecurityManager>,
    pub users_repo: Arc<dyn UserRepository>,
    pub libraries_repo: Arc<dyn LibraryRepository>,
    pub scrape_store: Arc<dyn ScrapeStoreRepository>,
    pub events: Arc<dyn RealtimeEventPort>,
    pub write_suppress: Arc<WriteSuppressionTracker>,
    pub shutdown_rx: watch::Receiver<bool>,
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
    pub library_id: Uuid,
    pub library_name: String,
    pub write_sidecar_default: bool,
    pub query: ScrapeQuery,
    #[serde(default)]
    pub external_ids: BTreeMap<String, String>,
    #[serde(default)]
    pub locked_fields: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntityScrapeStateDto {
    pub entity_kind: ScrapeEntityKind,
    pub entity_id: Uuid,
    #[serde(default)]
    pub external_ids: BTreeMap<String, String>,
    #[serde(default)]
    pub locked_fields: Vec<String>,
    pub last_scraped_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateEntityScrapeStateInput {
    pub entity_kind: ScrapeEntityKind,
    pub entity_id: Uuid,
    #[serde(default)]
    pub locked_fields: Option<Vec<String>>,
    #[serde(default)]
    pub external_ids: Option<BTreeMap<String, String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerApplyScrapeInput {
    pub entity_kind: ScrapeEntityKind,
    pub entity_id: Uuid,
    pub metadata: ScrapedMetadata,
    #[serde(default)]
    pub only_fill_missing: bool,
    #[serde(default = "default_true")]
    pub apply_cover: bool,
    #[serde(default)]
    pub selected_cover_url: Option<String>,
    #[serde(default)]
    pub selected_backdrop_url: Option<String>,
    #[serde(default)]
    pub write_sidecar: Option<bool>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchScrapeTargetInput {
    pub entity_kind: ScrapeEntityKind,
    pub entity_id: Uuid,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BatchScrapeInput {
    pub media_kind: Option<String>,
    pub library_id: Option<Uuid>,
    pub targets: Vec<BatchScrapeTargetInput>,
    pub min_auto_apply_confidence: Option<u8>,
    pub only_fill_missing: Option<bool>,
    pub apply_cover: Option<bool>,
    pub write_sidecar: Option<bool>,
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScrapeJobDto {
    pub id: String,
    /// `"running"` | `"completed"` | `"cancelled"` | `"failed"`
    pub status: String,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScrapeReviewPayload {
    pub query: ScrapeQuery,
    pub proposed: ScrapedMetadata,
    #[serde(default)]
    pub field_sources: BTreeMap<String, FieldSourceBadge>,
    #[serde(default)]
    pub artwork_candidates: Vec<ArtworkCandidate>,
    pub confidence: ScrapeConfidence,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScrapeReviewItemDto {
    pub id: Uuid,
    pub media_kind: MediaKind,
    pub entity_kind: ScrapeEntityKind,
    pub entity_id: Uuid,
    pub library_id: Uuid,
    pub library_name: String,
    pub current_title: String,
    pub current_subtitle: Option<String>,
    pub query: ScrapeQuery,
    pub proposed: ScrapedMetadata,
    #[serde(default)]
    pub field_sources: BTreeMap<String, FieldSourceBadge>,
    #[serde(default)]
    pub artwork_candidates: Vec<ArtworkCandidate>,
    pub confidence: ScrapeConfidence,
    pub write_sidecar_default: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ScrapeShowEpisodesInput {
    pub provider_id: Option<String>,
    pub external_id: Option<String>,
    pub only_fill_missing: Option<bool>,
    pub write_sidecar: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScrapeShowEpisodesReportDto {
    pub show_id: Uuid,
    pub seasons_fetched: usize,
    pub episodes_updated: usize,
    pub sidecar_warning: Option<String>,
}

pub(super) struct AuditCacheSnapshot {
    pub created_at: Instant,
    pub items: Vec<ScrapeAuditItemDto>,
}

pub struct ServerScraperService {
    settings_path: PathBuf,
    legacy_review_queue_path: PathBuf,
    security: Arc<SecurityManager>,
    settings: RwLock<ScraperSettings>,
    settings_write_lock: Mutex<()>,
    plugin_reload_lock: Mutex<()>,
    scrape_store: Arc<dyn ScrapeStoreRepository>,
    jobs: RwLock<VecDeque<ScrapeJobDto>>,
    job_cancels: StdMutex<HashMap<String, watch::Sender<bool>>>,
    active_batch_scopes: StdMutex<HashSet<String>>,
    entity_locks: EntityLockTable,
    audit_cache: RwLock<Option<AuditCacheSnapshot>>,
    engine: ScraperEngine,
    adapters: Vec<Arc<dyn DomainScrapeAdapter>>,
    users_repo: Arc<dyn UserRepository>,
    libraries_repo: Arc<dyn LibraryRepository>,
    events: Arc<dyn RealtimeEventPort>,
    write_suppress: Arc<WriteSuppressionTracker>,
    shutdown_rx: watch::Receiver<bool>,
    allow_private_ips: bool,
    #[cfg(feature = "video")]
    video_ingest: Arc<xmedia_video::application::ingest::VideoIngestService>,
}

impl ServerScraperService {
    pub fn new(deps: ServerScraperDeps) -> Self {
        let settings_path = deps.data_dir.join("scraper-settings.json");
        let legacy_review_queue_path = deps.data_dir.join("scrape-review-queue.json");

        let mut loaded_settings: ScraperSettings = std::fs::read_to_string(&settings_path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        let had_plaintext = has_unencrypted_secrets(&loaded_settings);
        decrypt_settings_secrets(&deps.security, &mut loaded_settings);
        let upgraded = loaded_settings.scraper_priorities.upgrade_legacy_defaults();
        if upgraded || had_plaintext {
            let _ = persist_encrypted_settings(&deps.security, &settings_path, &loaded_settings);
        }

        let providers = deps
            .providers
            .unwrap_or_else(build_default_scraper_providers);
        let cache: Arc<dyn ScrapeCachePort> = Arc::new(ScrapeMetadataCache::new(Some(
            deps.data_dir.join("scrape-cache"),
        )));
        let transport: Arc<dyn ScraperTransportPort> = Arc::new(ReqwestScraperTransport);
        let engine = ScraperEngine::new(providers, cache, transport);

        let adapters: Vec<Arc<dyn DomainScrapeAdapter>> = vec![
            #[cfg(feature = "book")]
            Arc::new(BookScrapeAdapter(deps.book_catalog)),
            #[cfg(feature = "comic")]
            Arc::new(ComicScrapeAdapter(deps.comic_catalog)),
            #[cfg(feature = "music")]
            Arc::new(MusicScrapeAdapter(deps.music_ingest)),
            #[cfg(feature = "video")]
            Arc::new(VideoScrapeAdapter(deps.video_ingest.clone())),
        ];

        Self {
            settings_path,
            legacy_review_queue_path,
            security: deps.security,
            settings: RwLock::new(loaded_settings),
            settings_write_lock: Mutex::new(()),
            plugin_reload_lock: Mutex::new(()),
            scrape_store: deps.scrape_store,
            jobs: RwLock::new(VecDeque::with_capacity(16)),
            job_cancels: StdMutex::new(HashMap::new()),
            active_batch_scopes: StdMutex::new(HashSet::new()),
            entity_locks: EntityLockTable::default(),
            audit_cache: RwLock::new(None),
            engine,
            adapters,
            users_repo: deps.users_repo,
            libraries_repo: deps.libraries_repo,
            events: deps.events,
            write_suppress: deps.write_suppress,
            shutdown_rx: deps.shutdown_rx,
            allow_private_ips: deps.allow_private_ips,
            #[cfg(feature = "video")]
            video_ingest: deps.video_ingest,
        }
    }

    /// One-time migration importing any legacy `scrape-review-queue.json` into DB `scrape_review_items`.
    pub async fn migrate_legacy_review_queue(&self) {
        if !self.legacy_review_queue_path.is_file() {
            return;
        }
        let Ok(raw) = tokio::fs::read_to_string(&self.legacy_review_queue_path).await else {
            return;
        };
        if let Ok(items) = serde_json::from_str::<Vec<ScrapeReviewItemDto>>(&raw) {
            for item in items {
                if let Ok(rec) = review_dto_to_record(&item) {
                    let _ = self.scrape_store.upsert_review(&rec).await;
                }
            }
            let backup = self
                .legacy_review_queue_path
                .with_extension("json.migrated");
            let _ = tokio::fs::rename(&self.legacy_review_queue_path, backup).await;
        }
    }

    /// Invalidates the short-TTL in-memory completeness audit snapshot (called on media/library mutations).
    pub async fn invalidate_audit_cache(&self) {
        *self.audit_cache.write().await = None;
    }

    pub(super) fn adapter_for(
        &self,
        entity_kind: ScrapeEntityKind,
    ) -> DomainResult<&Arc<dyn DomainScrapeAdapter>> {
        self.adapters
            .iter()
            .find(|a| a.supports(entity_kind))
            .ok_or_else(|| {
                DomainError::UnsupportedFormat(format!(
                    "module for '{}' is disabled",
                    entity_kind.as_str()
                ))
            })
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
        persist_encrypted_settings(&self.security, &self.settings_path, &cfg)?;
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

    pub async fn provider_cache(
        &self,
        provider_id: &str,
    ) -> DomainResult<xmedia_scraper::ScrapeProviderCacheDto> {
        let ttl = self.settings.read().await.scrape_cache_ttl_ms;
        let engine = self.engine.clone();
        let pid = provider_id.trim().to_string();
        tokio::task::spawn_blocking(move || engine.provider_cache(&pid, ttl))
            .await
            .map_err(|e| DomainError::Storage(format!("provider cache task panicked: {e}")))
    }

    pub fn clear_cache(&self) -> DomainResult<usize> {
        self.engine.clear_cache()
    }

    pub async fn clear_provider_cache(&self, provider_id: &str) -> DomainResult<usize> {
        let engine = self.engine.clone();
        let pid = provider_id.trim().to_string();
        tokio::task::spawn_blocking(move || engine.clear_provider_cache(&pid))
            .await
            .map_err(|e| DomainError::Storage(format!("clear provider cache task panicked: {e}")))?
    }

    pub async fn delete_cache_entry(&self, digest: &str) -> DomainResult<bool> {
        let engine = self.engine.clone();
        let key = digest.trim().to_string();
        tokio::task::spawn_blocking(move || engine.delete_cache_entry(&key))
            .await
            .map_err(|e| DomainError::Storage(format!("delete cache entry task panicked: {e}")))?
    }

    pub async fn proxy_image(&self, url: &str) -> DomainResult<(Vec<u8>, String)> {
        let cfg = self.settings.read().await.clone();
        self.engine.proxy_image(&cfg, url).await
    }

    pub async fn list_jobs(&self) -> Vec<ScrapeJobDto> {
        self.jobs.read().await.iter().cloned().collect()
    }

    pub fn cancel_job(&self, job_id: &str) -> bool {
        let guard = self.job_cancels.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(tx) = guard.get(job_id) {
            let _ = tx.send(true);
            true
        } else {
            false
        }
    }

    pub async fn list_review_queue(&self) -> DomainResult<Vec<ScrapeReviewItemDto>> {
        let records = self.scrape_store.list_reviews(500).await?;
        Ok(records
            .into_iter()
            .filter_map(|r| review_record_to_dto(r).ok())
            .collect())
    }

    pub async fn dismiss_review_item(&self, id: Uuid) -> DomainResult<bool> {
        self.scrape_store.delete_review(id).await
    }

    pub async fn get_entity_state(
        &self,
        entity_kind: ScrapeEntityKind,
        entity_id: Uuid,
    ) -> DomainResult<EntityScrapeStateDto> {
        let opt = self
            .scrape_store
            .get_state(entity_kind.as_str(), entity_id)
            .await?;
        Ok(match opt {
            Some(st) => EntityScrapeStateDto {
                entity_kind,
                entity_id,
                external_ids: st.external_ids,
                locked_fields: st.locked_fields,
                last_scraped_at: st.last_scraped_at.map(|t| t.to_string()),
            },
            None => EntityScrapeStateDto {
                entity_kind,
                entity_id,
                external_ids: BTreeMap::new(),
                locked_fields: Vec::new(),
                last_scraped_at: None,
            },
        })
    }

    pub async fn update_entity_state(
        &self,
        input: UpdateEntityScrapeStateInput,
    ) -> DomainResult<EntityScrapeStateDto> {
        let entity_mutex = self
            .entity_locks
            .lock_for(input.entity_kind, input.entity_id);
        let _entity_guard = entity_mutex.lock().await;
        let (lib, _) = self
            .adapter_for(input.entity_kind)?
            .resolve_query(input.entity_kind, input.entity_id)
            .await?;
        let existing = self
            .scrape_store
            .get_state(input.entity_kind.as_str(), input.entity_id)
            .await?;
        let mut external_ids = existing
            .as_ref()
            .map(|s| s.external_ids.clone())
            .unwrap_or_default();
        if let Some(new_ids) = input.external_ids {
            external_ids = new_ids
                .into_iter()
                .filter(|(k, v)| !k.trim().is_empty() && !v.trim().is_empty())
                .collect();
        }
        let locked_fields = match input.locked_fields {
            Some(fields) => {
                let mut seen = HashSet::new();
                fields
                    .into_iter()
                    .map(|f| f.trim().to_ascii_lowercase())
                    .filter(|f| !f.is_empty() && seen.insert(f.clone()))
                    .collect()
            }
            None => existing
                .as_ref()
                .map(|s| s.locked_fields.clone())
                .unwrap_or_default(),
        };
        let state = MediaScrapeState {
            entity_key: media_scrape_entity_key(input.entity_kind.as_str(), input.entity_id),
            media_kind: input.entity_kind.media_kind(),
            entity_kind: input.entity_kind.as_str().to_string(),
            entity_id: input.entity_id,
            library_id: lib.id,
            external_ids: external_ids.clone(),
            locked_fields: locked_fields.clone(),
            last_scraped_at: existing.and_then(|s| s.last_scraped_at),
            updated_at: Timestamp::now(),
        };
        self.scrape_store.upsert_state(&state).await?;
        Ok(EntityScrapeStateDto {
            entity_kind: input.entity_kind,
            entity_id: input.entity_id,
            external_ids,
            locked_fields,
            last_scraped_at: state.last_scraped_at.map(|t| t.to_string()),
        })
    }

    pub(super) async fn upsert_job(&self, job: ScrapeJobDto) {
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

    pub(super) async fn resolve_system_admin(&self) -> DomainResult<User> {
        let users = self.users_repo.list_all().await?;
        users
            .into_iter()
            .find(|u| u.is_active && u.role.is_admin())
            .ok_or_else(|| DomainError::NotFound("no active admin user for auto-scrape".into()))
    }
}

fn has_unencrypted_secrets(s: &ScraperSettings) -> bool {
    let check = |opt: &Option<String>| {
        opt.as_deref()
            .map(str::trim)
            .is_some_and(|v| !v.is_empty() && !v.starts_with("enc:v1:"))
    };
    check(&s.credentials.tmdb_api_key)
        || check(&s.credentials.bangumi_access_token)
        || check(&s.credentials.http_proxy)
        || s.credentials
            .extra
            .values()
            .any(|v| !v.trim().is_empty() && !v.starts_with("enc:v1:"))
        || s.provider_configs.values().any(|c| check(&c.http_proxy))
}

fn decrypt_settings_secrets(sec: &SecurityManager, s: &mut ScraperSettings) {
    s.credentials.tmdb_api_key = sec.decrypt_optional_secret(s.credentials.tmdb_api_key.as_deref());
    s.credentials.bangumi_access_token =
        sec.decrypt_optional_secret(s.credentials.bangumi_access_token.as_deref());
    s.credentials.http_proxy = sec.decrypt_optional_secret(s.credentials.http_proxy.as_deref());
    for val in s.credentials.extra.values_mut() {
        if let Some(plain) = sec.decrypt_optional_secret(Some(val.as_str())) {
            *val = plain;
        }
    }
    for cfg in s.provider_configs.values_mut() {
        cfg.http_proxy = sec.decrypt_optional_secret(cfg.http_proxy.as_deref());
    }
}

fn persist_encrypted_settings(
    sec: &SecurityManager,
    path: &Path,
    plain: &ScraperSettings,
) -> DomainResult<()> {
    let mut disk = plain.clone();
    disk.credentials.tmdb_api_key =
        sec.encrypt_optional_secret(disk.credentials.tmdb_api_key.as_deref())?;
    disk.credentials.bangumi_access_token =
        sec.encrypt_optional_secret(disk.credentials.bangumi_access_token.as_deref())?;
    disk.credentials.http_proxy =
        sec.encrypt_optional_secret(disk.credentials.http_proxy.as_deref())?;
    for val in disk.credentials.extra.values_mut() {
        if let Some(enc) = sec.encrypt_optional_secret(Some(val.as_str()))? {
            *val = enc;
        }
    }
    for cfg in disk.provider_configs.values_mut() {
        cfg.http_proxy = sec.encrypt_optional_secret(cfg.http_proxy.as_deref())?;
    }
    let bytes = serde_json::to_vec_pretty(&disk)
        .map_err(|e| DomainError::Storage(format!("serialize scraper settings failed: {e}")))?;
    write_file_atomic_mode(path, &bytes, true).map_err(DomainError::Storage)
}

pub(super) fn review_dto_to_record(dto: &ScrapeReviewItemDto) -> DomainResult<ScrapeReviewRecord> {
    let payload = ScrapeReviewPayload {
        query: dto.query.clone(),
        proposed: dto.proposed.clone(),
        field_sources: dto.field_sources.clone(),
        artwork_candidates: dto.artwork_candidates.clone(),
        confidence: dto.confidence.clone(),
    };
    let payload_json = serde_json::to_string(&payload)
        .map_err(|e| DomainError::Storage(format!("serialize review payload failed: {e}")))?;
    let tier_str = match dto.confidence.tier {
        ConfidenceTier::High => "high",
        ConfidenceTier::Medium => "medium",
        ConfidenceTier::Low => "low",
    };
    Ok(ScrapeReviewRecord {
        id: dto.id,
        media_kind: dto.media_kind,
        entity_kind: dto.entity_kind.as_str().to_string(),
        entity_id: dto.entity_id,
        library_id: LibraryId(dto.library_id),
        library_name: dto.library_name.clone(),
        current_title: dto.current_title.clone(),
        current_subtitle: dto.current_subtitle.clone(),
        payload_json,
        confidence_score: i32::from(dto.confidence.score),
        confidence_tier: tier_str.to_string(),
        write_sidecar_default: dto.write_sidecar_default,
        created_at: dto.created_at.parse().unwrap_or_else(|_| Timestamp::now()),
    })
}

pub(super) fn review_record_to_dto(rec: ScrapeReviewRecord) -> DomainResult<ScrapeReviewItemDto> {
    let entity_kind = ScrapeEntityKind::parse(&rec.entity_kind).ok_or_else(|| {
        DomainError::Persistence(format!("unknown scrape entity_kind '{}'", rec.entity_kind))
    })?;
    let payload: ScrapeReviewPayload = serde_json::from_str(&rec.payload_json).map_err(|e| {
        warn!(review_id = %rec.id, error = %e, "corrupted review queue payload JSON");
        DomainError::Persistence(format!("corrupted review payload: {e}"))
    })?;
    Ok(ScrapeReviewItemDto {
        id: rec.id,
        media_kind: rec.media_kind,
        entity_kind,
        entity_id: rec.entity_id,
        library_id: rec.library_id.0,
        library_name: rec.library_name,
        current_title: rec.current_title,
        current_subtitle: rec.current_subtitle,
        query: payload.query,
        proposed: payload.proposed,
        field_sources: payload.field_sources,
        artwork_candidates: payload.artwork_candidates,
        confidence: payload.confidence,
        write_sidecar_default: rec.write_sidecar_default,
        created_at: rec.created_at.to_string(),
    })
}

pub(super) fn now_iso() -> String {
    Timestamp::now().to_string()
}

pub(super) fn should_auto_apply(confidence: &ScrapeConfidence, threshold: u8) -> bool {
    confidence.score >= threshold && confidence.tier != ConfidenceTier::Low
}
