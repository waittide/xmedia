mod v2;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use xmedia_source::http::HttpClientConfig;
use xmedia_source::model::{SourceCallError, SourceCallOutput, SourceRuntimeState};

use crate::application::ports::MusicSourceEnginePort;
use crate::domain::online::{
    LyricsLookupQuery, MusicSourceSpec, MusicTrackContext, OnlineMusicExploreResult,
    OnlineMusicLyricsResult, OnlineMusicStreamResult, OnlineMusicTrackItem, infer_audio_format,
    is_http_url, normalize_artist, parse_duration_secs,
};

#[derive(Debug, Clone)]
pub struct MusicSourceEngine {
    http_config: HttpClientConfig,
    js_timeout: Duration,
}

impl Default for MusicSourceEngine {
    fn default() -> Self {
        Self {
            http_config: HttpClientConfig::default(),
            js_timeout: Duration::from_secs(45),
        }
    }
}

impl MusicSourceEngine {
    pub fn new(http_config: HttpClientConfig, js_timeout: Duration) -> Self {
        Self {
            http_config,
            js_timeout,
        }
    }

    pub fn http_config(&self) -> &HttpClientConfig {
        &self.http_config
    }
}

impl MusicSourceEnginePort for MusicSourceEngine {
    fn search_sync_with_control(
        &self,
        source: &MusicSourceSpec,
        initial_state: SourceRuntimeState,
        keyword: &str,
        page: u32,
        limit: u32,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Vec<OnlineMusicTrackItem>>, SourceCallError> {
        self.search_v2_sync(
            &source.manifest,
            &source.js_code,
            initial_state,
            keyword,
            page,
            limit,
            None,
            op_timeout,
            cancel_flag,
        )
    }

    fn search_with_filters_sync_with_control(
        &self,
        source: &MusicSourceSpec,
        initial_state: SourceRuntimeState,
        keyword: &str,
        page: u32,
        limit: u32,
        filters: Option<&serde_json::Value>,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Vec<OnlineMusicTrackItem>>, SourceCallError> {
        self.search_v2_sync(
            &source.manifest,
            &source.js_code,
            initial_state,
            keyword,
            page,
            limit,
            filters,
            op_timeout,
            cancel_flag,
        )
    }

    fn fetch_home_sync_with_control(
        &self,
        source: &MusicSourceSpec,
        initial_state: SourceRuntimeState,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<
        SourceCallOutput<Vec<xmedia_source::plugin_v2::PluginHomeSectionDto<OnlineMusicTrackItem>>>,
        SourceCallError,
    > {
        self.fetch_home_v2_sync(
            &source.manifest,
            &source.js_code,
            initial_state,
            op_timeout,
            cancel_flag,
        )
    }

    fn explore_sync_with_control(
        &self,
        source: &MusicSourceSpec,
        initial_state: SourceRuntimeState,
        explore_url_override: Option<&str>,
        page: u32,
        limit: u32,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<OnlineMusicExploreResult>, SourceCallError> {
        self.explore_v2_sync(
            &source.manifest,
            &source.js_code,
            initial_state,
            explore_url_override,
            page,
            limit,
            op_timeout,
            cancel_flag,
        )
    }

    fn fetch_track_detail_sync_with_control(
        &self,
        source: &MusicSourceSpec,
        initial_state: SourceRuntimeState,
        ctx: &MusicTrackContext,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<OnlineMusicTrackItem>, SourceCallError> {
        self.fetch_track_detail_v2_sync(
            &source.manifest,
            &source.js_code,
            initial_state,
            ctx,
            op_timeout,
            cancel_flag,
        )
    }

    fn resolve_stream_sync_with_control(
        &self,
        source: &MusicSourceSpec,
        initial_state: SourceRuntimeState,
        ctx: &MusicTrackContext,
        quality: Option<&str>,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<OnlineMusicStreamResult>, SourceCallError> {
        self.resolve_stream_v2_sync(
            source,
            &source.manifest,
            &source.js_code,
            initial_state,
            ctx,
            quality,
            op_timeout,
            cancel_flag,
        )
    }

    fn resolve_cover_sync_with_control(
        &self,
        source: &MusicSourceSpec,
        initial_state: SourceRuntimeState,
        ctx: &MusicTrackContext,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Option<String>>, SourceCallError> {
        self.resolve_cover_v2_sync(
            &source.manifest,
            &source.js_code,
            initial_state,
            ctx,
            op_timeout,
            cancel_flag,
        )
    }

    fn resolve_lyrics_sync_with_control(
        &self,
        source: &MusicSourceSpec,
        initial_state: SourceRuntimeState,
        ctx: &MusicTrackContext,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Option<OnlineMusicLyricsResult>>, SourceCallError> {
        self.resolve_lyrics_v2_sync(
            &source.manifest,
            &source.js_code,
            initial_state,
            ctx,
            op_timeout,
            cancel_flag,
        )
    }

    fn match_lyrics_sync_with_control(
        &self,
        source: &MusicSourceSpec,
        initial_state: SourceRuntimeState,
        query: &LyricsLookupQuery,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Option<OnlineMusicLyricsResult>>, SourceCallError> {
        self.match_lyrics_v2_sync(
            &source.manifest,
            &source.js_code,
            initial_state,
            query,
            op_timeout,
            cancel_flag,
        )
    }

    fn http_config(&self) -> HttpClientConfig {
        self.http_config.clone()
    }
}
