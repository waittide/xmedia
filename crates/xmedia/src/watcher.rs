use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use jiff::Timestamp;
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::{mpsc, watch};
use tracing::{debug, info, warn};
use xmedia_core::application::library::LibraryService;
use xmedia_core::application::ports::SystemEvent;
use xmedia_core::domain::library::{Library, LibraryId, LibraryKind, LibraryWatchMode};
use xmedia_core::domain::repository::LibraryRepository;
use xmedia_core::infra::events::BroadcastEventHub;
use xmedia_core::infra::fs_filter::{is_ignored_nas_dir_name, is_ignored_nas_file_name};

use crate::scraper::ServerScraperService;

struct PendingDebounce {
    debounce_secs: u64,
    last_event: Instant,
    touched_files: HashMap<PathBuf, u64>,
}

struct ActiveWatch {
    root_path: PathBuf,
    debounce_secs: u64,
    _watcher: RecommendedWatcher,
}

fn should_ignore_watch_path(root: &Path, path: &Path) -> bool {
    let rel = path.strip_prefix(root).unwrap_or(path);
    let mut comps = rel.components().peekable();
    while let Some(comp) = comps.next() {
        let Some(name) = comp.as_os_str().to_str() else {
            return true;
        };
        let is_last = comps.peek().is_none();
        if is_last {
            if is_ignored_nas_file_name(name) && !path.is_dir() {
                return true;
            }
            if path.is_dir() && is_ignored_nas_dir_name(name) {
                return true;
            }
        } else if is_ignored_nas_dir_name(name) {
            return true;
        }
    }
    false
}

/// Checks whether all recently modified files under a pending library have stopped growing.
/// Updates `touched_files` with latest byte lengths; returns `true` if every existing file
/// kept the exact same size since the previous observation (safe to scan).
pub(crate) fn check_files_size_stable(touched_files: &mut HashMap<PathBuf, u64>) -> bool {
    let mut all_stable = true;
    let mut stale_removed = Vec::new();
    for (path, prev_size) in touched_files.iter_mut() {
        match std::fs::metadata(path) {
            Ok(meta) if meta.is_file() => {
                let cur = meta.len();
                if cur != *prev_size {
                    *prev_size = cur;
                    all_stable = false;
                }
            }
            _ => stale_removed.push(path.clone()),
        }
    }
    for p in stale_removed {
        touched_files.remove(&p);
    }
    all_stable
}

/// Spawns the NAS-friendly background library auto-discovery & post-scan auto-scrape daemon.
/// Automatically exits when `shutdown_rx` fires.
pub fn spawn_library_watcher(
    libraries_repo: Arc<dyn LibraryRepository>,
    libraries: Arc<LibraryService>,
    events: Arc<BroadcastEventHub>,
    scraper: Arc<ServerScraperService>,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    tokio::spawn(async move {
        let (fs_tx, mut fs_rx) = mpsc::channel::<(LibraryId, PathBuf)>(512);
        let mut active_watches: HashMap<LibraryId, ActiveWatch> = HashMap::new();
        let mut pending: HashMap<LibraryId, PendingDebounce> = HashMap::new();
        let mut last_periodic_attempt: HashMap<LibraryId, Instant> = HashMap::new();
        let mut event_rx = events.subscribe();

        reconcile_watches(&libraries_repo, &fs_tx, &mut active_watches).await;

        let mut debounce_tick = tokio::time::interval(Duration::from_secs(2));
        debounce_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        let mut periodic_tick = tokio::time::interval(Duration::from_secs(60));
        periodic_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        loop {
            tokio::select! {
                changed = shutdown_rx.changed() => {
                    if changed.is_err() || *shutdown_rx.borrow() {
                        debug!("library watcher daemon shutting down");
                        break;
                    }
                }
                maybe_fs = fs_rx.recv() => {
                    let Some((lib_id, path)) = maybe_fs else {
                        break;
                    };
                    let Some(watch_entry) = active_watches.get(&lib_id) else {
                        continue;
                    };
                    if should_ignore_watch_path(&watch_entry.root_path, &path) {
                        continue;
                    }
                    let entry = pending.entry(lib_id).or_insert_with(|| PendingDebounce {
                        debounce_secs: watch_entry.debounce_secs,
                        last_event: Instant::now(),
                        touched_files: HashMap::new(),
                    });
                    entry.last_event = Instant::now();
                    if entry.touched_files.len() < 256
                        && let Ok(meta) = std::fs::metadata(&path)
                        && meta.is_file()
                    {
                        entry.touched_files.insert(path, meta.len());
                    }
                }
                ev = event_rx.recv() => {
                    match ev {
                        Ok(SystemEvent::LibrarySettingsUpdated { .. }) => {
                            reconcile_watches(&libraries_repo, &fs_tx, &mut active_watches).await;
                        }
                        Ok(SystemEvent::LibraryScanCompleted { library_id, added, .. }) => {
                            if added > 0 {
                                let sc = Arc::clone(&scraper);
                                tokio::spawn(async move {
                                    sc.auto_scrape_library_after_scan(library_id).await;
                                });
                            }
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                            reconcile_watches(&libraries_repo, &fs_tx, &mut active_watches).await;
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                        _ => {}
                    }
                }
                _ = debounce_tick.tick() => {
                    let now = Instant::now();
                    let ready_ids: Vec<LibraryId> = pending
                        .iter()
                        .filter(|(_, p)| now.duration_since(p.last_event) >= Duration::from_secs(p.debounce_secs))
                        .map(|(id, _)| *id)
                        .collect();

                    for lib_id in ready_ids {
                        let Some(mut p) = pending.remove(&lib_id) else {
                            continue;
                        };
                        let stable = tokio::task::spawn_blocking(move || {
                            let ok = check_files_size_stable(&mut p.touched_files);
                            (ok, p)
                        })
                        .await;
                        match stable {
                            Ok((false, mut p_still_writing)) => {
                                debug!(library_id = %lib_id, "files still growing in watched library; extending quiet period");
                                p_still_writing.last_event = Instant::now();
                                p_still_writing.debounce_secs = 15;
                                pending.insert(lib_id, p_still_writing);
                            }
                            Ok((true, _)) => {
                                info!(library_id = %lib_id, "filesystem activity settled; triggering incremental library scan");
                                if let Err(err) = libraries.trigger_scan_internal(lib_id).await {
                                    debug!(library_id = %lib_id, error = %err, "realtime scan trigger skipped");
                                }
                            }
                            Err(_) => {}
                        }
                    }
                }
                _ = periodic_tick.tick() => {
                    reconcile_watches(&libraries_repo, &fs_tx, &mut active_watches).await;
                    run_periodic_scans(&libraries_repo, &libraries, &mut last_periodic_attempt).await;
                }
            }
        }
    });
}

async fn reconcile_watches(
    libraries_repo: &Arc<dyn LibraryRepository>,
    fs_tx: &mpsc::Sender<(LibraryId, PathBuf)>,
    active_watches: &mut HashMap<LibraryId, ActiveWatch>,
) {
    let Ok(libs) = libraries_repo.list(None).await else {
        return;
    };
    let mut desired: HashMap<LibraryId, (PathBuf, u64)> = HashMap::new();
    for lib in libs {
        if lib.settings.watch_mode == LibraryWatchMode::Realtime
            && let LibraryKind::LocalMount { ref root_path } = lib.kind
        {
            let p = PathBuf::from(root_path);
            if p.is_dir() {
                desired.insert(lib.id, (p, lib.settings.watch_debounce_secs.clamp(5, 300)));
            }
        }
    }

    // Drop watches that are no longer desired or whose path changed
    let desired_ids: HashSet<LibraryId> = desired.keys().copied().collect();
    active_watches.retain(|id, w| {
        desired_ids.contains(id) && desired.get(id).is_some_and(|(p, _)| *p == w.root_path)
    });

    for (lib_id, (root_path, debounce_secs)) in desired {
        if let Some(existing) = active_watches.get_mut(&lib_id) {
            existing.debounce_secs = debounce_secs;
            continue;
        }
        let tx = fs_tx.clone();
        let watcher_res = notify::recommended_watcher(move |res: notify::Result<Event>| {
            if let Ok(event) = res {
                for path in event.paths {
                    let _ = tx.try_send((lib_id, path));
                }
            }
        });
        match watcher_res {
            Ok(mut watcher) => {
                if let Err(err) = watcher.watch(&root_path, RecursiveMode::Recursive) {
                    warn!(
                        library_id = %lib_id,
                        path = %root_path.display(),
                        error = %err,
                        "failed watching library directory; consider switching library to Periodic mode on SMB/NFS mounts"
                    );
                } else {
                    info!(
                        library_id = %lib_id,
                        path = %root_path.display(),
                        debounce_secs,
                        "started realtime filesystem watcher for library"
                    );
                    active_watches.insert(
                        lib_id,
                        ActiveWatch {
                            root_path,
                            debounce_secs,
                            _watcher: watcher,
                        },
                    );
                }
            }
            Err(err) => {
                warn!(library_id = %lib_id, error = %err, "failed creating OS filesystem watcher");
            }
        }
    }
}

async fn run_periodic_scans(
    libraries_repo: &Arc<dyn LibraryRepository>,
    libraries: &Arc<LibraryService>,
    last_attempt: &mut HashMap<LibraryId, Instant>,
) {
    let Ok(libs) = libraries_repo.list(None).await else {
        return;
    };
    let now_ts = Timestamp::now().as_second();
    let now_inst = Instant::now();

    for lib in libs {
        if !should_trigger_periodic_scan(&lib, now_ts, last_attempt.get(&lib.id), now_inst) {
            continue;
        }
        last_attempt.insert(lib.id, now_inst);
        info!(
            library_id = %lib.id,
            library = %lib.name,
            interval_hours = lib.settings.scan_interval_hours,
            "triggering periodic incremental library scan"
        );
        if let Err(err) = libraries.trigger_scan_internal(lib.id).await {
            debug!(library_id = %lib.id, error = %err, "periodic scan skipped");
        }
    }
}

pub(crate) fn should_trigger_periodic_scan(
    lib: &Library,
    now_epoch_secs: i64,
    last_attempt: Option<&Instant>,
    now_inst: Instant,
) -> bool {
    if lib.settings.watch_mode != LibraryWatchMode::Periodic || lib.kind.is_managed() {
        return false;
    }
    if lib.scan_status.is_scanning() {
        return false;
    }
    let interval_secs = (lib.settings.scan_interval_hours.clamp(1, 168) as i64) * 3600;
    if let Some(prev_inst) = last_attempt
        && now_inst.duration_since(*prev_inst).as_secs() < interval_secs as u64
    {
        return false;
    }
    match lib.last_scanned_at {
        Some(last) => now_epoch_secs.saturating_sub(last.as_second()) >= interval_secs,
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn size_stability_detects_growing_file_then_settles() {
        let dir = TempDir::new().unwrap();
        let f = dir.path().join("movie.mkv");
        std::fs::write(&f, b"part1").unwrap();

        let mut map = HashMap::new();
        map.insert(f.clone(), 5);
        assert!(check_files_size_stable(&mut map));

        // Simulate ongoing SMB write growing the file
        std::fs::write(&f, b"part1-more-data").unwrap();
        assert!(!check_files_size_stable(&mut map));
        assert_eq!(map.get(&f), Some(&15));
        // Second pass with no further writes -> stable
        assert!(check_files_size_stable(&mut map));
    }

    #[test]
    fn watch_path_filter_ignores_nas_junk_and_incomplete_files() {
        let root = Path::new("/media/video");
        assert!(should_ignore_watch_path(
            root,
            Path::new("/media/video/@eaDir/foo.jpg")
        ));
        assert!(should_ignore_watch_path(
            root,
            Path::new("/media/video/Movies/film.mkv.!qB")
        ));
        assert!(should_ignore_watch_path(
            root,
            Path::new("/media/video/Movies/.DS_Store")
        ));
        assert!(!should_ignore_watch_path(
            root,
            Path::new("/media/video/Movies/Inception (2010).mkv")
        ));
    }
}
