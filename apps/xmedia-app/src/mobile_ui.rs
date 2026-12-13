use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};

use crate::app_icon::AppIconVariant;

const MAX_SYSTEM_FONT_BYTES: u64 = 48 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScreenOrientationMode {
    #[default]
    Auto,
    Landscape,
    Portrait,
}

impl ScreenOrientationMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Landscape => "landscape",
            Self::Portrait => "portrait",
        }
    }

    pub fn parse_or_default(raw: Option<&str>) -> Self {
        match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
            Some("landscape") => Self::Landscape,
            Some("portrait") => Self::Portrait,
            _ => Self::Auto,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct SafeAreaInsetsDto {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl SafeAreaInsetsDto {
    pub fn is_non_zero(self) -> bool {
        self.top > 0.0 || self.right > 0.0 || self.bottom > 0.0 || self.left > 0.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionsStatusDto {
    pub platform: String,
    pub sdk_int: u32,
    pub storage_granted: bool,
    pub storage_manage_all: bool,
    pub notifications_granted: bool,
    pub notifications_required: bool,
    pub default_storage_dir: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectoryPickerResultDto {
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncomingFileDto {
    pub id: String,
    pub filename: String,
    pub temp_path: String,
    #[serde(default)]
    pub mime_type: String,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default)]
    pub action: String,
}

pub fn current_platform() -> &'static str {
    #[cfg(target_os = "android")]
    {
        "android"
    }
    #[cfg(target_os = "ios")]
    {
        "ios"
    }
    #[cfg(target_os = "macos")]
    {
        "macos"
    }
    #[cfg(target_os = "windows")]
    {
        "windows"
    }
    #[cfg(target_os = "linux")]
    {
        "linux"
    }
    #[cfg(not(any(
        target_os = "android",
        target_os = "ios",
        target_os = "macos",
        target_os = "windows",
        target_os = "linux"
    )))]
    {
        "unknown"
    }
}

pub fn default_visible_storage_dir(fallback_data_dir: &Path) -> PathBuf {
    #[cfg(target_os = "android")]
    {
        let _ = fallback_data_dir;
        PathBuf::from("/storage/emulated/0/XMedia")
    }
    #[cfg(not(target_os = "android"))]
    {
        if let Some(home) = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .filter(|v| !v.is_empty())
        {
            return PathBuf::from(home).join("XMedia");
        }
        fallback_data_dir.join("media")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaPlaybackStateDto {
    #[serde(default)]
    pub active: bool,
    pub playing: bool,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub album: String,
    #[serde(default)]
    pub duration_ms: i64,
    #[serde(default)]
    pub position_ms: i64,
    #[serde(default = "default_media_playback_rate")]
    pub playback_rate: f32,
    #[serde(default)]
    pub artwork_url: String,
    #[serde(skip)]
    pub artwork_auth_header: String,
}

fn default_media_playback_rate() -> f32 {
    1.0
}

impl Default for MediaPlaybackStateDto {
    fn default() -> Self {
        Self {
            active: false,
            playing: false,
            title: String::new(),
            artist: String::new(),
            album: String::new(),
            duration_ms: 0,
            position_ms: 0,
            playback_rate: 1.0,
            artwork_url: String::new(),
            artwork_auth_header: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemFontFaceDto {
    pub slot: usize,
    pub family_index: usize,
    pub css_format: String,
    pub variable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<u16>,
}

#[derive(Debug, Clone)]
pub enum SystemFontSource {
    File(PathBuf),
    Memory(Arc<[u8]>),
}

#[derive(Debug, Clone)]
pub struct SystemFontEntry {
    pub source: SystemFontSource,
    pub mime_type: &'static str,
    pub dto: SystemFontFaceDto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SfntHeaderInspection {
    pub mime_type: &'static str,
    pub css_format: &'static str,
    pub variable: bool,
}

pub fn inspect_font_header_bytes(buf: &[u8]) -> Option<SfntHeaderInspection> {
    if buf.len() < 12 {
        return None;
    }
    let magic = &buf[0..4];
    let (mime_type, css_format, sfnt_offset) = match magic {
        [0x00, 0x01, 0x00, 0x00] | b"true" | b"typ1" => ("font/ttf", "truetype", Some(0usize)),
        b"OTTO" => ("font/otf", "opentype", Some(0usize)),
        b"ttcf" => {
            if buf.len() < 16 {
                return None;
            }
            let count = u32::from_be_bytes([buf[8], buf[9], buf[10], buf[11]]) as usize;
            let first_offset = if count > 0 {
                u32::from_be_bytes([buf[12], buf[13], buf[14], buf[15]]) as usize
            } else {
                0
            };
            ("font/collection", "truetype", Some(first_offset))
        }
        b"wOFF" => ("font/woff", "woff", None),
        b"wOF2" => ("font/woff2", "woff2", None),
        _ => return None,
    };

    let mut variable = false;
    if let Some(base) = sfnt_offset
        && base.saturating_add(12) <= buf.len()
    {
        let num_tables = u16::from_be_bytes([buf[base + 4], buf[base + 5]]) as usize;
        for i in 0..num_tables.min(128) {
            let rec = base.saturating_add(12).saturating_add(i.saturating_mul(16));
            if rec.saturating_add(4) > buf.len() {
                break;
            }
            if &buf[rec..rec + 4] == b"fvar" {
                variable = true;
                break;
            }
        }
    }

    Some(SfntHeaderInspection {
        mime_type,
        css_format,
        variable,
    })
}

pub fn inspect_system_font_file(path: &Path) -> Option<SfntHeaderInspection> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || !(16..=MAX_SYSTEM_FONT_BYTES).contains(&meta.len()) {
        return None;
    }
    let mut file = std::fs::File::open(path).ok()?;
    let mut header = [0u8; 2048];
    let n = file.read(&mut header).ok()?;
    inspect_font_header_bytes(&header[..n])
}

pub fn should_skip_stock_cjk_collection(path: &Path, ttc_index: i32) -> bool {
    if ttc_index > 0 {
        return true;
    }
    let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".ttc")
        && (lower.starts_with("notosanscjk") || lower.starts_with("notoserifcjk"))
}

pub fn physical_insets_to_css_px(
    top_px: i32,
    right_px: i32,
    bottom_px: i32,
    left_px: i32,
    density: f32,
) -> SafeAreaInsetsDto {
    let scale = if density.is_finite() && density > 0.0 {
        density
    } else {
        1.0
    };
    let to_css = |px: i32| -> f32 {
        let clamped = px.max(0) as f32 / scale;
        (clamped * 100.0).round() / 100.0
    };
    SafeAreaInsetsDto {
        top: to_css(top_px),
        right: to_css(right_px),
        bottom: to_css(bottom_px),
        left: to_css(left_px),
    }
}

pub fn build_host_safe_area_js(insets: SafeAreaInsetsDto) -> String {
    format!(
        "(function(){{var d=document.documentElement;if(!d||!d.style)return;\
         d.style.setProperty('--host-safe-area-top','{:.2}px');\
         d.style.setProperty('--host-safe-area-right','{:.2}px');\
         d.style.setProperty('--host-safe-area-bottom','{:.2}px');\
         d.style.setProperty('--host-safe-area-left','{:.2}px');}})();",
        insets.top.max(0.0),
        insets.right.max(0.0),
        insets.bottom.max(0.0),
        insets.left.max(0.0),
    )
}

#[derive(Default)]
struct MobileUiBridgeInner {
    cached_insets: RwLock<Option<SafeAreaInsetsDto>>,
    system_fonts: RwLock<Vec<SystemFontEntry>>,
    last_dark: RwLock<Option<bool>>,
    desired_icon: RwLock<Option<AppIconVariant>>,
    media_playback: RwLock<MediaPlaybackStateDto>,
    fullscreen_active: RwLock<bool>,
    orientation_mode: RwLock<ScreenOrientationMode>,
    queued_incoming_files: RwLock<Vec<IncomingFileDto>>,
}
#[derive(Clone, Default)]
pub struct MobileUiBridge {
    inner: Arc<MobileUiBridgeInner>,
}

impl MobileUiBridge {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cached_safe_area(&self) -> Option<SafeAreaInsetsDto> {
        self.inner.cached_insets.read().ok().and_then(|g| *g)
    }

    pub fn system_font_dtos(&self) -> Vec<SystemFontFaceDto> {
        self.inner
            .system_fonts
            .read()
            .map(|g| g.iter().map(|e| e.dto.clone()).collect())
            .unwrap_or_default()
    }

    pub fn get_system_font(&self, slot: usize) -> Option<SystemFontEntry> {
        self.inner
            .system_fonts
            .read()
            .ok()
            .and_then(|g| g.get(slot).cloned())
    }

    pub fn cached_desired_icon(&self) -> Option<AppIconVariant> {
        self.inner.desired_icon.read().ok().and_then(|g| *g)
    }

    pub fn apply_app_icon(&self, variant: AppIconVariant) {
        if let Ok(mut guard) = self.inner.desired_icon.write() {
            *guard = Some(variant);
        }
    }

    pub fn sync_media_playback(&self, state: MediaPlaybackStateDto) {
        if let Ok(mut guard) = self.inner.media_playback.write() {
            *guard = state;
        }
    }

    pub fn is_fullscreen(&self) -> bool {
        self.inner
            .fullscreen_active
            .read()
            .map(|g| *g)
            .unwrap_or(false)
    }

    pub fn orientation_mode(&self) -> ScreenOrientationMode {
        self.inner
            .orientation_mode
            .read()
            .map(|g| *g)
            .unwrap_or_default()
    }

    pub async fn set_fullscreen(
        &self,
        fullscreen: bool,
        orientation: ScreenOrientationMode,
    ) -> Option<SafeAreaInsetsDto> {
        let effective_orientation = if fullscreen {
            orientation
        } else {
            ScreenOrientationMode::Auto
        };
        if let Ok(mut guard) = self.inner.fullscreen_active.write() {
            *guard = fullscreen;
        }
        if let Ok(mut guard) = self.inner.orientation_mode.write() {
            *guard = effective_orientation;
        }
        self.cached_safe_area()
    }

    pub async fn query_safe_area(&self) -> Option<SafeAreaInsetsDto> {
        let dark = self.inner.last_dark.read().ok().and_then(|g| *g);
        self.dispatch_sync(dark).await
    }

    pub async fn sync_appearance(&self, dark: bool) -> Option<SafeAreaInsetsDto> {
        if let Ok(mut guard) = self.inner.last_dark.write() {
            *guard = Some(dark);
        }
        self.dispatch_sync(Some(dark)).await
    }

    pub async fn permissions_status(&self, fallback_data_dir: &Path) -> PermissionsStatusDto {
        PermissionsStatusDto {
            platform: current_platform().to_string(),
            sdk_int: 0,
            storage_granted: !cfg!(target_os = "android"),
            storage_manage_all: !cfg!(target_os = "android"),
            notifications_granted: !cfg!(target_os = "android"),
            notifications_required: false,
            default_storage_dir: default_visible_storage_dir(fallback_data_dir)
                .to_string_lossy()
                .into_owned(),
        }
    }

    pub fn request_storage_permission(&self) -> bool {
        false
    }

    pub fn request_notification_permission(&self) -> bool {
        false
    }

    pub fn launch_directory_picker(&self) -> DirectoryPickerResultDto {
        DirectoryPickerResultDto {
            status: "unsupported".to_string(),
            path: None,
            error: None,
        }
    }

    pub async fn poll_directory_picker_result(&self) -> DirectoryPickerResultDto {
        DirectoryPickerResultDto {
            status: "unsupported".to_string(),
            path: None,
            error: None,
        }
    }

    pub fn push_incoming_file(&self, file: IncomingFileDto) {
        if let Ok(mut guard) = self.inner.queued_incoming_files.write() {
            guard.push(file);
        }
    }

    pub async fn list_incoming_files(&self) -> Vec<IncomingFileDto> {
        self.inner
            .queued_incoming_files
            .read()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn remove_incoming_file(&self, id: &str) {
        if let Ok(mut guard) = self.inner.queued_incoming_files.write() {
            guard.retain(|item| item.id != id);
        }
    }

    pub fn scan_media_file(&self, _path: &Path) {}

    async fn dispatch_sync(&self, _dark: Option<bool>) -> Option<SafeAreaInsetsDto> {
        self.cached_safe_area()
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_physical_insets_to_css_pixels_and_clamps_invalid_inputs() {
        let dto = physical_insets_to_css_px(84, 0, 42, -10, 2.625);
        assert_eq!(dto.top, 32.0);
        assert_eq!(dto.right, 0.0);
        assert_eq!(dto.bottom, 16.0);
        assert_eq!(dto.left, 0.0);
        assert!(dto.is_non_zero());

        let fallback = physical_insets_to_css_px(24, 0, 0, 0, 0.0);
        assert_eq!(fallback.top, 24.0);
    }

    #[test]
    fn formats_safe_area_css_variable_script() {
        let script = build_host_safe_area_js(SafeAreaInsetsDto {
            top: 28.5,
            right: 0.0,
            bottom: 15.25,
            left: 0.0,
        });
        assert!(script.contains("'--host-safe-area-top','28.50px'"));
        assert!(script.contains("'--host-safe-area-bottom','15.25px'"));
    }

    #[test]
    fn detects_sfnt_variable_table_and_skips_stock_cjk_collections() {
        let mut ttf = vec![0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0, 0, 0, 0, 0, 0];
        ttf.extend_from_slice(b"fvar");
        ttf.extend_from_slice(&[0u8; 12]);
        let info = inspect_font_header_bytes(&ttf).expect("valid ttf header");
        assert_eq!(info.mime_type, "font/ttf");
        assert_eq!(info.css_format, "truetype");
        assert!(info.variable);

        assert!(should_skip_stock_cjk_collection(
            Path::new("/system/fonts/NotoSansCJK-Regular.ttc"),
            0
        ));
        assert!(should_skip_stock_cjk_collection(
            Path::new("/system/fonts/CustomCollection.ttc"),
            2
        ));
        assert!(!should_skip_stock_cjk_collection(
            Path::new("/system/fonts/MapleMono-NF-CN-Regular.ttf"),
            0
        ));
    }

    #[test]
    fn tracks_desired_app_icon_across_updates() {
        let bridge = MobileUiBridge::new();
        assert_eq!(bridge.cached_desired_icon(), None);

        bridge.apply_app_icon(AppIconVariant::Porcelain);
        assert_eq!(
            bridge.cached_desired_icon(),
            Some(AppIconVariant::Porcelain)
        );

        bridge.apply_app_icon(AppIconVariant::Monolith);
        assert_eq!(bridge.cached_desired_icon(), Some(AppIconVariant::Monolith));
    }

    #[tokio::test]
    async fn tracks_fullscreen_and_screen_orientation_state() {
        let bridge = MobileUiBridge::new();
        assert!(!bridge.is_fullscreen());
        assert_eq!(bridge.orientation_mode(), ScreenOrientationMode::Auto);

        let _ = bridge
            .set_fullscreen(true, ScreenOrientationMode::Landscape)
            .await;
        assert!(bridge.is_fullscreen());
        assert_eq!(bridge.orientation_mode(), ScreenOrientationMode::Landscape);

        let _ = bridge
            .set_fullscreen(false, ScreenOrientationMode::Landscape)
            .await;
        assert!(!bridge.is_fullscreen());
        assert_eq!(bridge.orientation_mode(), ScreenOrientationMode::Auto);
        assert_eq!(
            ScreenOrientationMode::parse_or_default(Some("LANDSCAPE")),
            ScreenOrientationMode::Landscape
        );
        assert_eq!(
            ScreenOrientationMode::parse_or_default(Some("portrait")),
            ScreenOrientationMode::Portrait
        );
        assert_eq!(
            ScreenOrientationMode::parse_or_default(Some("unknown")),
            ScreenOrientationMode::Auto
        );
    }
}
