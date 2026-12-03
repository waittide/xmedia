use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::application::dto::{ShowDetailDto, VideoSummaryDto};
pub use crate::application::ports::{HlsProxyOutcome, ProxyStreamOutcome, ProxyStreamPayload};
use crate::domain::id::VideoId;
pub use crate::domain::online::VideoSourceTestMode;
use crate::domain::online::{
    ExecutionDiagnostics, OnlineVideoCategory, OnlineVideoDetail, OnlineVideoPlayResult,
    OnlineVideoQualityOption, OnlineVideoSubtitle, OnlineVideoSummary,
};

pub type VideoSourceSummaryDto = xmedia_source::crud::SourceSummaryDto;
pub type ImportVideoSourcesReportDto =
    xmedia_source::crud::ImportSourcesReportDto<VideoSourceSummaryDto>;
pub type UpdateVideoSourceInput = xmedia_source::crud::UpdateSourceInput;
pub type BatchVideoSourceAction = xmedia_source::crud::BatchSourceAction;
pub type BatchVideoSourcesInput = xmedia_source::crud::BatchSourcesInput;
pub type BatchVideoSourcesReportDto = xmedia_source::crud::BatchSourcesReportDto;
pub type VideoSourceTestStepDto = xmedia_source::crud::SourceTestStepDto;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct VideoSourceTestInput {
    pub keyword: Option<String>,
    pub mode: VideoSourceTestMode,
    pub category_id: Option<String>,
    pub video_id: Option<String>,
    pub detail_url: Option<String>,
    pub play_url: Option<String>,
    pub group_name: Option<String>,
    pub target_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VideoSourceTestPayload {
    pub categories: Vec<OnlineVideoCategory>,
    pub search_items: Vec<OnlineVideoSummary>,
    pub video_detail: Option<OnlineVideoDetail>,
    pub play_result: Option<OnlineVideoPlayResult>,
}

pub type VideoSourceTestReportDto =
    xmedia_source::crud::SourceTestReportDto<VideoSourceTestMode, VideoSourceTestPayload>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineVideoCategoriesResponseDto {
    pub source_id: Uuid,
    pub source_name: String,
    pub categories: Vec<OnlineVideoCategory>,
    #[serde(default)]
    pub has_explore: bool,
    pub diagnostics: ExecutionDiagnostics,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineVideoSearchItemDto {
    pub source_id: Uuid,
    pub source_name: String,
    #[serde(flatten)]
    pub video: OnlineVideoSummary,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineVideoSearchErrorDto {
    pub source_id: Uuid,
    pub source_name: String,
    pub error: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineVideoSearchResponseDto {
    pub keyword: String,
    pub page: u32,
    pub results: Vec<OnlineVideoSearchItemDto>,
    pub errors: Vec<OnlineVideoSearchErrorDto>,
    pub toasts: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineVideoBrowseResponseDto {
    pub source_id: Uuid,
    pub source_name: String,
    pub category_id: Option<String>,
    pub results: Vec<OnlineVideoSummary>,
    pub total: Option<u64>,
    pub page: u32,
    pub page_count: Option<u32>,
    pub diagnostics: ExecutionDiagnostics,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineVideoHomeResponseDto {
    pub source_id: Uuid,
    pub source_name: String,
    pub has_home: bool,
    pub sections: Vec<xmedia_source::plugin_v2::PluginHomeSectionDto<OnlineVideoSummary>>,
    pub diagnostics: ExecutionDiagnostics,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineVideoDetailResponseDto {
    pub source_id: Uuid,
    pub source_name: String,
    #[serde(flatten)]
    pub detail: OnlineVideoDetail,
    pub diagnostics: ExecutionDiagnostics,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineVideoPlayResponseDto {
    pub source_id: Uuid,
    pub source_name: String,
    #[serde(flatten)]
    pub play: OnlineVideoPlayResult,
    pub diagnostics: ExecutionDiagnostics,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TrackOnlineVideoInput {
    pub source_id: Uuid,
    #[serde(default)]
    pub video_id: Option<String>,
    #[serde(default)]
    pub detail_url: Option<String>,
    #[serde(default)]
    pub group_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackOnlineVideoResultDto {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub video: Option<VideoSummaryDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show: Option<ShowDetailDto>,
    pub added_episodes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackedVideoPlayResponseDto {
    pub video_id: VideoId,
    pub cached: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proxy_stream_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub qualities: Vec<OnlineVideoQualityOption>,
    #[serde(default)]
    pub subtitles: Vec<OnlineVideoSubtitle>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CacheTrackedShowInput {
    #[serde(default)]
    pub video_ids: Option<Vec<VideoId>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoCacheReportDto {
    pub cached_count: usize,
    pub skipped_count: usize,
    pub failed_count: usize,
    #[serde(default)]
    pub errors: Vec<String>,
}
