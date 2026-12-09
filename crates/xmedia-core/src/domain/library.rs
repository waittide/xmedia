#[cfg(feature = "server")]
use std::collections::BTreeMap;
#[cfg(feature = "server")]
use std::path::{Path, PathBuf};

#[cfg(feature = "server")]
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::domain::error::{DomainError, DomainResult};

#[cfg(feature = "server")]
crate::define_uuid_id!(LibraryId);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Book,
    Comic,
    Music,
    Video,
}

impl MediaKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Book => "book",
            Self::Comic => "comic",
            Self::Music => "music",
            Self::Video => "video",
        }
    }

    #[cfg(feature = "server")]
    fn default_managed_name(self) -> &'static str {
        match self {
            Self::Book => "Uploaded Books",
            Self::Comic => "Uploaded Comics",
            Self::Music => "Uploaded Music",
            Self::Video => "Uploaded Videos",
        }
    }

    pub fn parse(raw: &str) -> DomainResult<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "book" | "books" => Ok(Self::Book),
            "comic" | "comics" => Ok(Self::Comic),
            "music" | "audio" => Ok(Self::Music),
            "video" | "videos" => Ok(Self::Video),
            other => Err(DomainError::Validation(format!(
                "unknown media kind: {other}"
            ))),
        }
    }
}

#[cfg(feature = "server")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LibraryKind {
    Managed,
    LocalMount { root_path: String },
}

#[cfg(feature = "server")]
impl LibraryKind {
    pub fn is_managed(&self) -> bool {
        matches!(self, Self::Managed)
    }

    pub fn root_path(&self) -> Option<&str> {
        match self {
            Self::Managed => None,
            Self::LocalMount { root_path } => Some(root_path.as_str()),
        }
    }
}

#[cfg(feature = "server")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ScanStatus {
    #[default]
    Idle,
    Scanning {
        scanned: u64,
        #[serde(default)]
        total: Option<u64>,
    },
    Completed {
        scanned: u64,
        added: u64,
        updated: u64,
        missing: u64,
    },
    Failed {
        message: String,
    },
}

#[cfg(feature = "server")]
impl ScanStatus {
    pub fn is_scanning(&self) -> bool {
        matches!(self, Self::Scanning { .. })
    }
}

#[cfg(feature = "server")]
fn paths_overlap(a: &Path, b: &Path) -> bool {
    a == b || a.starts_with(b) || b.starts_with(a)
}

#[cfg(feature = "server")]
fn verify_mount_prefixes(canonical_path: &Path, prefixes: &[PathBuf]) -> DomainResult<()> {
    if prefixes.is_empty() || prefixes.iter().any(|p| canonical_path.starts_with(p)) {
        Ok(())
    } else {
        Err(DomainError::Forbidden(
            "mount path is outside the configured allowed mount prefixes".into(),
        ))
    }
}

#[cfg(feature = "server")]
fn default_true() -> bool {
    true
}

#[cfg(feature = "server")]
fn default_watch_debounce_secs() -> u64 {
    45
}

#[cfg(feature = "server")]
fn default_scan_interval_hours() -> u32 {
    12
}

/// Auto-discovery mode for a mounted NAS/local library directory.
#[cfg(feature = "server")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LibraryWatchMode {
    #[default]
    Manual,
    /// OS filesystem watcher (`notify`) with quiet-period debounce + size stability check.
    Realtime,
    /// Low-frequency periodic incremental scan (SMB/NFS/cloud mounts & HDD spin-down friendly).
    Periodic,
}

/// Per-library metadata scraping & auto-discovery policy.
#[cfg(feature = "server")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibrarySettings {
    /// Write standard sidecar/tags (.nfo / ComicInfo.xml / OPF / audio tags & artwork) on scrape.
    /// Defaults to `true`; degrades gracefully to DB-only on read-only mounts.
    #[serde(default = "default_true")]
    pub write_sidecar_on_scrape: bool,
    /// Auto-discovery mode for `LocalMount` libraries.
    #[serde(default)]
    pub watch_mode: LibraryWatchMode,
    /// Quiet period (seconds) before triggering a scan after filesystem activity in `Realtime` mode.
    #[serde(default = "default_watch_debounce_secs")]
    pub watch_debounce_secs: u64,
    /// Interval (hours) between periodic scans in `Periodic` mode.
    #[serde(default = "default_scan_interval_hours")]
    pub scan_interval_hours: u32,
    /// Automatically run silent high-confidence scraping after a library scan discovers new items.
    #[serde(default)]
    pub auto_scrape_on_scan: bool,
    /// Only populate missing fields during automatic scraping, preserving local NFO/tags/edits.
    #[serde(default = "default_true")]
    pub only_fill_missing_on_auto_scrape: bool,
}

#[cfg(feature = "server")]
impl Default for LibrarySettings {
    fn default() -> Self {
        Self {
            write_sidecar_on_scrape: true,
            watch_mode: LibraryWatchMode::Manual,
            watch_debounce_secs: default_watch_debounce_secs(),
            scan_interval_hours: default_scan_interval_hours(),
            auto_scrape_on_scan: false,
            only_fill_missing_on_auto_scrape: true,
        }
    }
}

#[cfg(feature = "server")]
impl LibrarySettings {
    pub fn normalized(mut self) -> Self {
        self.watch_debounce_secs = self.watch_debounce_secs.clamp(5, 300);
        self.scan_interval_hours = self.scan_interval_hours.clamp(1, 168);
        self
    }
}

#[cfg(feature = "server")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Library {
    pub id: LibraryId,
    pub name: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub localized_names: BTreeMap<String, String>,
    pub media_kind: MediaKind,
    pub kind: LibraryKind,
    #[serde(default)]
    pub settings: LibrarySettings,
    pub scan_status: ScanStatus,
    pub last_scanned_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[cfg(feature = "server")]
impl Library {
    pub fn new_managed(media_kind: MediaKind) -> DomainResult<Self> {
        let name = Self::validate_name(media_kind.default_managed_name().to_string())?;
        let now = Timestamp::now();
        Ok(Self {
            id: LibraryId::new(),
            name,
            localized_names: BTreeMap::new(),
            media_kind,
            kind: LibraryKind::Managed,
            settings: LibrarySettings::default(),
            scan_status: ScanStatus::Idle,
            last_scanned_at: None,
            created_at: now,
            updated_at: now,
        })
    }

    pub fn new_local_mount(
        media_kind: MediaKind,
        name: impl Into<String>,
        canonical_path: &Path,
        allowed_prefixes: &[PathBuf],
        data_dir: Option<&Path>,
        existing_mounts: &[(String, PathBuf)],
    ) -> DomainResult<Self> {
        let name = Self::validate_name(name.into())?;
        Self::check_mount_overlap(canonical_path, allowed_prefixes, data_dir, existing_mounts)?;
        let root_path = canonical_path.to_string_lossy().trim().to_string();
        if root_path.is_empty() {
            return Err(DomainError::Validation(
                "library root path cannot be empty".into(),
            ));
        }
        let now = Timestamp::now();
        Ok(Self {
            id: LibraryId::new(),
            name,
            localized_names: BTreeMap::new(),
            media_kind,
            kind: LibraryKind::LocalMount { root_path },
            settings: LibrarySettings::default(),
            scan_status: ScanStatus::Idle,
            last_scanned_at: None,
            created_at: now,
            updated_at: now,
        })
    }

    fn check_mount_overlap(
        canonical_path: &Path,
        allowed_prefixes: &[PathBuf],
        data_dir: Option<&Path>,
        existing_mounts: &[(String, PathBuf)],
    ) -> DomainResult<()> {
        verify_mount_prefixes(canonical_path, allowed_prefixes)?;
        if let Some(data) = data_dir
            && paths_overlap(canonical_path, data)
        {
            return Err(DomainError::Validation(
                "mount path cannot overlap with xmedia data directory".into(),
            ));
        }
        for (existing_name, existing_path) in existing_mounts {
            if paths_overlap(canonical_path, existing_path) {
                return Err(DomainError::Validation(format!(
                    "mount path overlaps with existing library '{existing_name}'"
                )));
            }
        }
        Ok(())
    }

    fn validate_name(raw: String) -> DomainResult<String> {
        let trimmed = raw.trim().to_string();
        let char_len = trimmed.chars().count();
        if char_len == 0 || char_len > 128 {
            return Err(DomainError::Validation(
                "library name must be between 1 and 128 characters".into(),
            ));
        }
        Ok(trimmed)
    }

    pub fn normalize_localized_names(
        raw: BTreeMap<String, String>,
    ) -> DomainResult<BTreeMap<String, String>> {
        let mut normalized = BTreeMap::new();
        for (raw_locale, raw_value) in raw {
            let locale = raw_locale.trim();
            let value = raw_value.trim();
            if locale.is_empty() || value.is_empty() {
                continue;
            }
            if locale.len() > 32
                || !locale
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
            {
                return Err(DomainError::Validation(format!(
                    "invalid locale code '{locale}' for localized repository name"
                )));
            }
            if value.chars().count() > 128 {
                return Err(DomainError::Validation(
                    "localized library name must be at most 128 characters".into(),
                ));
            }
            normalized.insert(locale.to_string(), value.to_string());
        }
        if normalized.len() > 32 {
            return Err(DomainError::Validation(
                "at most 32 localized names are supported".into(),
            ));
        }
        Ok(normalized)
    }

    pub fn rename(&mut self, name: impl Into<String>) -> DomainResult<()> {
        self.name = Self::validate_name(name.into())?;
        self.updated_at = Timestamp::now();
        Ok(())
    }

    pub fn set_localized_names(
        &mut self,
        localized_names: BTreeMap<String, String>,
    ) -> DomainResult<()> {
        self.localized_names = Self::normalize_localized_names(localized_names)?;
        self.updated_at = Timestamp::now();
        Ok(())
    }

    pub fn update_settings(&mut self, settings: LibrarySettings) {
        self.settings = settings.normalized();
        self.updated_at = Timestamp::now();
    }

    pub fn set_scan_status(&mut self, status: ScanStatus) {
        let now = Timestamp::now();
        if matches!(status, ScanStatus::Completed { .. }) {
            self.last_scanned_at = Some(now);
        }
        self.scan_status = status;
        self.updated_at = now;
    }

    pub fn ensure_scannable(&self) -> DomainResult<()> {
        if self.kind.is_managed() {
            return Err(DomainError::Validation(
                "managed upload library does not require directory scanning".into(),
            ));
        }
        if self.scan_status.is_scanning() {
            return Err(DomainError::Conflict(
                "library scan is already in progress".into(),
            ));
        }
        Ok(())
    }

    pub fn ensure_deletable(&self) -> DomainResult<()> {
        if self.kind.is_managed() {
            return Err(DomainError::Validation(
                "default managed library cannot be deleted".into(),
            ));
        }
        Ok(())
    }

    pub fn recover_interrupted_scan(&mut self, reason: impl Into<String>) -> bool {
        if self.scan_status.is_scanning() {
            self.set_scan_status(ScanStatus::Failed {
                message: reason.into(),
            });
            true
        } else {
            false
        }
    }
}
