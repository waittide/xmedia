pub mod commands;
pub mod ffi;
pub mod manager;
pub mod surface;

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

pub const MPV_VIDEO_EVENT: &str = "mpv://video-state";
pub const MPV_AUDIO_EVENT: &str = "mpv://audio-state";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MpvCapabilitiesDto {
    pub available: bool,
    pub video_available: bool,
    pub audio_available: bool,
    pub version: Option<String>,
    pub backend: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MpvTrackDto {
    pub id: i64,
    #[serde(rename = "type")]
    pub track_type: String,
    pub title: Option<String>,
    pub lang: Option<String>,
    pub codec: Option<String>,
    pub external: bool,
    pub external_filename: Option<String>,
    pub selected: bool,
    pub default_track: bool,
    pub ff_index: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MpvVideoStateEvent {
    pub seq: u64,
    pub event: String,
    pub time_pos: f64,
    pub duration: f64,
    pub paused: bool,
    pub buffering: bool,
    pub eof: bool,
    pub aid: Option<i64>,
    pub sid: Option<i64>,
    pub tracks: Vec<MpvTrackDto>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MpvAudioStateEvent {
    pub seq: u64,
    pub event: String,
    pub time_pos: f64,
    pub duration: f64,
    pub cache_end: f64,
    pub paused: bool,
    pub buffering: bool,
    pub ended: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MpvSubtitleInput {
    pub id: String,
    pub url: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub lang: Option<String>,
    #[serde(default)]
    pub select: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MpvLoadVideoRequest {
    pub url: String,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    #[serde(default)]
    pub start_secs: f64,
    #[serde(default = "default_true")]
    pub auto_play: bool,
    #[serde(default = "default_speed")]
    pub speed: f64,
    #[serde(default = "default_volume")]
    pub volume: f64,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub subtitles: Vec<MpvSubtitleInput>,
    #[serde(default)]
    pub initial_audio_ff_index: Option<i64>,
    #[serde(default)]
    pub initial_subtitle_ff_index: Option<i64>,
    #[serde(default)]
    pub disable_subtitles: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MpvLoadAudioRequest {
    pub url: String,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    #[serde(default)]
    pub start_secs: f64,
    #[serde(default = "default_true")]
    pub auto_play: bool,
    #[serde(default = "default_speed")]
    pub speed: f64,
    #[serde(default = "default_volume")]
    pub volume: f64,
    #[serde(default)]
    pub muted: bool,
}

fn default_true() -> bool {
    true
}

fn default_speed() -> f64 {
    1.0
}

fn default_volume() -> f64 {
    1.0
}
