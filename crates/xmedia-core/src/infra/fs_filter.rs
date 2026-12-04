use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Tracks filesystem paths recently written by XMedia itself (sidecars, covers, in-place EPUB/audio tags)
/// so the realtime filesystem watcher does not self-trigger redundant rescans or HDD spin-ups.
#[derive(Debug, Default)]
pub struct WriteSuppressionTracker {
    entries: Mutex<HashMap<PathBuf, Instant>>,
}

impl WriteSuppressionTracker {
    pub fn new() -> Self {
        Self::default()
    }

    fn normalize(path: &Path) -> PathBuf {
        path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
    }

    pub fn suppress_path(&self, path: &Path, ttl: Duration) {
        let deadline = Instant::now() + ttl;
        let norm = Self::normalize(path);
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        guard.insert(norm, deadline);
        if !path.as_os_str().is_empty() {
            guard.insert(path.to_path_buf(), deadline);
        }
        if guard.len() > 2048 {
            let now = Instant::now();
            guard.retain(|_, exp| *exp > now);
        }
    }

    pub fn suppress_paths(&self, paths: &[PathBuf], ttl: Duration) {
        if paths.is_empty() {
            return;
        }
        let deadline = Instant::now() + ttl;
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        for p in paths {
            guard.insert(Self::normalize(p), deadline);
            guard.insert(p.clone(), deadline);
        }
        if guard.len() > 2048 {
            let now = Instant::now();
            guard.retain(|_, exp| *exp > now);
        }
    }

    /// Zero-syscall exact-path lookup suitable for hot async loops.
    pub fn is_suppressed_exact(&self, path: &Path) -> bool {
        let now = Instant::now();
        let guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        guard.get(path).is_some_and(|exp| *exp > now)
    }

    pub fn is_suppressed(&self, path: &Path) -> bool {
        let now = Instant::now();
        {
            let guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            if guard.is_empty() {
                return false;
            }
            if guard.get(path).is_some_and(|exp| *exp > now) {
                return true;
            }
        }
        // Perform filesystem canonicalize outside the mutex so slow NAS mounts never contend.
        if let Ok(canon) = path.canonicalize() {
            let guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            if guard.get(&canon).is_some_and(|exp| *exp > now) {
                return true;
            }
        }
        false
    }
}

/// Directory names commonly produced by NAS systems, OS indexers, or trash bins.
const IGNORED_NAS_DIR_NAMES: &[&str] = &[
    "@eadir",
    "#recycle",
    "#snapshot",
    ".@__thumb",
    "$recycle.bin",
    "system volume information",
    "__macosx",
    "lost+found",
    "recycle.bin",
    "thumbs",
];

/// Exact file names commonly produced as OS/NAS thumbnails or metadata noise.
const IGNORED_NAS_FILE_NAMES: &[&str] = &[
    "thumbs.db",
    "desktop.ini",
    ".ds_store",
    ".nomedia",
    ".xmediaignore",
];

/// Suffixes belonging to incomplete downloads / in-progress transfers.
const INCOMPLETE_DOWNLOAD_SUFFIXES: &[&str] = &[
    ".part",
    ".tmp",
    ".crdownload",
    ".!qb",
    ".downloading",
    ".aria2",
    ".bc!",
    ".utpart",
];

/// Returns true if a directory name should never be descended during media scanning.
pub fn is_ignored_nas_dir_name(name: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.starts_with('.') {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    IGNORED_NAS_DIR_NAMES.contains(&lower.as_str())
}

/// Returns true if a file name should be skipped during media scanning.
pub fn is_ignored_nas_file_name(name: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.starts_with('.') {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    if IGNORED_NAS_FILE_NAMES.contains(&lower.as_str()) {
        return true;
    }
    INCOMPLETE_DOWNLOAD_SUFFIXES
        .iter()
        .any(|suf| lower.ends_with(suf))
}

/// Returns true if `dir` contains a `.nomedia` or `.xmediaignore` opt-out marker file.
pub fn dir_has_ignore_marker(dir: &Path) -> bool {
    dir.join(".nomedia").exists() || dir.join(".xmediaignore").exists()
}

/// Combined directory predicate for `WalkDir::filter_entry` or recursive directory scanners.
/// Note: callers should always allow the scan root itself (`depth == 0`).
pub fn should_descend_nas_dir(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    if is_ignored_nas_dir_name(name) {
        return false;
    }
    !dir_has_ignore_marker(path)
}

/// Combined file predicate for NAS media scanners.
pub fn should_index_nas_file(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    !is_ignored_nas_file_name(name)
}

/// Predicate ready to pass into `walkdir::IntoIter::filter_entry`.
pub fn allow_walkdir_entry(depth: usize, path: &Path, is_dir: bool) -> bool {
    if depth == 0 {
        return true;
    }
    if is_dir {
        should_descend_nas_dir(path)
    } else {
        should_index_nas_file(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn nas_junk_dirs_and_incomplete_downloads_are_filtered() {
        for dir in [
            "@eaDir",
            "#recycle",
            ".@__thumb",
            "$RECYCLE.BIN",
            "__MACOSX",
            ".git",
        ] {
            assert!(is_ignored_nas_dir_name(dir), "should ignore dir {dir}");
        }
        assert!(!is_ignored_nas_dir_name("Season 01"));

        for file in [
            ".DS_Store",
            "._movie.mkv",
            "Thumbs.db",
            "movie.mkv.!qB",
            "album.flac.part",
            "book.epub.aria2",
            "comic.cbz.crdownload",
        ] {
            assert!(is_ignored_nas_file_name(file), "should ignore file {file}");
        }
        assert!(!is_ignored_nas_file_name("episode_01.mkv"));
    }

    #[test]
    fn nomedia_and_xmediaignore_markers_block_directory_descent() {
        let dir = TempDir::new().unwrap();
        let ok_sub = dir.path().join("Season 01");
        let skipped_sub = dir.path().join("Extras");
        let skipped_sub2 = dir.path().join("Scratch");
        std::fs::create_dir_all(&ok_sub).unwrap();
        std::fs::create_dir_all(&skipped_sub).unwrap();
        std::fs::create_dir_all(&skipped_sub2).unwrap();
        std::fs::write(skipped_sub.join(".nomedia"), b"").unwrap();
        std::fs::write(skipped_sub2.join(".xmediaignore"), b"").unwrap();

        assert!(should_descend_nas_dir(&ok_sub));
        assert!(!should_descend_nas_dir(&skipped_sub));
        assert!(!should_descend_nas_dir(&skipped_sub2));
    }

    #[test]
    fn write_suppression_tracker_suppresses_recent_self_writes_and_expires() {
        let tracker = WriteSuppressionTracker::new();
        let tmp = TempDir::new().unwrap();
        let nfo = tmp.path().join("movie.nfo");
        std::fs::write(&nfo, b"<movie/>").unwrap();

        assert!(!tracker.is_suppressed(&nfo));
        tracker.suppress_path(&nfo, Duration::from_secs(30));
        assert!(tracker.is_suppressed(&nfo));

        let other = tmp.path().join("other.mkv");
        assert!(!tracker.is_suppressed(&other));

        tracker.suppress_path(&other, Duration::from_millis(5));
        std::thread::sleep(Duration::from_millis(15));
        assert!(!tracker.is_suppressed(&other));
    }
}
