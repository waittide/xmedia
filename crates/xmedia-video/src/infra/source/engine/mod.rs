mod v2;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use xmedia_source::http::HttpClientConfig;
use xmedia_source::model::{SourceCallError, SourceCallOutput, SourceRuntimeState};

use crate::application::ports::VideoSourceEnginePort;
use crate::domain::online::{
    OnlineVideoCategory, OnlineVideoDetail, OnlineVideoPlayResult, OnlineVideoSummary,
    VideoBrowseOutput, VideoSourceSpec,
};

#[derive(Debug, Clone)]
pub struct VideoSourceEngine {
    http_config: HttpClientConfig,
    js_timeout: Duration,
}

impl Default for VideoSourceEngine {
    fn default() -> Self {
        Self {
            http_config: HttpClientConfig::default(),
            js_timeout: Duration::from_secs(45),
        }
    }
}

impl VideoSourceEngine {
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

impl VideoSourceEnginePort for VideoSourceEngine {
    fn fetch_categories_sync_with_control(
        &self,
        source: &VideoSourceSpec,
        state: SourceRuntimeState,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Vec<OnlineVideoCategory>>, SourceCallError> {
        self.fetch_categories_v2_sync(
            &source.manifest,
            &source.js_code,
            state,
            op_timeout,
            cancel_flag,
        )
    }

    fn search_sync_with_control(
        &self,
        source: &VideoSourceSpec,
        state: SourceRuntimeState,
        keyword: &str,
        page: u32,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Vec<OnlineVideoSummary>>, SourceCallError> {
        self.search_v2_sync(
            &source.manifest,
            &source.js_code,
            state,
            keyword,
            page,
            None,
            op_timeout,
            cancel_flag,
        )
    }

    fn search_with_filters_sync_with_control(
        &self,
        source: &VideoSourceSpec,
        state: SourceRuntimeState,
        keyword: &str,
        page: u32,
        filters: Option<&serde_json::Value>,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<Vec<OnlineVideoSummary>>, SourceCallError> {
        self.search_v2_sync(
            &source.manifest,
            &source.js_code,
            state,
            keyword,
            page,
            filters,
            op_timeout,
            cancel_flag,
        )
    }

    fn fetch_home_sync_with_control(
        &self,
        source: &VideoSourceSpec,
        state: SourceRuntimeState,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<
        SourceCallOutput<Vec<xmedia_source::plugin_v2::PluginHomeSectionDto<OnlineVideoSummary>>>,
        SourceCallError,
    > {
        self.fetch_home_v2_sync(
            &source.manifest,
            &source.js_code,
            state,
            op_timeout,
            cancel_flag,
        )
    }

    fn browse_sync_with_control(
        &self,
        source: &VideoSourceSpec,
        state: SourceRuntimeState,
        category_id: Option<&str>,
        page: u32,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<VideoBrowseOutput>, SourceCallError> {
        self.browse_v2_sync(
            &source.manifest,
            &source.js_code,
            state,
            category_id,
            page,
            op_timeout,
            cancel_flag,
        )
    }

    fn fetch_detail_sync_with_control(
        &self,
        source: &VideoSourceSpec,
        state: SourceRuntimeState,
        video_id: Option<&str>,
        detail_url: Option<&str>,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<OnlineVideoDetail>, SourceCallError> {
        self.fetch_detail_v2_sync(
            &source.manifest,
            &source.js_code,
            state,
            video_id,
            detail_url,
            op_timeout,
            cancel_flag,
        )
    }

    fn resolve_play_sync_with_control(
        &self,
        source: &VideoSourceSpec,
        state: SourceRuntimeState,
        play_url: &str,
        group_name: Option<&str>,
        quality: Option<&str>,
        op_timeout: Duration,
        cancel_flag: Arc<AtomicBool>,
    ) -> Result<SourceCallOutput<OnlineVideoPlayResult>, SourceCallError> {
        self.resolve_play_v2_sync(
            source,
            &source.manifest,
            &source.js_code,
            state,
            play_url,
            group_name,
            quality,
            op_timeout,
            cancel_flag,
        )
    }

    fn http_config(&self) -> HttpClientConfig {
        self.http_config.clone()
    }
}
