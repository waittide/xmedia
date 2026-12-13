//! File imports use app-owned copies. Folder grants are never temporary files.
use cpui::Waker;
use std::{path::PathBuf, sync::Mutex};

static FOLDER: Mutex<Option<Result<String, String>>> = Mutex::new(None);
pub fn take_folder() -> Option<Result<String, String>> {
    FOLDER.lock().ok()?.take()
}
fn selected_folder(path: String, error: String) {
    let result = if !error.is_empty() {
        Err(error)
    } else if path.is_empty() {
        return;
    } else {
        Ok(path)
    };
    if let Ok(mut folder) = FOLDER.lock() {
        *folder = Some(result);
    }
    if let Ok(state) = PICKER.lock()
        && let Some(w) = &state.wake
    {
        w.wake();
    }
}
#[cfg(target_os = "android")]
pub fn pick_folder(app: &cpui::AndroidApp) -> anyhow::Result<()> {
    // Both handles belong to the activity for the lifetime of AndroidApp.
    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) }?;
    let mut env = vm.attach_current_thread()?;
    let activity = unsafe { jni::objects::JObject::from_raw(app.activity_as_ptr().cast()) };
    env.call_method(&activity, "pickFolder", "()V", &[])?;
    Ok(())
}
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
extern "system" fn Java_app_xmedia_client_MainActivity_selectedFolder(
    mut env: jni::JNIEnv<'_>,
    _: jni::objects::JClass<'_>,
    path: jni::objects::JString<'_>,
    error: jni::objects::JString<'_>,
) {
    let path = env.get_string(&path).map(String::from).unwrap_or_default();
    let error = env.get_string(&error).map(String::from).unwrap_or_default();
    selected_folder(path, error);
}
#[cfg(target_os = "android")]
pub fn write_media(
    app: &cpui::AndroidApp,
    tree: &str,
    path: &std::path::Path,
    relative: &std::path::Path,
) -> anyhow::Result<()> {
    use jni::objects::{JObject, JString, JValue};
    // The worker holds an AndroidApp clone. Local string references are released
    // for each write, even on a permanently attached worker thread.
    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) }?;
    let mut env = vm.attach_current_thread()?;
    let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
    env.with_local_frame(8, |env| -> anyhow::Result<()> {
        let tree = env.new_string(tree)?;
        let file = env.new_string(path.to_string_lossy())?;
        let rel = env.new_string(relative.to_string_lossy())?;
        let result = env.call_method(
            &activity,
            "writeMedia",
            "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
            &[
                JValue::Object(&tree),
                JValue::Object(&file),
                JValue::Object(&rel),
            ],
        );
        if env.exception_check()? {
            env.exception_clear()?;
            anyhow::bail!("无法访问系统目录，请重新选择");
        }
        let error = JString::from(result?.l()?);
        let error: String = env.get_string(&error)?.into();
        anyhow::ensure!(error.is_empty(), "{error}");
        Ok(())
    })
}
#[cfg(target_os = "ios")]
pub fn pick_folder() {
    unsafe extern "C" {
        fn xmedia_pick_folder();
    }
    unsafe { xmedia_pick_folder() };
}
#[cfg(target_os = "ios")]
#[unsafe(no_mangle)]
extern "C" fn xmedia_folder_selected(
    path: *const std::ffi::c_char,
    error: *const std::ffi::c_char,
) {
    // UIKit supplies valid non-null C strings during the callback.
    let copy = |p| {
        unsafe { std::ffi::CStr::from_ptr(p) }
            .to_string_lossy()
            .into_owned()
    };
    selected_folder(copy(path), copy(error));
}

pub enum Pick {
    Media(PathBuf),
    Font(PathBuf),
}
#[derive(Default)]
struct Selection {
    wake: Option<Waker>,
    result: Option<Result<Pick, String>>,
}
static PICKER: Mutex<Selection> = Mutex::new(Selection {
    wake: None,
    result: None,
});

pub fn register(wake: Waker) {
    if let Ok(mut state) = PICKER.lock() {
        state.wake = Some(wake);
    }
}
pub fn take() -> Option<Result<Pick, String>> {
    PICKER.lock().ok()?.result.take()
}
fn finish(path: String, error: String, font: bool) {
    if let Ok(mut state) = PICKER.lock() {
        state.result = if !error.is_empty() {
            Some(Err(error))
        } else if !path.is_empty() {
            Some(Ok(if font {
                Pick::Font(path.into())
            } else {
                Pick::Media(path.into())
            }))
        } else {
            None
        };
        if let Some(w) = state.wake.as_ref() {
            w.wake();
        }
    }
}

#[cfg(target_os = "android")]
pub fn pick(wake: Waker, app: &cpui::AndroidApp, font: bool) -> anyhow::Result<()> {
    PICKER.lock().unwrap().wake = Some(wake);
    // The VM and borrowed Activity reference are valid for the lifetime of AndroidApp.
    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) }?;
    let mut env = vm.attach_current_thread()?;
    let activity = unsafe { jni::objects::JObject::from_raw(app.activity_as_ptr().cast()) };
    env.call_method(
        &activity,
        if font { "pickFont" } else { "pickMedia" },
        "()V",
        &[],
    )?;
    Ok(())
}
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
extern "system" fn Java_app_xmedia_client_MainActivity_selected(
    mut env: jni::JNIEnv<'_>,
    _: jni::objects::JClass<'_>,
    path: jni::objects::JString<'_>,
    error: jni::objects::JString<'_>,
) {
    let path = env.get_string(&path).map(String::from).unwrap_or_default();
    let error = env.get_string(&error).map(String::from).unwrap_or_default();
    finish(path, error, false);
}
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
extern "system" fn Java_app_xmedia_client_MainActivity_selectedFont(
    mut env: jni::JNIEnv<'_>,
    _: jni::objects::JClass<'_>,
    path: jni::objects::JString<'_>,
    error: jni::objects::JString<'_>,
) {
    let path = env.get_string(&path).map(String::from).unwrap_or_default();
    let error = env.get_string(&error).map(String::from).unwrap_or_default();
    finish(path, error, true);
}
#[cfg(target_os = "android")]
pub fn reduce_motion(app: &cpui::AndroidApp) -> anyhow::Result<bool> {
    // Both handles belong to the activity and remain live during android_main.
    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) }?;
    let mut env = vm.attach_current_thread()?;
    let activity = unsafe { jni::objects::JObject::from_raw(app.activity_as_ptr().cast()) };
    Ok(env
        .call_method(&activity, "reduceMotion", "()Z", &[])?
        .z()?)
}
#[cfg(target_os = "ios")]
pub fn reduce_motion() -> bool {
    unsafe extern "C" {
        fn xmedia_reduce_motion() -> bool;
    }
    // UIKit initializes the app on the main thread before calling Rust.
    unsafe { xmedia_reduce_motion() }
}
#[cfg(target_os = "android")]
pub fn paths(app: &cpui::AndroidApp, method: &str) -> anyhow::Result<Vec<PathBuf>> {
    // Both handles belong to the activity and remain live during android_main.
    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) }?;
    let mut env = vm.attach_current_thread()?;
    let activity = unsafe { jni::objects::JObject::from_raw(app.activity_as_ptr().cast()) };
    let obj = env
        .call_method(&activity, method, "()Ljava/lang/String;", &[])?
        .l()?;
    let value = env.auto_local(jni::objects::JString::from(obj));
    let text: String = env.get_string(&value)?.into();
    Ok(text
        .lines()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect())
}
#[cfg(target_os = "ios")]
pub fn pick(wake: Waker, font: bool) {
    PICKER.lock().unwrap().wake = Some(wake);
    unsafe extern "C" {
        fn xmedia_pick(font: bool);
    }
    // CPUI invokes ui() on UIKit's main thread.
    unsafe { xmedia_pick(font) };
}
#[cfg(target_os = "ios")]
#[unsafe(no_mangle)]
extern "C" fn xmedia_selected(path: *const std::ffi::c_char, error: *const std::ffi::c_char) {
    // main.m supplies two non-null, NUL-terminated strings valid throughout the call.
    let copy = |p| {
        unsafe { std::ffi::CStr::from_ptr(p) }
            .to_string_lossy()
            .into_owned()
    };
    finish(copy(path), copy(error), false);
}
#[cfg(target_os = "ios")]
#[unsafe(no_mangle)]
extern "C" fn xmedia_font_selected(path: *const std::ffi::c_char, error: *const std::ffi::c_char) {
    // UIKit supplies non-null UTF-8 strings valid during the callback.
    let copy = |s| {
        unsafe { std::ffi::CStr::from_ptr(s) }
            .to_string_lossy()
            .into_owned()
    };
    finish(copy(path), copy(error), true);
}

#[cfg(target_os = "android")]
pub static BACK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(target_os = "android")]
pub static BACK_TARGET: Mutex<Option<Waker>> = Mutex::new(None);
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
extern "system" fn Java_app_xmedia_client_MainActivity_goBack(
    _: jni::JNIEnv<'_>,
    _: jni::objects::JClass<'_>,
) -> jni::sys::jboolean {
    if let Ok(guard) = BACK_TARGET.lock()
        && let Some(waker) = guard.as_ref()
    {
        BACK.store(true, std::sync::atomic::Ordering::Release);
        waker.wake();
        return 1;
    }
    0
}
