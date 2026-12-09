use std::collections::HashMap;
use std::path::{Path, PathBuf};

use async_trait::async_trait;
use bytes::Bytes;
use walkdir::WalkDir;
use xmedia_core::application::ports::{BinaryPayload, ByteRangeSpec, ByteRangeStream};
use xmedia_core::domain::error::{DomainError, DomainResult};
use xmedia_core::domain::library::MediaKind;
use xmedia_core::domain::library::{Library, LibraryKind};
use xmedia_core::infra::fingerprint::{fast_content_fingerprint, max_mtime_secs};
use xmedia_core::infra::media_root::ManagedMediaRoot;
use xmedia_core::infra::stream::{
    move_or_copy_file, open_file_range_stream_spec, sanitize_join, sha256_file_hex, sha256_hex,
};
use xmedia_core::infra::thumbnail::ThumbnailStore;
use xmedia_formats::music::{
    AudioFormatExt, find_album_cover_path, sidecar_lrc_path as resolve_sidecar_lrc_path,
};

use crate::application::ports::{
    MusicScannerPort, MusicStoragePort, ScannedAudioEntry, StoredManagedAudio,
};
use crate::domain::catalog::{AudioFormat, Track, TrackId, TrackSource};

#[derive(Clone)]
pub struct LocalMusicStorage {
    media_root: ManagedMediaRoot,
    lyrics_dir: PathBuf,
    thumbnails: ThumbnailStore,
}

impl LocalMusicStorage {
    pub fn new(data_dir: impl AsRef<Path>) -> DomainResult<Self> {
        let media_root = ManagedMediaRoot::new(data_dir.as_ref());
        Self::with_media_root(data_dir, media_root)
    }

    pub fn with_media_root(
        data_dir: impl AsRef<Path>,
        media_root: ManagedMediaRoot,
    ) -> DomainResult<Self> {
        let base = data_dir.as_ref().join("music");
        let lyrics_dir = base.join("lyrics");
        let _ = media_root.ensure_uploads_dir(MediaKind::Music)?;
        std::fs::create_dir_all(&lyrics_dir).map_err(|e| {
            DomainError::Storage(format!(
                "failed to create music dir {}: {e}",
                lyrics_dir.display()
            ))
        })?;
        let thumbnails = ThumbnailStore::new(&base)?;
        Ok(Self {
            media_root,
            lyrics_dir,
            thumbnails,
        })
    }

    fn resolve_track_path(&self, library: &Library, track: &Track) -> DomainResult<PathBuf> {
        match (&library.kind, &track.source) {
            (LibraryKind::Managed, TrackSource::Managed { storage_key, .. }) => self
                .media_root
                .resolve_managed_file(MediaKind::Music, storage_key),
            (LibraryKind::Managed, TrackSource::OnlineTracked(info)) => {
                if info.cached
                    && let Some(ref key) = info.storage_key
                {
                    self.media_root.resolve_managed_file(MediaKind::Music, key)
                } else {
                    Err(DomainError::NotFound(
                        "online-tracked audio is not cached yet".into(),
                    ))
                }
            }
            (
                LibraryKind::LocalMount { root_path },
                TrackSource::LocalPath { relative_path, .. },
            ) => sanitize_join(Path::new(root_path), relative_path),
            _ => Err(DomainError::Validation(
                "mismatched library kind and track source".into(),
            )),
        }
    }
}

#[async_trait]
impl MusicStoragePort for LocalMusicStorage {
    async fn save_managed_audio(
        &self,
        track_id: TrackId,
        format: AudioFormat,
        data: Bytes,
    ) -> DomainResult<StoredManagedAudio> {
        let uploads_dir = self
            .media_root
            .ensure_uploads_dir_async(MediaKind::Music)
            .await?;
        let file_name = format!("{}.{}", track_id.0, format.extension());
        let dest = uploads_dir.join(&file_name);
        let file_size = data.len() as u64;
        let data_for_hash = data.clone();
        let file_hash = tokio::task::spawn_blocking(move || sha256_hex(&data_for_hash))
            .await
            .map_err(|e| DomainError::Storage(format!("audio hash task failed: {e}")))?;

        tokio::fs::write(&dest, &data)
            .await
            .map_err(|e| DomainError::Storage(format!("failed saving managed audio: {e}")))?;
        self.media_root.notify_file_written(&dest);
        Ok(StoredManagedAudio {
            storage_key: file_name,
            file_hash,
            file_size,
        })
    }

    async fn save_managed_audio_from_path(
        &self,
        track_id: TrackId,
        format: AudioFormat,
        src_path: &Path,
    ) -> DomainResult<StoredManagedAudio> {
        let uploads_dir = self
            .media_root
            .ensure_uploads_dir_async(MediaKind::Music)
            .await?;
        let file_name = format!("{}.{}", track_id.0, format.extension());
        let dest = uploads_dir.join(&file_name);
        let _ = move_or_copy_file(src_path, &dest).await?;
        self.media_root.notify_file_written(&dest);
        let (file_size, file_hash) = sha256_file_hex(dest).await?;
        Ok(StoredManagedAudio {
            storage_key: file_name,
            file_hash,
            file_size,
        })
    }

    async fn save_managed_sidecar_lrc(
        &self,
        track_id: TrackId,
        data: Bytes,
    ) -> DomainResult<String> {
        let file_name = format!("{}.lrc", track_id.0);
        let dest = self.lyrics_dir.join(&file_name);
        tokio::fs::write(&dest, &data)
            .await
            .map_err(|e| DomainError::Storage(format!("failed saving sidecar lrc: {e}")))?;
        Ok(file_name)
    }

    async fn save_managed_sidecar_lrc_from_path(
        &self,
        track_id: TrackId,
        src_path: &Path,
    ) -> DomainResult<String> {
        let file_name = format!("{}.lrc", track_id.0);
        let dest = self.lyrics_dir.join(&file_name);
        tokio::fs::copy(src_path, &dest)
            .await
            .map_err(|e| DomainError::Storage(format!("failed saving sidecar lrc: {e}")))?;
        Ok(file_name)
    }

    async fn delete_managed_file(&self, storage_key: &str) -> DomainResult<()> {
        let mut bases = self.media_root.candidate_uploads_dirs(MediaKind::Music);
        bases.push(self.lyrics_dir.clone());
        for base in &bases {
            if let Ok(p) = sanitize_join(base, storage_key) {
                let _ = tokio::fs::remove_file(&p).await;
            }
        }
        Ok(())
    }

    async fn save_cover(&self, _cover_id: &str, cover: &BinaryPayload) -> DomainResult<String> {
        self.thumbnails
            .store_cover_bytes_async(cover.bytes.clone())
            .await
    }

    async fn read_cover(
        &self,
        cover_key: &str,
        max_size: Option<u32>,
    ) -> DomainResult<BinaryPayload> {
        self.thumbnails
            .load_cover_async(cover_key.to_string(), max_size)
            .await
    }

    async fn resolve_audio_fs_path(
        &self,
        library: &Library,
        track: &Track,
    ) -> DomainResult<String> {
        let p = self.resolve_track_path(library, track)?;
        if !tokio::fs::metadata(&p)
            .await
            .map(|m| m.is_file())
            .unwrap_or(false)
        {
            return Err(DomainError::NotFound(format!(
                "audio file missing on disk: {}",
                p.display()
            )));
        }
        Ok(p.to_string_lossy().into_owned())
    }

    async fn read_sidecar_lrc_for_track(
        &self,
        library: &Library,
        track: &Track,
    ) -> DomainResult<Option<Bytes>> {
        match (&library.kind, &track.source) {
            (
                LibraryKind::Managed,
                TrackSource::Managed {
                    sidecar_lrc_key: Some(key),
                    ..
                },
            ) => {
                let p = sanitize_join(&self.lyrics_dir, key)?;
                if let Some(b) =
                    read_regular_bounded_async(&p, Some(&self.lyrics_dir), MAX_SIDECAR_LRC_BYTES)
                        .await?
                {
                    return Ok(Some(Bytes::from(b)));
                }
                Ok(None)
            }
            (LibraryKind::Managed, TrackSource::OnlineTracked(info))
                if info.sidecar_lrc_key.is_some() =>
            {
                if let Some(ref key) = info.sidecar_lrc_key {
                    let p = sanitize_join(&self.lyrics_dir, key)?;
                    if let Some(b) = read_regular_bounded_async(
                        &p,
                        Some(&self.lyrics_dir),
                        MAX_SIDECAR_LRC_BYTES,
                    )
                    .await?
                    {
                        return Ok(Some(Bytes::from(b)));
                    }
                }
                Ok(None)
            }
            (
                LibraryKind::LocalMount { root_path },
                TrackSource::LocalPath {
                    relative_path,
                    sidecar_lrc_path,
                    ..
                },
            ) => {
                let root = Path::new(root_path);
                if let Some(rel_lrc) = sidecar_lrc_path {
                    let p = sanitize_join(root, rel_lrc)?;
                    if let Ok(Some(b)) =
                        read_regular_bounded_async(&p, Some(root), MAX_SIDECAR_LRC_BYTES).await
                    {
                        return Ok(Some(Bytes::from(b)));
                    }
                }
                let audio_p = sanitize_join(root, relative_path)?;
                let lrc_p = resolve_sidecar_lrc_path(&audio_p);
                if let Ok(Some(b)) =
                    read_regular_bounded_async(&lrc_p, Some(root), MAX_SIDECAR_LRC_BYTES).await
                {
                    return Ok(Some(Bytes::from(b)));
                }
                Ok(None)
            }
            _ => Ok(None),
        }
    }

    async fn open_audio_stream(
        &self,
        library: &Library,
        track: &Track,
        spec: ByteRangeSpec,
    ) -> DomainResult<ByteRangeStream> {
        let path = self.resolve_track_path(library, track)?;
        open_file_range_stream_spec(&path, spec).await
    }
}

#[derive(Default)]
pub struct LocalMusicScanner;

#[async_trait]
impl MusicScannerPort for LocalMusicScanner {
    async fn scan_audio_entries(&self, root_path: &str) -> DomainResult<Vec<ScannedAudioEntry>> {
        let root = PathBuf::from(root_path);
        tokio::task::spawn_blocking(move || -> DomainResult<Vec<ScannedAudioEntry>> {
            if !root.is_dir() {
                return Err(DomainError::Storage(format!(
                    "music root missing: {}",
                    root.display()
                )));
            }
            let mut dir_cover_lookup: HashMap<PathBuf, Option<String>> = HashMap::new();
            let mut out = Vec::new();

            for entry in WalkDir::new(&root)
                .follow_links(false)
                .into_iter()
                .filter_entry(|e| {
                    xmedia_core::infra::fs_filter::allow_walkdir_entry(
                        e.depth(),
                        e.path(),
                        e.file_type().is_dir(),
                    )
                })
            {
                let Ok(entry) = entry else { continue };
                if !entry.file_type().is_file() {
                    continue;
                }
                let path = entry.path();
                let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
                    continue;
                };
                if AudioFormatExt::from_extension(ext).is_none()
                    && ext.parse::<AudioFormat>().is_err()
                {
                    continue;
                }
                let Ok(meta) = entry.metadata() else {
                    continue;
                };
                let Ok(rel) = path.strip_prefix(&root) else {
                    continue;
                };
                let relative_path = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");

                let fallback_title = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("Untitled")
                    .to_string();

                let sidecar_lrc = resolve_sidecar_lrc_path(path);
                let has_safe_lrc = is_regular_non_symlink(&sidecar_lrc);
                let sidecar_lrc_relative_path = if has_safe_lrc {
                    sidecar_lrc.strip_prefix(&root).ok().map(|r| {
                        r.components()
                            .map(|c| c.as_os_str().to_string_lossy().into_owned())
                            .collect::<Vec<_>>()
                            .join("/")
                    })
                } else {
                    None
                };

                let parent_dir = path.parent().unwrap_or(&root).to_path_buf();
                let directory_cover_path = dir_cover_lookup
                    .entry(parent_dir)
                    .or_insert_with(|| {
                        find_album_cover_path(path)
                            .filter(|p| is_regular_non_symlink(p))
                            .map(|p| p.to_string_lossy().into_owned())
                    })
                    .clone();

                let mut sidecars: Vec<PathBuf> = Vec::new();
                if has_safe_lrc {
                    sidecars.push(sidecar_lrc);
                }
                if let Some(ref cov) = directory_cover_path {
                    sidecars.push(PathBuf::from(cov));
                }
                let file_mtime = max_mtime_secs(path, &sidecars);

                out.push(ScannedAudioEntry {
                    absolute_path: path.to_string_lossy().into_owned(),
                    relative_path,
                    ext_hint: ext.to_ascii_lowercase(),
                    file_size: meta.len(),
                    file_mtime,
                    fallback_title,
                    sidecar_lrc_relative_path,
                    directory_cover_path,
                });
            }

            out.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
            Ok(out)
        })
        .await
        .map_err(|e| DomainError::Storage(format!("music scan panicked: {e}")))?
    }

    async fn read_directory_cover(
        &self,
        absolute_cover_path: &str,
    ) -> DomainResult<Option<BinaryPayload>> {
        let p = Path::new(absolute_cover_path);
        let Some(bytes) = read_regular_bounded_async(p, None, MAX_DIR_COVER_BYTES).await? else {
            return Ok(None);
        };
        if bytes.is_empty() {
            return Ok(None);
        }
        let Some(mime_type) = xmedia_core::infra::thumbnail::sniff_raster_image_mime(&bytes) else {
            return Ok(None);
        };
        Ok(Some(BinaryPayload {
            bytes,
            mime_type: mime_type.to_string(),
        }))
    }

    async fn compute_file_fingerprint(&self, absolute_path: &str) -> DomainResult<String> {
        let path = PathBuf::from(absolute_path);
        let (_, hash) = tokio::task::spawn_blocking(move || fast_content_fingerprint(&path))
            .await
            .map_err(|e| DomainError::Storage(format!("fingerprint task failed: {e}")))??;
        Ok(hash)
    }
}

const MAX_SIDECAR_LRC_BYTES: u64 = 2 * 1024 * 1024;
const MAX_DIR_COVER_BYTES: u64 = 16 * 1024 * 1024;

fn is_regular_non_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .map(|m| !m.file_type().is_symlink() && m.is_file())
        .unwrap_or(false)
}

async fn read_regular_bounded_async(
    path: &Path,
    expected_root: Option<&Path>,
    max_bytes: u64,
) -> DomainResult<Option<Vec<u8>>> {
    let path_owned = path.to_path_buf();
    let root_owned = expected_root.map(Path::to_path_buf);
    tokio::task::spawn_blocking(move || {
        let Ok(meta) = std::fs::symlink_metadata(&path_owned) else {
            return Ok(None);
        };
        if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > max_bytes {
            return Ok(None);
        }
        let target = if let Some(ref root) = root_owned {
            let Ok(canon_root) = std::fs::canonicalize(root) else {
                return Ok(None);
            };
            let Ok(canon_file) = std::fs::canonicalize(&path_owned) else {
                return Ok(None);
            };
            if !canon_file.starts_with(&canon_root) {
                return Ok(None);
            }
            canon_file
        } else {
            path_owned
        };
        let bytes = std::fs::read(&target)
            .map_err(|e| DomainError::Storage(format!("failed reading file: {e}")))?;
        if (bytes.len() as u64) > max_bytes {
            return Ok(None);
        }
        Ok(Some(bytes))
    })
    .await
    .map_err(|e| DomainError::Storage(format!("file read task failed: {e}")))?
}
