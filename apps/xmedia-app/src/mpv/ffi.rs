use std::ffi::{CStr, CString, c_char, c_double, c_int, c_void};
use std::path::PathBuf;
use std::ptr::{self, NonNull};
use std::sync::{Arc, OnceLock};

use libloading::Library;

#[repr(C)]
pub struct mpv_handle {
    _private: [u8; 0],
}

#[repr(C)]
pub struct mpv_render_context {
    _private: [u8; 0],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum MpvFormat {
    None = 0,
    String = 1,
    OsdString = 2,
    Flag = 3,
    Int64 = 4,
    Double = 5,
}

pub const MPV_EVENT_NONE: c_int = 0;
pub const MPV_EVENT_SHUTDOWN: c_int = 1;
pub const MPV_EVENT_START_FILE: c_int = 6;
pub const MPV_EVENT_END_FILE: c_int = 7;
pub const MPV_EVENT_FILE_LOADED: c_int = 8;
pub const MPV_EVENT_SEEK: c_int = 20;
pub const MPV_EVENT_PLAYBACK_RESTART: c_int = 21;
pub const MPV_EVENT_PROPERTY_CHANGE: c_int = 22;

pub const MPV_END_FILE_REASON_EOF: c_int = 0;
pub const MPV_END_FILE_REASON_STOP: c_int = 2;
pub const MPV_END_FILE_REASON_QUIT: c_int = 3;
pub const MPV_END_FILE_REASON_ERROR: c_int = 4;

#[allow(dead_code)]
pub const MPV_RENDER_PARAM_INVALID: c_int = 0;
#[allow(dead_code)]
pub const MPV_RENDER_PARAM_API_TYPE: c_int = 1;
#[allow(dead_code)]
pub const MPV_RENDER_PARAM_OPENGL_INIT_PARAMS: c_int = 2;
#[allow(dead_code)]
pub const MPV_RENDER_PARAM_OPENGL_FBO: c_int = 3;
#[allow(dead_code)]
pub const MPV_RENDER_PARAM_FLIP_Y: c_int = 4;
#[allow(dead_code)]
pub const MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME: c_int = 12;
#[allow(dead_code)]
pub const MPV_RENDER_UPDATE_FRAME: u64 = 1 << 0;

#[repr(C)]
struct MpvEventRaw {
    event_id: c_int,
    error: c_int,
    reply_userdata: u64,
    data: *mut c_void,
}

#[repr(C)]
struct MpvEventPropertyRaw {
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct MpvEventEndFileRaw {
    reason: c_int,
    error: c_int,
    playlist_entry_id: i64,
    playlist_insert_id: i64,
    playlist_insert_num_entries: c_int,
}

#[repr(C)]
#[allow(dead_code)]
pub struct MpvRenderParam {
    pub param_type: c_int,
    pub data: *mut c_void,
}

#[repr(C)]
#[allow(dead_code)]
pub struct MpvOpenGlInitParams {
    pub get_proc_address: Option<unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void>,
    pub get_proc_address_ctx: *mut c_void,
}

#[repr(C)]
#[allow(dead_code)]
pub struct MpvOpenGlFbo {
    pub fbo: c_int,
    pub w: c_int,
    pub h: c_int,
    pub internal_format: c_int,
}

#[derive(Debug, Clone)]
pub enum MpvPropertyValue {
    None,
    String(String),
    Flag(bool),
    Int64(i64),
    Double(f64),
}

#[derive(Debug, Clone)]
pub enum OwnedMpvEvent {
    Shutdown,
    StartFile,
    FileLoaded,
    EndFile {
        reason: c_int,
        error: Option<String>,
    },
    Seek,
    PlaybackRestart,
    PropertyChange {
        name: String,
        value: MpvPropertyValue,
    },
    Other,
}

type FnClientApiVersion = unsafe extern "C" fn() -> u64;
type FnErrorString = unsafe extern "C" fn(c_int) -> *const c_char;
type FnFree = unsafe extern "C" fn(*mut c_void);
type FnCreate = unsafe extern "C" fn() -> *mut mpv_handle;
type FnInitialize = unsafe extern "C" fn(*mut mpv_handle) -> c_int;
type FnTerminateDestroy = unsafe extern "C" fn(*mut mpv_handle);
type FnSetOption =
    unsafe extern "C" fn(*mut mpv_handle, *const c_char, c_int, *mut c_void) -> c_int;
type FnSetOptionString =
    unsafe extern "C" fn(*mut mpv_handle, *const c_char, *const c_char) -> c_int;
type FnCommand = unsafe extern "C" fn(*mut mpv_handle, *const *const c_char) -> c_int;
type FnCommandAsync = unsafe extern "C" fn(*mut mpv_handle, u64, *const *const c_char) -> c_int;
type FnSetProperty =
    unsafe extern "C" fn(*mut mpv_handle, *const c_char, c_int, *mut c_void) -> c_int;
type FnSetPropertyString =
    unsafe extern "C" fn(*mut mpv_handle, *const c_char, *const c_char) -> c_int;
type FnGetPropertyString = unsafe extern "C" fn(*mut mpv_handle, *const c_char) -> *mut c_char;
type FnObserveProperty = unsafe extern "C" fn(*mut mpv_handle, u64, *const c_char, c_int) -> c_int;
type FnWaitEvent = unsafe extern "C" fn(*mut mpv_handle, c_double) -> *mut MpvEventRaw;
type FnWakeup = unsafe extern "C" fn(*mut mpv_handle);

type FnRenderContextCreate = unsafe extern "C" fn(
    *mut *mut mpv_render_context,
    *mut mpv_handle,
    *mut MpvRenderParam,
) -> c_int;
type FnRenderContextSetUpdateCallback = unsafe extern "C" fn(
    *mut mpv_render_context,
    Option<unsafe extern "C" fn(*mut c_void)>,
    *mut c_void,
);
type FnRenderContextUpdate = unsafe extern "C" fn(*mut mpv_render_context) -> u64;
type FnRenderContextRender =
    unsafe extern "C" fn(*mut mpv_render_context, *mut MpvRenderParam) -> c_int;
type FnRenderContextReportSwap = unsafe extern "C" fn(*mut mpv_render_context);
type FnRenderContextFree = unsafe extern "C" fn(*mut mpv_render_context);

pub struct MpvLibrary {
    _library: Library,
    pub loaded_from: String,
    pub api_version: u64,
    error_string: FnErrorString,
    free: FnFree,
    create: FnCreate,
    initialize: FnInitialize,
    terminate_destroy: FnTerminateDestroy,
    set_option: FnSetOption,
    set_option_string: FnSetOptionString,
    command: FnCommand,
    command_async: FnCommandAsync,
    set_property: FnSetProperty,
    set_property_string: FnSetPropertyString,
    get_property_string: FnGetPropertyString,
    observe_property: FnObserveProperty,
    wait_event: FnWaitEvent,
    wakeup: FnWakeup,
    render_context_create: Option<FnRenderContextCreate>,
    render_context_set_update_callback: Option<FnRenderContextSetUpdateCallback>,
    render_context_update: Option<FnRenderContextUpdate>,
    render_context_render: Option<FnRenderContextRender>,
    render_context_report_swap: Option<FnRenderContextReportSwap>,
    render_context_free: Option<FnRenderContextFree>,
}

// SAFETY: libloading::Library and resolved C function pointers are immutable after load.
unsafe impl Send for MpvLibrary {}
unsafe impl Sync for MpvLibrary {}

#[cfg(unix)]
fn ensure_c_numeric_locale() {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    const LC_NUMERIC: c_int = 1;
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd",
        target_os = "dragonfly"
    ))]
    const LC_NUMERIC: c_int = 4;

    unsafe extern "C" {
        fn setlocale(category: c_int, locale: *const c_char) -> *const c_char;
    }
    // libmpv requires LC_NUMERIC == "C" (GTK3 changes process locale on startup).
    unsafe {
        setlocale(LC_NUMERIC, c"C".as_ptr());
    }
}

#[cfg(not(unix))]
fn ensure_c_numeric_locale() {}

fn candidate_library_paths() -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(explicit) = std::env::var("XMEDIA_LIBMPV_PATH") {
        let trimmed = explicit.trim();
        if !trimmed.is_empty() {
            out.push(trimmed.to_string());
        }
    }

    let exe_dir: Option<PathBuf> = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()));

    #[cfg(windows)]
    {
        if let Some(dir) = &exe_dir {
            for name in ["libmpv-2.dll", "mpv-2.dll", "resources\\libmpv-2.dll"] {
                out.push(dir.join(name).to_string_lossy().to_string());
            }
        }
        out.push("libmpv-2.dll".to_string());
        out.push("mpv-2.dll".to_string());
    }

    #[cfg(target_os = "macos")]
    {
        if let Some(dir) = &exe_dir {
            for rel in [
                "../Frameworks/Libmpv.framework/Libmpv",
                "../Frameworks/libmpv.2.dylib",
                "../Frameworks/libmpv.dylib",
                "libmpv.2.dylib",
            ] {
                out.push(dir.join(rel).to_string_lossy().to_string());
            }
        }
        out.push("/opt/homebrew/lib/libmpv.2.dylib".to_string());
        out.push("/usr/local/lib/libmpv.2.dylib".to_string());
        out.push("libmpv.2.dylib".to_string());
        out.push("libmpv.dylib".to_string());
    }

    #[cfg(target_os = "android")]
    {
        out.push("libmpv.so".to_string());
        out.push("libmpv.so.2".to_string());
    }

    #[cfg(all(
        unix,
        not(target_os = "macos"),
        not(target_os = "ios"),
        not(target_os = "android")
    ))]
    {
        if let Some(dir) = &exe_dir {
            for rel in ["libmpv.so.2", "../lib/libmpv.so.2", "libmpv.so"] {
                out.push(dir.join(rel).to_string_lossy().to_string());
            }
        }
        out.push("libmpv.so.2".to_string());
        out.push("libmpv.so".to_string());
    }

    #[cfg(target_os = "ios")]
    {
        out.push("@rpath/Libmpv.framework/Libmpv".to_string());
        out.push("@executable_path/Frameworks/Libmpv.framework/Libmpv".to_string());
        out.push("Libmpv.framework/Libmpv".to_string());
        out.push("libmpv.2.dylib".to_string());
    }

    out
}

impl MpvLibrary {
    pub fn global() -> Result<Arc<Self>, String> {
        static CACHE: OnceLock<Result<Arc<MpvLibrary>, String>> = OnceLock::new();
        CACHE.get_or_init(Self::load_uncached).clone()
    }

    fn load_uncached() -> Result<Arc<Self>, String> {
        let mut last_err = String::from("no candidate libmpv library paths");
        for candidate in candidate_library_paths() {
            match unsafe { Library::new(&candidate) } {
                Ok(lib) => match Self::from_library(lib, candidate.clone()) {
                    Ok(wrapped) => return Ok(Arc::new(wrapped)),
                    Err(err) => {
                        last_err = format!("{candidate}: {err}");
                    }
                },
                Err(err) => {
                    last_err = format!("{candidate}: {err}");
                }
            }
        }
        Err(format!("failed to load libmpv: {last_err}"))
    }

    fn from_library(library: Library, loaded_from: String) -> Result<Self, String> {
        unsafe {
            let client_api_version: FnClientApiVersion = *library
                .get(b"mpv_client_api_version\0")
                .map_err(|e| e.to_string())?;
            let api_version = client_api_version();
            let error_string: FnErrorString = *library
                .get(b"mpv_error_string\0")
                .map_err(|e| e.to_string())?;
            let free: FnFree = *library.get(b"mpv_free\0").map_err(|e| e.to_string())?;
            let create: FnCreate = *library.get(b"mpv_create\0").map_err(|e| e.to_string())?;
            let initialize: FnInitialize = *library
                .get(b"mpv_initialize\0")
                .map_err(|e| e.to_string())?;
            let terminate_destroy: FnTerminateDestroy = *library
                .get(b"mpv_terminate_destroy\0")
                .map_err(|e| e.to_string())?;
            let set_option: FnSetOption = *library
                .get(b"mpv_set_option\0")
                .map_err(|e| e.to_string())?;
            let set_option_string: FnSetOptionString = *library
                .get(b"mpv_set_option_string\0")
                .map_err(|e| e.to_string())?;
            let command: FnCommand = *library.get(b"mpv_command\0").map_err(|e| e.to_string())?;
            let command_async: FnCommandAsync = *library
                .get(b"mpv_command_async\0")
                .map_err(|e| e.to_string())?;
            let set_property: FnSetProperty = *library
                .get(b"mpv_set_property\0")
                .map_err(|e| e.to_string())?;
            let set_property_string: FnSetPropertyString = *library
                .get(b"mpv_set_property_string\0")
                .map_err(|e| e.to_string())?;
            let get_property_string: FnGetPropertyString = *library
                .get(b"mpv_get_property_string\0")
                .map_err(|e| e.to_string())?;
            let observe_property: FnObserveProperty = *library
                .get(b"mpv_observe_property\0")
                .map_err(|e| e.to_string())?;
            let wait_event: FnWaitEvent = *library
                .get(b"mpv_wait_event\0")
                .map_err(|e| e.to_string())?;
            let wakeup: FnWakeup = *library.get(b"mpv_wakeup\0").map_err(|e| e.to_string())?;

            let render_context_create = library
                .get::<FnRenderContextCreate>(b"mpv_render_context_create\0")
                .ok()
                .map(|s| *s);
            let render_context_set_update_callback = library
                .get::<FnRenderContextSetUpdateCallback>(
                    b"mpv_render_context_set_update_callback\0",
                )
                .ok()
                .map(|s| *s);
            let render_context_update = library
                .get::<FnRenderContextUpdate>(b"mpv_render_context_update\0")
                .ok()
                .map(|s| *s);
            let render_context_render = library
                .get::<FnRenderContextRender>(b"mpv_render_context_render\0")
                .ok()
                .map(|s| *s);
            let render_context_report_swap = library
                .get::<FnRenderContextReportSwap>(b"mpv_render_context_report_swap\0")
                .ok()
                .map(|s| *s);
            let render_context_free = library
                .get::<FnRenderContextFree>(b"mpv_render_context_free\0")
                .ok()
                .map(|s| *s);

            Ok(Self {
                _library: library,
                loaded_from,
                api_version,
                error_string,
                free,
                create,
                initialize,
                terminate_destroy,
                set_option,
                set_option_string,
                command,
                command_async,
                set_property,
                set_property_string,
                get_property_string,
                observe_property,
                wait_event,
                wakeup,
                render_context_create,
                render_context_set_update_callback,
                render_context_update,
                render_context_render,
                render_context_report_swap,
                render_context_free,
            })
        }
    }

    pub fn has_render_api(&self) -> bool {
        self.render_context_create.is_some()
            && self.render_context_set_update_callback.is_some()
            && self.render_context_update.is_some()
            && self.render_context_render.is_some()
            && self.render_context_report_swap.is_some()
            && self.render_context_free.is_some()
    }

    pub fn format_error(&self, code: c_int) -> String {
        let ptr = unsafe { (self.error_string)(code) };
        if ptr.is_null() {
            format!("mpv error {code}")
        } else {
            unsafe { CStr::from_ptr(ptr) }
                .to_string_lossy()
                .into_owned()
        }
    }

    pub fn version_string(&self) -> String {
        let major = self.api_version >> 16;
        let minor = self.api_version & 0xffff;
        format!("{major}.{minor}")
    }
}

pub struct MpvHandle {
    lib: Arc<MpvLibrary>,
    ptr: NonNull<mpv_handle>,
}

// SAFETY: libmpv client handles are explicitly documented as thread-safe across all client API calls;
// mpv_terminate_destroy runs in Drop only after the final Arc<MpvHandle> reference is released.
unsafe impl Send for MpvHandle {}
unsafe impl Sync for MpvHandle {}

impl MpvHandle {
    pub fn create(lib: Arc<MpvLibrary>) -> Result<Self, String> {
        ensure_c_numeric_locale();
        let raw = unsafe { (lib.create)() };
        let ptr = NonNull::new(raw).ok_or_else(|| "mpv_create returned null".to_string())?;
        Ok(Self { lib, ptr })
    }

    #[allow(dead_code)]
    pub fn library(&self) -> &Arc<MpvLibrary> {
        &self.lib
    }

    pub fn as_ptr(&self) -> *mut mpv_handle {
        self.ptr.as_ptr()
    }

    fn check(&self, code: c_int, context: &str) -> Result<(), String> {
        if code >= 0 {
            Ok(())
        } else {
            Err(format!("{context}: {}", self.lib.format_error(code)))
        }
    }

    pub fn initialize(&self) -> Result<(), String> {
        ensure_c_numeric_locale();
        let code = unsafe { (self.lib.initialize)(self.ptr.as_ptr()) };
        self.check(code, "mpv_initialize")
    }

    pub fn set_option_string(&self, name: &str, value: &str) -> Result<(), String> {
        let c_name = CString::new(name).map_err(|_| format!("invalid option name '{name}'"))?;
        let c_val =
            CString::new(value).map_err(|_| format!("invalid option value for '{name}'"))?;
        let code = unsafe {
            (self.lib.set_option_string)(self.ptr.as_ptr(), c_name.as_ptr(), c_val.as_ptr())
        };
        self.check(code, name)
    }

    #[allow(dead_code)]
    pub fn set_option_int64(&self, name: &str, mut value: i64) -> Result<(), String> {
        let c_name = CString::new(name).map_err(|_| format!("invalid option name '{name}'"))?;
        let code = unsafe {
            (self.lib.set_option)(
                self.ptr.as_ptr(),
                c_name.as_ptr(),
                MpvFormat::Int64 as c_int,
                (&mut value as *mut i64).cast::<c_void>(),
            )
        };
        self.check(code, name)
    }

    pub fn command(&self, args: &[&str]) -> Result<(), String> {
        let c_args: Vec<CString> = args
            .iter()
            .map(|a| CString::new(*a).map_err(|_| "mpv command argument contains NUL".to_string()))
            .collect::<Result<_, _>>()?;
        let mut ptrs: Vec<*const c_char> = c_args.iter().map(|s| s.as_ptr()).collect();
        ptrs.push(ptr::null());
        let code = unsafe { (self.lib.command)(self.ptr.as_ptr(), ptrs.as_ptr()) };
        self.check(code, args.first().copied().unwrap_or("mpv_command"))
    }

    pub fn command_async(&self, reply_userdata: u64, args: &[&str]) -> Result<(), String> {
        let c_args: Vec<CString> = args
            .iter()
            .map(|a| CString::new(*a).map_err(|_| "mpv command argument contains NUL".to_string()))
            .collect::<Result<_, _>>()?;
        let mut ptrs: Vec<*const c_char> = c_args.iter().map(|s| s.as_ptr()).collect();
        ptrs.push(ptr::null());
        let code =
            unsafe { (self.lib.command_async)(self.ptr.as_ptr(), reply_userdata, ptrs.as_ptr()) };
        self.check(code, args.first().copied().unwrap_or("mpv_command_async"))
    }

    pub fn set_property_string(&self, name: &str, value: &str) -> Result<(), String> {
        let c_name = CString::new(name).map_err(|_| format!("invalid property name '{name}'"))?;
        let c_val =
            CString::new(value).map_err(|_| format!("invalid property value for '{name}'"))?;
        let code = unsafe {
            (self.lib.set_property_string)(self.ptr.as_ptr(), c_name.as_ptr(), c_val.as_ptr())
        };
        self.check(code, name)
    }

    pub fn set_property_flag(&self, name: &str, value: bool) -> Result<(), String> {
        let c_name = CString::new(name).map_err(|_| format!("invalid property name '{name}'"))?;
        let mut raw: c_int = if value { 1 } else { 0 };
        let code = unsafe {
            (self.lib.set_property)(
                self.ptr.as_ptr(),
                c_name.as_ptr(),
                MpvFormat::Flag as c_int,
                (&mut raw as *mut c_int).cast::<c_void>(),
            )
        };
        self.check(code, name)
    }

    pub fn set_property_double(&self, name: &str, mut value: f64) -> Result<(), String> {
        let c_name = CString::new(name).map_err(|_| format!("invalid property name '{name}'"))?;
        let code = unsafe {
            (self.lib.set_property)(
                self.ptr.as_ptr(),
                c_name.as_ptr(),
                MpvFormat::Double as c_int,
                (&mut value as *mut f64).cast::<c_void>(),
            )
        };
        self.check(code, name)
    }

    pub fn set_property_int64(&self, name: &str, mut value: i64) -> Result<(), String> {
        let c_name = CString::new(name).map_err(|_| format!("invalid property name '{name}'"))?;
        let code = unsafe {
            (self.lib.set_property)(
                self.ptr.as_ptr(),
                c_name.as_ptr(),
                MpvFormat::Int64 as c_int,
                (&mut value as *mut i64).cast::<c_void>(),
            )
        };
        self.check(code, name)
    }

    pub fn get_property_string(&self, name: &str) -> Option<String> {
        let c_name = CString::new(name).ok()?;
        let raw = unsafe { (self.lib.get_property_string)(self.ptr.as_ptr(), c_name.as_ptr()) };
        if raw.is_null() {
            return None;
        }
        let s = unsafe { CStr::from_ptr(raw) }
            .to_string_lossy()
            .into_owned();
        unsafe { (self.lib.free)(raw.cast::<c_void>()) };
        Some(s)
    }

    pub fn observe_property(
        &self,
        reply_userdata: u64,
        name: &str,
        format: MpvFormat,
    ) -> Result<(), String> {
        let c_name = CString::new(name).map_err(|_| format!("invalid property name '{name}'"))?;
        let code = unsafe {
            (self.lib.observe_property)(
                self.ptr.as_ptr(),
                reply_userdata,
                c_name.as_ptr(),
                format as c_int,
            )
        };
        self.check(code, name)
    }

    pub fn wait_event(&self, timeout_secs: f64) -> Option<OwnedMpvEvent> {
        let ev_ptr = unsafe { (self.lib.wait_event)(self.ptr.as_ptr(), timeout_secs) };
        if ev_ptr.is_null() {
            return None;
        }
        let ev = unsafe { &*ev_ptr };
        match ev.event_id {
            MPV_EVENT_NONE => None,
            MPV_EVENT_SHUTDOWN => Some(OwnedMpvEvent::Shutdown),
            MPV_EVENT_START_FILE => Some(OwnedMpvEvent::StartFile),
            MPV_EVENT_FILE_LOADED => Some(OwnedMpvEvent::FileLoaded),
            MPV_EVENT_SEEK => Some(OwnedMpvEvent::Seek),
            MPV_EVENT_PLAYBACK_RESTART => Some(OwnedMpvEvent::PlaybackRestart),
            MPV_EVENT_END_FILE => {
                if ev.data.is_null() {
                    Some(OwnedMpvEvent::EndFile {
                        reason: MPV_END_FILE_REASON_STOP,
                        error: None,
                    })
                } else {
                    let end = unsafe { &*ev.data.cast::<MpvEventEndFileRaw>() };
                    let error = if end.reason == MPV_END_FILE_REASON_ERROR && end.error < 0 {
                        Some(self.lib.format_error(end.error))
                    } else {
                        None
                    };
                    Some(OwnedMpvEvent::EndFile {
                        reason: end.reason,
                        error,
                    })
                }
            }
            MPV_EVENT_PROPERTY_CHANGE => {
                if ev.data.is_null() {
                    return Some(OwnedMpvEvent::Other);
                }
                let prop = unsafe { &*ev.data.cast::<MpvEventPropertyRaw>() };
                if prop.name.is_null() {
                    return Some(OwnedMpvEvent::Other);
                }
                let name = unsafe { CStr::from_ptr(prop.name) }
                    .to_string_lossy()
                    .into_owned();
                let value = if prop.data.is_null() {
                    MpvPropertyValue::None
                } else {
                    match prop.format {
                        1 | 2 => {
                            let s_ptr = unsafe { *prop.data.cast::<*const c_char>() };
                            if s_ptr.is_null() {
                                MpvPropertyValue::None
                            } else {
                                MpvPropertyValue::String(
                                    unsafe { CStr::from_ptr(s_ptr) }
                                        .to_string_lossy()
                                        .into_owned(),
                                )
                            }
                        }
                        3 => MpvPropertyValue::Flag(unsafe { *prop.data.cast::<c_int>() } != 0),
                        4 => MpvPropertyValue::Int64(unsafe { *prop.data.cast::<i64>() }),
                        5 => MpvPropertyValue::Double(unsafe { *prop.data.cast::<c_double>() }),
                        _ => MpvPropertyValue::None,
                    }
                };
                Some(OwnedMpvEvent::PropertyChange { name, value })
            }
            _ => Some(OwnedMpvEvent::Other),
        }
    }

    pub fn wakeup(&self) {
        unsafe { (self.lib.wakeup)(self.ptr.as_ptr()) };
    }
}

impl Drop for MpvHandle {
    fn drop(&mut self) {
        unsafe { (self.lib.terminate_destroy)(self.ptr.as_ptr()) };
    }
}

#[allow(dead_code)]
pub struct MpvRenderContext {
    lib: Arc<MpvLibrary>,
    // Keep handle alive until after mpv_render_context_free runs.
    _handle: Arc<MpvHandle>,
    ptr: NonNull<mpv_render_context>,
}

// SAFETY: Access to MpvRenderContext is synchronized by the owning platform GL thread.
unsafe impl Send for MpvRenderContext {}
unsafe impl Sync for MpvRenderContext {}

#[allow(dead_code)]
impl MpvRenderContext {
    pub fn create_opengl(
        handle: Arc<MpvHandle>,
        get_proc_address: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
        ctx: *mut c_void,
    ) -> Result<Self, String> {
        let lib = handle.library().clone();
        let create_fn = lib
            .render_context_create
            .ok_or_else(|| "libmpv missing mpv_render_context_create".to_string())?;

        let api_type = c"opengl";
        let mut gl_init = MpvOpenGlInitParams {
            get_proc_address: Some(get_proc_address),
            get_proc_address_ctx: ctx,
        };
        let mut params = [
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_API_TYPE,
                data: api_type.as_ptr() as *mut c_void,
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_OPENGL_INIT_PARAMS,
                data: (&mut gl_init as *mut MpvOpenGlInitParams).cast::<c_void>(),
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_INVALID,
                data: ptr::null_mut(),
            },
        ];

        let mut out_ctx: *mut mpv_render_context = ptr::null_mut();
        let code = unsafe { create_fn(&mut out_ctx, handle.as_ptr(), params.as_mut_ptr()) };
        if code < 0 {
            return Err(format!(
                "mpv_render_context_create failed: {}",
                lib.format_error(code)
            ));
        }
        let ptr = NonNull::new(out_ctx)
            .ok_or_else(|| "mpv_render_context_create returned null".to_string())?;
        Ok(Self {
            lib,
            _handle: handle,
            ptr,
        })
    }

    /// # Safety
    /// The caller must guarantee `ctx` stays valid until the update callback is cleared or the
    /// render context is dropped.
    pub unsafe fn set_update_callback(
        &self,
        cb: Option<unsafe extern "C" fn(*mut c_void)>,
        ctx: *mut c_void,
    ) {
        if let Some(f) = self.lib.render_context_set_update_callback {
            unsafe { f(self.ptr.as_ptr(), cb, ctx) };
        }
    }

    pub fn update(&self) -> u64 {
        self.lib
            .render_context_update
            .map(|f| unsafe { f(self.ptr.as_ptr()) })
            .unwrap_or(0)
    }

    pub fn render_opengl_fbo(
        &self,
        fbo: c_int,
        w: c_int,
        h: c_int,
        flip_y: bool,
    ) -> Result<(), String> {
        let render_fn = self
            .lib
            .render_context_render
            .ok_or_else(|| "libmpv missing mpv_render_context_render".to_string())?;
        let mut fbo_param = MpvOpenGlFbo {
            fbo,
            w,
            h,
            internal_format: 0,
        };
        let mut flip: c_int = if flip_y { 1 } else { 0 };
        let mut block: c_int = 0;
        let mut params = [
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_OPENGL_FBO,
                data: (&mut fbo_param as *mut MpvOpenGlFbo).cast::<c_void>(),
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_FLIP_Y,
                data: (&mut flip as *mut c_int).cast::<c_void>(),
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME,
                data: (&mut block as *mut c_int).cast::<c_void>(),
            },
            MpvRenderParam {
                param_type: MPV_RENDER_PARAM_INVALID,
                data: ptr::null_mut(),
            },
        ];
        let code = unsafe { render_fn(self.ptr.as_ptr(), params.as_mut_ptr()) };
        if code < 0 {
            Err(format!(
                "mpv_render_context_render failed: {}",
                self.lib.format_error(code)
            ))
        } else {
            Ok(())
        }
    }

    pub fn report_swap(&self) {
        if let Some(f) = self.lib.render_context_report_swap {
            unsafe { f(self.ptr.as_ptr()) };
        }
    }
}

impl Drop for MpvRenderContext {
    fn drop(&mut self) {
        unsafe {
            self.set_update_callback(None, ptr::null_mut());
        }
        if let Some(free_fn) = self.lib.render_context_free {
            unsafe { free_fn(self.ptr.as_ptr()) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_system_libmpv_and_initializes_null_instance() {
        let Ok(lib) = MpvLibrary::global() else {
            // Skip gracefully on CI environments without libmpv installed.
            return;
        };
        assert!(lib.api_version >= (2 << 16), "expected libmpv ABI v2+");
        let handle = MpvHandle::create(lib).expect("mpv_create");
        handle.set_option_string("vid", "no").expect("vid=no");
        handle.set_option_string("ao", "null").expect("ao=null");
        handle.set_option_string("idle", "yes").expect("idle=yes");
        handle.initialize().expect("mpv_initialize");
        assert_eq!(
            handle.get_property_string("idle-active").as_deref(),
            Some("yes")
        );
        handle
            .set_property_double("volume", 65.0)
            .expect("set volume");
        handle.set_property_flag("pause", true).expect("set pause");
        assert_eq!(handle.get_property_string("pause").as_deref(), Some("yes"));
        let track_list = handle
            .get_property_string("track-list")
            .expect("track-list json");
        let parsed: serde_json::Value =
            serde_json::from_str(&track_list).expect("track-list must be valid json");
        assert!(parsed.is_array());
    }
}
