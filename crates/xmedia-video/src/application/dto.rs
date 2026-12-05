use std::path::PathBuf;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use xmedia_core::application::dto::FfmpegStatusDto;
use xmedia_core::domain::library::LibraryId;
use xmedia_core::domain::media::ProbedAudioStream;

use crate::domain::id::{ShowId, VideoId, VideoShelfId};
use crate::domain::video::{VideoContainer, VideoItem, VideoShow};
use crate::domain::watch::WatchProgress;

pub fn season_uuid(show_id: ShowId, season_number: u32) -> Uuid {
    let hex = xmedia_core::infra::stream::sha256_hex(
        format!("xmedia:jf:season:{}:{}", show_id.0, season_number).as_bytes(),
    );
    Uuid::parse_str(&hex[..32]).unwrap_or_else(|_| Uuid::nil())
}

pub enum ResolvedCatalogEntity {
    Video(Box<VideoItem>),
    Show(VideoShow),
    Season { show: VideoShow, season_number: u32 },
}

#[derive(Debug, Clone)]
pub struct VideoUploadPathItem {
    pub filename: String,
    pub temp_path: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
pub struct VideoUploadResultDto {
    pub uploaded_videos: Vec<VideoSummaryDto>,
    pub attached_subtitles_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct VideoSystemStatusDto {
    pub ffmpeg: FfmpegStatusDto,
    pub scanning: bool,
    pub video_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubtitleTrackDto {
    /// e.g. `emb-2` for embedded stream 2, or `ext-<id>` for sidecar subtitle
    pub id: String,
    pub source_kind: String,
    pub codec_or_format: String,
    pub language: Option<String>,
    pub label: String,
    pub is_default: bool,
}

impl SubtitleTrackDto {
    pub fn collect_from_video(video: &VideoItem) -> Vec<Self> {
        let mut out = Vec::new();
        for sc in video.source.sidecar_subtitles() {
            out.push(Self {
                id: format!("ext-{}", sc.id),
                source_kind: "external".into(),
                codec_or_format: sc.format.clone(),
                language: sc.language.clone(),
                label: sc.label.clone(),
                is_default: out.is_empty(),
            });
        }
        for sub in &video.subtitle_streams {
            if sub.is_text_based {
                let label = sub
                    .title
                    .clone()
                    .or_else(|| sub.language.clone())
                    .unwrap_or_else(|| format!("Track #{}", sub.stream_index));
                out.push(Self {
                    id: format!("emb-{}", sub.stream_index),
                    source_kind: "embedded".into(),
                    codec_or_format: sub.codec.clone(),
                    language: sub.language.clone(),
                    label,
                    is_default: out.is_empty() && sub.is_default,
                });
            }
        }
        out
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineTrackedVideoDto {
    pub source_id: Uuid,
    pub video_id: String,
    pub detail_url: String,
    pub play_url: String,
    pub group_name: Option<String>,
    pub episode_name: Option<String>,
    pub cached: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineTrackedShowDto {
    pub source_id: Uuid,
    pub item_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoSummaryDto {
    pub id: VideoId,
    pub library_id: LibraryId,
    pub show_id: Option<ShowId>,
    pub show_title: Option<String>,
    pub season_number: Option<u32>,
    pub episode_number: Option<u32>,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_title: Option<String>,
    pub summary: String,
    pub year: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub studio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub premiered: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_rating: Option<String>,
    pub genres: Vec<String>,
    pub tags: Vec<String>,
    pub container: VideoContainer,
    pub mime_type: String,
    pub can_direct_play: bool,
    pub file_size: u64,
    pub duration_secs: u32,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub resolution: Option<String>,
    pub video_codec: Option<String>,
    pub poster_key: Option<String>,
    pub is_favorite: bool,
    pub progress: Option<WatchProgress>,
    pub created_at: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub online_tracking: Option<OnlineTrackedVideoDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoDetailDto {
    pub video: VideoSummaryDto,
    pub bit_rate_kbps: Option<u32>,
    pub path: String,
    pub audio_streams: Vec<ProbedAudioStream>,
    pub subtitles: Vec<SubtitleTrackDto>,
    pub prev_episode_id: Option<VideoId>,
    pub next_episode_id: Option<VideoId>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShowSummaryDto {
    pub id: ShowId,
    pub library_id: LibraryId,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_title: Option<String>,
    pub summary: String,
    pub year: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub studio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub premiered: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_rating: Option<String>,
    pub genres: Vec<String>,
    pub tags: Vec<String>,
    pub poster_key: Option<String>,
    pub season_count: u32,
    pub episode_count: u32,
    pub watched_episode_count: u32,
    pub is_favorite: bool,
    pub created_at: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub online_tracking: Option<OnlineTrackedShowDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoolVideoSummaryDto {
    #[serde(flatten)]
    pub video: VideoSummaryDto,
    pub bound: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoolShowSummaryDto {
    #[serde(flatten)]
    pub show: ShowSummaryDto,
    pub bound: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoPoolDto {
    pub movies: Vec<PoolVideoSummaryDto>,
    pub shows: Vec<PoolShowSummaryDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeasonGroupDto {
    pub season_number: u32,
    pub episodes: Vec<VideoSummaryDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShowDetailDto {
    pub show: ShowSummaryDto,
    pub seasons: Vec<SeasonGroupDto>,
    pub continue_episode: Option<VideoSummaryDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoHomeOverviewDto {
    pub continue_watching: Vec<VideoSummaryDto>,
    pub recent_videos: Vec<VideoSummaryDto>,
    pub recent_shows: Vec<ShowSummaryDto>,
    pub total_videos: u64,
    pub movies_count: u64,
    pub total_shows: u64,
    pub watching_count: u64,
    pub favorites_count: u64,
    pub shelves_count: u64,
    pub genres_count: u64,
    pub tags_count: u64,
    pub libraries_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoFavoritesDto {
    pub videos: Vec<VideoSummaryDto>,
    pub shows: Vec<ShowSummaryDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoShelfDto {
    pub id: VideoShelfId,
    pub name: String,
    pub description: String,
    pub video_count: usize,
    pub poster_key: Option<String>,
    pub updated_at: Timestamp,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoShelfDetailDto {
    pub shelf: VideoShelfDto,
    pub videos: Vec<VideoSummaryDto>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SaveWatchProgressInput {
    pub position_secs: f64,
    pub duration_secs: Option<u32>,
    pub completed: Option<bool>,
    pub selected_audio_stream: Option<u32>,
    pub selected_subtitle: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoTaxonomyItemDto {
    pub name: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoTaxonomyDto {
    pub genres: Vec<VideoTaxonomyItemDto>,
    pub tags: Vec<VideoTaxonomyItemDto>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpsertVideoShelfInput {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub video_ids: Vec<VideoId>,
}
