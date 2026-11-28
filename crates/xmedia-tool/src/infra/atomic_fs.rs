use std::io::{BufReader, Write};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use tempfile::NamedTempFile;
use uuid::Uuid;
use xmedia_core::domain::error::{DomainError, DomainResult};
use zip::ZipArchive;

use crate::domain::workspace::SHARED_DIR_SIDECAR_FILES;

/// RAII rollback guard holding a sibling `.xmedia-bak` snapshot of an existing file.
/// Automatically restores `target` if dropped before `commit()` is called.
pub struct FileRollbackGuard {
    target: PathBuf,
    bak_path: PathBuf,
    active: bool,
}

impl FileRollbackGuard {
    pub fn stage(target: &Path) -> DomainResult<Option<Self>> {
        if !target.is_file() {
            return Ok(None);
        }
        let parent = target.parent().ok_or_else(|| {
            DomainError::Storage(format!("target path '{}' has no parent", target.display()))
        })?;
        let fname = target
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("media");
        let bak_path = parent.join(format!(".{fname}.{}.xmedia-bak", Uuid::now_v7().simple()));
        std::fs::copy(target, &bak_path).map_err(|e| {
            DomainError::Storage(format!(
                "failed creating rollback backup for '{}': {e}",
                target.display()
            ))
        })?;
        if let Ok(bak_file) = std::fs::File::open(&bak_path) {
            let _ = bak_file.sync_all();
        }
        Ok(Some(Self {
            target: target.to_path_buf(),
            bak_path,
            active: true,
        }))
    }

    pub fn commit(mut self) {
        self.active = false;
        let _ = std::fs::remove_file(&self.bak_path);
    }
}

impl Drop for FileRollbackGuard {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        if self.bak_path.is_file() {
            let _ = std::fs::rename(&self.bak_path, &self.target);
        }
    }
}

fn verify_staged_media_integrity(target: &Path, staging: &Path) -> DomainResult<()> {
    let ext = target
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if matches!(ext.as_str(), "epub" | "cbz" | "zip") {
        let f = std::fs::File::open(staging).map_err(|e| {
            DomainError::Storage(format!("failed opening staged archive for verify: {e}"))
        })?;
        let archive = ZipArchive::new(BufReader::new(f)).map_err(|e| {
            DomainError::Validation(format!(
                "staged archive '{}' failed post-write integrity check: {e}",
                target.display()
            ))
        })?;
        if archive.is_empty() {
            return Err(DomainError::Validation(format!(
                "staged archive '{}' is unexpectedly empty",
                target.display()
            )));
        }
    }
    Ok(())
}

fn apply_target_permissions(target: &Path, staging: &Path) {
    if let Ok(meta) = std::fs::metadata(target) {
        let _ = std::fs::set_permissions(staging, meta.permissions());
    } else {
        #[cfg(unix)]
        {
            let _ = std::fs::set_permissions(staging, std::fs::Permissions::from_mode(0o644));
        }
    }
}

/// Writes `bytes` to a sibling temporary file, fsyncs, preserves file permissions, and atomically replaces `target`.
pub fn atomic_write_bytes(target: &Path, bytes: &[u8]) -> DomainResult<()> {
    let parent = target.parent().ok_or_else(|| {
        DomainError::Storage(format!("target path '{}' has no parent", target.display()))
    })?;
    std::fs::create_dir_all(parent).map_err(|e| {
        DomainError::Storage(format!(
            "failed to create parent directory '{}': {e}",
            parent.display()
        ))
    })?;

    let mut tmp = NamedTempFile::new_in(parent).map_err(|e| {
        DomainError::Storage(format!(
            "failed to create temp file in '{}': {e}",
            parent.display()
        ))
    })?;
    tmp.write_all(bytes)
        .map_err(|e| DomainError::Storage(format!("failed writing temp file: {e}")))?;
    tmp.as_file()
        .sync_all()
        .map_err(|e| DomainError::Storage(format!("failed syncing temp file: {e}")))?;
    apply_target_permissions(target, tmp.path());
    tmp.persist(target).map_err(|e| {
        DomainError::Storage(format!(
            "failed atomically persisting '{}': {e}",
            target.display()
        ))
    })?;
    Ok(())
}

/// Writes sensitive configuration `bytes` to a sibling temporary file with strict owner-only
/// (`0o600` on Unix) permissions, fsyncs, and atomically replaces `target`.
pub fn atomic_write_private_bytes(target: &Path, bytes: &[u8]) -> DomainResult<()> {
    let parent = target.parent().ok_or_else(|| {
        DomainError::Storage(format!("target path '{}' has no parent", target.display()))
    })?;
    std::fs::create_dir_all(parent).map_err(|e| {
        DomainError::Storage(format!(
            "failed to create parent directory '{}': {e}",
            parent.display()
        ))
    })?;

    let mut tmp = NamedTempFile::new_in(parent).map_err(|e| {
        DomainError::Storage(format!(
            "failed to create temp file in '{}': {e}",
            parent.display()
        ))
    })?;
    #[cfg(unix)]
    {
        std::fs::set_permissions(tmp.path(), std::fs::Permissions::from_mode(0o600)).map_err(
            |e| DomainError::Storage(format!("failed setting 0600 permissions on temp file: {e}")),
        )?;
    }
    tmp.write_all(bytes)
        .map_err(|e| DomainError::Storage(format!("failed writing temp file: {e}")))?;
    tmp.as_file()
        .sync_all()
        .map_err(|e| DomainError::Storage(format!("failed syncing temp file: {e}")))?;
    tmp.persist(target).map_err(|e| {
        DomainError::Storage(format!(
            "failed atomically persisting '{}': {e}",
            target.display()
        ))
    })?;
    Ok(())
}

/// Writes a fresh replacement for `target` via `build(temp_path)` without pre-copying `target`,
/// preserves permissions, fsyncs, and atomically replaces `target`.
pub fn atomic_write_via_temp<F>(target: &Path, build: F) -> DomainResult<()>
where
    F: FnOnce(&Path) -> DomainResult<()>,
{
    let parent = target.parent().ok_or_else(|| {
        DomainError::Storage(format!("target path '{}' has no parent", target.display()))
    })?;
    std::fs::create_dir_all(parent).map_err(|e| {
        DomainError::Storage(format!(
            "failed to create parent directory '{}': {e}",
            parent.display()
        ))
    })?;

    let tmp = NamedTempFile::new_in(parent).map_err(|e| {
        DomainError::Storage(format!(
            "failed to create temp file in '{}': {e}",
            parent.display()
        ))
    })?;

    build(tmp.path())?;

    let reopened = std::fs::File::open(tmp.path())
        .map_err(|e| DomainError::Storage(format!("failed reopening staging file: {e}")))?;
    let _ = reopened.sync_all();
    verify_staged_media_integrity(target, tmp.path())?;
    apply_target_permissions(target, tmp.path());

    let rollback = FileRollbackGuard::stage(target)?;
    tmp.persist(target).map_err(|e| {
        DomainError::Storage(format!(
            "failed atomically replacing '{}': {e}",
            target.display()
        ))
    })?;
    if let Some(guard) = rollback {
        guard.commit();
    }
    Ok(())
}

/// Copies `target` to a sibling temporary file, runs `mutate(temp_path)`, fsyncs, preserves
/// permissions, and atomically replaces `target` so the source file is never partially overwritten on error.
pub fn atomic_mutate_copy<F>(target: &Path, mutate: F) -> DomainResult<()>
where
    F: FnOnce(&Path) -> DomainResult<()>,
{
    let parent = target.parent().ok_or_else(|| {
        DomainError::Storage(format!("target path '{}' has no parent", target.display()))
    })?;
    let tmp = NamedTempFile::new_in(parent).map_err(|e| {
        DomainError::Storage(format!(
            "failed to create temp file in '{}': {e}",
            parent.display()
        ))
    })?;
    std::fs::copy(target, tmp.path()).map_err(|e| {
        DomainError::Storage(format!(
            "failed copying '{}' to staging file: {e}",
            target.display()
        ))
    })?;

    mutate(tmp.path())?;

    let reopened = std::fs::File::open(tmp.path())
        .map_err(|e| DomainError::Storage(format!("failed reopening staging file: {e}")))?;
    let _ = reopened.sync_all();
    verify_staged_media_integrity(target, tmp.path())?;
    apply_target_permissions(target, tmp.path());

    let rollback = FileRollbackGuard::stage(target)?;
    tmp.persist(target).map_err(|e| {
        DomainError::Storage(format!(
            "failed atomically replacing '{}': {e}",
            target.display()
        ))
    })?;
    if let Some(guard) = rollback {
        guard.commit();
    }
    Ok(())
}

/// Discovers companion sidecar files sharing the same filename stem in the same directory
/// (e.g. `song.lrc`, `book.opf`, `book.jpg`, `movie.nfo`, `movie.zh.srt`, `movie-poster.jpg`),
/// returning `(path, suffix_after_stem)`.
pub fn find_companion_sidecars(media_file: &Path) -> Vec<(PathBuf, String)> {
    let Some(parent) = media_file.parent() else {
        return Vec::new();
    };
    let Some(stem) = media_file.file_stem().and_then(|s| s.to_str()) else {
        return Vec::new();
    };
    let main_is_image = media_file
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp" | "avif"
            )
        });
    let Ok(entries) = std::fs::read_dir(parent) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if p == media_file || !p.is_file() {
            continue;
        }
        let Some(fname) = p.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let Some(rest) = fname.strip_prefix(stem) else {
            continue;
        };
        let lower = rest.to_ascii_lowercase();
        let is_companion = if rest.starts_with('.') {
            lower.ends_with(".lrc")
                || lower.ends_with(".nfo")
                || lower.ends_with(".opf")
                || lower.ends_with(".srt")
                || lower.ends_with(".ass")
                || lower.ends_with(".ssa")
                || lower.ends_with(".vtt")
                || (!main_is_image && matches!(lower.as_str(), ".jpg" | ".jpeg" | ".png" | ".webp"))
        } else if rest.starts_with('-') {
            matches!(
                lower.as_str(),
                "-poster.jpg"
                    | "-poster.jpeg"
                    | "-poster.png"
                    | "-poster.webp"
                    | "-fanart.jpg"
                    | "-fanart.jpeg"
                    | "-fanart.png"
                    | "-fanart.webp"
                    | "-thumb.jpg"
                    | "-thumb.jpeg"
                    | "-thumb.png"
                    | "-thumb.webp"
            )
        } else {
            false
        };
        if is_companion {
            let suffix = rest.to_string();
            out.push((p, suffix));
        }
    }
    out
}

/// Additional orphan-only filenames cleaned when a vacated directory has no media files left.
const EXTRA_ORPHAN_DIR_SIDECAR_FILES: &[&str] = &[
    "backdrop.jpg",
    "backdrop.jpeg",
    "backdrop.png",
    "backdrop.webp",
    ".ds_store",
    "thumbs.db",
];

fn is_orphan_jellyfin_dir_sidecar(file_name: &str) -> bool {
    let lower = file_name.to_ascii_lowercase();
    SHARED_DIR_SIDECAR_FILES.contains(&lower.as_str())
        || EXTRA_ORPHAN_DIR_SIDECAR_FILES.contains(&lower.as_str())
}

/// Removes vacated directories starting at `start_dir` walking upward, strictly stopping before `stop_at_root`.
///
/// If a vacated Jellyfin movie/season/series directory no longer contains any media or user files
/// (only orphan `movie.nfo` / `season.nfo` / `tvshow.nfo` / `poster.*` / `fanart.*`), those orphan
/// metadata files are removed first so no empty 0-file ghost folder is left behind on re-scrape/rename.
pub fn cleanup_empty_parent_dirs(start_dir: &Path, stop_at_root: &Path) {
    let mut cur = Some(start_dir);
    while let Some(dir) = cur {
        if dir == stop_at_root || !dir.starts_with(stop_at_root) {
            break;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            break;
        };
        let mut orphan_files = Vec::new();
        let mut has_non_orphan = false;
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                has_non_orphan = true;
                break;
            }
            let Some(fname) = p.file_name().and_then(|s| s.to_str()) else {
                has_non_orphan = true;
                break;
            };
            if is_orphan_jellyfin_dir_sidecar(fname) {
                orphan_files.push(p);
            } else {
                has_non_orphan = true;
                break;
            }
        }
        if has_non_orphan {
            break;
        }
        for orphan in orphan_files {
            let _ = std::fs::remove_file(orphan);
        }
        if std::fs::remove_dir(dir).is_ok() {
            cur = dir.parent();
        } else {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rollback_guard_restores_original_file_on_drop_and_rejects_corrupt_cbz() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("chapter.txt");
        std::fs::write(&target, b"original-bytes").unwrap();

        {
            let _guard = FileRollbackGuard::stage(&target).unwrap();
            std::fs::write(&target, b"corrupted-partial").unwrap();
            // dropped without commit() -> restores original-bytes
        }
        assert_eq!(std::fs::read(&target).unwrap(), b"original-bytes");

        let cbz = tmp.path().join("broken.cbz");
        std::fs::write(&cbz, b"keep-me").unwrap();
        let err = atomic_write_via_temp(&cbz, |staging| {
            std::fs::write(staging, b"not-a-valid-zip").unwrap();
            Ok(())
        });
        assert!(err.is_err());
        assert_eq!(std::fs::read(&cbz).unwrap(), b"keep-me");
    }
}
