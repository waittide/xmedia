use std::sync::Arc;

use tauri::State;

use super::manager::MpvManager;
use super::{MpvCapabilitiesDto, MpvLoadAudioRequest, MpvLoadVideoRequest};

pub struct MpvManagerState(pub Arc<MpvManager>);

#[tauri::command]
pub fn mpv_capabilities(state: State<'_, MpvManagerState>) -> MpvCapabilitiesDto {
    state.0.capabilities()
}

#[tauri::command]
pub async fn mpv_video_load(
    state: State<'_, MpvManagerState>,
    request: MpvLoadVideoRequest,
) -> Result<u64, String> {
    state.0.load_video(request).await
}

#[tauri::command]
pub fn mpv_video_set_paused(state: State<'_, MpvManagerState>, paused: bool) -> Result<(), String> {
    state.0.video_set_paused(paused)
}

#[tauri::command]
pub fn mpv_video_seek(state: State<'_, MpvManagerState>, position_secs: f64) -> Result<(), String> {
    state.0.video_seek(position_secs)
}

#[tauri::command]
pub fn mpv_video_set_volume(state: State<'_, MpvManagerState>, volume: f64) -> Result<(), String> {
    state.0.video_set_volume(volume)
}

#[tauri::command]
pub fn mpv_video_set_mute(state: State<'_, MpvManagerState>, muted: bool) -> Result<(), String> {
    state.0.video_set_mute(muted)
}

#[tauri::command]
pub fn mpv_video_set_speed(state: State<'_, MpvManagerState>, speed: f64) -> Result<(), String> {
    state.0.video_set_speed(speed)
}

#[tauri::command]
pub fn mpv_video_set_audio_track(
    state: State<'_, MpvManagerState>,
    track_id: Option<i64>,
) -> Result<(), String> {
    state.0.video_set_audio_track(track_id)
}

#[tauri::command]
pub fn mpv_video_set_subtitle_track(
    state: State<'_, MpvManagerState>,
    track_id: Option<i64>,
) -> Result<(), String> {
    state.0.video_set_subtitle_track(track_id)
}

#[tauri::command]
pub async fn mpv_video_add_subtitle(
    state: State<'_, MpvManagerState>,
    url: String,
    title: Option<String>,
    lang: Option<String>,
    select: Option<bool>,
) -> Result<(), String> {
    state
        .0
        .video_add_subtitle(
            &url,
            title.as_deref(),
            lang.as_deref(),
            select.unwrap_or(true),
        )
        .await
}

#[tauri::command]
pub fn mpv_video_set_visible(
    state: State<'_, MpvManagerState>,
    visible: bool,
) -> Result<(), String> {
    state.0.video_set_visible(visible)
}

#[tauri::command]
pub fn mpv_video_stop(state: State<'_, MpvManagerState>) -> Result<(), String> {
    state.0.video_stop()
}

#[tauri::command]
pub async fn mpv_audio_load(
    state: State<'_, MpvManagerState>,
    request: MpvLoadAudioRequest,
) -> Result<u64, String> {
    state.0.load_audio(request).await
}

#[tauri::command]
pub fn mpv_audio_set_paused(state: State<'_, MpvManagerState>, paused: bool) -> Result<(), String> {
    state.0.audio_set_paused(paused)
}

#[tauri::command]
pub fn mpv_audio_seek(state: State<'_, MpvManagerState>, position_secs: f64) -> Result<(), String> {
    state.0.audio_seek(position_secs)
}

#[tauri::command]
pub fn mpv_audio_set_volume(state: State<'_, MpvManagerState>, volume: f64) -> Result<(), String> {
    state.0.audio_set_volume(volume)
}

#[tauri::command]
pub fn mpv_audio_set_mute(state: State<'_, MpvManagerState>, muted: bool) -> Result<(), String> {
    state.0.audio_set_mute(muted)
}

#[tauri::command]
pub fn mpv_audio_set_speed(state: State<'_, MpvManagerState>, speed: f64) -> Result<(), String> {
    state.0.audio_set_speed(speed)
}

#[tauri::command]
pub fn mpv_audio_stop(state: State<'_, MpvManagerState>) -> Result<(), String> {
    state.0.audio_stop()
}
