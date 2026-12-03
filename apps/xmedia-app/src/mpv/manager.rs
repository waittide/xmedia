use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, WebviewWindow};
use url::Url;

use crate::local_engine::LocalEngine;

use super::ffi::{
    MPV_END_FILE_REASON_EOF, MPV_END_FILE_REASON_ERROR, MpvFormat, MpvHandle, MpvLibrary,
    MpvPropertyValue, OwnedMpvEvent,
};
use super::surface::{
    VideoSurfaceController, VideoSurfaceMode, attach_video_surface, platform_video_surface_mode,
};
use super::{
    MPV_AUDIO_EVENT, MPV_VIDEO_EVENT, MpvAudioStateEvent, MpvCapabilitiesDto, MpvLoadAudioRequest,
    MpvLoadVideoRequest, MpvSubtitleInput, MpvTrackDto, MpvVideoStateEvent,
};

const TIME_EMIT_MIN_INTERVAL: Duration = Duration::from_millis(160);
const MAX_CUSTOM_HEADERS: usize = 16;

pub struct LocalGatewayAuthContext {
    gateway_port: u16,
    local_engine: LocalEngine,
    cached_token: RwLock<Option<String>>,
}

impl LocalGatewayAuthContext {
    pub fn new(gateway_port: u16, local_engine: LocalEngine) -> Self {
        Self {
            gateway_port,
            local_engine,
            cached_token: RwLock::new(None),
        }
    }

    pub fn gateway_origin(&self) -> String {
        format!("http://127.0.0.1:{}", self.gateway_port)
    }

    pub fn is_local_gateway_url(&self, parsed: &Url) -> bool {
        if parsed.scheme() != "http" {
            return false;
        }
        if parsed.port_or_known_default() != Some(self.gateway_port) {
            return false;
        }
        parsed.host_str().is_some_and(|h| {
            h.eq_ignore_ascii_case("127.0.0.1")
                || h.eq_ignore_ascii_case("localhost")
                || h == "[::1]"
                || h == "::1"
        })
    }

    pub async fn get_or_issue_token(&self) -> Result<String, String> {
        let existing = self
            .cached_token
            .read()
            .ok()
            .and_then(|guard| guard.clone());
        if let Some(existing) = existing
            && self.local_engine.verify_local_admin_token(&existing).await
        {
            return Ok(existing);
        }
        let session = self
            .local_engine
            .issue_auto_session()
            .await
            .map_err(|e| format!("failed to issue local gateway session for mpv: {e}"))?;
        if let Ok(mut guard) = self.cached_token.write() {
            *guard = Some(session.token.clone());
        }
        Ok(session.token)
    }
}

#[derive(Default)]
struct VideoSharedState {
    seq: u64,
    time_pos: f64,
    duration: f64,
    paused: bool,
    buffering: bool,
    eof: bool,
    aid: Option<i64>,
    sid: Option<i64>,
    tracks: Vec<MpvTrackDto>,
    pending_subtitles: Vec<MpvSubtitleInput>,
    initial_audio_ff_index: Option<i64>,
    initial_subtitle_ff_index: Option<i64>,
    disable_subtitles: bool,
    pending_seek_secs: Option<f64>,
    file_loaded: bool,
}

#[derive(Default)]
struct AudioSharedState {
    seq: u64,
    time_pos: f64,
    duration: f64,
    cache_end: f64,
    paused: bool,
    buffering: bool,
    ended: bool,
    awaiting_start_file: bool,
    pending_seek_secs: Option<f64>,
}

struct VideoSlot {
    handle: Arc<MpvHandle>,
    surface: Arc<dyn VideoSurfaceController>,
    state: Arc<Mutex<VideoSharedState>>,
    stop_flag: Arc<AtomicBool>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

struct AudioSlot {
    handle: Arc<MpvHandle>,
    state: Arc<Mutex<AudioSharedState>>,
    stop_flag: Arc<AtomicBool>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

pub struct MpvManager {
    gateway_auth: Arc<LocalGatewayAuthContext>,
    capabilities: MpvCapabilitiesDto,
    video: Option<VideoSlot>,
    audio: Option<AudioSlot>,
    seq_counter: AtomicU64,
}

impl MpvManager {
    pub fn init(
        app: AppHandle,
        window: &WebviewWindow,
        gateway_auth: Arc<LocalGatewayAuthContext>,
    ) -> Self {
        let lib = match MpvLibrary::global() {
            Ok(lib) => lib,
            Err(err) => {
                tracing::info!(error = %err, "libmpv unavailable; falling back to WebView HTML5 media");
                return Self {
                    gateway_auth,
                    capabilities: MpvCapabilitiesDto {
                        available: false,
                        video_available: false,
                        audio_available: false,
                        version: None,
                        backend: "html5".to_string(),
                        error: Some(err),
                    },
                    video: None,
                    audio: None,
                    seq_counter: AtomicU64::new(1),
                };
            }
        };

        let version = Some(lib.version_string());
        tracing::info!(
            loaded_from = %lib.loaded_from,
            api_version = %lib.version_string(),
            render_api = lib.has_render_api(),
            "loaded libmpv dynamically"
        );

        let audio = match Self::init_audio_slot(app.clone(), lib.clone()) {
            Ok(slot) => Some(slot),
            Err(err) => {
                tracing::warn!(error = %err, "failed to initialize libmpv audio instance");
                None
            }
        };

        let mut video_err: Option<String> = None;
        let video = match Self::init_video_slot(app, window, lib.clone()) {
            Ok(slot) => Some(slot),
            Err(err) => {
                tracing::warn!(error = %err, "failed to initialize libmpv video overlay instance");
                video_err = Some(err);
                None
            }
        };

        let video_available = video.is_some();
        let audio_available = audio.is_some();
        let backend = match (video_available, platform_video_surface_mode()) {
            (true, VideoSurfaceMode::OpenGlRenderApi) => "libmpv-opengl".to_string(),
            (true, VideoSurfaceMode::NativeWid) => "libmpv-wid".to_string(),
            (false, _) if audio_available => "libmpv-audio-only".to_string(),
            _ => "html5".to_string(),
        };

        Self {
            gateway_auth,
            capabilities: MpvCapabilitiesDto {
                available: video_available || audio_available,
                video_available,
                audio_available,
                version,
                backend,
                error: if video_available && audio_available {
                    None
                } else {
                    video_err
                },
            },
            video,
            audio,
            seq_counter: AtomicU64::new(1),
        }
    }

    pub fn capabilities(&self) -> MpvCapabilitiesDto {
        self.capabilities.clone()
    }

    pub fn sync_video_surface_bounds(&self) {
        if let Some(ref video) = self.video {
            video.surface.sync_bounds();
        }
    }

    fn apply_common_security_options(handle: &MpvHandle) {
        let _ = handle.set_option_string("config", "no");
        let _ = handle.set_option_string("load-scripts", "no");
        let _ = handle.set_option_string("ytdl", "no");
        let _ = handle.set_option_string("osc", "no");
        let _ = handle.set_option_string("osd-level", "0");
        let _ = handle.set_option_string("input-default-bindings", "no");
        let _ = handle.set_option_string("input-vo-keyboard", "no");
        let _ = handle.set_option_string("terminal", "no");
        let _ = handle.set_option_string("idle", "yes");
        let _ = handle.set_option_string("cache", "yes");
        let _ = handle.set_option_string("demuxer-max-bytes", "64MiB");
        let _ = handle.set_option_string("demuxer-max-back-bytes", "16MiB");
        let _ = handle.set_option_string("user-agent", "XMedia/libmpv");
        let _ = handle.set_option_string("network-timeout", "30");
    }

    fn init_audio_slot(app: AppHandle, lib: Arc<MpvLibrary>) -> Result<AudioSlot, String> {
        let handle = Arc::new(MpvHandle::create(lib)?);
        Self::apply_common_security_options(&handle);
        handle.set_option_string("vid", "no")?;
        let _ = handle.set_option_string("audio-display", "no");
        let _ = handle.set_option_string("keep-open", "no");
        #[cfg(target_os = "android")]
        {
            let _ = handle.set_option_string("ao", "audiotrack,opensles");
        }
        handle.initialize()?;

        handle.observe_property(1, "time-pos", MpvFormat::Double)?;
        handle.observe_property(2, "duration", MpvFormat::Double)?;
        handle.observe_property(3, "pause", MpvFormat::Flag)?;
        handle.observe_property(4, "paused-for-cache", MpvFormat::Flag)?;
        handle.observe_property(5, "demuxer-cache-time", MpvFormat::Double)?;

        let state = Arc::new(Mutex::new(AudioSharedState {
            paused: true,
            ..Default::default()
        }));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let h_clone = handle.clone();
        let st_clone = state.clone();
        let stop_clone = stop_flag.clone();

        let join = thread::Builder::new()
            .name("xmedia-mpv-audio".to_string())
            .spawn(move || {
                audio_event_loop(app, h_clone, st_clone, stop_clone);
            })
            .map_err(|e| format!("failed spawning mpv audio event thread: {e}"))?;

        Ok(AudioSlot {
            handle,
            state,
            stop_flag,
            thread: Mutex::new(Some(join)),
        })
    }

    fn init_video_slot(
        app: AppHandle,
        window: &WebviewWindow,
        lib: Arc<MpvLibrary>,
    ) -> Result<VideoSlot, String> {
        let mode = platform_video_surface_mode();
        if mode == VideoSurfaceMode::Unsupported {
            return Err("video overlay surface is not enabled on this platform yet".to_string());
        }
        if mode == VideoSurfaceMode::OpenGlRenderApi && !lib.has_render_api() {
            return Err("libmpv build lacks mpv_render_context API".to_string());
        }

        let handle = Arc::new(MpvHandle::create(lib)?);
        Self::apply_common_security_options(&handle);
        let _ = handle.set_option_string("keep-open", "yes");
        let _ = handle.set_option_string("sub-auto", "no");
        let _ = handle.set_option_string("embeddedfonts", "yes");
        let _ = handle.set_option_string("sub-ass", "yes");
        let _ = handle.set_option_string("sub-ass-override", "no");
        let _ = handle.set_option_string("hwdec", "auto-safe");

        let surface = match mode {
            VideoSurfaceMode::OpenGlRenderApi => {
                handle.set_option_string("vo", "libmpv")?;
                handle.initialize()?;
                attach_video_surface(window, handle.clone())?
            }
            VideoSurfaceMode::NativeWid => {
                let surface = attach_video_surface(window, handle.clone())?;
                handle.initialize()?;
                surface
            }
            VideoSurfaceMode::Unsupported => unreachable!(),
        };

        handle.observe_property(1, "time-pos", MpvFormat::Double)?;
        handle.observe_property(2, "duration", MpvFormat::Double)?;
        handle.observe_property(3, "pause", MpvFormat::Flag)?;
        handle.observe_property(4, "paused-for-cache", MpvFormat::Flag)?;
        handle.observe_property(5, "eof-reached", MpvFormat::Flag)?;
        handle.observe_property(6, "aid", MpvFormat::String)?;
        handle.observe_property(7, "sid", MpvFormat::String)?;
        handle.observe_property(8, "track-list/count", MpvFormat::Int64)?;

        let state = Arc::new(Mutex::new(VideoSharedState {
            paused: true,
            ..Default::default()
        }));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let h_clone = handle.clone();
        let st_clone = state.clone();
        let stop_clone = stop_flag.clone();

        let join = thread::Builder::new()
            .name("xmedia-mpv-video".to_string())
            .spawn(move || {
                video_event_loop(app, h_clone, st_clone, stop_clone);
            })
            .map_err(|e| format!("failed spawning mpv video event thread: {e}"))?;

        Ok(VideoSlot {
            handle,
            surface,
            state,
            stop_flag,
            thread: Mutex::new(Some(join)),
        })
    }

    async fn resolve_media_url_and_headers(
        &self,
        raw_url: &str,
        raw_headers: &HashMap<String, String>,
    ) -> Result<(String, Vec<String>), String> {
        let resolved_str =
            resolve_and_validate_http_url(raw_url, &self.gateway_auth.gateway_origin())?;
        let parsed = Url::parse(&resolved_str).map_err(|e| format!("invalid media URL: {e}"))?;

        let mut header_lines = Vec::new();
        let mut has_auth = false;
        for (k, v) in raw_headers.iter().take(MAX_CUSTOM_HEADERS) {
            let key = k.trim();
            let val = v.trim();
            if key.is_empty()
                || val.is_empty()
                || key.contains(['\r', '\n', ':'])
                || val.contains(['\r', '\n'])
            {
                continue;
            }
            if key.eq_ignore_ascii_case("authorization") {
                has_auth = true;
            }
            header_lines.push(format!("{key}: {val}"));
        }

        if !has_auth && self.gateway_auth.is_local_gateway_url(&parsed) {
            let token = self.gateway_auth.get_or_issue_token().await?;
            header_lines.push(format!("Authorization: Bearer {token}"));
        }

        Ok((resolved_str, header_lines))
    }

    async fn resolve_subtitle_url(&self, raw_url: &str) -> Result<String, String> {
        let resolved_str =
            resolve_and_validate_http_url(raw_url, &self.gateway_auth.gateway_origin())?;
        let mut parsed =
            Url::parse(&resolved_str).map_err(|e| format!("invalid subtitle URL: {e}"))?;
        if self.gateway_auth.is_local_gateway_url(&parsed) {
            let has_token = parsed.query_pairs().any(|(k, _)| k == "token");
            if !has_token {
                let token = self.gateway_auth.get_or_issue_token().await?;
                parsed.query_pairs_mut().append_pair("token", &token);
            }
        }
        Ok(parsed.to_string())
    }

    pub async fn load_video(&self, req: MpvLoadVideoRequest) -> Result<u64, String> {
        let slot = self
            .video
            .as_ref()
            .ok_or_else(|| "libmpv video backend is not available".to_string())?;

        let (resolved_url, headers) = self
            .resolve_media_url_and_headers(&req.url, &req.headers)
            .await?;

        let mut resolved_subs = Vec::with_capacity(req.subtitles.len());
        for sub in req.subtitles {
            if let Ok(sub_url) = self.resolve_subtitle_url(&sub.url).await {
                resolved_subs.push(MpvSubtitleInput {
                    url: sub_url,
                    ..sub
                });
            }
        }

        let seq = self.seq_counter.fetch_add(1, Ordering::AcqRel);
        {
            let mut st = slot
                .state
                .lock()
                .map_err(|_| "video state lock poisoned".to_string())?;
            st.seq = seq;
            st.time_pos = req.start_secs.max(0.0);
            st.duration = 0.0;
            st.paused = !req.auto_play;
            st.buffering = true;
            st.eof = false;
            st.aid = None;
            st.sid = None;
            st.tracks.clear();
            st.pending_subtitles = resolved_subs;
            st.initial_audio_ff_index = req.initial_audio_ff_index;
            st.initial_subtitle_ff_index = req.initial_subtitle_ff_index;
            st.disable_subtitles = req.disable_subtitles;
            st.pending_seek_secs = if req.start_secs.is_finite() && req.start_secs > 0.5 {
                Some(req.start_secs)
            } else {
                None
            };
            st.file_loaded = false;
        }

        slot.surface.set_visible(true);
        apply_http_headers(&slot.handle, &headers)?;
        let _ = slot
            .handle
            .set_property_double("volume", (req.volume.clamp(0.0, 1.0)) * 100.0);
        let _ = slot.handle.set_property_flag("mute", req.muted);
        let _ = slot
            .handle
            .set_property_double("speed", req.speed.clamp(0.25, 4.0));
        let _ = slot.handle.set_property_flag("pause", !req.auto_play);
        slot.handle
            .command(&["loadfile", &resolved_url, "replace"])?;
        Ok(seq)
    }

    pub fn video_set_paused(&self, paused: bool) -> Result<(), String> {
        let slot = self
            .video
            .as_ref()
            .ok_or_else(|| "libmpv video backend is not available".to_string())?;
        slot.handle.set_property_flag("pause", paused)
    }

    pub fn video_seek(&self, target_secs: f64) -> Result<(), String> {
        let slot = self
            .video
            .as_ref()
            .ok_or_else(|| "libmpv video backend is not available".to_string())?;
        if !target_secs.is_finite() || target_secs < 0.0 {
            return Err("invalid seek position".to_string());
        }
        let target_str = format!("{target_secs:.3}");
        slot.handle
            .command_async(0, &["seek", &target_str, "absolute", "exact"])
    }

    pub fn video_set_volume(&self, volume: f64) -> Result<(), String> {
        let slot = self
            .video
            .as_ref()
            .ok_or_else(|| "libmpv video backend is not available".to_string())?;
        slot.handle
            .set_property_double("volume", volume.clamp(0.0, 1.0) * 100.0)
    }

    pub fn video_set_mute(&self, muted: bool) -> Result<(), String> {
        let slot = self
            .video
            .as_ref()
            .ok_or_else(|| "libmpv video backend is not available".to_string())?;
        slot.handle.set_property_flag("mute", muted)
    }

    pub fn video_set_speed(&self, speed: f64) -> Result<(), String> {
        let slot = self
            .video
            .as_ref()
            .ok_or_else(|| "libmpv video backend is not available".to_string())?;
        slot.handle
            .set_property_double("speed", speed.clamp(0.25, 4.0))
    }

    pub fn video_set_audio_track(&self, track_id: Option<i64>) -> Result<(), String> {
        let slot = self
            .video
            .as_ref()
            .ok_or_else(|| "libmpv video backend is not available".to_string())?;
        match track_id {
            Some(id) if id > 0 => slot.handle.set_property_int64("aid", id),
            _ => slot.handle.set_property_string("aid", "no"),
        }
    }

    pub fn video_set_subtitle_track(&self, track_id: Option<i64>) -> Result<(), String> {
        let slot = self
            .video
            .as_ref()
            .ok_or_else(|| "libmpv video backend is not available".to_string())?;
        match track_id {
            Some(id) if id > 0 => {
                let _ = slot.handle.set_property_flag("sub-visibility", true);
                slot.handle.set_property_int64("sid", id)
            }
            _ => slot.handle.set_property_string("sid", "no"),
        }
    }

    pub async fn video_add_subtitle(
        &self,
        url: &str,
        title: Option<&str>,
        lang: Option<&str>,
        select: bool,
    ) -> Result<(), String> {
        let slot = self
            .video
            .as_ref()
            .ok_or_else(|| "libmpv video backend is not available".to_string())?;
        let resolved = self.resolve_subtitle_url(url).await?;
        let flag = if select { "select" } else { "auto" };
        let title_str = title.unwrap_or("").trim();
        let lang_str = lang.unwrap_or("").trim();
        if !title_str.is_empty() && !lang_str.is_empty() {
            slot.handle
                .command(&["sub-add", &resolved, flag, title_str, lang_str])
        } else if !title_str.is_empty() {
            slot.handle
                .command(&["sub-add", &resolved, flag, title_str])
        } else {
            slot.handle.command(&["sub-add", &resolved, flag])
        }
    }

    pub fn video_set_visible(&self, visible: bool) -> Result<(), String> {
        let slot = self
            .video
            .as_ref()
            .ok_or_else(|| "libmpv video backend is not available".to_string())?;
        slot.surface.set_visible(visible);
        Ok(())
    }

    pub fn video_stop(&self) -> Result<(), String> {
        let Some(slot) = self.video.as_ref() else {
            return Ok(());
        };
        if let Ok(mut st) = slot.state.lock() {
            st.seq = self.seq_counter.fetch_add(1, Ordering::AcqRel);
            st.pending_subtitles.clear();
            st.pending_seek_secs = None;
            st.paused = true;
            st.buffering = false;
            st.tracks.clear();
        }
        let _ = slot.handle.command(&["stop"]);
        slot.surface.set_visible(false);
        Ok(())
    }

    pub async fn load_audio(&self, req: MpvLoadAudioRequest) -> Result<u64, String> {
        let slot = self
            .audio
            .as_ref()
            .ok_or_else(|| "libmpv audio backend is not available".to_string())?;

        let (resolved_url, headers) = self
            .resolve_media_url_and_headers(&req.url, &req.headers)
            .await?;

        let seq = self.seq_counter.fetch_add(1, Ordering::AcqRel);
        {
            let mut st = slot
                .state
                .lock()
                .map_err(|_| "audio state lock poisoned".to_string())?;
            st.seq = seq;
            st.time_pos = req.start_secs.max(0.0);
            st.duration = 0.0;
            st.cache_end = 0.0;
            st.paused = !req.auto_play;
            st.buffering = true;
            st.ended = false;
            st.awaiting_start_file = true;
            st.pending_seek_secs = if req.start_secs.is_finite() && req.start_secs > 0.2 {
                Some(req.start_secs)
            } else {
                None
            };
        }

        apply_http_headers(&slot.handle, &headers)?;
        let _ = slot
            .handle
            .set_property_double("volume", (req.volume.clamp(0.0, 1.0)) * 100.0);
        let _ = slot.handle.set_property_flag("mute", req.muted);
        let _ = slot
            .handle
            .set_property_double("speed", req.speed.clamp(0.25, 4.0));
        let _ = slot.handle.set_property_flag("pause", !req.auto_play);
        slot.handle
            .command(&["loadfile", &resolved_url, "replace"])?;
        Ok(seq)
    }

    pub fn audio_set_paused(&self, paused: bool) -> Result<(), String> {
        let slot = self
            .audio
            .as_ref()
            .ok_or_else(|| "libmpv audio backend is not available".to_string())?;
        slot.handle.set_property_flag("pause", paused)
    }

    pub fn audio_seek(&self, target_secs: f64) -> Result<(), String> {
        let slot = self
            .audio
            .as_ref()
            .ok_or_else(|| "libmpv audio backend is not available".to_string())?;
        if !target_secs.is_finite() || target_secs < 0.0 {
            return Err("invalid audio seek position".to_string());
        }
        let target_str = format!("{target_secs:.3}");
        slot.handle
            .command_async(0, &["seek", &target_str, "absolute", "exact"])
    }

    pub fn audio_set_volume(&self, volume: f64) -> Result<(), String> {
        let slot = self
            .audio
            .as_ref()
            .ok_or_else(|| "libmpv audio backend is not available".to_string())?;
        slot.handle
            .set_property_double("volume", volume.clamp(0.0, 1.0) * 100.0)
    }

    pub fn audio_set_mute(&self, muted: bool) -> Result<(), String> {
        let slot = self
            .audio
            .as_ref()
            .ok_or_else(|| "libmpv audio backend is not available".to_string())?;
        slot.handle.set_property_flag("mute", muted)
    }

    pub fn audio_set_speed(&self, speed: f64) -> Result<(), String> {
        let slot = self
            .audio
            .as_ref()
            .ok_or_else(|| "libmpv audio backend is not available".to_string())?;
        slot.handle
            .set_property_double("speed", speed.clamp(0.25, 4.0))
    }

    pub fn audio_stop(&self) -> Result<(), String> {
        let Some(slot) = self.audio.as_ref() else {
            return Ok(());
        };
        if let Ok(mut st) = slot.state.lock() {
            st.seq = self.seq_counter.fetch_add(1, Ordering::AcqRel);
            st.pending_seek_secs = None;
            st.paused = true;
            st.buffering = false;
            st.ended = false;
            st.awaiting_start_file = false;
        }
        let _ = slot.handle.command(&["stop"]);
        Ok(())
    }

    pub fn shutdown(&self) {
        if let Some(ref video) = self.video {
            video.stop_flag.store(true, Ordering::Release);
            let _ = video.handle.command(&["quit"]);
            video.handle.wakeup();
            if let Ok(mut guard) = video.thread.lock()
                && let Some(join) = guard.take()
            {
                let _ = join.join();
            }
            video.surface.shutdown();
        }
        if let Some(ref audio) = self.audio {
            audio.stop_flag.store(true, Ordering::Release);
            let _ = audio.handle.command(&["quit"]);
            audio.handle.wakeup();
            if let Ok(mut guard) = audio.thread.lock()
                && let Some(join) = guard.take()
            {
                let _ = join.join();
            }
        }
    }
}

fn apply_http_headers(handle: &MpvHandle, headers: &[String]) -> Result<(), String> {
    if headers.is_empty() {
        let _ = handle.set_property_string("http-header-fields", "");
        return Ok(());
    }
    // mpv parses comma-separated lists; quote each entry if it contains a comma.
    let joined = headers
        .iter()
        .map(|h| {
            if h.contains(',') {
                format!("\"{}\"", h.replace('"', "\\\""))
            } else {
                h.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(",");
    handle.set_property_string("http-header-fields", &joined)
}

pub fn resolve_and_validate_http_url(raw: &str, local_origin: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("media URL must not be empty".to_string());
    }
    let resolved = if trimmed.starts_with('/') && !trimmed.starts_with("//") {
        format!("{}{}", local_origin.trim_end_matches('/'), trimmed)
    } else {
        trimmed.to_string()
    };
    let parsed = Url::parse(&resolved).map_err(|_| "invalid media URL".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(format!(
            "unsupported media URL scheme '{}' (only http/https allowed)",
            parsed.scheme()
        ));
    }
    Ok(parsed.to_string())
}

fn parse_mpv_track_id(raw: &str) -> Option<i64> {
    let t = raw.trim();
    if t.is_empty() || t == "no" || t == "auto" {
        return None;
    }
    t.parse::<i64>().ok().filter(|&id| id > 0)
}

fn read_mpv_track_list(handle: &MpvHandle) -> Vec<MpvTrackDto> {
    let Some(raw_json) = handle.get_property_string("track-list") else {
        return Vec::new();
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw_json) else {
        return Vec::new();
    };
    let Some(arr) = val.as_array() else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let id = item.get("id")?.as_i64()?;
            let track_type = item.get("type")?.as_str()?.to_string();
            Some(MpvTrackDto {
                id,
                track_type,
                title: item.get("title").and_then(|v| v.as_str()).map(String::from),
                lang: item.get("lang").and_then(|v| v.as_str()).map(String::from),
                codec: item.get("codec").and_then(|v| v.as_str()).map(String::from),
                external: item
                    .get("external")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
                external_filename: item
                    .get("external-filename")
                    .and_then(|v| v.as_str())
                    .map(String::from),
                selected: item
                    .get("selected")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
                default_track: item
                    .get("default")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
                ff_index: item.get("ff-index").and_then(|v| v.as_i64()),
            })
        })
        .collect()
}

fn emit_video_snapshot(
    app: &AppHandle,
    st: &VideoSharedState,
    event_name: &str,
    error: Option<String>,
) {
    let payload = MpvVideoStateEvent {
        seq: st.seq,
        event: event_name.to_string(),
        time_pos: st.time_pos,
        duration: st.duration,
        paused: st.paused,
        buffering: st.buffering,
        eof: st.eof,
        aid: st.aid,
        sid: st.sid,
        tracks: st.tracks.clone(),
        error,
    };
    let _ = app.emit(MPV_VIDEO_EVENT, payload);
}

fn emit_audio_snapshot(
    app: &AppHandle,
    st: &AudioSharedState,
    event_name: &str,
    error: Option<String>,
) {
    let payload = MpvAudioStateEvent {
        seq: st.seq,
        event: event_name.to_string(),
        time_pos: st.time_pos,
        duration: st.duration,
        cache_end: st.cache_end,
        paused: st.paused,
        buffering: st.buffering,
        ended: st.ended,
        error,
    };
    let _ = app.emit(MPV_AUDIO_EVENT, payload);
}

fn video_event_loop(
    app: AppHandle,
    handle: Arc<MpvHandle>,
    state: Arc<Mutex<VideoSharedState>>,
    stop_flag: Arc<AtomicBool>,
) {
    let mut last_time_emit = Instant::now() - TIME_EMIT_MIN_INTERVAL;
    while !stop_flag.load(Ordering::Acquire) {
        let Some(ev) = handle.wait_event(0.25) else {
            continue;
        };
        match ev {
            OwnedMpvEvent::Shutdown => break,
            OwnedMpvEvent::StartFile => {
                if let Ok(mut st) = state.lock() {
                    st.buffering = true;
                    st.eof = false;
                    st.file_loaded = false;
                    emit_video_snapshot(&app, &st, "start-file", None);
                }
            }
            OwnedMpvEvent::FileLoaded => {
                let (pending_subs, init_audio_ff, init_sub_ff, disable_subs, seek_secs) = {
                    if let Ok(mut st) = state.lock() {
                        st.file_loaded = true;
                        st.buffering = false;
                        (
                            std::mem::take(&mut st.pending_subtitles),
                            st.initial_audio_ff_index.take(),
                            st.initial_subtitle_ff_index.take(),
                            st.disable_subtitles,
                            st.pending_seek_secs.take(),
                        )
                    } else {
                        continue;
                    }
                };

                if let Some(secs) = seek_secs
                    && secs > 0.5
                {
                    let target = format!("{secs:.3}");
                    let _ = handle.command(&["seek", &target, "absolute", "exact"]);
                }

                let mut selected_external_sub = false;
                for sub in pending_subs {
                    let flag = if sub.select {
                        selected_external_sub = true;
                        "select"
                    } else {
                        "auto"
                    };
                    let title = sub.title.as_deref().unwrap_or("").trim();
                    let lang = sub.lang.as_deref().unwrap_or("").trim();
                    let _ = if !title.is_empty() && !lang.is_empty() {
                        handle.command(&["sub-add", &sub.url, flag, title, lang])
                    } else if !title.is_empty() {
                        handle.command(&["sub-add", &sub.url, flag, title])
                    } else {
                        handle.command(&["sub-add", &sub.url, flag])
                    };
                }

                let tracks = read_mpv_track_list(&handle);
                if let Some(ff_idx) = init_audio_ff
                    && let Some(t) = tracks
                        .iter()
                        .find(|t| t.track_type == "audio" && t.ff_index == Some(ff_idx))
                {
                    let _ = handle.set_property_int64("aid", t.id);
                }

                if disable_subs && !selected_external_sub {
                    let _ = handle.set_property_string("sid", "no");
                } else if let Some(ff_idx) = init_sub_ff
                    && let Some(t) = tracks
                        .iter()
                        .find(|t| t.track_type == "sub" && t.ff_index == Some(ff_idx))
                {
                    let _ = handle.set_property_int64("sid", t.id);
                }

                let refreshed_tracks = read_mpv_track_list(&handle);
                let aid = handle
                    .get_property_string("aid")
                    .and_then(|s| parse_mpv_track_id(&s));
                let sid = handle
                    .get_property_string("sid")
                    .and_then(|s| parse_mpv_track_id(&s));

                if let Ok(mut st) = state.lock() {
                    st.tracks = refreshed_tracks;
                    st.aid = aid;
                    st.sid = sid;
                    emit_video_snapshot(&app, &st, "file-loaded", None);
                }
            }
            OwnedMpvEvent::PlaybackRestart => {
                if let Ok(mut st) = state.lock() {
                    st.buffering = false;
                    emit_video_snapshot(&app, &st, "playback-restart", None);
                }
            }
            OwnedMpvEvent::EndFile { reason, error } => {
                if let Ok(mut st) = state.lock() {
                    st.buffering = false;
                    if reason == MPV_END_FILE_REASON_EOF {
                        st.eof = true;
                        st.paused = true;
                        emit_video_snapshot(&app, &st, "eof", None);
                    } else if reason == MPV_END_FILE_REASON_ERROR {
                        st.paused = true;
                        emit_video_snapshot(
                            &app,
                            &st,
                            "error",
                            Some(error.unwrap_or_else(|| "mpv playback error".to_string())),
                        );
                    }
                }
            }
            OwnedMpvEvent::PropertyChange { name, value } => {
                let mut should_emit = false;
                let mut event_tag = "state";
                let mut refresh_tracks = false;
                {
                    let Ok(mut st) = state.lock() else {
                        continue;
                    };
                    match (name.as_str(), value) {
                        ("time-pos", MpvPropertyValue::Double(pos)) if pos.is_finite() => {
                            st.time_pos = pos.max(0.0);
                            if last_time_emit.elapsed() >= TIME_EMIT_MIN_INTERVAL {
                                last_time_emit = Instant::now();
                                should_emit = true;
                                event_tag = "time";
                            }
                        }
                        ("duration", MpvPropertyValue::Double(dur)) if dur.is_finite() => {
                            st.duration = dur.max(0.0);
                            should_emit = true;
                            event_tag = "duration";
                        }
                        ("pause", MpvPropertyValue::Flag(paused)) => {
                            st.paused = paused;
                            should_emit = true;
                            event_tag = "pause";
                        }
                        ("paused-for-cache", MpvPropertyValue::Flag(buf)) => {
                            st.buffering = buf;
                            should_emit = true;
                            event_tag = "buffering";
                        }
                        ("eof-reached", MpvPropertyValue::Flag(eof)) => {
                            let prev = st.eof;
                            st.eof = eof;
                            if eof && !prev {
                                st.paused = true;
                                should_emit = true;
                                event_tag = "eof";
                            }
                        }
                        ("aid", MpvPropertyValue::String(s)) => {
                            st.aid = parse_mpv_track_id(&s);
                            refresh_tracks = true;
                        }
                        ("sid", MpvPropertyValue::String(s)) => {
                            st.sid = parse_mpv_track_id(&s);
                            refresh_tracks = true;
                        }
                        ("track-list/count", _) => {
                            refresh_tracks = true;
                        }
                        _ => {}
                    }
                    if should_emit && !refresh_tracks {
                        emit_video_snapshot(&app, &st, event_tag, None);
                    }
                }
                if refresh_tracks {
                    let tracks = read_mpv_track_list(&handle);
                    if let Ok(mut st) = state.lock() {
                        st.tracks = tracks;
                        emit_video_snapshot(&app, &st, "tracks", None);
                    }
                }
            }
            OwnedMpvEvent::Seek | OwnedMpvEvent::Other => {}
        }
    }
}

fn audio_event_loop(
    app: AppHandle,
    handle: Arc<MpvHandle>,
    state: Arc<Mutex<AudioSharedState>>,
    stop_flag: Arc<AtomicBool>,
) {
    let mut last_time_emit = Instant::now() - TIME_EMIT_MIN_INTERVAL;
    while !stop_flag.load(Ordering::Acquire) {
        let Some(ev) = handle.wait_event(0.25) else {
            continue;
        };
        match ev {
            OwnedMpvEvent::Shutdown => break,
            OwnedMpvEvent::StartFile => {
                if let Ok(mut st) = state.lock() {
                    st.awaiting_start_file = false;
                    st.buffering = true;
                    st.ended = false;
                    emit_audio_snapshot(&app, &st, "start-file", None);
                }
            }
            OwnedMpvEvent::FileLoaded => {
                let seek_secs = if let Ok(mut st) = state.lock() {
                    if st.awaiting_start_file {
                        continue;
                    }
                    st.buffering = false;
                    st.pending_seek_secs.take()
                } else {
                    None
                };
                if let Some(secs) = seek_secs
                    && secs > 0.2
                {
                    let target = format!("{secs:.3}");
                    let _ = handle.command(&["seek", &target, "absolute", "exact"]);
                }
                if let Ok(st) = state.lock() {
                    emit_audio_snapshot(&app, &st, "file-loaded", None);
                }
            }
            OwnedMpvEvent::PlaybackRestart => {
                if let Ok(mut st) = state.lock() {
                    if st.awaiting_start_file {
                        continue;
                    }
                    st.buffering = false;
                    emit_audio_snapshot(&app, &st, "playback-restart", None);
                }
            }
            OwnedMpvEvent::EndFile { reason, error } => {
                if let Ok(mut st) = state.lock() {
                    if st.awaiting_start_file {
                        continue;
                    }
                    st.buffering = false;
                    if reason == MPV_END_FILE_REASON_EOF {
                        st.ended = true;
                        st.paused = true;
                        emit_audio_snapshot(&app, &st, "ended", None);
                    } else if reason == MPV_END_FILE_REASON_ERROR {
                        st.paused = true;
                        emit_audio_snapshot(
                            &app,
                            &st,
                            "error",
                            Some(error.unwrap_or_else(|| "mpv audio error".to_string())),
                        );
                    }
                }
            }
            OwnedMpvEvent::PropertyChange { name, value } => {
                let Ok(mut st) = state.lock() else {
                    continue;
                };
                if st.awaiting_start_file {
                    continue;
                }
                match (name.as_str(), value) {
                    ("time-pos", MpvPropertyValue::Double(pos)) if pos.is_finite() => {
                        st.time_pos = pos.max(0.0);
                        if last_time_emit.elapsed() >= TIME_EMIT_MIN_INTERVAL {
                            last_time_emit = Instant::now();
                            emit_audio_snapshot(&app, &st, "time", None);
                        }
                    }
                    ("duration", MpvPropertyValue::Double(dur)) if dur.is_finite() => {
                        st.duration = dur.max(0.0);
                        emit_audio_snapshot(&app, &st, "duration", None);
                    }
                    ("demuxer-cache-time", MpvPropertyValue::Double(cache_end))
                        if cache_end.is_finite() =>
                    {
                        st.cache_end = cache_end.max(0.0);
                    }
                    ("pause", MpvPropertyValue::Flag(paused)) => {
                        st.paused = paused;
                        emit_audio_snapshot(&app, &st, "pause", None);
                    }
                    ("paused-for-cache", MpvPropertyValue::Flag(buf)) => {
                        st.buffering = buf;
                        emit_audio_snapshot(&app, &st, "buffering", None);
                    }
                    _ => {}
                }
            }
            OwnedMpvEvent::Seek | OwnedMpvEvent::Other => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_and_resolves_only_http_urls() {
        let local = "http://127.0.0.1:41234";
        assert_eq!(
            resolve_and_validate_http_url("/api/v1/video/1/stream?direct=true", local).unwrap(),
            "http://127.0.0.1:41234/api/v1/video/1/stream?direct=true"
        );
        assert_eq!(
            resolve_and_validate_http_url("https://media.example.com/a.mkv", local).unwrap(),
            "https://media.example.com/a.mkv"
        );
        assert!(resolve_and_validate_http_url("file:///etc/passwd", local).is_err());
        assert!(resolve_and_validate_http_url("edl://foo", local).is_err());
        assert!(resolve_and_validate_http_url("//evil.example.com/x", local).is_err());
        assert!(resolve_and_validate_http_url("", local).is_err());
    }
}
