use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::UNIX_EPOCH;

use flate2::read::DeflateDecoder;
use lru::LruCache;
use zip::{CompressionMethod, ZipArchive};

use crate::error::{FormatError, FormatResult};

const MAX_CACHED_ZIP_ARCHIVES: usize = 64;
const MAX_ZIP_PREALLOC_BYTES: usize = 1024 * 1024;
const MAX_INDEXED_ENTRIES_FOR_CACHE: usize = 32_768;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ZipCacheKey {
    path: PathBuf,
    file_len: u64,
    modified_nanos: Option<u128>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ZipCompressionKind {
    Stored,
    Deflated,
    Other,
}

#[derive(Debug, Clone, Copy)]
struct ZipEntryLoc {
    data_start: u64,
    compressed_size: u64,
    uncompressed_size: u64,
    compression: ZipCompressionKind,
}

struct ZipArchiveIndex {
    entries: HashMap<String, ZipEntryLoc>,
    lowercase_lookup: HashMap<String, String>,
}

static ZIP_INDEX_CACHE: LazyLock<Mutex<LruCache<ZipCacheKey, Arc<ZipArchiveIndex>>>> =
    LazyLock::new(|| {
        Mutex::new(LruCache::new(
            NonZeroUsize::new(MAX_CACHED_ZIP_ARCHIVES).expect("MAX_CACHED_ZIP_ARCHIVES > 0"),
        ))
    });

static ZIP_CACHE_HITS: AtomicU64 = AtomicU64::new(0);
static ZIP_CACHE_MISSES: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct ZipIndexCacheStats {
    pub cached_archives: usize,
    pub hits: u64,
    pub misses: u64,
}

pub fn zip_index_cache_stats() -> ZipIndexCacheStats {
    ZipIndexCacheStats {
        cached_archives: ZIP_INDEX_CACHE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len(),
        hits: ZIP_CACHE_HITS.load(Ordering::Relaxed),
        misses: ZIP_CACHE_MISSES.load(Ordering::Relaxed),
    }
}

fn cache_key_from_metadata(path: &Path, meta: &std::fs::Metadata) -> ZipCacheKey {
    let modified_nanos = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos());
    ZipCacheKey {
        path: path.to_path_buf(),
        file_len: meta.len(),
        modified_nanos,
    }
}

fn build_zip_index(path: &Path) -> FormatResult<Option<Arc<ZipArchiveIndex>>> {
    let file = File::open(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            FormatError::NotFound(format!("archive '{}' not found", path.display()))
        } else {
            FormatError::Io(format!("failed to open archive '{}': {e}", path.display()))
        }
    })?;
    let mut archive = ZipArchive::new(BufReader::new(file)).map_err(|e| {
        FormatError::Validation(format!("invalid zip archive '{}': {e}", path.display()))
    })?;

    let count = archive.len();
    if count > MAX_INDEXED_ENTRIES_FOR_CACHE {
        return Ok(None);
    }

    let mut entries = HashMap::with_capacity(count);
    let mut lowercase_lookup = HashMap::with_capacity(count);

    for idx in 0..count {
        let entry = archive.by_index_raw(idx).map_err(|e| {
            FormatError::Validation(format!(
                "corrupt zip entry #{idx} in '{}': {e}",
                path.display()
            ))
        })?;
        let Ok(name_cow) = entry.name() else {
            continue;
        };
        let name = name_cow.into_owned();
        let (data_start, compression) = match entry.data_start() {
            Some(offset) => {
                let kind = match entry.compression() {
                    CompressionMethod::Stored => ZipCompressionKind::Stored,
                    CompressionMethod::Deflated => ZipCompressionKind::Deflated,
                    _ => ZipCompressionKind::Other,
                };
                (offset, kind)
            }
            None => (0, ZipCompressionKind::Other),
        };
        let loc = ZipEntryLoc {
            data_start,
            compressed_size: entry.compressed_size(),
            uncompressed_size: entry.size(),
            compression,
        };
        let lower = name.to_lowercase();
        lowercase_lookup
            .entry(lower)
            .or_insert_with(|| name.clone());
        entries.insert(name, loc);
    }

    Ok(Some(Arc::new(ZipArchiveIndex {
        entries,
        lowercase_lookup,
    })))
}

fn read_entry_direct(
    path: &Path,
    entry_name: &str,
    loc: ZipEntryLoc,
    max_bytes: u64,
) -> FormatResult<Vec<u8>> {
    if loc.compression == ZipCompressionKind::Stored && loc.compressed_size > max_bytes {
        return Err(FormatError::Validation(format!(
            "archive entry '{entry_name}' exceeds maximum allowed size"
        )));
    }

    let mut file = File::open(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            FormatError::NotFound(format!("archive '{}' not found", path.display()))
        } else {
            FormatError::Io(format!("failed to open archive '{}': {e}", path.display()))
        }
    })?;
    file.seek(SeekFrom::Start(loc.data_start)).map_err(|e| {
        FormatError::Io(format!("failed seeking archive '{}': {e}", path.display()))
    })?;

    let prealloc = usize::try_from(loc.uncompressed_size)
        .unwrap_or(0)
        .min(MAX_ZIP_PREALLOC_BYTES)
        .min(usize::try_from(max_bytes).unwrap_or(MAX_ZIP_PREALLOC_BYTES));
    let mut buf = Vec::with_capacity(prealloc);

    match loc.compression {
        ZipCompressionKind::Stored => {
            file.take(loc.compressed_size.min(max_bytes.saturating_add(1)))
                .read_to_end(&mut buf)
                .map_err(|e| FormatError::Io(format!("failed reading stored zip entry: {e}")))?;
        }
        ZipCompressionKind::Deflated => {
            let compressed_reader = BufReader::new(file.take(loc.compressed_size));
            let decoder = DeflateDecoder::new(compressed_reader);
            decoder
                .take(max_bytes.saturating_add(1))
                .read_to_end(&mut buf)
                .map_err(|e| FormatError::Io(format!("failed inflating zip entry: {e}")))?;
        }
        ZipCompressionKind::Other => {
            return read_entry_fallback(path, entry_name, false, max_bytes);
        }
    }

    if (buf.len() as u64) > max_bytes {
        return Err(FormatError::Validation(format!(
            "archive entry '{entry_name}' exceeds maximum allowed size"
        )));
    }
    Ok(buf)
}

fn read_entry_fallback(
    path: &Path,
    entry_name: &str,
    case_insensitive_fallback: bool,
    max_bytes: u64,
) -> FormatResult<Vec<u8>> {
    let file = File::open(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            FormatError::NotFound(format!("archive '{}' not found", path.display()))
        } else {
            FormatError::Io(format!("failed to open archive '{}': {e}", path.display()))
        }
    })?;
    let mut archive = ZipArchive::new(BufReader::new(file)).map_err(|e| {
        FormatError::Validation(format!("invalid zip archive '{}': {e}", path.display()))
    })?;

    let resolved_name = if archive.index_for_name(entry_name).is_some() {
        Some(entry_name.to_string())
    } else if case_insensitive_fallback {
        let lower = entry_name.to_lowercase();
        let mut found = None;
        for idx in 0..archive.len().min(8192) {
            if let Ok(entry) = archive.by_index_raw(idx)
                && let Ok(name_cow) = entry.name()
                && name_cow.to_lowercase() == lower
            {
                found = Some(name_cow.into_owned());
                break;
            }
        }
        found
    } else {
        None
    };

    let Some(name) = resolved_name else {
        return Err(FormatError::NotFound(format!(
            "entry '{entry_name}' not found in '{}'",
            path.display()
        )));
    };

    let entry = archive.by_name(&name).map_err(|e| {
        FormatError::NotFound(format!(
            "entry '{name}' not found in '{}': {e}",
            path.display()
        ))
    })?;
    let prealloc = usize::try_from(entry.size())
        .unwrap_or(0)
        .min(MAX_ZIP_PREALLOC_BYTES)
        .min(usize::try_from(max_bytes).unwrap_or(MAX_ZIP_PREALLOC_BYTES));
    let mut buf = Vec::with_capacity(prealloc);
    entry
        .take(max_bytes.saturating_add(1))
        .read_to_end(&mut buf)
        .map_err(|e| FormatError::Io(format!("failed reading zip entry '{name}': {e}")))?;
    if (buf.len() as u64) > max_bytes {
        return Err(FormatError::Validation(format!(
            "archive entry '{name}' exceeds maximum allowed size"
        )));
    }
    Ok(buf)
}

/// Reads a single entry from a file-backed ZIP/CBZ/EPUB archive using a bounded LRU central-directory
/// index cache keyed by `(path, file_size, mtime)`.
///
/// Subsequent reads from the same archive jump directly to `data_start` and inflate in a single seek
/// without re-parsing the ZIP central directory.
pub fn read_zip_entry_cached(
    path: &Path,
    entry_name: &str,
    case_insensitive_fallback: bool,
    max_bytes: u64,
) -> FormatResult<Vec<u8>> {
    let meta = std::fs::metadata(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            FormatError::NotFound(format!("archive '{}' not found", path.display()))
        } else {
            FormatError::Io(format!("failed stating archive '{}': {e}", path.display()))
        }
    })?;
    let key = cache_key_from_metadata(path, &meta);

    let cached_index = {
        let mut guard = ZIP_INDEX_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        guard.get(&key).cloned()
    };

    let index = if let Some(idx) = cached_index {
        ZIP_CACHE_HITS.fetch_add(1, Ordering::Relaxed);
        idx
    } else {
        ZIP_CACHE_MISSES.fetch_add(1, Ordering::Relaxed);
        match build_zip_index(path)? {
            Some(idx) => {
                let mut guard = ZIP_INDEX_CACHE.lock().unwrap_or_else(|e| e.into_inner());
                guard.put(key, idx.clone());
                idx
            }
            None => {
                return read_entry_fallback(path, entry_name, case_insensitive_fallback, max_bytes);
            }
        }
    };

    let loc = index.entries.get(entry_name).copied().or_else(|| {
        if case_insensitive_fallback {
            let lower = entry_name.to_lowercase();
            index
                .lowercase_lookup
                .get(&lower)
                .and_then(|canonical| index.entries.get(canonical).copied())
        } else {
            None
        }
    });

    let Some(loc) = loc else {
        return Err(FormatError::NotFound(format!(
            "entry '{entry_name}' not found in '{}'",
            path.display()
        )));
    };

    read_entry_direct(path, entry_name, loc, max_bytes)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use tempfile::TempDir;
    use zip::write::SimpleFileOptions;

    use super::*;

    #[test]
    fn cached_zip_reader_serves_stored_and_deflated_entries_with_bounds() {
        let tmp = TempDir::new().unwrap();
        let archive_path = tmp.path().join("sample.cbz");
        {
            let file = File::create(&archive_path).unwrap();
            let mut writer = zip::ZipWriter::new(file);
            writer
                .start_file(
                    "001.jpg",
                    SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
                )
                .unwrap();
            writer.write_all(b"stored-page-payload").unwrap();

            writer
                .start_file(
                    "OEBPS/Text/Ch01.xhtml",
                    SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
                )
                .unwrap();
            writer
                .write_all(&b"<html>chapter content</html>".repeat(64))
                .unwrap();
            writer.finish().unwrap();
        }

        let before = zip_index_cache_stats();
        let p1 = read_zip_entry_cached(&archive_path, "001.jpg", false, 1024).unwrap();
        assert_eq!(p1, b"stored-page-payload");

        let ch1 =
            read_zip_entry_cached(&archive_path, "oebps/text/ch01.xhtml", true, 64 * 1024).unwrap();
        assert_eq!(ch1, b"<html>chapter content</html>".repeat(64));

        // Second lookup must hit cache
        let after = zip_index_cache_stats();
        assert!(after.hits > before.hits);

        // Enforce max_bytes zip-bomb bound
        let too_large = read_zip_entry_cached(&archive_path, "OEBPS/Text/Ch01.xhtml", false, 32);
        assert!(matches!(too_large, Err(FormatError::Validation(_))));

        // Missing entry
        let missing = read_zip_entry_cached(&archive_path, "nope.jpg", false, 1024);
        assert!(matches!(missing, Err(FormatError::NotFound(_))));
    }
}
