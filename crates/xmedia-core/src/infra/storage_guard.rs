use std::fs::{File, OpenOptions, TryLockError};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use toasty::Db;
use tokio::sync::Mutex;

use crate::domain::error::{DomainError, DomainResult};

static HOT_BACKUP_MUTEX: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

const LOCK_FILENAME: &str = "xmedia.lock";
const SQLITE_MAGIC: &[u8; 16] = b"SQLite format 3\0";
const MIN_SQLITE_BYTES: u64 = 4096;
const MAX_RETAINED_BACKUPS: usize = 20;
const RESTORE_PENDING_SUFFIX: &str = ".restore-pending";
const RESTORE_PENDING_META_SUFFIX: &str = ".restore-pending.meta";

/// Exclusive advisory OS lock on `<data_dir>/xmedia.lock`.
/// Released automatically by the kernel when the underlying `File` is dropped or the process exits.
#[derive(Debug)]
pub struct DataDirLock {
    file: File,
    path: PathBuf,
}

impl Drop for DataDirLock {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

impl DataDirLock {
    pub fn acquire(data_dir: &Path) -> DomainResult<Self> {
        std::fs::create_dir_all(data_dir).map_err(|e| {
            DomainError::Storage(format!(
                "failed to prepare data directory '{}': {e}",
                data_dir.display()
            ))
        })?;
        let lock_path = data_dir.join(LOCK_FILENAME);
        let mut opts = OpenOptions::new();
        opts.read(true).write(true).create(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(&lock_path).map_err(|e| {
            DomainError::Storage(format!(
                "failed to open lockfile '{}': {e}",
                lock_path.display()
            ))
        })?;

        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                let mut holder_buf = [0u8; 160];
                let holder_info = file
                    .read(&mut holder_buf)
                    .ok()
                    .and_then(|n| std::str::from_utf8(&holder_buf[..n]).ok())
                    .map(|s| s.lines().collect::<Vec<_>>().join(", "))
                    .filter(|s| !s.trim().is_empty());
                let suffix = holder_info
                    .map(|info| format!(" ({info})"))
                    .unwrap_or_default();
                return Err(DomainError::Conflict(format!(
                    "data directory '{}' is already locked by another running xmedia instance{suffix}",
                    data_dir.display()
                )));
            }
            Err(TryLockError::Error(err)) => {
                return Err(DomainError::Storage(format!(
                    "failed to lock data directory '{}': {err}",
                    lock_path.display()
                )));
            }
        }

        let stamp = format!(
            "pid={}\nstarted_at={}\n",
            std::process::id(),
            jiff::Timestamp::now()
        );
        if file.set_len(0).is_ok() && file.seek(SeekFrom::Start(0)).is_ok() {
            let _ = file.write_all(stamp.as_bytes());
            let _ = file.flush();
        }

        Ok(Self {
            file,
            path: lock_path,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BackupSnapshotDto {
    pub filename: String,
    pub size_bytes: u64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BackupStatusDto {
    pub supported: bool,
    pub pending_restore_from: Option<String>,
    pub backups: Vec<BackupSnapshotDto>,
}

pub fn resolve_sqlite_file_path(database_url: &str) -> Option<PathBuf> {
    let rest = database_url.trim().strip_prefix("sqlite:")?;
    if rest.starts_with(":memory:") {
        return None;
    }
    let clean = rest.split('?').next().unwrap_or(rest);
    let path_str = clean.strip_prefix("//").unwrap_or(clean).trim();
    if path_str.is_empty() {
        None
    } else {
        Some(PathBuf::from(path_str))
    }
}

pub fn validate_backup_filename(name: &str) -> DomainResult<&str> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 128 {
        return Err(DomainError::Validation("invalid backup filename".into()));
    }
    if trimmed.starts_with('.') || !trimmed.ends_with(".db") || trimmed.contains("..") {
        return Err(DomainError::Validation("invalid backup filename".into()));
    }
    if !trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
    {
        return Err(DomainError::Validation("invalid backup filename".into()));
    }
    Ok(trimmed)
}

pub fn verify_sqlite_file_header(path: &Path) -> DomainResult<u64> {
    let mut file = File::open(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            DomainError::NotFound("backup snapshot not found".into())
        } else {
            DomainError::Storage(format!("failed to open sqlite file: {e}"))
        }
    })?;
    let len = file
        .metadata()
        .map_err(|e| DomainError::Storage(format!("failed to stat sqlite file: {e}")))?
        .len();
    if len < MIN_SQLITE_BYTES {
        return Err(DomainError::Validation(
            "sqlite snapshot is truncated or smaller than minimum page size".into(),
        ));
    }
    let mut header = [0u8; 16];
    file.read_exact(&mut header)
        .map_err(|_| DomainError::Validation("failed to read sqlite header".into()))?;
    if &header != SQLITE_MAGIC {
        return Err(DomainError::Validation(
            "file does not have a valid SQLite 3 header".into(),
        ));
    }
    Ok(len)
}

fn pending_restore_paths(db_path: &Path) -> (PathBuf, PathBuf) {
    let mut pending_os = db_path.as_os_str().to_os_string();
    pending_os.push(RESTORE_PENDING_SUFFIX);
    let mut meta_os = db_path.as_os_str().to_os_string();
    meta_os.push(RESTORE_PENDING_META_SUFFIX);
    (PathBuf::from(pending_os), PathBuf::from(meta_os))
}

fn format_compact_timestamp(ts: jiff::Timestamp) -> String {
    let zdt = ts.to_zoned(jiff::tz::TimeZone::UTC);
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        zdt.year(),
        zdt.month(),
        zdt.day(),
        zdt.hour(),
        zdt.minute(),
        zdt.second()
    )
}

fn prune_excess_auto_backups(backups_dir: &Path) {
    let Ok(entries) = std::fs::read_dir(backups_dir) else {
        return;
    };
    let mut candidates: Vec<(std::time::SystemTime, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let file_name = entry.file_name();
            let name = file_name.to_str()?;
            if !name.starts_with("xmedia-backup-") || validate_backup_filename(name).is_err() {
                return None;
            }
            let meta = entry.metadata().ok()?;
            if !meta.is_file() {
                return None;
            }
            let modified = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
            Some((modified, entry.path()))
        })
        .collect();
    if candidates.len() <= MAX_RETAINED_BACKUPS {
        return;
    }
    candidates.sort_by_key(|a| std::cmp::Reverse(a.0));
    for (_, stale_path) in candidates.into_iter().skip(MAX_RETAINED_BACKUPS) {
        let _ = std::fs::remove_file(stale_path);
    }
}

pub async fn create_sqlite_hot_backup(
    db: &Db,
    database_url: &str,
    backups_dir: &Path,
) -> DomainResult<BackupSnapshotDto> {
    if resolve_sqlite_file_path(database_url).is_none() {
        return Err(DomainError::UnsupportedFormat(
            "online hot backup is only supported for file-backed SQLite databases".into(),
        ));
    }

    tokio::fs::create_dir_all(backups_dir).await.map_err(|e| {
        DomainError::Storage(format!(
            "failed to prepare backups directory '{}': {e}",
            backups_dir.display()
        ))
    })?;

    let canonical_dir = tokio::fs::canonicalize(backups_dir)
        .await
        .unwrap_or_else(|_| backups_dir.to_path_buf());
    let now = jiff::Timestamp::now();
    let short_id = &uuid::Uuid::now_v7().simple().to_string()[24..32];
    let filename = format!(
        "xmedia-backup-{}-{short_id}.db",
        format_compact_timestamp(now)
    );
    let tmp_path = canonical_dir.join(format!(".{filename}.tmp"));
    let final_path = canonical_dir.join(&filename);
    let _ = tokio::fs::remove_file(&tmp_path).await;

    let _backup_guard = HOT_BACKUP_MUTEX.lock().await;

    let tmp_str = tmp_path.to_string_lossy();
    if tmp_str.chars().any(|c| c.is_control()) {
        return Err(DomainError::Validation(
            "backup destination path contains invalid control characters".into(),
        ));
    }
    let escaped_tmp = tmp_str.replace('\'', "''");
    let mut db_conn = db.clone();
    if let Err(err) = toasty::sql::statement(format!("VACUUM INTO '{escaped_tmp}'"))
        .exec(&mut db_conn)
        .await
    {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(DomainError::Persistence(format!(
            "SQLite VACUUM INTO backup failed: {err}"
        )));
    }

    let tmp_for_verify = tmp_path.clone();
    let final_for_rename = final_path.clone();
    let dir_for_prune = canonical_dir.clone();
    let size_bytes = tokio::task::spawn_blocking(move || -> DomainResult<u64> {
        let size = match verify_sqlite_file_header(&tmp_for_verify) {
            Ok(sz) => sz,
            Err(err) => {
                let _ = std::fs::remove_file(&tmp_for_verify);
                return Err(err);
            }
        };
        if let Err(err) = std::fs::rename(&tmp_for_verify, &final_for_rename) {
            let _ = std::fs::remove_file(&tmp_for_verify);
            return Err(DomainError::Storage(format!(
                "failed to finalize backup snapshot: {err}"
            )));
        }
        prune_excess_auto_backups(&dir_for_prune);
        Ok(size)
    })
    .await
    .map_err(|e| DomainError::Storage(format!("backup verification task failed: {e}")))??;

    Ok(BackupSnapshotDto {
        filename,
        size_bytes,
        created_at: now.to_string(),
    })
}

pub async fn list_sqlite_backups(
    backups_dir: &Path,
    database_url: &str,
) -> DomainResult<BackupStatusDto> {
    let Some(db_path) = resolve_sqlite_file_path(database_url) else {
        return Ok(BackupStatusDto {
            supported: false,
            pending_restore_from: None,
            backups: Vec::new(),
        });
    };
    let backups_dir = backups_dir.to_path_buf();
    tokio::task::spawn_blocking(move || list_sqlite_backups_sync(&backups_dir, &db_path))
        .await
        .map_err(|e| DomainError::Storage(format!("failed to list backups: {e}")))?
}

fn list_sqlite_backups_sync(backups_dir: &Path, db_path: &Path) -> DomainResult<BackupStatusDto> {
    let (pending_path, meta_path) = pending_restore_paths(db_path);
    let pending_restore_from = if pending_path.is_file() {
        std::fs::read_to_string(&meta_path)
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| Some("staged".to_string()))
    } else {
        None
    };

    let mut rows: Vec<(std::time::SystemTime, BackupSnapshotDto)> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(backups_dir) {
        for entry in entries.flatten() {
            let file_name = entry.file_name();
            let Some(name) = file_name.to_str() else {
                continue;
            };
            if validate_backup_filename(name).is_err() {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if !meta.is_file() || meta.len() < MIN_SQLITE_BYTES {
                continue;
            }
            let modified = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
            let created_at = jiff::Timestamp::try_from(modified)
                .unwrap_or(jiff::Timestamp::UNIX_EPOCH)
                .to_string();
            rows.push((
                modified,
                BackupSnapshotDto {
                    filename: name.to_string(),
                    size_bytes: meta.len(),
                    created_at,
                },
            ));
        }
    }
    rows.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.filename.cmp(&a.1.filename)));

    Ok(BackupStatusDto {
        supported: true,
        pending_restore_from,
        backups: rows.into_iter().map(|(_, dto)| dto).collect(),
    })
}

pub fn resolve_sqlite_backup_download_path(
    backups_dir: &Path,
    filename: &str,
) -> DomainResult<PathBuf> {
    let clean_name = validate_backup_filename(filename)?;
    let canonical_dir = std::fs::canonicalize(backups_dir)
        .map_err(|_| DomainError::NotFound("backup snapshot not found".into()))?;
    let candidate = canonical_dir.join(clean_name);
    let canonical_file = std::fs::canonicalize(&candidate).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            DomainError::NotFound("backup snapshot not found".into())
        } else {
            DomainError::Storage(format!("failed to resolve backup file: {e}"))
        }
    })?;
    if !canonical_file.starts_with(&canonical_dir) {
        return Err(DomainError::Forbidden(
            "backup symlink escapes backups directory".into(),
        ));
    }
    verify_sqlite_file_header(&canonical_file)?;
    Ok(canonical_file)
}

pub async fn stage_sqlite_restore(
    backups_dir: &Path,
    database_url: &str,
    filename: &str,
) -> DomainResult<BackupStatusDto> {
    let db_path = resolve_sqlite_file_path(database_url).ok_or_else(|| {
        DomainError::UnsupportedFormat(
            "online restore is only supported for file-backed SQLite databases".into(),
        )
    })?;
    let clean_name = validate_backup_filename(filename)?.to_string();
    let backups_dir = backups_dir.to_path_buf();

    tokio::task::spawn_blocking(move || {
        let src_path = resolve_sqlite_backup_download_path(&backups_dir, &clean_name)?;
        if let Some(parent) = db_path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|e| {
                DomainError::Storage(format!("failed to prepare database directory: {e}"))
            })?;
        }
        let (pending_path, meta_path) = pending_restore_paths(&db_path);
        let mut tmp_os = pending_path.as_os_str().to_os_string();
        tmp_os.push(".tmp");
        let tmp_pending = PathBuf::from(tmp_os);

        std::fs::copy(&src_path, &tmp_pending).map_err(|e| {
            let _ = std::fs::remove_file(&tmp_pending);
            DomainError::Storage(format!("failed to copy snapshot for staged restore: {e}"))
        })?;
        if let Ok(f) = OpenOptions::new().write(true).open(&tmp_pending) {
            let _ = f.sync_all();
        }
        if let Err(err) = verify_sqlite_file_header(&tmp_pending) {
            let _ = std::fs::remove_file(&tmp_pending);
            return Err(err);
        }
        std::fs::rename(&tmp_pending, &pending_path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp_pending);
            DomainError::Storage(format!("failed to stage restore snapshot: {e}"))
        })?;
        let _ = std::fs::write(&meta_path, format!("{clean_name}\n"));
        list_sqlite_backups_sync(&backups_dir, &db_path)
    })
    .await
    .map_err(|e| DomainError::Storage(format!("stage restore task failed: {e}")))?
}

pub async fn cancel_staged_sqlite_restore(
    backups_dir: &Path,
    database_url: &str,
) -> DomainResult<BackupStatusDto> {
    let db_path = resolve_sqlite_file_path(database_url).ok_or_else(|| {
        DomainError::UnsupportedFormat(
            "online restore is only supported for file-backed SQLite databases".into(),
        )
    })?;
    let backups_dir = backups_dir.to_path_buf();
    tokio::task::spawn_blocking(move || {
        let (pending_path, meta_path) = pending_restore_paths(&db_path);
        let _ = std::fs::remove_file(&pending_path);
        let _ = std::fs::remove_file(&meta_path);
        list_sqlite_backups_sync(&backups_dir, &db_path)
    })
    .await
    .map_err(|e| DomainError::Storage(format!("cancel restore task failed: {e}")))?
}

pub async fn delete_sqlite_backup(
    backups_dir: &Path,
    database_url: &str,
    filename: &str,
) -> DomainResult<BackupStatusDto> {
    let db_path = resolve_sqlite_file_path(database_url).ok_or_else(|| {
        DomainError::UnsupportedFormat(
            "online backup is only supported for file-backed SQLite databases".into(),
        )
    })?;
    let clean_name = validate_backup_filename(filename)?.to_string();
    let backups_dir = backups_dir.to_path_buf();

    tokio::task::spawn_blocking(move || {
        let target = resolve_sqlite_backup_download_path(&backups_dir, &clean_name)?;
        std::fs::remove_file(&target)
            .map_err(|e| DomainError::Storage(format!("failed to delete backup snapshot: {e}")))?;
        list_sqlite_backups_sync(&backups_dir, &db_path)
    })
    .await
    .map_err(|e| DomainError::Storage(format!("delete backup task failed: {e}")))?
}

/// Applies a previously staged `<db_path>.restore-pending` snapshot before any DB pool connects.
/// Saves the previous live database to `<backups_dir>/pre-restore-<timestamp>.db`, purges `-wal`
/// and `-shm` sidecars, and rolls back automatically if swapping the staged snapshot fails.
pub fn apply_staged_sqlite_restore_on_startup(
    database_url: &str,
    backups_dir: &Path,
) -> DomainResult<bool> {
    let Some(db_path) = resolve_sqlite_file_path(database_url) else {
        return Ok(false);
    };
    let (pending_path, meta_path) = pending_restore_paths(&db_path);
    if !pending_path.exists() {
        return Ok(false);
    }

    if let Err(err) = verify_sqlite_file_header(&pending_path) {
        let _ = std::fs::remove_file(&pending_path);
        let _ = std::fs::remove_file(&meta_path);
        return Err(err);
    }

    std::fs::create_dir_all(backups_dir).map_err(|e| {
        DomainError::Storage(format!(
            "failed to create backups directory for pre-restore safety copy: {e}"
        ))
    })?;

    let mut rollback_copy: Option<PathBuf> = None;
    if db_path.is_file() {
        let now = jiff::Timestamp::now();
        let short_id = &uuid::Uuid::now_v7().simple().to_string()[24..32];
        let safety_path = backups_dir.join(format!(
            "pre-restore-{}-{short_id}.db",
            format_compact_timestamp(now)
        ));
        std::fs::copy(&db_path, &safety_path).map_err(|e| {
            DomainError::Storage(format!(
                "failed to create pre-restore safety copy '{}': {e}",
                safety_path.display()
            ))
        })?;
        rollback_copy = Some(safety_path);
    }

    let wal_path = PathBuf::from(format!("{}-wal", db_path.display()));
    let shm_path = PathBuf::from(format!("{}-shm", db_path.display()));
    let _ = std::fs::remove_file(&wal_path);
    let _ = std::fs::remove_file(&shm_path);

    if let Err(err) = std::fs::rename(&pending_path, &db_path) {
        if let Some(safety) = rollback_copy.as_ref() {
            let _ = std::fs::copy(safety, &db_path);
        }
        return Err(DomainError::Storage(format!(
            "failed to activate staged database restore (rolled back to pre-restore snapshot): {err}"
        )));
    }

    let _ = std::fs::remove_file(&meta_path);
    tracing::info!(
        db_path = %db_path.display(),
        safety_backup = ?rollback_copy,
        "activated staged SQLite snapshot restore on startup"
    );
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ensure_core_schema, register_core_models};
    use toasty::schema::ModelSet;

    #[test]
    fn data_dir_lock_blocks_second_holder_until_first_drops() {
        let tmp = tempfile::TempDir::new().unwrap();
        let first = DataDirLock::acquire(tmp.path()).expect("first lock should succeed");
        let second_err = DataDirLock::acquire(tmp.path()).expect_err("second lock must fail");
        assert!(matches!(second_err, DomainError::Conflict(_)));
        assert!(second_err.to_string().contains("pid="));

        drop(first);
        let reacquired =
            DataDirLock::acquire(tmp.path()).expect("lock must be re-acquirable after drop");
        assert!(reacquired.path().is_file());
    }

    #[test]
    fn backup_filename_validation_rejects_traversal_and_invalid_magic() {
        assert!(validate_backup_filename("xmedia-backup-20261129-030000-abcd1234.db").is_ok());
        assert!(validate_backup_filename("../evil.db").is_err());
        assert!(validate_backup_filename("/etc/passwd.db").is_err());
        assert!(validate_backup_filename(".hidden.db").is_err());
        assert!(validate_backup_filename("not-sqlite.txt").is_err());

        let tmp = tempfile::TempDir::new().unwrap();
        let fake = tmp.path().join("fake.db");
        std::fs::write(&fake, vec![b'X'; 8192]).unwrap();
        assert!(verify_sqlite_file_header(&fake).is_err());
    }

    #[tokio::test]
    async fn vacuum_into_hot_backup_stage_restore_and_startup_swap_roundtrip() {
        let tmp = tempfile::TempDir::new().unwrap();
        let db_path = tmp.path().join("xmedia.db");
        let backups_dir = tmp.path().join("backups");
        let db_url = format!("sqlite:{}", db_path.display());

        let mut models = ModelSet::new();
        register_core_models(&mut models);
        let mut db = Db::builder()
            .models(models)
            .connect(&db_url)
            .await
            .expect("connect sqlite");
        crate::configure_sqlite_pragmas(&mut db, &db_url)
            .await
            .expect("configure sqlite pragmas should succeed");
        ensure_core_schema(&mut db, &db_url).await.unwrap();

        let (snap_a, snap_b) = tokio::join!(
            create_sqlite_hot_backup(&db, &db_url, &backups_dir),
            create_sqlite_hot_backup(&db, &db_url, &backups_dir),
        );
        let snap = snap_a.expect("concurrent hot backup #1 should succeed");
        let snap2 = snap_b.expect("concurrent hot backup #2 should succeed");
        assert!(snap.size_bytes >= MIN_SQLITE_BYTES);
        assert!(snap2.size_bytes >= MIN_SQLITE_BYTES);
        assert_ne!(snap.filename, snap2.filename);

        let staged = stage_sqlite_restore(&backups_dir, &db_url, &snap.filename)
            .await
            .expect("stage restore should succeed");
        assert_eq!(
            staged.pending_restore_from.as_deref(),
            Some(snap.filename.as_str())
        );

        drop(db);

        let swapped = apply_staged_sqlite_restore_on_startup(&db_url, &backups_dir)
            .expect("startup swap should succeed");
        assert!(swapped);

        let after = list_sqlite_backups(&backups_dir, &db_url).await.unwrap();
        assert!(after.pending_restore_from.is_none());
        assert!(
            after
                .backups
                .iter()
                .any(|b| b.filename.starts_with("pre-restore-")),
            "pre-restore safety snapshot must be retained"
        );
    }
}
