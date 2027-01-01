//! Recursive filesystem watch per library root (notify + debouncer).

use std::collections::{BTreeSet, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::analyze::work::AnalysisSink;
use crate::db::Db;
use crate::db::settings;
use crate::error::AppResult;
use crate::indexer::{self, is_audio_file};
use crate::samples;
use notify::event::{ModifyKind, RenameMode};
use notify::{EventKind, RecursiveMode};
use notify_debouncer_full::{DebounceEventResult, Debouncer, RecommendedCache, new_debouncer};

const DEBOUNCE_MS: u64 = 400;

pub trait WatchSink: AnalysisSink + Clone {
    fn new_files(&self, paths: Vec<String>, needs_confirmation: bool);
}

/// Keeps the debouncer alive. Dropping stops watches.
pub struct WatchGuard {
    _debouncer: Debouncer<notify::RecommendedWatcher, RecommendedCache>,
}

pub struct WatchShared {
    pub db: Arc<Db>,
    pub peaks_dir: PathBuf,
    pub skip_paths: Mutex<HashSet<String>>,
}

impl WatchShared {
    pub fn new(db: Arc<Db>, peaks_dir: PathBuf) -> Self {
        Self {
            db,
            peaks_dir,
            skip_paths: Mutex::new(HashSet::new()),
        }
    }
}

pub fn start(
    app: impl WatchSink,
    shared: Arc<WatchShared>,
    roots: Vec<PathBuf>,
) -> AppResult<WatchGuard> {
    let app_cb = app;
    let shared_cb = Arc::clone(&shared);

    let mut debouncer = new_debouncer(
        Duration::from_millis(DEBOUNCE_MS),
        None,
        move |result: DebounceEventResult| match result {
            Ok(events) => {
                if let Err(e) = handle_events(&app_cb, &shared_cb, &events) {
                    eprintln!("watch handler error: {e}");
                }
            }
            Err(errors) => {
                for err in errors {
                    eprintln!("watch error: {err}");
                }
            }
        },
    )
    .map_err(|e| crate::error::AppError::msg(e.to_string()))?;

    for root in &roots {
        if root.is_dir()
            && let Err(e) = debouncer.watch(root.as_path(), RecursiveMode::Recursive)
        {
            eprintln!("failed to watch {}: {e}", root.display());
        }
    }

    Ok(WatchGuard {
        _debouncer: debouncer,
    })
}

fn handle_events(
    app: &impl WatchSink,
    shared: &WatchShared,
    events: &[notify_debouncer_full::DebouncedEvent],
) -> AppResult<()> {
    let mut files = BTreeSet::new();
    let mut folders = BTreeSet::new();
    let mut removed = BTreeSet::new();
    let mut structural = false;

    for event in events {
        match event.kind {
            EventKind::Modify(ModifyKind::Name(RenameMode::Both)) => {
                let [from, to] = event.paths.as_slice() else {
                    continue;
                };
                if to.is_dir() {
                    if indexer::apply_directory_path_change(&shared.db, from, Some(to))? {
                        structural = true;
                    } else {
                        folders.insert(to.clone());
                    }
                } else if is_audio_file(to) && to.is_file() {
                    if shared.db.with_conn(|conn| {
                        samples::update_path(conn, &from.to_string_lossy(), &to.to_string_lossy())
                    })? {
                        structural = true;
                    } else {
                        files.insert(to.clone());
                    }
                } else {
                    removed.insert(from.clone());
                }
            }
            // macOS reports a move across the watch boundary without a direction.
            EventKind::Create(_)
            | EventKind::Modify(ModifyKind::Name(RenameMode::To | RenameMode::Any)) => {
                for path in &event.paths {
                    if path.is_dir() {
                        folders.insert(path.clone());
                    } else if path.is_file() && is_audio_file(path) {
                        files.insert(path.clone());
                    } else if !path.exists() {
                        removed.insert(path.clone());
                    }
                }
            }
            EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(RenameMode::From)) => {
                removed.extend(event.paths.iter().cloned());
            }
            EventKind::Modify(ModifyKind::Data(_) | ModifyKind::Metadata(_) | ModifyKind::Any) => {
                files.extend(
                    event
                        .paths
                        .iter()
                        .filter(|p| is_audio_file(p) && p.is_file())
                        .cloned(),
                );
            }
            _ => {}
        }
    }

    for path in removed {
        if path.exists() {
            continue;
        }
        if is_audio_file(&path) {
            structural |= shared
                .db
                .with_conn(|conn| samples::mark_missing(conn, &path.to_string_lossy()))?;
        } else if path.extension().is_none() {
            structural |= indexer::apply_directory_path_change(&shared.db, &path, None)?;
        }
    }

    let mut scanned = BTreeSet::new();
    for folder in folders {
        let Some(parent) = folder.parent() else {
            continue;
        };
        // A notification about the watched root itself must not rescan the library.
        if parent.ancestors().any(|p| scanned.contains(p))
            || indexer::root_id_for_path(&shared.db, parent)?.is_none()
            || folder.is_symlink()
        {
            continue;
        }
        for entry in walkdir::WalkDir::new(&folder)
            .into_iter()
            .filter_map(Result::ok)
        {
            if entry.file_type().is_file() && is_audio_file(entry.path()) {
                files.insert(entry.into_path());
            }
        }
        scanned.insert(folder);
    }

    let mut changed_ids = Vec::new();
    let mut became_local = Vec::new();
    let mut new_files = Vec::new();
    for path in files {
        let Some(refresh) = samples::refresh_technical(&shared.db, &path.to_string_lossy())? else {
            new_files.push(path);
            continue;
        };
        if refresh.changed {
            changed_ids.push(refresh.sample_id);
        }
        if refresh.content_changed && !refresh.became_local {
            let _ = std::fs::remove_file(
                shared
                    .peaks_dir
                    .join(format!("{}.peaks", refresh.sample_id)),
            );
        }
        if refresh.became_local || refresh.content_changed {
            became_local.push(refresh.sample_id);
        }
    }

    if !new_files.is_empty() {
        let ignore = shared.db.with_conn(indexer::build_ignore_set)?;
        let skip = shared
            .skip_paths
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        new_files.retain(|p| !ignore.is_match(p) && !skip.contains(p.to_string_lossy().as_ref()));
    }

    if !became_local.is_empty() {
        became_local.sort_unstable();
        became_local.dedup();
        changed_ids.extend_from_slice(&became_local);
        crate::analyze::enqueue_ids(
            app.clone(),
            shared.db.clone(),
            shared.peaks_dir.clone(),
            became_local,
        );
    }

    if !new_files.is_empty() {
        let mode = shared
            .db
            .with_conn(|conn| {
                Ok(settings::get(conn, "new_file_mode")?
                    .and_then(|v| v.as_str().map(ToString::to_string))
                    .unwrap_or_else(|| "auto".into()))
            })
            .unwrap_or_else(|_| "auto".into());

        if mode == "ask" {
            let paths: Vec<String> = new_files
                .iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
            app.new_files(paths, true);
        } else {
            let total = u64::try_from(new_files.len()).unwrap_or(u64::MAX);
            crate::analyze::work::start(app, total);
            let indexed = indexer::index_paths(&shared.db, &new_files)?;
            crate::analyze::work::finish(app, u64::try_from(indexed.len()).unwrap_or(u64::MAX));
            if !indexed.is_empty() {
                structural = true;
                crate::analyze::enqueue_ids(
                    app.clone(),
                    shared.db.clone(),
                    shared.peaks_dir.clone(),
                    indexed,
                );
                let notify = shared
                    .db
                    .with_conn(|conn| {
                        Ok(settings::get(conn, "notify_auto_index")?
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false))
                    })
                    .unwrap_or(false);
                if notify {
                    let paths: Vec<String> = new_files
                        .iter()
                        .map(|p| p.to_string_lossy().into_owned())
                        .collect();
                    app.new_files(paths, false);
                }
            }
        }
    }

    if structural || !changed_ids.is_empty() {
        app.changed("watch", structural, &changed_ids);
    }
    Ok(())
}

/// Restart watches for all current roots. Replaces any previous guard.
pub fn restart(
    app: &impl WatchSink,
    shared: &Arc<WatchShared>,
    guard_slot: &Mutex<Option<WatchGuard>>,
) {
    let roots: Vec<PathBuf> = shared
        .db
        .with_conn(|conn| {
            use crate::db::schema::roots::dsl as roots_dsl;
            use diesel::prelude::*;
            let paths: Vec<String> = roots_dsl::roots.select(roots_dsl::path).load(conn)?;
            Ok(paths.into_iter().map(PathBuf::from).collect::<Vec<_>>())
        })
        .unwrap_or_default();

    let n_roots = roots.len();
    let reg_start = Instant::now();
    let mut slot = guard_slot
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    // Drop old first
    *slot = None;
    match start(app.clone(), Arc::clone(shared), roots) {
        Ok(guard) => *slot = Some(guard),
        Err(e) => eprintln!("failed to start watches: {e}"),
    }
    drop(slot);
    crate::profile_log::event(
        "watch.register",
        reg_start.elapsed(),
        &format!("roots={n_roots}"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browser::{AnalysisEvent, AnalysisObserver};
    use crate::db::schema::samples::dsl;
    use crate::paths::AppPaths;
    use diesel::prelude::*;
    use notify::Event;
    use notify::event::MetadataKind;
    use notify_debouncer_full::DebouncedEvent;
    use std::fs;
    use std::path::Path;
    use std::sync::mpsc;

    fn event(kind: EventKind, paths: &[&Path]) -> DebouncedEvent {
        let mut event = Event::new(kind);
        event.paths.extend(paths.iter().map(|p| p.to_path_buf()));
        DebouncedEvent::new(event, Instant::now())
    }

    fn library(root: &Path) -> WatchShared {
        fs::create_dir(root).unwrap();
        let paths = AppPaths::for_test(root.parent().unwrap());
        let db = Db::open(&paths).unwrap();
        db.with_conn(|conn| crate::library::add_root(conn, root.to_str().unwrap()))
            .unwrap();
        WatchShared::new(Arc::new(db), paths.peaks_dir)
    }

    fn rows(shared: &WatchShared) -> Vec<(i32, String)> {
        shared
            .db
            .with_conn(|conn| {
                Ok(dsl::samples
                    .select((dsl::id, dsl::path))
                    .order(dsl::path)
                    .load(conn)?)
            })
            .unwrap()
    }

    #[test]
    fn moved_pack_and_file_metadata_events_index_each_sample_once() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap().join("samples");
        let shared = library(&root);
        let pack = root.join("pack");
        fs::create_dir_all(pack.join("loops")).unwrap();
        let kick = pack.join("kick.wav");
        let bass = pack.join("loops/bass.wav");
        fs::write(&kick, b"RIFF").unwrap();
        fs::write(&bass, b"RIFF").unwrap();
        fs::write(pack.join("notes.txt"), b"notes").unwrap();
        fs::write(root.join("unrelated.wav"), b"RIFF").unwrap();
        shared
            .db
            .with_conn(|conn| settings::set(conn, "notify_auto_index", &serde_json::json!(true)))
            .unwrap();
        let (tx, rx) = mpsc::channel();
        let app = AnalysisObserver::new(move |e| {
            let _ = tx.send(e);
        });
        let events = [
            event(
                EventKind::Modify(ModifyKind::Metadata(MetadataKind::Any)),
                &[&root],
            ),
            event(
                EventKind::Modify(ModifyKind::Name(RenameMode::Any)),
                &[&root],
            ),
            event(
                EventKind::Modify(ModifyKind::Name(RenameMode::Any)),
                &[&pack],
            ),
            event(
                EventKind::Create(notify::event::CreateKind::Folder),
                &[&pack.join("loops")],
            ),
            event(
                EventKind::Modify(ModifyKind::Metadata(MetadataKind::Any)),
                &[&kick],
            ),
        ];
        handle_events(&app, &shared, &events).unwrap();
        let indexed = rows(&shared);
        assert_eq!(
            indexed
                .iter()
                .map(|(_, path)| Path::new(path))
                .collect::<Vec<_>>(),
            [kick, bass]
        );
        assert!(
            rx.try_iter()
                .any(|e| matches!(e, AnalysisEvent::IndexedFiles(2)))
        );
        handle_events(&app, &shared, &events).unwrap();
        assert_eq!(rows(&shared), indexed);
        assert!(!rx.try_iter().any(|e| matches!(
            e,
            AnalysisEvent::IndexedFiles(_) | AnalysisEvent::Started(_)
        )));
    }

    #[test]
    fn renaming_an_unindexed_pack_respects_ask_skip_and_ignore_rules() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap().join("samples");
        let shared = library(&root);
        shared
            .db
            .with_conn(|conn| settings::set(conn, "new_file_mode", &serde_json::json!("ask")))
            .unwrap();
        let pack = root.join("renamed");
        fs::create_dir_all(pack.join("Bounces")).unwrap();
        let new = pack.join("new.wav");
        let skipped = pack.join("skip.wav");
        fs::write(&new, b"RIFF").unwrap();
        fs::write(&skipped, b"RIFF").unwrap();
        fs::write(pack.join("Bounces/ignored.wav"), b"RIFF").unwrap();
        shared
            .skip_paths
            .lock()
            .unwrap()
            .insert(skipped.to_string_lossy().into_owned());
        let (tx, rx) = mpsc::channel();
        let app = AnalysisObserver::new(move |e| {
            let _ = tx.send(e);
        });
        let events = [event(
            EventKind::Modify(ModifyKind::Name(RenameMode::Both)),
            &[&root.join("original"), &pack],
        )];
        handle_events(&app, &shared, &events).unwrap();
        let AnalysisEvent::NewFiles(paths) = rx.try_recv().unwrap() else {
            panic!("expected confirmation")
        };
        assert_eq!(paths, [new.to_string_lossy()]);
        assert_eq!(rows(&shared).len(), 0);
    }

    #[test]
    fn known_folder_rename_keeps_ids_without_walking_the_destination() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap().join("samples");
        let shared = library(&root);
        let from = root.join("original");
        let to = root.join("renamed");
        fs::create_dir(&from).unwrap();
        let kick = from.join("kick.wav");
        fs::write(&kick, b"RIFF").unwrap();
        indexer::index_paths(&shared.db, &[kick]).unwrap();
        let id = rows(&shared).first().unwrap().0;
        fs::rename(&from, &to).unwrap();
        fs::write(to.join("unrelated.wav"), b"RIFF").unwrap();
        let events = [event(
            EventKind::Modify(ModifyKind::Name(RenameMode::Both)),
            &[&from, &to],
        )];
        handle_events(&AnalysisObserver::new(|_| {}), &shared, &events).unwrap();
        assert_eq!(
            rows(&shared),
            [(id, to.join("kick.wav").to_string_lossy().into_owned())]
        );
    }

    #[test]
    fn metadata_alone_can_discover_a_new_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap().join("samples");
        let shared = library(&root);
        let path = root.join("new.wav");
        fs::write(&path, b"RIFF").unwrap();
        let events = [event(
            EventKind::Modify(ModifyKind::Metadata(MetadataKind::Any)),
            &[&path],
        )];
        handle_events(&AnalysisObserver::new(|_| {}), &shared, &events).unwrap();
        assert_eq!(rows(&shared).len(), 1);
    }
}
