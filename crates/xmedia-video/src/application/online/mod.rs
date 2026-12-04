mod browse;
mod cache;
mod debug;
mod dto;
mod hls_stage;
mod interactions;
mod playback;
mod proxy;
mod tracked;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use uuid::Uuid;
use xmedia_core::application::bindings::MediaBindingService;
use xmedia_core::application::ports::RealtimeEventPort;
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::repository::LibraryRepository;
use xmedia_core::domain::user::User;
pub(super) use xmedia_source::concurrency::{
    AsyncLockMap, CancelOnDrop, CancelTasksOnDrop, weak_lock,
};
use xmedia_source::crud::{SourceCrudService, SourceRecord};
use xmedia_source::model::ConcurrentRateSpec;
use xmedia_source::rate_limit::{RateLimiterMap, acquire_source_rate_slot};

use crate::application::ingest::VideoIngestService;
use crate::application::ports::{
    VideoMediaEnginePort, VideoSourceEnginePort, VideoStoragePort, VideoStreamTransportPort,
};
use crate::application::projector::VideoProjector;
use crate::application::shows::VideoShowService;
use crate::domain::id::VideoId;
use crate::domain::online::{SourceRuntimeState, VideoSourceSpec};
use crate::domain::repository::VideoCatalogRepository;

pub use dto::*;
pub use interactions::*;

const SEARCH_MAX_CONCURRENCY: usize = 16;
const SEARCH_PER_SOURCE_TIMEOUT: Duration = Duration::from_secs(20);
const DETAIL_OP_TIMEOUT: Duration = Duration::from_secs(25);
const SOURCE_TEST_TOTAL_TIMEOUT: Duration = Duration::from_secs(90);

#[derive(Clone)]
pub(in crate::application) struct VideoTrackingDeps {
    pub(super) libraries: Arc<dyn LibraryRepository>,
    pub(super) catalog_repo: Arc<dyn VideoCatalogRepository>,
    pub(super) bindings: Arc<MediaBindingService>,
    pub(super) shows: Arc<VideoShowService>,
    pub(super) ingest: Arc<VideoIngestService>,
    pub(super) projector: VideoProjector,
    pub(super) storage: Arc<dyn VideoStoragePort>,
    pub(super) media_engine: Arc<dyn VideoMediaEnginePort>,
    pub(super) events: Arc<dyn RealtimeEventPort>,
}

pub struct VideoOnlineService {
    source_crud: Arc<SourceCrudService<VideoSourceSpec>>,
    engine: Arc<dyn VideoSourceEnginePort>,
    transport: Arc<dyn VideoStreamTransportPort>,
    track_locks: AsyncLockMap<(Uuid, String)>,
    video_cache_locks: AsyncLockMap<VideoId>,
    rate_limiters: RateLimiterMap,
    tracking: Option<VideoTrackingDeps>,
    op_timeout: Duration,
    detail_timeout: Duration,
}

impl VideoOnlineService {
    pub fn new(
        source_crud: Arc<SourceCrudService<VideoSourceSpec>>,
        engine: Arc<dyn VideoSourceEnginePort>,
        transport: Arc<dyn VideoStreamTransportPort>,
    ) -> Self {
        Self {
            source_crud,
            engine,
            transport,
            track_locks: Arc::new(Mutex::new(HashMap::new())),
            video_cache_locks: Arc::new(Mutex::new(HashMap::new())),
            rate_limiters: Arc::new(Mutex::new(HashMap::new())),
            tracking: None,
            op_timeout: SEARCH_PER_SOURCE_TIMEOUT,
            detail_timeout: DETAIL_OP_TIMEOUT,
        }
    }

    pub fn source_crud(&self) -> &Arc<SourceCrudService<VideoSourceSpec>> {
        &self.source_crud
    }

    pub fn http_config(&self) -> xmedia_source::http::HttpClientConfig {
        self.engine.http_config()
    }

    pub(in crate::application) fn with_tracking(mut self, deps: VideoTrackingDeps) -> Self {
        self.tracking = Some(deps);
        self
    }

    #[cfg(test)]
    pub(crate) fn with_timeouts(mut self, op_timeout: Duration, detail_timeout: Duration) -> Self {
        self.op_timeout = op_timeout;
        self.detail_timeout = detail_timeout;
        self
    }

    pub(super) async fn load_source(&self, id: Uuid) -> DomainResult<SourceRecord> {
        self.source_crud.load_source(id).await
    }

    pub(super) async fn load_source_for_actor(
        &self,
        actor: &User,
        id: Uuid,
    ) -> DomainResult<SourceRecord> {
        self.source_crud.load_source_for_actor(actor, id).await
    }

    pub(super) async fn resolve_source_media_request_for_actor(
        &self,
        actor: &User,
        source_id: Uuid,
        target_url: &str,
        kind: &str,
        include_cookies: bool,
    ) -> DomainResult<(String, HashMap<String, String>)> {
        let rec = self.load_source_for_actor(actor, source_id).await?;
        let spec = <VideoSourceSpec as xmedia_source::crud::SourceSpecAdapter>::parse_single(
            &rec.raw_source,
        )
        .map_err(DomainError::Validation)?;
        if !spec.manifest.has_media_modifier {
            let cookies = include_cookies.then_some(&rec.runtime_state.cookies);
            return Ok((
                target_url.to_string(),
                spec.build_media_headers(target_url, cookies),
            ));
        }
        let cfg = self.http_config();
        let (mod_url, mut mod_headers, _) = self
            .source_crud
            .resolve_source_media_request(&rec, target_url, kind, &cfg)
            .await?;
        if !include_cookies {
            mod_headers.retain(|k, _| !k.eq_ignore_ascii_case("cookie"));
        }
        Ok((mod_url, mod_headers))
    }

    pub(super) async fn resolve_internal_media_request(
        &self,
        source_id: Option<Uuid>,
        target_url: &str,
        kind: &str,
    ) -> (String, HashMap<String, String>) {
        let Some(sid) = source_id else {
            return (target_url.to_string(), HashMap::new());
        };
        let Ok(rec) = self.load_source(sid).await else {
            return (target_url.to_string(), HashMap::new());
        };
        let cfg = self.http_config();
        if let Ok((mod_url, mod_headers, _)) = self
            .source_crud
            .resolve_source_media_request(&rec, target_url, kind, &cfg)
            .await
        {
            return (mod_url, mod_headers);
        }
        let Ok(spec) = <VideoSourceSpec as xmedia_source::crud::SourceSpecAdapter>::parse_single(
            &rec.raw_source,
        ) else {
            return (target_url.to_string(), HashMap::new());
        };
        (
            target_url.to_string(),
            spec.build_media_headers(target_url, Some(&rec.runtime_state.cookies)),
        )
    }

    pub(super) async fn persist_runtime_state_with_base(
        &self,
        id: Uuid,
        base_state: &SourceRuntimeState,
        new_state: SourceRuntimeState,
    ) -> DomainResult<()> {
        self.source_crud
            .persist_runtime_state_with_base(id, base_state, new_state)
            .await
    }

    pub async fn import_sources(
        &self,
        actor: &User,
        raw_source: &str,
    ) -> DomainResult<ImportVideoSourcesReportDto> {
        self.source_crud.import_sources(actor, raw_source).await
    }

    pub(super) async fn acquire_rate_slot(
        &self,
        source_id: Uuid,
        spec: Option<ConcurrentRateSpec>,
        timeout: Duration,
    ) -> Result<(), String> {
        acquire_source_rate_slot(&self.rate_limiters, source_id, spec, timeout).await
    }
}
