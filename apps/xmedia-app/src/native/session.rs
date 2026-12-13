//! The transport controls hold only a weak player reference. Playback and seeking
//! continue to work when the platform suspends window redraws.
use super::Player;
use crate::mpv::ffi::MpvHandle;
use cpui::Waker;
use std::sync::{Mutex, Weak};

struct Target {
    handle: Weak<MpvHandle>,
    wake: Waker,
    next: i32,
}
static ACTIVE: Mutex<Option<Target>> = Mutex::new(None);
fn command(action: i32, position: f64) {
    let Ok(mut guard) = ACTIVE.lock() else { return };
    let Some(target) = guard.as_mut() else { return };
    let Some(handle) = target.handle.upgrade() else {
        return;
    };
    let _ = match action {
        1 | 2 => handle.set_property_flag("pause", action == 2),
        3 => handle.command_async(0, &["cycle", "pause"]),
        4..=6 => {
            if action == 6 {
                let _ = handle.set_property_flag("pause", true);
            }
            target.next = action;
            Ok(())
        }
        7 => handle.command_async(0, &["seek", &position.to_string(), "absolute+exact"]),
        8 => handle.command_async(0, &["seek", &position.to_string(), "relative"]),
        _ => return,
    };
    target.wake.wake();
}
pub fn take() -> i32 {
    ACTIVE
        .lock()
        .ok()
        .and_then(|mut guard| guard.as_mut().map(|t| std::mem::take(&mut t.next)))
        .unwrap_or_default()
}

#[derive(Default)]
pub struct Session {
    #[cfg(not(target_os = "android"))]
    controls: Option<souvlaki::MediaControls>,
    #[cfg(target_os = "android")]
    app: Option<cpui::AndroidApp>,
    last: Option<(String, bool, u64, u64, bool)>,
}
impl Session {
    pub fn update(
        &mut self,
        player: Option<&Player>,
        wake: Waker,
        position: u64,
        duration: u64,
        #[cfg(target_os = "android")] android: &cpui::AndroidApp,
    ) {
        #[cfg(target_os = "android")]
        if self.app.is_none() {
            self.app = Some(android.clone());
        }
        let Some(player) = player else {
            self.clear();
            return;
        };
        let handle = player.downgrade();
        if let Ok(mut active) = ACTIVE.lock()
            && !active.as_ref().is_some_and(|t| t.handle.ptr_eq(&handle))
        {
            *active = Some(Target {
                handle,
                wake,
                next: 0,
            });
            self.last = None;
        }
        #[cfg(target_os = "android")]
        let has_art = !player.metadata.thumbnail.is_empty();
        #[cfg(not(target_os = "android"))]
        let has_art = false;
        let snapshot = (
            player.title.clone(),
            player.paused,
            position,
            duration,
            has_art,
        );
        if self.last.as_ref() == Some(&snapshot) {
            return;
        }
        #[cfg(target_os = "android")]
        self.publish(Some(player), position, duration);
        #[cfg(not(target_os = "android"))]
        {
            use souvlaki::{MediaMetadata, MediaPlayback, MediaPosition};
            use std::time::Duration;
            if self.controls.is_none() && self.last.is_none() {
                self.controls = attach();
            }
            if let Some(controls) = &mut self.controls {
                if self
                    .last
                    .as_ref()
                    .is_none_or(|old| old.0 != snapshot.0 || old.3 != duration)
                {
                    let _ = controls.set_metadata(MediaMetadata {
                        title: Some(&player.title),
                        artist: Some(&player.metadata.artist),
                        duration: Some(Duration::from_secs(duration)),
                        ..Default::default()
                    });
                }
                let progress = Some(MediaPosition(Duration::from_secs(position)));
                let _ = controls.set_playback(if player.paused {
                    MediaPlayback::Paused { progress }
                } else {
                    MediaPlayback::Playing { progress }
                });
            }
        }
        self.last = Some(snapshot);
    }
    fn clear(&mut self) {
        if self.last.take().is_none() {
            return;
        }
        if let Ok(mut active) = ACTIVE.lock() {
            *active = None;
        }
        #[cfg(target_os = "android")]
        self.publish(None, 0, 0);
        #[cfg(not(target_os = "android"))]
        if let Some(mut controls) = self.controls.take() {
            let _ = controls.set_playback(souvlaki::MediaPlayback::Stopped);
        }
    }
    #[cfg(target_os = "android")]
    fn publish(&self, player: Option<&Player>, position: u64, duration: u64) {
        let title = player.map_or("", |p| p.title.as_str());
        let artist = player.map_or("", |p| p.metadata.artist.as_str());
        let playing = player.is_some_and(|p| !p.paused);
        // Null keeps the current cover. Empty bytes explicitly clear it on track change.
        let changed = player.is_some_and(|p| {
            self.last
                .as_ref()
                .is_none_or(|s| s.4 == p.metadata.thumbnail.is_empty())
        });
        use jni::objects::{JObject, JValue};
        let Some(app) = &self.app else { return };
        // The VM and Activity are owned by AndroidApp. Release local references on every update.
        let Ok(vm) = (unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) }) else {
            return;
        };
        let Ok(mut env) = vm.attach_current_thread() else {
            return;
        };
        let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
        let Ok(text) = env.new_string(title) else {
            return;
        };
        let text = env.auto_local(text);
        let Ok(artist) = env.new_string(artist) else {
            return;
        };
        let artist = env.auto_local(artist);
        let art = if let Some(p) = player.filter(|_| changed) {
            let Ok(bytes) = env.byte_array_from_slice(&p.metadata.thumbnail) else {
                return;
            };
            JObject::from(bytes)
        } else {
            JObject::null()
        };
        let art = env.auto_local(art);
        if env
            .call_method(
                &activity,
                "mediaState",
                "(Ljava/lang/String;Ljava/lang/String;[BZJJ)V",
                &[
                    JValue::Object(&text),
                    JValue::Object(&artist),
                    JValue::Object(&art),
                    JValue::Bool(playing.into()),
                    JValue::Long((position * 1000) as i64),
                    JValue::Long((duration * 1000) as i64),
                ],
            )
            .is_err()
        {
            let _ = env.exception_clear();
        }
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.clear();
    }
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
extern "system" fn Java_app_xmedia_client_PlaybackService_transport(
    _: jni::JNIEnv<'_>,
    _: jni::objects::JClass<'_>,
    action: i32,
    position: i64,
) {
    command(action, position as f64 / 1000.);
}

#[cfg(not(target_os = "android"))]
fn attach() -> Option<souvlaki::MediaControls> {
    use souvlaki::{MediaControlEvent as Event, MediaControls, PlatformConfig, SeekDirection};
    #[cfg(windows)]
    let hwnd = {
        let h = unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow() };
        if h.is_null() {
            return None;
        }
        Some(h)
    };
    #[cfg(not(windows))]
    let hwnd = None;
    let mut controls = MediaControls::new(PlatformConfig {
        display_name: "XMedia",
        dbus_name: "XMedia",
        hwnd,
    })
    .ok()?;
    controls
        .attach(|event| match event {
            Event::Play => command(1, 0.),
            Event::Pause => command(2, 0.),
            Event::Toggle => command(3, 0.),
            Event::Previous => command(4, 0.),
            Event::Next => command(5, 0.),
            Event::Stop => command(6, 0.),
            Event::SetPosition(p) => command(7, p.0.as_secs_f64()),
            Event::Seek(dir) => command(
                8,
                if dir == SeekDirection::Forward {
                    10.
                } else {
                    -10.
                },
            ),
            Event::SeekBy(dir, d) => command(
                8,
                if dir == SeekDirection::Forward {
                    d.as_secs_f64()
                } else {
                    -d.as_secs_f64()
                },
            ),
            _ => (),
        })
        .ok()?;
    Some(controls)
}
