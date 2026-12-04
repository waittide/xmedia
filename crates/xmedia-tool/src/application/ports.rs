use std::path::{Path, PathBuf};

use async_trait::async_trait;
use xmedia_core::application::ports::BinaryPayload;
use xmedia_core::domain::error::DomainResult;
use xmedia_core::domain::library::MediaKind;

use crate::application::ops::{ToolboxCommand, ToolboxOutput, WebhookTestReportDto};
use crate::domain::config::{ToolSettings, XmediaWebhookConfig};
use crate::domain::media::{CompletenessFlags, MediaMetadataPatch, MediaMetadataPayload};
use crate::domain::workspace::{ManagedRoot, SandboxPath};
pub use xmedia_scraper::ports::{
    ScrapeCacheLookup, ScrapeCachePort, ScrapeCacheValue, ScrapeCacheWrite, ScraperProviderPort,
    ScraperTransportPort,
};

/// Port for persisting `ToolSettings` (roots, provider API keys, rename templates).
#[async_trait]
pub trait ConfigRepositoryPort: Send + Sync {
    async fn load(&self) -> DomainResult<ToolSettings>;
    async fn save(&self, settings: &ToolSettings) -> DomainResult<()>;
}

/// Sandbox-aware filesystem & sidecar operations port.
pub trait WorkspaceFsPort: Send + Sync {
    fn validate_safe_host_directory(&self, canonical: &Path, label: &str) -> DomainResult<()>;

    fn open_managed_root(
        &self,
        name: String,
        raw_path: &Path,
        default_kind: Option<MediaKind>,
    ) -> DomainResult<ManagedRoot>;

    fn resolve_existing_in_root(
        &self,
        root: &ManagedRoot,
        rel_path: &str,
    ) -> DomainResult<SandboxPath>;

    fn resolve_target_in_root(&self, root: &ManagedRoot, rel_path: &str) -> DomainResult<PathBuf>;

    fn find_companion_sidecars(&self, media_file: &Path) -> Vec<(PathBuf, String)>;

    fn collect_relocated_companions(
        &self,
        _root_path: &Path,
        _media_abs: &Path,
        _rendered_stem: &str,
        _parent_rel: &str,
        _target_parent_rel: &str,
        _meta: &MediaMetadataPayload,
    ) -> Vec<(String, String)> {
        Vec::new()
    }

    fn cleanup_empty_parent_dirs(&self, start_dir: &Path, stop_at_root: &Path);
}

/// Quick summary returned when scanning a directory listing so folder views remain fast.
#[derive(Debug, Clone)]
pub struct QuickFileSummary {
    pub display_title: String,
    pub display_subtitle: String,
    pub year: Option<i32>,
    pub completeness: CompletenessFlags,
    pub metadata: Option<MediaMetadataPayload>,
}

/// Read or write operation on embedded or sidecar media artwork.
#[derive(Debug, Clone, Copy)]
pub enum ArtworkIo<'a> {
    Read {
        slot: Option<&'a str>,
    },
    Write {
        slot: &'a str,
        bytes: &'a [u8],
        mime_type: &'a str,
    },
}

/// Port for inspecting and atomically writing metadata/artwork of local media files for one `MediaKind`.
#[async_trait]
pub trait MediaInspectorPort: Send + Sync {
    fn media_kind(&self) -> MediaKind;

    /// Returns `true` when `path` is a supported media file or standalone directory-backed media item.
    fn supports_path(&self, path: &Path) -> bool;

    /// Lightweight summary used when listing a directory.
    async fn summarize_file(&self, path: &Path, fallback_stem: &str) -> QuickFileSummary;

    /// Full metadata read (including streams, lyrics, ComicInfo.xml, OPF, NFO).
    async fn inspect_file(&self, path: &Path) -> DomainResult<MediaMetadataPayload>;

    /// Atomically applies a metadata patch to the file (or sidecar `.nfo` / `.lrc`).
    async fn write_metadata(
        &self,
        path: &Path,
        patch: &MediaMetadataPatch,
    ) -> DomainResult<MediaMetadataPayload>;

    /// Reads or writes embedded or sidecar artwork (`"cover"` / `"poster"` / `"fanart"` / `"thumb"`).
    async fn artwork(&self, path: &Path, op: ArtworkIo<'_>) -> DomainResult<Option<BinaryPayload>>;
}

/// Narrow command-dispatched port encapsulating format-specific content editing, packaging, and optimization.
pub trait MediaToolboxPort: Send + Sync {
    fn execute(&self, cmd: ToolboxCommand) -> DomainResult<ToolboxOutput>;
}

/// Port for testing connectivity and triggering incremental library scans on a linked `xmedia` server.
#[async_trait]
pub trait HttpWebhookPort: Send + Sync {
    async fn notify_rescan(&self, cfg: &XmediaWebhookConfig, changed_root_path: &Path);

    async fn dispatch_rescan(
        &self,
        cfg: &XmediaWebhookConfig,
        changed_root_path: Option<&Path>,
        trigger_scans: bool,
    ) -> DomainResult<WebhookTestReportDto>;
}
