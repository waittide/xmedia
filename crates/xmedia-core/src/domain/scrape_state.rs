use std::collections::BTreeMap;

use async_trait::async_trait;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::error::DomainResult;
use crate::domain::library::{LibraryId, MediaKind};

/// Canonical composite key (`"{entity_kind}:{entity_id}"`) for persistent scrape state lookup.
pub fn media_scrape_entity_key(entity_kind: &str, entity_id: Uuid) -> String {
    format!("{}:{entity_id}", entity_kind.trim())
}

/// Persistent DB record for a medium/low-confidence scrape match awaiting manual confirmation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScrapeReviewRecord {
    pub id: Uuid,
    pub media_kind: MediaKind,
    pub entity_kind: String,
    pub entity_id: Uuid,
    pub library_id: LibraryId,
    pub library_name: String,
    pub current_title: String,
    pub current_subtitle: Option<String>,
    /// JSON payload storing `{ query, proposed, field_sources, artwork_candidates, confidence }`.
    pub payload_json: String,
    pub confidence_score: i32,
    pub confidence_tier: String,
    pub write_sidecar_default: bool,
    pub created_at: Timestamp,
}

/// First-class persistent external provider IDs and user-locked fields for any catalog entity.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaScrapeState {
    pub entity_key: String,
    pub media_kind: MediaKind,
    pub entity_kind: String,
    pub entity_id: Uuid,
    pub library_id: LibraryId,
    /// Persistent external IDs (`tmdb`, `imdb`, `bangumi`, `douban`, `musicbrainz`, `isbn`, `anilist`, ...).
    #[serde(default)]
    pub external_ids: BTreeMap<String, String>,
    /// Field names locked by the user that automatic/manual scraping must never overwrite.
    #[serde(default)]
    pub locked_fields: Vec<String>,
    pub last_scraped_at: Option<Timestamp>,
    pub updated_at: Timestamp,
}

/// Persistent DB record for a user-installed or overridden QuickJS scraper plugin.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScraperPluginRecord {
    pub id: String,
    pub script: String,
    pub version: String,
    pub source_repo: Option<String>,
    pub sha256: String,
    pub updated_at: Timestamp,
}

/// Cross-DB repository port for persistent review queue items, per-entity scrape state, and scraper plugins.
#[async_trait]
pub trait ScrapeStoreRepository: Send + Sync {
    async fn list_reviews(&self, limit: usize) -> DomainResult<Vec<ScrapeReviewRecord>>;
    async fn count_reviews(&self) -> DomainResult<usize>;
    async fn find_review(&self, id: Uuid) -> DomainResult<Option<ScrapeReviewRecord>>;
    /// Atomically removes and returns a review item (prevents TOCTOU double-approval races).
    async fn take_review(&self, id: Uuid) -> DomainResult<Option<ScrapeReviewRecord>>;
    async fn upsert_review(&self, item: &ScrapeReviewRecord) -> DomainResult<()>;
    async fn delete_review(&self, id: Uuid) -> DomainResult<bool>;
    async fn delete_reviews_by_entity(
        &self,
        entity_kind: &str,
        entity_id: Uuid,
    ) -> DomainResult<usize>;
    async fn delete_reviews_by_library(&self, library_id: LibraryId) -> DomainResult<usize>;

    async fn get_state(
        &self,
        entity_kind: &str,
        entity_id: Uuid,
    ) -> DomainResult<Option<MediaScrapeState>>;
    async fn upsert_state(&self, state: &MediaScrapeState) -> DomainResult<()>;
    async fn delete_state(&self, entity_kind: &str, entity_id: Uuid) -> DomainResult<()>;
    async fn delete_states_by_library(&self, library_id: LibraryId) -> DomainResult<usize>;

    async fn list_scraper_plugins(&self) -> DomainResult<Vec<ScraperPluginRecord>>;
    async fn get_scraper_plugin(&self, id: &str) -> DomainResult<Option<ScraperPluginRecord>>;
    /// Insert when absent, or replace only the persisted revision selected for editing.
    async fn save_scraper_plugin(
        &self,
        record: &ScraperPluginRecord,
        previous_sha256: Option<&str>,
    ) -> DomainResult<()>;
    async fn delete_scraper_plugin(&self, id: &str) -> DomainResult<bool>;
}
