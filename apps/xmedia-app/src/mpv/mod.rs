pub mod ffi;

use cpui::Bitmap;
use ffi::{MPV_RENDER_UPDATE_FRAME, MpvHandle, MpvLibrary, MpvRenderContext, OwnedMpvEvent};
use std::{sync::Arc, time::Duration};
use tokio::sync::watch;

#[derive(Default)]
pub(crate) struct MediaInfo {
    pub artist: String,
    pub cover: Option<String>,
    pub source: Option<serde_json::Value>,
    #[cfg(target_os = "android")]
    pub thumbnail: Vec<u8>,
}

pub struct Player {
    handle: Arc<MpvHandle>,
    frames: Option<watch::Receiver<Result<Option<Bitmap>, String>>>,
    pub title: String,
    pub media_id: Option<uuid::Uuid>,
    pub lyrics: Vec<(u64, String)>,
    pub(crate) metadata: Box<MediaInfo>,
    pub resume: u64,
    pub ready: bool,
    pub subtitles: Vec<(tempfile::NamedTempFile, String)>,
    pub paused: bool,
    pub(crate) stream_guard: Option<tokio::sync::oneshot::Sender<()>>,
}

impl Player {
    pub fn open(title: String, url: &str, video: bool) -> Result<Self, String> {
        let handle = Arc::new(MpvHandle::create(MpvLibrary::global()?)?);
        handle.set_option_string("config", "no")?;
        handle.set_option_string("load-scripts", "no")?;
        handle.set_option_string("vo", if video { "libmpv" } else { "null" })?;
        if video {
            // Allow copy-back hardware decoders with the software presentation path.
            // libmpv falls back to software when the codec or device is unsupported.
            let _ = handle.set_option_string("hwdec", "auto-copy");
        } else {
            handle.set_option_string("vid", "no")?;
        }
        handle.initialize()?;
        let frames = if video {
            let (tx, rx) = watch::channel(Ok(None));
            let renderer = handle.clone();
            let path = url.to_owned();
            std::thread::Builder::new()
                .name("xmedia-video".into())
                .spawn(move || {
                    if let Err(e) = render_video(renderer, &path, &tx) {
                        let _ = tx.send(Err(e));
                    }
                })
                .map_err(|e| e.to_string())?;
            Some(rx)
        } else {
            handle.command(&["loadfile", url, "replace"])?;
            None
        };
        Ok(Self {
            handle,
            frames,
            title,
            media_id: None,
            lyrics: Vec::new(),
            metadata: Box::default(),
            resume: 0,
            ready: false,
            subtitles: Vec::new(),
            paused: false,
            stream_guard: None,
        })
    }
    pub fn frame(&mut self) -> Result<Option<Bitmap>, String> {
        if let Some(rx) = &mut self.frames {
            rx.borrow_and_update().clone()
        } else {
            Ok(None)
        }
    }
    pub(crate) fn downgrade(&self) -> std::sync::Weak<MpvHandle> {
        Arc::downgrade(&self.handle)
    }
    pub fn video(&self) -> bool {
        self.frames.is_some()
    }
    pub fn property(&self, key: &str) -> String {
        self.handle.get_property_string(key).unwrap_or_default()
    }
    pub fn set(&self, key: &str, value: &str) -> Result<(), String> {
        self.handle.set_property_string(key, value)
    }
    pub fn tracks(&self, kind: &str) -> Vec<(String, String)> {
        let mut choices = vec![("no".to_string(), "关闭".to_string())];
        let count = self
            .property("track-list/count")
            .parse::<u32>()
            .unwrap_or_default()
            .min(256);
        for i in 0..count {
            let get = |prop: &str| self.property(&format!("track-list/{i}/{prop}"));
            if get("type") == kind {
                let id = get("id");
                let name = [get("title"), get("lang"), get("codec")]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · ");
                choices.push((id.clone(), format!("{id}  {name}")));
            }
        }
        choices
    }
    pub fn add_subtitle(&self, path: &str) -> Result<(), String> {
        self.handle.command_async(0, &["sub-add", path, "select"])
    }
    pub fn seek_to(&self, time: f64) -> Result<(), String> {
        self.handle
            .command_async(0, &["seek", &time.to_string(), "absolute+exact"])
    }
    pub fn ended(&mut self) -> Result<bool, String> {
        while let Some(event) = self.handle.wait_event(0.) {
            match event {
                OwnedMpvEvent::FileLoaded => {
                    self.ready = true;
                    if self.resume > 0 {
                        self.seek_to(self.resume as f64)?;
                        self.resume = 0;
                    }
                    for (file, title) in &self.subtitles {
                        if let Some(path) = file.path().to_str() {
                            self.handle
                                .command_async(0, &["sub-add", path, "auto", title])?;
                        }
                    }
                }
                OwnedMpvEvent::EndFile { error: Some(e), .. } => return Err(e),
                OwnedMpvEvent::EndFile { .. } | OwnedMpvEvent::Shutdown => return Ok(true),
                _ => (),
            }
        }
        Ok(false)
    }
    pub fn toggle(&mut self) -> Result<(), String> {
        self.handle.set_property_flag("pause", !self.paused)?;
        self.paused = !self.paused;
        Ok(())
    }
    pub fn seek(&self, delta: i32) -> Result<(), String> {
        self.handle
            .command_async(0, &["seek", &delta.to_string(), "relative"])
    }
    pub fn seconds(&self, key: &str) -> u64 {
        self.handle
            .get_property_string(key)
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or_default() as u64
    }
}

// All render-context calls stay on one thread. A slow window only retains the latest frame.
fn render_video(
    handle: Arc<MpvHandle>,
    path: &str,
    tx: &watch::Sender<Result<Option<Bitmap>, String>>,
) -> Result<(), String> {
    let thread = std::thread::current();
    unsafe extern "C" fn notify(data: *mut std::ffi::c_void) {
        // SAFETY: the thread handle is kept alive until the callback is unregistered below.
        unsafe { (&*data.cast::<std::thread::Thread>()).unpark() };
    }
    // Drop the context before the callback data on all return paths.
    let mut renderer = MpvRenderContext::software(handle.clone())?;
    unsafe {
        renderer.set_update_callback(Some(notify), std::ptr::from_ref(&thread).cast_mut().cast())
    };
    handle.command(&["loadfile", path, "replace"])?;
    let mut dimensions = (960, 540);
    while !tx.is_closed() {
        std::thread::park_timeout(Duration::from_millis(100));
        if renderer.update() & MPV_RENDER_UPDATE_FRAME == 0 {
            continue;
        }
        if let Some(aspect) = handle
            .get_property_string("video-params/aspect")
            .and_then(|s| s.parse::<f32>().ok())
            .filter(|v| *v > 0.)
        {
            let h = (1280. / aspect).min(720.);
            dimensions = ((h * aspect).round() as u32, h.round() as u32);
        }
        let (w, h) = dimensions;
        let pixels = renderer.render(w, h)?;
        if tx.send(Ok(Bitmap::from_rgba(w, h, pixels))).is_err() {
            break;
        }
        renderer.report_swap();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn software_video_produces_opaque_red_frame() {
        if MpvLibrary::global().is_err()
            || std::process::Command::new("ffmpeg")
                .arg("-version")
                .output()
                .is_err()
        {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.mkv");
        assert!(
            std::process::Command::new("ffmpeg")
                .args([
                    "-loglevel",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "color=red:s=160x90:d=2",
                    "-c:v",
                    "ffv1"
                ])
                .arg(&path)
                .status()
                .unwrap()
                .success()
        );
        let mut player = Player::open("test".into(), path.to_str().unwrap(), true).unwrap();
        let rx = player.frames.as_mut().unwrap();
        tokio::time::timeout(Duration::from_secs(8), async {
            loop {
                rx.changed().await.unwrap();
                if let Some(bitmap) = rx.borrow_and_update().as_ref().unwrap() {
                    let rgba = bitmap.rgba();
                    let [r, g, b, a] = rgba.as_chunks::<4>().0[rgba.len() / 8];
                    if r > 200 && g < 50 && b < 50 && a == 255 {
                        break;
                    }
                }
            }
        })
        .await
        .expect("no decoded video frame");
    }
}
