use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use jiff::Timestamp;
use notify::event::ModifyKind;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::{mpsc, watch};
use tracing::{debug, info, warn};
use xmedia_core::application::library::LibraryService;
use xmedia_core::application::ports::SystemEvent;
use xmedia_core::domain::library::{Library, LibraryId, LibraryKind, LibraryWatchMode};
use xmedia_core::domain::repository::LibraryRepository;
use xmedia_core::infra::events::BroadcastEventHub;
use xmedia_core::infra::fs_filter::{
    WriteSuppressionTracker, dir_has_ignore_marker, is_ignored_nas_dir_name,
    is_ignored_nas_file_name,
};

use crate::scraper::ServerScraperService;

const MAX_TRACKED_TOUCHED_FILES: usize = 512;

struct PendingDebounce {
    /// Original user-configured debounce seconds (never clobbered by extension retries).
    configured_debounce_secs: u64,
    next_wait_secs: u64,
    last_event: Instant,
    /// Rolling window of newest modified paths (`path -> observed size, None if not yet stat'd`).
    touched_files: HashMap<PathBuf, Option<u64>>,
    touched_order: VecDeque<PathBuf>,
}

impl PendingDebounce {
    fn new(configured_debounce_secs: u64) -> Self {
        Self {
            configured_debounce_secs,
            next_wait_secs: configured_debounce_secs,
            last_event: Instant::now(),
            touched_files: HashMap::new(),
            touched_order: VecDeque::new(),
        }
    }

    fn record_path(&mut self, path: PathBuf) {
        self.last_event = Instant::now();
        self.next_wait_secs = self.configured_debounce_secs;
        if self.touched_files.contains_key(&path) {
            return;
        }
        while self.touched_files.len() >= MAX_TRACKED_TOUCHED_FILES {
            let Some(oldest) = self.touched_order.pop_front() else {
                break;
            };
            self.touched_files.remove(&oldest);
        }
        self.touched_files.insert(path.clone(), None);
        self.touched_order.push_back(path);
    }
}

struct ActiveWatch {
    root_path: PathBuf,
    debounce_secs: u64,
    _watcher: RecommendedWatcher,
}

/// Strictly filters `notify::EventKind` so read-only `Access` events (e.g. streaming video,
/// reading covers, or scanning) NEVER trigger rescans or wake up NAS disks.
pub(crate) fn is_relevant_fs_event(kind: &EventKind) -> bool {
    matches!(
        kind,
        EventKind::Create(_)
            | EventKind::Remove(_)
            | EventKind::Modify(ModifyKind::Data(_) | ModifyKind::Name(_) | ModifyKind::Any)
    )
}

/// Pure string-based fast filter executed on the async loop with ZERO disk `stat()` syscalls.
pub(crate) fn should_ignore_watch_path_fast(root: &Path, path: &Path) -> bool {
    let rel = path.strip_prefix(root).unwrap_or(path);
    let mut comps = rel.components().peekable();
    while let Some(comp) = comps.next() {
        let Some(name) = comp.as_os_str().to_str() else {
            return true;
        };
        let is_last = comps.peek().is_none();
        if is_last {
            if is_ignored_nas_file_name(name) || is_ignored_nas_dir_name(name) {
                return true;
            }
        } else if is_ignored_nas_dir_name(name) {
            return true;
        }
    }
    false
}

/// Blocking check executed inside `spawn_blocking` verifying whether any ancestor directory between
/// `root` and `path` contains a `.nomedia` or `.xmediaignore` opt-out marker.
pub(crate) fn has_ignored_ancestor_marker(root: &Path, path: &Path) -> bool {
    let mut cur = if path.is_dir() {
        Some(path)
    } else {
        path.parent()
    };
    while let Some(dir) = cur {
        if dir == root {
            break;
        }
        if dir_has_ignore_marker(dir) {
            return true;
        }
        if !dir.starts_with(root) {
            break;
        }
        cur = dir.parent();
    }
    false
}

/// Evaluates whether recently touched files have settled (no longer growing in byte length),
/// filtering out files inside `.nomedia`/`.xmediaignore` subtrees.
/// Executed strictly inside `spawn_blocking` so Tokio workers never block on slow NAS storage.
/// Returns `(should_scan, still_growing)`:
/// - `(false, true)` → files are still growing (or first observation just recorded sizes)
/// - `(true, false)` → at least one non-ignored file stabilized (or was deleted/renamed)
/// - `(false, false)` → every touched path fell under `.nomedia`/`.xmediaignore` (skip scan!)
pub(crate) fn evaluate_pending_files_blocking(
    root: &Path,
    touched_files: &mut HashMap<PathBuf, Option<u64>>,
    write_suppress: &WriteSuppressionTracker,
) -> (bool, bool) {
    let mut still_growing = false;
    let mut any_eligible = false;
    let mut to_remove = Vec::new();

    for (path, prev_size) in touched_files.iter_mut() {
        if write_suppress.is_suppressed(path) || has_ignored_ancestor_marker(root, path) {
            to_remove.push(path.clone());
            continue;
        }
        match std::fs::metadata(path) {
            Ok(meta) if meta.is_file() => {
                any_eligible = true;
                let cur = meta.len();
                match *prev_size {
                    None => {
                        // First observation after quiet window — record baseline & verify once more
                        // only if non-empty and modified within the last 5 seconds.
                        let recently_modified = meta
                            .modified()
                            .ok()
                            .and_then(|m| m.elapsed().ok())
                            .is_some_and(|age| age < Duration::from_secs(5));
                        *prev_size = Some(cur);
                        if recently_modified {
                            still_growing = true;
                        }
                    }
                    Some(prev) if prev != cur => {
                        *prev_size = Some(cur);
                        still_growing = true;
                    }
                    Some(_) => {}
                }
            }
            Ok(_) => {
                // Directory create/rename
                any_eligible = true;
                to_remove.push(path.clone());
            }
            Err(_) => {
                // Deleted or renamed-away file still warrants an incremental missing-check scan
                any_eligible = true;
                to_remove.push(path.clone());
            }
        }
    }
    for p in to_remove {
        touched_files.remove(&p);
    }

    if still_growing {
        (false, true)
    } else {
        (any_eligible, false)
    }
}

/// Spawns the NAS-friendly background library auto-discovery & post-scan auto-scrape daemon.
/// Automatically exits when `shutdown_rx` fires.
pub fn spawn_library_watcher(
    libraries_repo: Arc<dyn LibraryRepository>,
    libraries: Arc<LibraryService>,
    events: Arc<BroadcastEventHub>,
    scraper: Arc<ServerScraperService>,
    write_suppress: Arc<WriteSuppressionTracker>,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    tokio::spawn(async move {
        let (fs_tx, mut fs_rx) = mpsc::channel::<(LibraryId, PathBuf)>(1024);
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
                    if should_ignore_watch_path_fast(&watch_entry.root_path, &path)
                        || write_suppress.is_suppressed_exact(&path)
                    {
                        continue;
                    }
                    let entry = pending
                        .entry(lib_id)
                        .or_insert_with(|| PendingDebounce::new(watch_entry.debounce_secs));
                    entry.configured_debounce_secs = watch_entry.debounce_secs;
                    entry.record_path(path);
                }
                ev = event_rx.recv() => {
                    match ev {
                        Ok(SystemEvent::LibrarySettingsUpdated { .. }) => {
                            scraper.invalidate_audit_cache().await;
                            reconcile_watches(&libraries_repo, &fs_tx, &mut active_watches).await;
                        }
                        Ok(SystemEvent::MediaChanged { .. }) => {
                            scraper.invalidate_audit_cache().await;
                        }
                        Ok(SystemEvent::LibraryScanCompleted { library_id, added, .. }) => {
                            scraper.invalidate_audit_cache().await;
                            if added > 0 {
                                let sc = Arc::clone(&scraper);
                                tokio::spawn(async move {
                                    sc.auto_scrape_library_after_scan(library_id).await;
                                });
                            }
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                            scraper.invalidate_audit_cache().await;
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
                        .filter(|(_, p)| now.duration_since(p.last_event) >= Duration::from_secs(p.next_wait_secs))
                        .map(|(id, _)| *id)
                        .collect();

                    for lib_id in ready_ids {
                        let Some(mut p) = pending.remove(&lib_id) else {
                            continue;
                        };
                        let Some(root_path) = active_watches.get(&lib_id).map(|w| w.root_path.clone()) else {
                            continue;
                        };
                        let ws = Arc::clone(&write_suppress);
                        let eval = tokio::task::spawn_blocking(move || {
                            let (should_scan, still_growing) = evaluate_pending_files_blocking(
                                &root_path,
                                &mut p.touched_files,
                                &ws,
                            );
                            (should_scan, still_growing, p)
                        })
                        .await;
                        match eval {
                            Ok((_, true, mut p_growing)) => {
                                debug!(library_id = %lib_id, "files still growing in watched library; re-checking after debounce");
                                p_growing.last_event = Instant::now();
                                p_growing.next_wait_secs =
                                    p_growing.configured_debounce_secs.clamp(5, 15);
                                pending.insert(lib_id, p_growing);
                            }
                            Ok((true, false, _)) => {
                                info!(library_id = %lib_id, "filesystem activity settled; triggering incremental library scan");
                                if let Err(err) = libraries.trigger_scan_internal(lib_id).await {
                                    debug!(library_id = %lib_id, error = %err, "realtime scan trigger skipped");
                                }
                            }
                            Ok((false, false, _)) => {
                                debug!(library_id = %lib_id, "all pending watch paths were under .nomedia/.xmediaignore; skipping scan");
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
            if let Ok(event) = res
                && is_relevant_fs_event(&event.kind)
            {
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

/// Triggers at most ONE periodic scan per 60s tick to stagger HDD spin-ups across NAS volumes.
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
            "triggering staggered periodic incremental library scan"
        );
        if let Err(err) = libraries.trigger_scan_internal(lib.id).await {
            debug!(library_id = %lib.id, error = %err, "periodic scan skipped");
        }
        // Stagger: trigger at most 1 periodic scan per tick so NAS disk arrays never spike simultaneously.
        break;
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
    use notify::event::{AccessKind, CreateKind, DataChange};
    use tempfile::TempDir;

    #[test]
    fn event_kind_filter_ignores_readonly_access_and_accepts_mutations() {
        assert!(!is_relevant_fs_event(&EventKind::Access(AccessKind::Any)));
        assert!(is_relevant_fs_event(&EventKind::Create(CreateKind::File)));
        assert!(is_relevant_fs_event(&EventKind::Modify(ModifyKind::Data(
            DataChange::Size
        ))));
    }

    #[test]
    fn watch_path_filter_ignores_nas_junk_incomplete_and_nomedia_ancestors() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        assert!(should_ignore_watch_path_fast(
            root,
            &root.join("@eaDir/thumb.jpg")
        ));
        assert!(should_ignore_watch_path_fast(
            root,
            &root.join("Movie.mkv.!qB")
        ));
        assert!(should_ignore_watch_path_fast(
            root,
            &root.join("#recycle/book.epub")
        ));
        assert!(!should_ignore_watch_path_fast(
            root,
            &root.join("Shows/Dune/S01E01.mkv")
        ));

        let ignored_dir = root.join("Extras/Sub");
        std::fs::create_dir_all(&ignored_dir).unwrap();
        std::fs::write(root.join("Extras/.nomedia"), b"").unwrap();
        let hidden_file = ignored_dir.join("trailer.mkv");
        std::fs::write(&hidden_file, b"bytes").unwrap();
        assert!(has_ignored_ancestor_marker(root, &hidden_file));

        let ws = WriteSuppressionTracker::new();
        let mut pending = HashMap::new();
        pending.insert(hidden_file, Some(5));
        let (should_scan, still_growing) = evaluate_pending_files_blocking(root, &mut pending, &ws);
        assert!(!should_scan);
        assert!(!still_growing);

        // Even if an inotify event arrived milliseconds before suppress_path() ran,
        // the post-debounce evaluation must drop the self-written path and skip the scan!
        let self_written = root.join("Dune.nfo");
        std::fs::write(&self_written, b"<movie/>").unwrap();
        let mut late_pending = HashMap::new();
        late_pending.insert(self_written.clone(), None);
        ws.suppress_path(&self_written, Duration::from_secs(60));
        let (should_scan_self, growing_self) =
            evaluate_pending_files_blocking(root, &mut late_pending, &ws);
        assert!(!should_scan_self);
        assert!(!growing_self);
    }

    #[test]
    fn size_stability_detects_growing_file_then_settles_while_preserving_debounce() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("copying.mkv");
        std::fs::write(&file, b"part1").unwrap();
        let ws = WriteSuppressionTracker::new();

        let mut pending = PendingDebounce::new(90);
        pending.record_path(file.clone());
        assert_eq!(pending.configured_debounce_secs, 90);

        // First eval observes baseline size on freshly written file -> asks for confirmation
        let (should_scan1, growing1) =
            evaluate_pending_files_blocking(tmp.path(), &mut pending.touched_files, &ws);
        assert!(!should_scan1);
        assert!(growing1);

        // File grows during transfer -> still_growing
        std::fs::write(&file, b"part1-part2-more-data").unwrap();
        let (should_scan2, growing2) =
            evaluate_pending_files_blocking(tmp.path(), &mut pending.touched_files, &ws);
        assert!(!should_scan2);
        assert!(growing2);

        // No more writes -> settles and triggers scan; configured_debounce_secs preserved!
        let (should_scan3, growing3) =
            evaluate_pending_files_blocking(tmp.path(), &mut pending.touched_files, &ws);
        assert!(should_scan3);
        assert!(!growing3);
        assert_eq!(pending.configured_debounce_secs, 90);
    }
}
