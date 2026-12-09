use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use crate::domain::error::{DomainError, DomainResult};
use crate::domain::library::MediaKind;
use crate::infra::stream::sanitize_join;

/// Optional host callback invoked after a managed media file is committed to disk
/// (e.g., Android `MediaScannerConnection.scanFile` so File Manager / MediaStore
/// immediately indexes imported files in user-visible storage).
pub type MediaFileNotifier = Arc<dyn Fn(&Path) + Send + Sync>;

/// Dynamic managed-media root shared across book, comic, music, and video storages.
///
/// By default (when `custom_root` is `None`), each domain writes to
/// `<fallback_data_dir>/<domain>/uploads` — matching traditional server deployments.
///
/// When a standalone app user selects a user-visible storage directory (e.g.
/// `/storage/emulated/0/XMedia`), each domain writes to clean human-visible folders
/// (`Books/`, `Comics/`, `Music/`, `Videos/`) directly under `custom_root`, while
/// continuing to resolve previously imported files stored under `fallback_data_dir`.
#[derive(Clone)]
pub struct ManagedMediaRoot {
    fallback_data_dir: PathBuf,
    custom_root: Arc<RwLock<Option<PathBuf>>>,
    file_notifier: Arc<RwLock<Option<MediaFileNotifier>>>,
}

impl ManagedMediaRoot {
    pub fn new(fallback_data_dir: impl AsRef<Path>) -> Self {
        Self {
            fallback_data_dir: fallback_data_dir.as_ref().to_path_buf(),
            custom_root: Arc::new(RwLock::new(None)),
            file_notifier: Arc::new(RwLock::new(None)),
        }
    }

    pub fn with_custom_root(
        fallback_data_dir: impl AsRef<Path>,
        custom_root: Option<PathBuf>,
    ) -> Self {
        Self {
            fallback_data_dir: fallback_data_dir.as_ref().to_path_buf(),
            custom_root: Arc::new(RwLock::new(custom_root)),
            file_notifier: Arc::new(RwLock::new(None)),
        }
    }

    pub fn fallback_data_dir(&self) -> &Path {
        &self.fallback_data_dir
    }

    pub fn custom_root(&self) -> Option<PathBuf> {
        self.custom_root.read().ok().and_then(|g| g.clone())
    }

    pub fn active_root(&self) -> PathBuf {
        self.custom_root()
            .unwrap_or_else(|| self.fallback_data_dir.clone())
    }

    pub fn set_file_notifier(&self, notifier: Option<MediaFileNotifier>) {
        if let Ok(mut guard) = self.file_notifier.write() {
            *guard = notifier;
        }
    }

    pub fn notify_file_written(&self, path: &Path) {
        if let Some(cb) = self.file_notifier.read().ok().and_then(|g| g.clone()) {
            cb(path);
        }
    }

    /// Validates that `next` (when `Some`) is an absolute writable directory, creates
    /// it if needed, and updates the live root used for all subsequent managed imports.
    pub fn set_custom_root(&self, next: Option<PathBuf>) -> DomainResult<()> {
        let validated = match next {
            Some(path) => {
                if !path.is_absolute() {
                    return Err(DomainError::Validation(
                        "storage directory path must be absolute".into(),
                    ));
                }
                ensure_writable_directory(&path)?;
                Some(path)
            }
            None => None,
        };
        let mut guard = self
            .custom_root
            .write()
            .map_err(|_| DomainError::Storage("media root lock poisoned".into()))?;
        *guard = validated;
        Ok(())
    }

    pub fn domain_folder_name(kind: MediaKind) -> &'static str {
        match kind {
            MediaKind::Book => "Books",
            MediaKind::Comic => "Comics",
            MediaKind::Music => "Music",
            MediaKind::Video => "Videos",
        }
    }

    pub fn fallback_uploads_dir(&self, kind: MediaKind) -> PathBuf {
        self.fallback_data_dir.join(kind.as_str()).join("uploads")
    }

    /// Returns the active uploads directory for `kind` without creating it.
    pub fn uploads_dir(&self, kind: MediaKind) -> PathBuf {
        if let Some(custom) = self.custom_root() {
            custom.join(Self::domain_folder_name(kind))
        } else {
            self.fallback_uploads_dir(kind)
        }
    }

    /// Ensures the active uploads directory for `kind` exists on disk and returns it.
    pub fn ensure_uploads_dir(&self, kind: MediaKind) -> DomainResult<PathBuf> {
        let dir = self.uploads_dir(kind);
        std::fs::create_dir_all(&dir).map_err(|e| {
            DomainError::Storage(format!(
                "failed to create {} storage directory '{}': {e}",
                kind.as_str(),
                dir.display()
            ))
        })?;
        Ok(dir)
    }

    /// Async variant of `ensure_uploads_dir`.
    pub async fn ensure_uploads_dir_async(&self, kind: MediaKind) -> DomainResult<PathBuf> {
        let dir = self.uploads_dir(kind);
        tokio::fs::create_dir_all(&dir).await.map_err(|e| {
            DomainError::Storage(format!(
                "failed to create {} storage directory '{}': {e}",
                kind.as_str(),
                dir.display()
            ))
        })?;
        Ok(dir)
    }

    /// Resolves a managed `storage_key`, checking the active uploads directory first
    /// and falling back to the legacy `fallback_data_dir/<domain>/uploads` directory
    /// so files imported before changing storage directories remain readable.
    pub fn resolve_managed_file(
        &self,
        kind: MediaKind,
        storage_key: &str,
    ) -> DomainResult<PathBuf> {
        let active_dir = self.uploads_dir(kind);
        let active_path = sanitize_join(&active_dir, storage_key)?;
        if active_path.exists() {
            return Ok(active_path);
        }
        let fallback_dir = self.fallback_uploads_dir(kind);
        if fallback_dir != active_dir {
            let fallback_path = sanitize_join(&fallback_dir, storage_key)?;
            if fallback_path.exists() {
                return Ok(fallback_path);
            }
        }
        Ok(active_path)
    }

    /// Returns all candidate roots (active + fallback) that may hold managed files for `kind`.
    pub fn candidate_uploads_dirs(&self, kind: MediaKind) -> Vec<PathBuf> {
        let active_dir = self.uploads_dir(kind);
        let fallback_dir = self.fallback_uploads_dir(kind);
        if fallback_dir == active_dir {
            vec![active_dir]
        } else {
            vec![active_dir, fallback_dir]
        }
    }
}

/// Ensures `dir` exists and is writable by creating and deleting a small probe file.
pub fn ensure_writable_directory(dir: &Path) -> DomainResult<()> {
    std::fs::create_dir_all(dir).map_err(|e| {
        DomainError::Storage(format!(
            "cannot create storage directory '{}': {e}",
            dir.display()
        ))
    })?;
    let probe = dir.join(format!(".xmedia_write_probe_{}", uuid::Uuid::now_v7()));
    std::fs::write(&probe, b"ok").map_err(|e| {
        DomainError::Storage(format!(
            "storage directory '{}' is not writable: {e}",
            dir.display()
        ))
    })?;
    let _ = std::fs::remove_file(&probe);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_root_uses_visible_domain_subfolders_and_falls_back_to_legacy_files() {
        let fallback = tempfile::tempdir().expect("fallback");
        let custom = tempfile::tempdir().expect("custom");

        let root = ManagedMediaRoot::new(fallback.path());
        assert_eq!(
            root.uploads_dir(MediaKind::Book),
            fallback.path().join("book").join("uploads")
        );

        let legacy_dir = root
            .ensure_uploads_dir(MediaKind::Book)
            .expect("legacy dir");
        let legacy_file = legacy_dir.join("legacy.epub");
        std::fs::write(&legacy_file, b"legacy").expect("write legacy");

        root.set_custom_root(Some(custom.path().to_path_buf()))
            .expect("set custom root");
        assert_eq!(
            root.uploads_dir(MediaKind::Book),
            custom.path().join("Books")
        );
        assert_eq!(
            root.uploads_dir(MediaKind::Comic),
            custom.path().join("Comics")
        );
        assert_eq!(
            root.uploads_dir(MediaKind::Music),
            custom.path().join("Music")
        );
        assert_eq!(
            root.uploads_dir(MediaKind::Video),
            custom.path().join("Videos")
        );

        // Legacy file still resolves seamlessly after switching storage directory.
        assert_eq!(
            root.resolve_managed_file(MediaKind::Book, "legacy.epub")
                .expect("resolve legacy"),
            legacy_file
        );

        // New file in custom root resolves directly to custom root.
        let active_dir = root
            .ensure_uploads_dir(MediaKind::Book)
            .expect("active dir");
        let active_file = active_dir.join("new.epub");
        std::fs::write(&active_file, b"new").expect("write new");
        assert_eq!(
            root.resolve_managed_file(MediaKind::Book, "new.epub")
                .expect("resolve new"),
            active_file
        );
    }

    #[test]
    fn relative_storage_dir_is_rejected() {
        let fallback = tempfile::tempdir().expect("fallback");
        let root = ManagedMediaRoot::new(fallback.path());
        let err = root
            .set_custom_root(Some(PathBuf::from("relative/path")))
            .expect_err("relative path must fail");
        assert!(matches!(err, DomainError::Validation(_)));
    }
}
