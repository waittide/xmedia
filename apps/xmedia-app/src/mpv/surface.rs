use std::sync::Arc;

use tauri::WebviewWindow;

use super::ffi::MpvHandle;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoSurfaceMode {
    /// OpenGL render context inside a native GL surface underneath a transparent WebView (Linux).
    OpenGlRenderApi,
    /// Native child window/view handle (`wid`) underneath a transparent WebView (Windows/macOS).
    NativeWid,
    /// Video surface not yet implemented on this platform (Phase 2/3 mobile targets).
    Unsupported,
}

pub fn platform_video_surface_mode() -> VideoSurfaceMode {
    #[cfg(any(
        target_os = "linux",
        target_os = "dragonfly",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd"
    ))]
    {
        VideoSurfaceMode::OpenGlRenderApi
    }
    #[cfg(any(windows, target_os = "macos", target_os = "android", target_os = "ios"))]
    {
        VideoSurfaceMode::NativeWid
    }
    #[cfg(not(any(
        target_os = "linux",
        target_os = "dragonfly",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd",
        windows,
        target_os = "macos",
        target_os = "android",
        target_os = "ios"
    )))]
    {
        VideoSurfaceMode::Unsupported
    }
}

pub trait VideoSurfaceController: Send + Sync {
    fn set_visible(&self, visible: bool);
    fn sync_bounds(&self) {}
    fn shutdown(&self);
}

#[cfg(any(
    target_os = "linux",
    target_os = "dragonfly",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd"
))]
mod platform {
    use std::cell::RefCell;
    use std::ffi::{CStr, c_char, c_int, c_void};
    use std::ptr;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, OnceLock};

    use gdk::RGBA;
    use glib::SendWeakRef;
    use gtk::prelude::*;
    use libloading::Library;
    use tauri::WebviewWindow;
    use webkit2gtk::WebViewExt;

    use super::VideoSurfaceController;
    use crate::mpv::ffi::{MPV_RENDER_UPDATE_FRAME, MpvHandle, MpvRenderContext};

    const GL_FRAMEBUFFER_BINDING: u32 = 0x8CA6;

    type FnGetProcAddress = unsafe extern "C" fn(*const c_char) -> *mut c_void;
    type FnGlGetIntegerv = unsafe extern "C" fn(u32, *mut c_int);

    struct GlResolver {
        _egl_lib: Option<Library>,
        _gl_lib: Option<Library>,
        egl_get_proc: Option<FnGetProcAddress>,
        glx_get_proc: Option<FnGetProcAddress>,
        gl_get_integerv: Option<FnGlGetIntegerv>,
    }

    unsafe impl Send for GlResolver {}
    unsafe impl Sync for GlResolver {}

    impl GlResolver {
        fn global() -> &'static Self {
            static INSTANCE: OnceLock<GlResolver> = OnceLock::new();
            INSTANCE.get_or_init(|| unsafe {
                let egl_lib = Library::new("libEGL.so.1")
                    .or_else(|_| Library::new("libEGL.so"))
                    .ok();
                let gl_lib = Library::new("libGL.so.1")
                    .or_else(|_| Library::new("libGL.so"))
                    .or_else(|_| Library::new("libGLESv2.so.2"))
                    .ok();

                let egl_get_proc = egl_lib
                    .as_ref()
                    .and_then(|l| l.get::<FnGetProcAddress>(b"eglGetProcAddress\0").ok())
                    .map(|s| *s);
                let glx_get_proc = gl_lib
                    .as_ref()
                    .and_then(|l| {
                        l.get::<FnGetProcAddress>(b"glXGetProcAddressARB\0")
                            .or_else(|_| l.get::<FnGetProcAddress>(b"glXGetProcAddress\0"))
                            .ok()
                    })
                    .map(|s| *s);

                let resolver = GlResolver {
                    _egl_lib: egl_lib,
                    _gl_lib: gl_lib,
                    egl_get_proc,
                    glx_get_proc,
                    gl_get_integerv: None,
                };
                let gl_get_integerv_ptr = resolver.resolve_raw(c"glGetIntegerv".as_ptr());
                let gl_get_integerv = if gl_get_integerv_ptr.is_null() {
                    None
                } else {
                    Some(std::mem::transmute::<*mut c_void, FnGlGetIntegerv>(
                        gl_get_integerv_ptr,
                    ))
                };

                GlResolver {
                    gl_get_integerv,
                    ..resolver
                }
            })
        }

        unsafe fn resolve_raw(&self, name: *const c_char) -> *mut c_void {
            if name.is_null() {
                return ptr::null_mut();
            }
            if let Some(f) = self.egl_get_proc {
                let p = unsafe { f(name) };
                if !p.is_null() {
                    return p;
                }
            }
            if let Some(f) = self.glx_get_proc {
                let p = unsafe { f(name) };
                if !p.is_null() {
                    return p;
                }
            }
            if let Ok(name_bytes) = unsafe { CStr::from_ptr(name) }.to_str() {
                let mut sym = name_bytes.as_bytes().to_vec();
                sym.push(0);
                if let Some(lib) = &self._gl_lib
                    && let Ok(p) = unsafe { lib.get::<*mut c_void>(&sym) }
                {
                    let raw = *p;
                    if !raw.is_null() {
                        return raw;
                    }
                }
            }
            ptr::null_mut()
        }

        fn current_fbo(&self) -> c_int {
            let Some(get_int) = self.gl_get_integerv else {
                return 0;
            };
            let mut fbo: c_int = 0;
            unsafe { get_int(GL_FRAMEBUFFER_BINDING, &mut fbo) };
            fbo
        }
    }

    unsafe extern "C" fn gl_get_proc_address(
        _ctx: *mut c_void,
        name: *const c_char,
    ) -> *mut c_void {
        unsafe { GlResolver::global().resolve_raw(name) }
    }

    struct WakeupToken {
        area: SendWeakRef<gtk::GLArea>,
        pending: Arc<AtomicBool>,
    }

    unsafe extern "C" fn on_mpv_render_update(ctx: *mut c_void) {
        if ctx.is_null() {
            return;
        }
        let token = unsafe { &*(ctx as *const WakeupToken) };
        if token
            .pending
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        let area = token.area.clone();
        let pending = Arc::clone(&token.pending);
        glib::MainContext::default().invoke(move || {
            pending.store(false, Ordering::Release);
            if let Some(widget) = area.upgrade()
                && widget.is_visible()
            {
                widget.queue_render();
            }
        });
    }

    struct RenderSlot {
        ctx: Option<MpvRenderContext>,
        wakeup_raw: *const WakeupToken,
    }

    impl RenderSlot {
        fn clear(&mut self) {
            if let Some(render_ctx) = self.ctx.take() {
                unsafe {
                    render_ctx.set_update_callback(None, ptr::null_mut());
                }
                drop(render_ctx);
            }
            if !self.wakeup_raw.is_null() {
                // SAFETY: mpv_render_context_free already unregistered the callback and joined
                // internal render threads, so no future on_mpv_render_update will run.
                let _ = unsafe { Arc::from_raw(self.wakeup_raw) };
                self.wakeup_raw = ptr::null();
            }
        }
    }

    impl Drop for RenderSlot {
        fn drop(&mut self) {
            self.clear();
        }
    }

    pub struct LinuxVideoSurface {
        gl_area: SendWeakRef<gtk::GLArea>,
        webview: SendWeakRef<webkit2gtk::WebView>,
        visible: Arc<AtomicBool>,
    }

    impl VideoSurfaceController for LinuxVideoSurface {
        fn set_visible(&self, visible: bool) {
            self.visible.store(visible, Ordering::Release);
            let gl_area = self.gl_area.clone();
            let webview = self.webview.clone();
            glib::MainContext::default().invoke(move || {
                if let Some(wv) = webview.upgrade() {
                    if visible {
                        wv.set_background_color(&RGBA::new(0.0, 0.0, 0.0, 0.0));
                    } else {
                        wv.set_background_color(&RGBA::new(0.0, 0.0, 0.0, 1.0));
                    }
                }
                if let Some(area) = gl_area.upgrade() {
                    if visible {
                        area.show();
                        area.queue_render();
                    } else {
                        area.hide();
                    }
                }
            });
        }

        fn shutdown(&self) {
            self.set_visible(false);
        }
    }

    pub fn attach_video_surface(
        window: &WebviewWindow,
        mpv: Arc<MpvHandle>,
    ) -> Result<Arc<dyn VideoSurfaceController>, String> {
        let (tx, rx) =
            std::sync::mpsc::sync_channel::<Result<Arc<dyn VideoSurfaceController>, String>>(1);

        window
            .with_webview(move |platform_webview| {
                let webview = platform_webview.inner();
                let Some(parent_widget) = webview.parent() else {
                    let _ = tx.send(Err("WebKitWebView has no parent GTK container".to_string()));
                    return;
                };
                let Ok(vbox) = parent_widget.downcast::<gtk::Box>() else {
                    let _ = tx.send(Err(
                        "WebKitWebView parent container is not a gtk::Box".to_string()
                    ));
                    return;
                };

                let overlay = gtk::Overlay::new();
                let gl_area = gtk::GLArea::new();
                gl_area.set_auto_render(false);
                gl_area.set_has_depth_buffer(false);
                gl_area.set_has_stencil_buffer(false);
                gl_area.set_hexpand(true);
                gl_area.set_vexpand(true);

                // Reparent WebView on top of GtkGLArea inside GtkOverlay so transparent WebView
                // regions reveal the hardware-accelerated libmpv video frame underneath.
                vbox.remove(&webview);
                overlay.add(&gl_area);
                overlay.add_overlay(&webview);
                overlay.set_overlay_pass_through(&webview, false);
                vbox.pack_start(&overlay, true, true, 0);
                overlay.show();
                webview.show();
                // Keep hidden until video playback starts so normal browsing has zero GL overhead.
                gl_area.hide();

                let render_slot = Rc::new(RefCell::new(RenderSlot {
                    ctx: None,
                    wakeup_raw: ptr::null(),
                }));

                let mpv_for_realize = mpv.clone();
                let slot_for_realize = render_slot.clone();
                gl_area.connect_realize(move |area| {
                    area.make_current();
                    if let Some(err) = area.error() {
                        tracing::error!(error = %err, "GtkGLArea realize error for libmpv");
                        return;
                    }
                    let mut slot = slot_for_realize.borrow_mut();
                    slot.clear();
                    match MpvRenderContext::create_opengl(
                        mpv_for_realize.clone(),
                        gl_get_proc_address,
                        ptr::null_mut(),
                    ) {
                        Ok(render_ctx) => {
                            let token = Arc::new(WakeupToken {
                                area: SendWeakRef::from(area.downgrade()),
                                pending: Arc::new(AtomicBool::new(false)),
                            });
                            let raw = Arc::into_raw(token);
                            unsafe {
                                render_ctx.set_update_callback(
                                    Some(on_mpv_render_update),
                                    raw as *mut c_void,
                                );
                            }
                            slot.ctx = Some(render_ctx);
                            slot.wakeup_raw = raw;
                        }
                        Err(err) => {
                            tracing::error!(error = %err, "failed to create libmpv OpenGL render context");
                        }
                    }
                });

                let slot_for_render = render_slot.clone();
                gl_area.connect_render(move |area, _gl_ctx| {
                    let slot = slot_for_render.borrow();
                    if let Some(ref render_ctx) = slot.ctx {
                        let flags = render_ctx.update();
                        let scale = area.scale_factor().max(1);
                        let w = (area.allocated_width() * scale).max(1);
                        let h = (area.allocated_height() * scale).max(1);
                        let fbo = GlResolver::global().current_fbo();
                        if let Err(err) = render_ctx.render_opengl_fbo(fbo, w, h, true) {
                            tracing::debug!(error = %err, "mpv_render_context_render failed");
                        } else if (flags & MPV_RENDER_UPDATE_FRAME) != 0 {
                            render_ctx.report_swap();
                        }
                    }
                    glib::Propagation::Stop
                });

                let slot_for_unrealize = render_slot.clone();
                gl_area.connect_unrealize(move |area| {
                    area.make_current();
                    slot_for_unrealize.borrow_mut().clear();
                });

                let surface = Arc::new(LinuxVideoSurface {
                    gl_area: SendWeakRef::from(gl_area.downgrade()),
                    webview: SendWeakRef::from(webview.downgrade()),
                    visible: Arc::new(AtomicBool::new(false)),
                });
                let _ = tx.send(Ok(surface));
            })
            .map_err(|e| format!("failed scheduling GTK video surface setup: {e}"))?;

        rx.recv()
            .map_err(|_| "GTK video surface setup channel closed unexpectedly".to_string())?
    }
}

#[cfg(windows)]
mod platform {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicIsize, Ordering};

    use tauri::WebviewWindow;
    use tauri::window::Color;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{COLOR_WINDOWFRAME, HBRUSH};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, HWND_BOTTOM, RegisterClassW,
        SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
        ShowWindow, WNDCLASSW, WS_CHILD, WS_CLIPSIBLINGS,
    };

    use super::VideoSurfaceController;
    use crate::mpv::ffi::MpvHandle;

    unsafe extern "system" fn mpv_host_wndproc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    pub struct WindowsVideoSurface {
        parent_hwnd: AtomicIsize,
        child_hwnd: AtomicIsize,
        window: WebviewWindow,
    }

    impl VideoSurfaceController for WindowsVideoSurface {
        fn set_visible(&self, visible: bool) {
            let child = self.child_hwnd.load(Ordering::Acquire) as HWND;
            let parent = self.parent_hwnd.load(Ordering::Acquire) as HWND;
            if child.is_null() {
                return;
            }
            if visible {
                let _ = self.window.set_background_color(Some(Color(0, 0, 0, 0)));
                let mut rect = RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                };
                unsafe {
                    if !parent.is_null() && GetClientRect(parent, &mut rect) != 0 {
                        SetWindowPos(
                            child,
                            HWND_BOTTOM,
                            0,
                            0,
                            (rect.right - rect.left).max(1),
                            (rect.bottom - rect.top).max(1),
                            SWP_NOACTIVATE,
                        );
                    } else {
                        SetWindowPos(
                            child,
                            HWND_BOTTOM,
                            0,
                            0,
                            0,
                            0,
                            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                        );
                    }
                    ShowWindow(child, SW_SHOWNOACTIVATE);
                }
            } else {
                unsafe {
                    ShowWindow(child, SW_HIDE);
                }
            }
        }

        fn sync_bounds(&self) {
            let child = self.child_hwnd.load(Ordering::Acquire) as HWND;
            let parent = self.parent_hwnd.load(Ordering::Acquire) as HWND;
            if child.is_null() || parent.is_null() {
                return;
            }
            let mut rect = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            unsafe {
                if GetClientRect(parent, &mut rect) != 0 {
                    SetWindowPos(
                        child,
                        HWND_BOTTOM,
                        0,
                        0,
                        (rect.right - rect.left).max(1),
                        (rect.bottom - rect.top).max(1),
                        SWP_NOACTIVATE,
                    );
                }
            }
        }

        fn shutdown(&self) {
            let child = self.child_hwnd.swap(0, Ordering::AcqRel) as HWND;
            if !child.is_null() {
                unsafe {
                    DestroyWindow(child);
                }
            }
        }
    }

    impl Drop for WindowsVideoSurface {
        fn drop(&mut self) {
            self.shutdown();
        }
    }

    pub fn attach_video_surface(
        window: &WebviewWindow,
        mpv: Arc<MpvHandle>,
    ) -> Result<Arc<dyn VideoSurfaceController>, String> {
        let parent_hwnd = window
            .hwnd()
            .map_err(|e| format!("failed to get Win32 HWND: {e}"))?
            .0 as HWND;

        let class_name: Vec<u16> = "XMediaMpvHostClass\0".encode_utf16().collect();
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(mpv_host_wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: std::ptr::null_mut(),
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: COLOR_WINDOWFRAME as HBRUSH,
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };
        unsafe {
            RegisterClassW(&wc);
        }

        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 1280,
            bottom: 720,
        };
        unsafe {
            let _ = GetClientRect(parent_hwnd, &mut rect);
        }

        let child_hwnd = unsafe {
            CreateWindowExW(
                0,
                class_name.as_ptr(),
                std::ptr::null(),
                WS_CHILD | WS_CLIPSIBLINGS,
                0,
                0,
                (rect.right - rect.left).max(1),
                (rect.bottom - rect.top).max(1),
                parent_hwnd,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            )
        };
        if child_hwnd.is_null() {
            return Err("CreateWindowExW failed for libmpv video host".to_string());
        }

        unsafe {
            SetWindowPos(
                child_hwnd,
                HWND_BOTTOM,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            );
        }

        mpv.set_option_int64("wid", child_hwnd as isize as i64)?;
        let _ = mpv.set_option_string("vo", "gpu-next");
        let _ = mpv.set_option_string("gpu-api", "d3d11");
        let _ = mpv.set_option_string("hwdec", "d3d11va");

        Ok(Arc::new(WindowsVideoSurface {
            parent_hwnd: AtomicIsize::new(parent_hwnd as isize),
            child_hwnd: AtomicIsize::new(child_hwnd as isize),
            window: window.clone(),
        }))
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use objc2::MainThreadOnly;
    use objc2::rc::Retained;
    use objc2_app_kit::{
        NSAutoresizingMaskOptions, NSColor, NSView, NSWindow, NSWindowOrderingMode,
    };
    use objc2_foundation::{MainThreadMarker, NSRect};
    use tauri::WebviewWindow;
    use tauri::window::Color;

    use super::VideoSurfaceController;
    use crate::mpv::ffi::MpvHandle;

    pub struct MacOsVideoSurface {
        window: WebviewWindow,
        view_ptr: usize,
        visible: AtomicBool,
    }

    impl VideoSurfaceController for MacOsVideoSurface {
        fn set_visible(&self, visible: bool) {
            self.visible.store(visible, Ordering::Release);
            let view_ptr = self.view_ptr;
            let win = self.window.clone();
            let _ = self.window.run_on_main_thread(move || {
                if visible {
                    let _ = win.set_background_color(Some(Color(0, 0, 0, 0)));
                }
                if view_ptr != 0 {
                    unsafe {
                        let view: &NSView = &*(view_ptr as *const NSView);
                        view.setHidden(!visible);
                    }
                }
            });
        }

        fn shutdown(&self) {
            self.set_visible(false);
        }
    }

    pub fn attach_video_surface(
        window: &WebviewWindow,
        mpv: Arc<MpvHandle>,
    ) -> Result<Arc<dyn VideoSurfaceController>, String> {
        let (tx, rx) = std::sync::mpsc::sync_channel::<Result<usize, String>>(1);
        let win_clone = window.clone();
        window
            .with_webview(move |platform_webview| {
                let ns_win_ptr = platform_webview.ns_window() as *const NSWindow;
                let wk_view_ptr = platform_webview.inner() as *const NSView;
                if ns_win_ptr.is_null() || wk_view_ptr.is_null() {
                    let _ = tx.send(Err("missing NSWindow or WKWebView handle".to_string()));
                    return;
                }
                let Some(mtm) = MainThreadMarker::new() else {
                    let _ = tx.send(Err(
                        "macOS video surface setup not on main thread".to_string()
                    ));
                    return;
                };
                unsafe {
                    let ns_window: &NSWindow = &*ns_win_ptr;
                    let wk_view: &NSView = &*wk_view_ptr;
                    let Some(content_view) = ns_window.contentView() else {
                        let _ = tx.send(Err("NSWindow missing contentView".to_string()));
                        return;
                    };
                    let bounds: NSRect = content_view.bounds();
                    let host_view: Retained<NSView> =
                        NSView::initWithFrame(NSView::alloc(mtm), bounds);
                    host_view.setWantsLayer(true);
                    host_view.setAutoresizingMask(
                        NSAutoresizingMaskOptions::ViewWidthSizable
                            | NSAutoresizingMaskOptions::ViewHeightSizable,
                    );
                    host_view.setHidden(true);
                    ns_window.setBackgroundColor(Some(&NSColor::blackColor()));
                    content_view.addSubview_positioned_relativeTo(
                        &host_view,
                        NSWindowOrderingMode::Below,
                        Some(wk_view),
                    );
                    let raw_ptr = Retained::as_ptr(&host_view) as usize;
                    let _ = tx.send(Ok(raw_ptr));
                }
            })
            .map_err(|e| format!("failed scheduling macOS video surface setup: {e}"))?;

        let view_ptr = rx
            .recv()
            .map_err(|_| "macOS video surface setup channel closed".to_string())??;

        mpv.set_option_int64("wid", view_ptr as i64)?;
        let _ = mpv.set_option_string("vo", "gpu");
        let _ = mpv.set_option_string("hwdec", "videotoolbox");

        Ok(Arc::new(MacOsVideoSurface {
            window: win_clone,
            view_ptr,
            visible: AtomicBool::new(false),
        }))
    }
}

#[cfg(target_os = "android")]
mod platform {
    use std::ffi::{c_int, c_void};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, OnceLock, Weak};

    use jni::JNIEnv;
    use jni::objects::{GlobalRef, JObject, JValue};
    use jni::sys::jint;
    use libloading::Library;
    use tauri::WebviewWindow;

    use super::VideoSurfaceController;
    use crate::mpv::ffi::MpvHandle;

    #[derive(Default)]
    struct AndroidMpvBridgeState {
        mpv: Option<Weak<MpvHandle>>,
        surface_ref: Option<GlobalRef>,
        surface_width: i32,
        surface_height: i32,
        visible: bool,
    }

    fn bridge_state() -> &'static Mutex<AndroidMpvBridgeState> {
        static STATE: OnceLock<Mutex<AndroidMpvBridgeState>> = OnceLock::new();
        STATE.get_or_init(|| Mutex::new(AndroidMpvBridgeState::default()))
    }

    fn clear_jni_exception(env: &mut JNIEnv<'_>) {
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
    }

    fn register_ffmpeg_java_vm(env: &JNIEnv<'_>) {
        static REGISTERED: OnceLock<()> = OnceLock::new();
        REGISTERED.get_or_init(|| {
            let Ok(vm) = env.get_java_vm() else {
                return;
            };
            let vm_ptr = vm.get_java_vm_pointer().cast::<c_void>();
            type FnSetJavaVm = unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_int;
            for lib_name in ["libmpv.so", "libavcodec.so"] {
                if let Ok(lib) = unsafe { Library::new(lib_name) }
                    && let Ok(sym) = unsafe { lib.get::<FnSetJavaVm>(b"av_jni_set_java_vm\0") }
                {
                    let rc = unsafe { sym(vm_ptr, std::ptr::null_mut()) };
                    tracing::info!(
                        library = lib_name,
                        rc,
                        "registered Android JavaVM with FFmpeg MediaCodec"
                    );
                    std::mem::forget(lib);
                    break;
                }
            }
        });
    }

    pub struct AndroidVideoSurface {
        window: WebviewWindow,
        visible: AtomicBool,
    }

    impl VideoSurfaceController for AndroidVideoSurface {
        fn set_visible(&self, visible: bool) {
            self.visible.store(visible, Ordering::Release);
            if let Ok(mut guard) = bridge_state().lock() {
                guard.visible = visible;
                if let Some(mpv) = guard.mpv.as_ref().and_then(Weak::upgrade) {
                    if !visible {
                        let _ = mpv.set_property_string("vo", "null");
                    } else if guard.surface_ref.is_some() {
                        let _ = mpv.set_property_string("vo", "gpu");
                    }
                }
            }
            let _ = self.window.with_webview(move |platform_webview| {
                platform_webview
                    .jni_handle()
                    .exec(move |env, activity, _webview| {
                        let _ = env.call_method(
                            activity,
                            "setMpvVideoSurfaceVisible",
                            "(Z)V",
                            &[JValue::Bool(if visible { 1 } else { 0 })],
                        );
                        clear_jni_exception(env);
                    });
            });
        }

        fn shutdown(&self) {
            self.set_visible(false);
            if let Ok(mut guard) = bridge_state().lock() {
                if let Some(mpv) = guard.mpv.as_ref().and_then(Weak::upgrade) {
                    let _ = mpv.set_property_string("vo", "null");
                    let _ = mpv.set_property_int64("wid", 0);
                }
                guard.surface_ref = None;
                guard.mpv = None;
            }
        }
    }

    pub fn attach_video_surface(
        window: &WebviewWindow,
        mpv: Arc<MpvHandle>,
    ) -> Result<Arc<dyn VideoSurfaceController>, String> {
        let _ = mpv.set_option_string("vo", "null");
        let _ = mpv.set_option_string("gpu-context", "android");
        let _ = mpv.set_option_string("hwdec", "mediacodec-copy");
        let _ = mpv.set_option_string("ao", "audiotrack,opensles");
        let _ = mpv.set_option_string("force-window", "yes");

        if let Ok(mut guard) = bridge_state().lock() {
            guard.mpv = Some(Arc::downgrade(&mpv));
        }

        window
            .with_webview(|platform_webview| {
                platform_webview
                    .jni_handle()
                    .exec(|env, activity, _webview| {
                        register_ffmpeg_java_vm(env);
                        let _ = env.call_method(activity, "ensureMpvVideoSurface", "()V", &[]);
                        clear_jni_exception(env);
                    });
            })
            .map_err(|e| format!("failed scheduling Android mpv SurfaceView setup: {e}"))?;

        Ok(Arc::new(AndroidVideoSurface {
            window: window.clone(),
            visible: AtomicBool::new(false),
        }))
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_app_xmedia_client_MainActivity_nativeOnMpvSurfaceCreated(
        env: JNIEnv<'_>,
        _this: JObject<'_>,
        surface: JObject<'_>,
    ) {
        if surface.is_null() {
            return;
        }
        register_ffmpeg_java_vm(&env);
        let Ok(global_surface) = env.new_global_ref(surface) else {
            return;
        };
        let raw_wid = global_surface.as_raw() as isize as i64;
        let Ok(mut guard) = bridge_state().lock() else {
            return;
        };
        let prev_surface = guard.surface_ref.replace(global_surface);
        if let Some(mpv) = guard.mpv.as_ref().and_then(Weak::upgrade) {
            let _ = mpv.set_property_int64("wid", raw_wid);
            if guard.surface_width > 0 && guard.surface_height > 0 {
                let size_str = format!("{}x{}", guard.surface_width, guard.surface_height);
                let _ = mpv.set_property_string("android-surface-size", &size_str);
            }
            if guard.visible {
                let _ = mpv.set_property_string("vo", "gpu");
            }
        }
        drop(prev_surface);
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_app_xmedia_client_MainActivity_nativeOnMpvSurfaceChanged(
        _env: JNIEnv<'_>,
        _this: JObject<'_>,
        width: jint,
        height: jint,
    ) {
        if width <= 0 || height <= 0 {
            return;
        }
        let Ok(mut guard) = bridge_state().lock() else {
            return;
        };
        guard.surface_width = width;
        guard.surface_height = height;
        if let Some(mpv) = guard.mpv.as_ref().and_then(Weak::upgrade) {
            let size_str = format!("{width}x{height}");
            let _ = mpv.set_property_string("android-surface-size", &size_str);
            if guard.visible && guard.surface_ref.is_some() {
                let _ = mpv.set_property_string("vo", "gpu");
            }
        }
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_app_xmedia_client_MainActivity_nativeOnMpvSurfaceDestroyed(
        _env: JNIEnv<'_>,
        _this: JObject<'_>,
    ) {
        let Ok(mut guard) = bridge_state().lock() else {
            return;
        };
        if let Some(mpv) = guard.mpv.as_ref().and_then(Weak::upgrade) {
            // Detach VO synchronously before Android destroys the native Surface to prevent EGL crash.
            let _ = mpv.set_property_string("vo", "null");
            let _ = mpv.set_property_int64("wid", 0);
        }
        guard.surface_ref = None;
    }
}

#[cfg(target_os = "ios")]
mod platform {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use objc2::MainThreadOnly;
    use objc2::rc::Retained;
    use objc2_foundation::MainThreadMarker;
    use objc2_quartz_core::CAMetalLayer;
    use objc2_ui_kit::{UIColor, UIView, UIViewAutoresizing, UIViewController};
    use tauri::WebviewWindow;
    use tauri::window::Color;

    use super::VideoSurfaceController;
    use crate::mpv::ffi::MpvHandle;

    pub struct IosVideoSurface {
        window: WebviewWindow,
        host_view_ptr: usize,
        metal_layer_ptr: usize,
        wk_view_ptr: usize,
        visible: AtomicBool,
    }

    impl VideoSurfaceController for IosVideoSurface {
        fn set_visible(&self, visible: bool) {
            self.visible.store(visible, Ordering::Release);
            let host_ptr = self.host_view_ptr;
            let layer_ptr = self.metal_layer_ptr;
            let wk_ptr = self.wk_view_ptr;
            let win = self.window.clone();
            let _ = self.window.run_on_main_thread(move || {
                if visible {
                    let _ = win.set_background_color(Some(Color(0, 0, 0, 0)));
                }
                if wk_ptr != 0 && visible {
                    unsafe {
                        let wk_view: &UIView = &*(wk_ptr as *const UIView);
                        wk_view.setOpaque(false);
                        wk_view.setBackgroundColor(Some(&UIColor::clearColor()));
                    }
                }
                if host_ptr != 0 {
                    unsafe {
                        let host_view: &UIView = &*(host_ptr as *const UIView);
                        host_view.setHidden(!visible);
                        if visible && layer_ptr != 0 {
                            let layer: &CAMetalLayer = &*(layer_ptr as *const CAMetalLayer);
                            layer.setFrame(host_view.bounds());
                            layer.setContentsScale(host_view.contentScaleFactor());
                        }
                    }
                }
            });
        }

        fn sync_bounds(&self) {
            let host_ptr = self.host_view_ptr;
            let layer_ptr = self.metal_layer_ptr;
            if host_ptr == 0 || layer_ptr == 0 {
                return;
            }
            let _ = self.window.run_on_main_thread(move || unsafe {
                let host_view: &UIView = &*(host_ptr as *const UIView);
                let layer: &CAMetalLayer = &*(layer_ptr as *const CAMetalLayer);
                layer.setFrame(host_view.bounds());
                layer.setContentsScale(host_view.contentScaleFactor());
            });
        }

        fn shutdown(&self) {
            self.set_visible(false);
        }
    }

    pub fn attach_video_surface(
        window: &WebviewWindow,
        mpv: Arc<MpvHandle>,
    ) -> Result<Arc<dyn VideoSurfaceController>, String> {
        let (tx, rx) = std::sync::mpsc::sync_channel::<Result<(usize, usize, usize), String>>(1);
        let win_clone = window.clone();
        window
            .with_webview(move |platform_webview| {
                let vc_ptr = platform_webview.view_controller() as *const UIViewController;
                let wk_ptr = platform_webview.inner() as *const UIView;
                if vc_ptr.is_null() || wk_ptr.is_null() {
                    let _ = tx.send(Err(
                        "missing UIViewController or WKWebView handle on iOS".to_string()
                    ));
                    return;
                }
                let Some(mtm) = MainThreadMarker::new() else {
                    let _ = tx.send(Err("iOS video surface setup not on main thread".to_string()));
                    return;
                };
                unsafe {
                    let vc: &UIViewController = &*vc_ptr;
                    let wk_view: &UIView = &*wk_ptr;
                    let Some(root_view) = vc.view() else {
                        let _ = tx.send(Err("UIViewController missing root view".to_string()));
                        return;
                    };
                    let bounds = root_view.bounds();
                    let host_view: Retained<UIView> =
                        UIView::initWithFrame(UIView::alloc(mtm), bounds);
                    host_view.setAutoresizingMask(
                        UIViewAutoresizing::FlexibleWidth | UIViewAutoresizing::FlexibleHeight,
                    );
                    host_view.setBackgroundColor(Some(&UIColor::blackColor()));
                    host_view.setUserInteractionEnabled(false);
                    host_view.setHidden(true);

                    let metal_layer: Retained<CAMetalLayer> = CAMetalLayer::layer();
                    metal_layer.setFrame(bounds);
                    metal_layer.setContentsScale(root_view.contentScaleFactor());
                    host_view.layer().addSublayer(&metal_layer);

                    root_view.insertSubview_belowSubview(&host_view, wk_view);

                    let host_raw = Retained::as_ptr(&host_view) as usize;
                    let layer_raw = Retained::as_ptr(&metal_layer) as usize;
                    let _ = tx.send(Ok((host_raw, layer_raw, wk_ptr as usize)));
                }
            })
            .map_err(|e| format!("failed scheduling iOS CAMetalLayer setup: {e}"))?;

        let (host_view_ptr, metal_layer_ptr, wk_view_ptr) = rx
            .recv()
            .map_err(|_| "iOS video surface setup channel closed".to_string())??;

        mpv.set_option_int64("wid", metal_layer_ptr as i64)?;
        let _ = mpv.set_option_string("vo", "gpu-next");
        let _ = mpv.set_option_string("gpu-api", "vulkan");
        let _ = mpv.set_option_string("gpu-context", "moltenvk");
        let _ = mpv.set_option_string("hwdec", "videotoolbox");

        Ok(Arc::new(IosVideoSurface {
            window: win_clone,
            host_view_ptr,
            metal_layer_ptr,
            wk_view_ptr,
            visible: AtomicBool::new(false),
        }))
    }
}

#[cfg(not(any(
    target_os = "linux",
    target_os = "dragonfly",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
    windows,
    target_os = "macos",
    target_os = "android",
    target_os = "ios"
)))]
mod platform {
    use std::sync::Arc;

    use tauri::WebviewWindow;

    use super::VideoSurfaceController;
    use crate::mpv::ffi::MpvHandle;

    pub fn attach_video_surface(
        _window: &WebviewWindow,
        _mpv: Arc<MpvHandle>,
    ) -> Result<Arc<dyn VideoSurfaceController>, String> {
        Err("native video surface for this platform is scheduled for Phase 2/3".to_string())
    }
}

pub fn attach_video_surface(
    window: &WebviewWindow,
    mpv: Arc<MpvHandle>,
) -> Result<Arc<dyn VideoSurfaceController>, String> {
    platform::attach_video_surface(window, mpv)
}
