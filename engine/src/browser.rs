use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use diesel::prelude::*;
use diesel::sqlite::SqliteConnection;

use crate::analyze::{self, AnalysisQueuePayload, work::AnalysisSink};
pub use crate::analyze::{AnalysisProgress, AnalyzeMode, CustomOpts};
pub use crate::audio::decode_cache::DecodeCache;
use crate::audio::player::{convert_for_device, source_mtime_ms};
use crate::db::Db;
use crate::db::schema::samples;
use crate::paths::AppPaths;
pub use crate::samples::{HiddenFilter, Query as SampleQuery, SampleDto, TagChip, search_tokens};
pub use crate::tags::{TagAssignmentEdit, TagEdit, TagNode};
pub use crate::undo::SampleEdit;

pub use crate::audio::decode::DecodedAudio;
pub use crate::audio::jit::save_clip;
pub use crate::audio::peaks::{DEFAULT_BUCKETS, PeakData, generate_peaks, inspect_cached_peaks};
pub use crate::audio::player::{OutputDeviceInfo, PlayerEngine, SamplePlayType};
pub use crate::audio::spectrum::{
    CHART_BANDS, FrequencyDistribution, FrequencyFilter, FrequencyMode, MAX_HZ, hz_at_fraction,
    hz_fraction,
};
pub use crate::error::{AppError, AppResult};
use crate::fs_ready::{Availability, classify_path};
pub use crate::indexer::IndexProgress;
pub use crate::library::FolderNode;
use crate::library::{AddRootOutcome, OverlapReason};
pub use crate::splice::{CatalogStatus, refresh_catalog_status};
use crate::watch::{self, WatchGuard, WatchShared, WatchSink};

pub const APPLICATION_VERSION: &str = env!("CARGO_PKG_VERSION");
pub use crate::analyze::set_analyze_workers_for_focus;

#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct LibraryPreferences {
    pub new_file_mode: String,
    pub notify_auto_index: bool,
    pub ignore_list: Vec<String>,
    pub bpm_range_min: f64,
    pub bpm_range_max: f64,
    pub splice_enabled: bool,
}

impl Default for LibraryPreferences {
    fn default() -> Self {
        Self {
            new_file_mode: "auto".into(),
            notify_auto_index: false,
            ignore_list: crate::db::settings::DEFAULT_IGNORE
                .iter()
                .map(|pattern| (*pattern).to_owned())
                .collect(),
            bpm_range_min: 70.,
            bpm_range_max: 180.,
            splice_enabled: true,
        }
    }
}

pub fn read_library_preferences() -> AppResult<LibraryPreferences> {
    let paths = AppPaths::locate()?;
    if !paths.db_path.try_exists()? {
        return Ok(LibraryPreferences::default());
    }
    let mut conn = open_read_only(&paths.db_path)?;
    let stored = crate::db::settings::get_all(&mut conn)?;
    serde_json::from_value(stored).map_err(|error| AppError::msg(error.to_string()))
}

pub fn save_library_preferences(preferences: &LibraryPreferences) -> AppResult<()> {
    let paths = AppPaths::resolve()?;
    let db = Db::open(&paths)?;
    db.with_conn(|conn| {
        conn.immediate_transaction(|conn| {
            let stored = crate::db::settings::get_all(conn)?;
            let json = serde_json::to_value(preferences)
                .map_err(|error| AppError::msg(error.to_string()))?;
            if let Some(fields) = json.as_object() {
                for (key, value) in fields {
                    if stored.get(key) != Some(value) {
                        crate::db::settings::set(conn, key, value)?;
                    }
                }
            }
            Ok(())
        })
    })
}

#[derive(Debug, Queryable, Selectable)]
#[diesel(table_name = samples)]
pub struct BrowserSample {
    pub id: i32,
    pub path: String,
    pub filename: String,
    pub parent_path: String,
    pub bpm: Option<f64>,
    pub key_name: Option<String>,
    pub duration_ms: Option<f64>,
    pub date_added_ms: Option<i64>,
    pub date_created_ms: Option<i64>,
    pub favorite: i32,
    pub sample_type: Option<String>,
    pub catalog_source: Option<String>,
    pub availability: String,
    pub missing: i32,
    pub hidden: i32,
    pub use_count: i32,
}

#[derive(Default)]
pub struct BrowserLibrary {
    pub folders: Vec<FolderNode>,
    pub rows: Vec<BrowserSample>,
    pub peaks_dir: PathBuf,
    pub tags: HashMap<i64, Vec<TagChip>>,
}

/// Read the index without creating a database. An existing library is migrated first,
/// so a library from an older version opens in this one.
pub fn read_library() -> AppResult<BrowserLibrary> {
    read_library_at(AppPaths::locate()?)
}

fn read_library_at(paths: AppPaths) -> AppResult<BrowserLibrary> {
    if !paths.db_path.try_exists()? {
        return Ok(BrowserLibrary {
            peaks_dir: paths.peaks_dir,
            ..BrowserLibrary::default()
        });
    }
    crate::db::migrate_existing(&paths)?;
    let mut conn = open_read_only(&paths.db_path)?;
    conn.transaction(|conn| {
        Ok(BrowserLibrary {
            rows: samples::table
                .select(BrowserSample::as_select())
                .load(conn)?,
            peaks_dir: paths.peaks_dir,
            folders: crate::library::folder_tree(conn)?,
            tags: crate::samples::tag_chips(conn, None)?,
        })
    })
}

/// The library file, for showing it in Finder or Explorer.
pub fn library_file() -> AppResult<PathBuf> {
    Ok(AppPaths::locate()?.db_path)
}

/// Renames the library file so the next read starts an empty library. The old file stays in
/// the same folder under a dated name. Returns its new path.
pub fn set_library_aside() -> AppResult<PathBuf> {
    set_library_aside_at(&AppPaths::locate()?, &chrono::Local::now())
}

fn set_library_aside_at(
    paths: &AppPaths,
    now: &chrono::DateTime<chrono::Local>,
) -> AppResult<PathBuf> {
    let with_suffix = |path: &Path, suffix: &str| {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        PathBuf::from(name)
    };
    let aside = paths.data_dir.join(format!(
        "library {}.sqlite3",
        now.format("%Y-%m-%d %H.%M.%S")
    ));
    // SQLite pairs `-wal` and `-shm` with the main file by name. Move them first, so a new
    // library never starts next to an old write-ahead log.
    let mut moved = Vec::new();
    for suffix in ["-wal", "-shm", ""] {
        let from = with_suffix(&paths.db_path, suffix);
        if !from.try_exists()? {
            continue;
        }
        let to = with_suffix(&aside, suffix);
        if let Err(error) = std::fs::rename(&from, &to) {
            for (from, to) in moved.iter().rev() {
                let _ = std::fs::rename(to, from);
            }
            return Err(error.into());
        }
        moved.push((from, to));
    }
    Ok(aside)
}

pub fn matching_samples(query: &SampleQuery) -> AppResult<Vec<i32>> {
    let paths = AppPaths::locate()?;
    if !paths.db_path.try_exists()? {
        return Ok(Vec::new());
    }
    let mut conn = open_read_only(&paths.db_path)?;
    crate::samples::matching_sample_ids(&mut conn, query)
}

pub fn frequency_distribution(query: &SampleQuery) -> AppResult<FrequencyDistribution> {
    let paths = AppPaths::locate()?;
    if !paths.db_path.try_exists()? {
        return Ok(FrequencyDistribution::default());
    }
    let mut conn = open_read_only(&paths.db_path)?;
    crate::samples::frequency_distribution(&mut conn, query)
}

pub fn render_drag_clip(
    source: &Path,
    start: f64,
    end: f64,
    directory: &Path,
) -> AppResult<PathBuf> {
    let name = source
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("clip");
    let destination = crate::audio::jit::allocate_clip_path(directory, name, start, end);
    save_clip(source, start, end, &destination)?;
    Ok(destination)
}

const CLIP_FOLDER_PROMPT: &str = "clip_folder_prompt";

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipFolderPrompt {
    #[default]
    Unseen,
    Pending,
    Answered,
}

pub struct ClipLocation {
    pub directory: PathBuf,
    pub prompt: ClipFolderPrompt,
}

fn read_clip_location(conn: &mut SqliteConnection, default: &Path) -> AppResult<ClipLocation> {
    use crate::db::settings::get;

    let directory = get(conn, "clips_dir")?
        .and_then(|value| value.as_str().map(PathBuf::from))
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| default.to_owned());
    let prompt = if directory == default {
        get(conn, CLIP_FOLDER_PROMPT)?
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default()
    } else {
        ClipFolderPrompt::Answered
    };
    Ok(ClipLocation { directory, prompt })
}

pub fn clip_location() -> AppResult<ClipLocation> {
    let paths = AppPaths::locate()?;
    if !paths.db_path.try_exists()? {
        return Ok(ClipLocation {
            directory: paths.clips_dir,
            prompt: ClipFolderPrompt::Unseen,
        });
    }
    open_read_only(&paths.db_path)?.transaction(|conn| read_clip_location(conn, &paths.clips_dir))
}

pub fn clip_cache_size(directory: &Path) -> u64 {
    crate::audio::jit::cache_size(directory)
}

pub fn mark_clip_folder_pending() -> AppResult<ClipLocation> {
    update_clip_folder_prompt(ClipFolderPrompt::Pending)
}

pub fn keep_default_clip_cache() -> AppResult<ClipLocation> {
    update_clip_folder_prompt(ClipFolderPrompt::Answered)
}

fn update_clip_folder_prompt(prompt: ClipFolderPrompt) -> AppResult<ClipLocation> {
    let paths = AppPaths::resolve()?;
    Db::open(&paths)?.with_conn(|conn| write_clip_folder_prompt(conn, &paths.clips_dir, prompt))
}

fn write_clip_folder_prompt(
    conn: &mut SqliteConnection,
    default: &Path,
    prompt: ClipFolderPrompt,
) -> AppResult<ClipLocation> {
    conn.immediate_transaction(|conn| {
        let mut location = read_clip_location(conn, default)?;
        if location.prompt != ClipFolderPrompt::Answered && location.prompt != prompt {
            crate::db::settings::set(conn, CLIP_FOLDER_PROMPT, &serde_json::json!(prompt))?;
            location.prompt = prompt;
        }
        Ok(location)
    })
}

pub fn set_clip_cache(directory: &Path) -> AppResult<ClipLocation> {
    let paths = AppPaths::resolve()?;
    set_clip_cache_at(&paths, directory)
}

fn set_clip_cache_at(paths: &AppPaths, directory: &Path) -> AppResult<ClipLocation> {
    if !directory.is_absolute() {
        return Err(AppError::msg("Clip cache path must be absolute"));
    }
    let path = directory
        .to_str()
        .ok_or_else(|| AppError::msg("Clip cache path is not valid UTF-8"))?;
    std::fs::create_dir_all(directory)?;
    tempfile::NamedTempFile::new_in(directory)?.close()?;
    Db::open(paths)?.with_conn(|conn| {
        conn.immediate_transaction(|conn| {
            use crate::db::settings::set;

            set(conn, "clips_dir", &serde_json::json!(path))?;
            set(
                conn,
                CLIP_FOLDER_PROMPT,
                &serde_json::json!(ClipFolderPrompt::Answered),
            )?;
            Ok(ClipLocation {
                directory: directory.to_owned(),
                prompt: ClipFolderPrompt::Answered,
            })
        })
    })
}

pub fn clear_clip_cache() -> AppResult<ClipLocation> {
    crate::audio::jit::clear_default_clips_cache(&AppPaths::resolve()?)?;
    clip_location()
}

pub enum AnalysisEvent {
    Started(u64),
    Progress(AnalysisProgress),
    Rows(Vec<i64>),
    LibraryChanged,
    NewFiles(Vec<String>),
    IndexedFiles(usize),
    Scanning(Option<u64>),
}

#[derive(Clone)]
pub struct AnalysisObserver {
    notify: Arc<dyn Fn(AnalysisEvent) + Send + Sync>,
}

pub struct LibraryWatch {
    shared: Arc<WatchShared>,
    _guard: Mutex<Option<WatchGuard>>,
}

impl LibraryWatch {
    pub fn skip(&self, files: Vec<String>) {
        self.shared
            .skip_paths
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .extend(files);
    }
}

impl AnalysisObserver {
    pub fn new(notify: impl Fn(AnalysisEvent) + Send + Sync + 'static) -> Self {
        Self {
            notify: Arc::new(notify),
        }
    }

    pub fn queue_pending(&self) -> AppResult<()> {
        let paths = AppPaths::locate()?;
        self.queue_pending_at(&paths)
    }

    fn queue_pending_at(&self, paths: &AppPaths) -> AppResult<()> {
        if paths.db_path.try_exists()? {
            let db = Db::open(paths)?;
            analyze::enqueue_unanalyzed(self.clone(), Arc::new(db), paths.peaks_dir.clone());
        }
        Ok(())
    }

    pub fn reanalyze(&self, ids: Vec<i64>, mode: AnalyzeMode) -> AppResult<()> {
        let paths = AppPaths::locate()?;
        let db = Db::open(&paths)?;
        analyze::spawn_analysis_batch(self.clone(), Arc::new(db), paths.peaks_dir, ids, mode);
        Ok(())
    }

    pub fn reanalyze_library(&self) -> AppResult<()> {
        let paths = AppPaths::resolve()?;
        let db = Db::open(&paths)?;
        analyze::reanalyze_library(self.clone(), Arc::new(db), paths.peaks_dir)?;
        Ok(())
    }

    pub fn refresh_metadata(&self) -> AppResult<()> {
        let paths = AppPaths::resolve()?;
        let db = Db::open(&paths)?;
        analyze::refresh_metadata_all(self, &db)?;
        Ok(())
    }

    pub fn purge_missing(&self, sample: Option<i64>) -> AppResult<()> {
        let paths = AppPaths::resolve()?;
        let count = Db::open(&paths)?.with_conn(|conn| {
            if let Some(id) = sample {
                conn.immediate_transaction(|conn| {
                    if crate::samples::get_sample(conn, id)?.is_some_and(|sample| sample.missing) {
                        crate::samples::remove_sample(conn, id)?;
                        return Ok(1);
                    }
                    Ok(0)
                })
            } else {
                crate::samples::purge_missing(conn)
            }
        })?;
        if count > 0 {
            self.changed("purge-missing", true, &[]);
        }
        Ok(())
    }

    /// Sets every sample's use count back to zero.
    pub fn reset_use_counts(&self) -> AppResult<()> {
        let paths = AppPaths::resolve()?;
        Db::open(&paths)?.with_conn(crate::samples::reset_all_use_counts)?;
        self.changed("reset-use-counts", true, &[]);
        Ok(())
    }

    pub fn edit_folder(&self, edit: FolderEdit) -> AppResult<()> {
        let paths = AppPaths::resolve()?;
        let db = Arc::new(Db::open(&paths)?);
        match edit {
            FolderEdit::Favorite { path, favorite } => {
                db.with_conn(|conn| crate::library::set_folder_favorite(conn, &path, favorite))?;
            }
            FolderEdit::Remove(id) => {
                db.with_conn(|conn| crate::library::remove_root(conn, id))?;
            }
            FolderEdit::Reindex(id) => {
                (self.notify)(AnalysisEvent::Scanning(Some(0)));
                let result = crate::indexer::index_root(&db, id, |progress| {
                    if !progress.done {
                        (self.notify)(AnalysisEvent::Scanning(Some(progress.scanned)));
                    }
                });
                (self.notify)(AnalysisEvent::Scanning(None));
                result?;
                analyze::enqueue_unanalyzed(self.clone(), db, paths.peaks_dir);
            }
        }
        self.changed("folder-changed", true, &[]);
        Ok(())
    }

    pub fn watch_library(&self) -> AppResult<Option<LibraryWatch>> {
        let paths = AppPaths::locate()?;
        if !paths.db_path.try_exists()? {
            return Ok(None);
        }
        let db = Arc::new(Db::open(&paths)?);
        let shared = Arc::new(WatchShared::new(db, paths.peaks_dir));
        let guard = Mutex::new(None);
        watch::restart(self, &shared, &guard);
        Ok(Some(LibraryWatch {
            shared,
            _guard: guard,
        }))
    }

    pub fn index_files(&self, files: &[String]) -> AppResult<()> {
        let paths = AppPaths::locate()?;
        let db = Arc::new(Db::open(&paths)?);
        let files = files.iter().map(PathBuf::from).collect::<Vec<_>>();
        let indexed = crate::indexer::index_paths(&db, &files)?;
        if !indexed.is_empty() {
            self.changed("watch", true, &[]);
            analyze::enqueue_ids(self.clone(), db, paths.peaks_dir, indexed);
        }
        Ok(())
    }
}

impl AnalysisSink for AnalysisObserver {
    fn queue(&self, payload: AnalysisQueuePayload) {
        (self.notify)(AnalysisEvent::Started(payload.total));
    }

    fn progress(&self, progress: &AnalysisProgress) {
        (self.notify)(AnalysisEvent::Progress(progress.clone()));
    }

    fn changed(&self, reason: &str, structural: bool, ids: &[i64]) {
        if structural || reason == "watch" {
            (self.notify)(AnalysisEvent::LibraryChanged);
        } else {
            (self.notify)(AnalysisEvent::Rows(ids.to_vec()));
        }
    }
}

impl WatchSink for AnalysisObserver {
    fn new_files(&self, paths: Vec<String>, needs_confirmation: bool) {
        let event = if needs_confirmation {
            AnalysisEvent::NewFiles(paths)
        } else {
            AnalysisEvent::IndexedFiles(paths.len())
        };
        (self.notify)(event);
    }
}

pub enum FolderEdit {
    Favorite { path: String, favorite: bool },
    Remove(i64),
    Reindex(i64),
}

pub fn read_analyzed_samples(ids: &[i32]) -> AppResult<Vec<SampleDto>> {
    let paths = AppPaths::locate()?;
    let mut conn = open_read_only(&paths.db_path)?;
    let ids = ids.iter().map(|&id| i64::from(id)).collect::<Vec<_>>();
    crate::samples::get_samples(&mut conn, &ids)
}

pub fn read_sample(id: i64) -> AppResult<SampleDto> {
    let paths = AppPaths::locate()?;
    let mut conn = open_read_only(&paths.db_path)?;
    crate::samples::get_sample(&mut conn, id)?
        .ok_or_else(|| AppError::msg("Sample is no longer in the library"))
}

/// What the library looks like after an edit, undo or redo.
#[derive(Debug, Default)]
pub struct HistoryOutcome {
    pub samples: Vec<SampleDto>,
    /// Rows were added or removed: reread the library instead of patching rows.
    pub reload: bool,
    /// Problems the user should hear about, such as a file that could not be restored.
    pub notices: Vec<String>,
}

#[derive(Default)]
pub struct SampleHistory(crate::undo::UndoStack);

impl SampleHistory {
    pub fn edit(&mut self, ids: &[i64], edit: SampleEdit) -> AppResult<HistoryOutcome> {
        self.edit_at(&AppPaths::resolve()?, ids, edit)
    }

    fn edit_at(
        &mut self,
        paths: &AppPaths,
        ids: &[i64],
        edit: SampleEdit,
    ) -> AppResult<HistoryOutcome> {
        Db::open(paths)?.with_conn(|conn| {
            self.0.edit(conn, ids, edit)?;
            Ok(HistoryOutcome {
                samples: crate::samples::get_samples(conn, ids)?,
                ..HistoryOutcome::default()
            })
        })
    }

    /// Moves the samples' files to the Trash and removes them from the library.
    pub fn trash(&mut self, ids: &[i64]) -> AppResult<HistoryOutcome> {
        self.trash_at(&AppPaths::resolve()?, ids)
    }

    fn trash_at(&mut self, paths: &AppPaths, ids: &[i64]) -> AppResult<HistoryOutcome> {
        Db::open(paths)?.with_conn(|conn| {
            let step = self.0.trash(conn, ids)?;
            HistoryOutcome::after(conn, step)
        })
    }

    pub fn step(&mut self, redo: bool) -> AppResult<HistoryOutcome> {
        self.step_at(&AppPaths::resolve()?, redo)
    }

    fn step_at(&mut self, paths: &AppPaths, redo: bool) -> AppResult<HistoryOutcome> {
        Db::open(paths)?.with_conn(|conn| {
            let step = if redo {
                self.0.redo(conn)?
            } else {
                self.0.undo(conn)?
            };
            HistoryOutcome::after(conn, step)
        })
    }
}

impl HistoryOutcome {
    fn after(conn: &mut SqliteConnection, step: crate::undo::Step) -> AppResult<Self> {
        let Some(action) = step.action else {
            return Ok(Self {
                notices: step.notices,
                ..Self::default()
            });
        };
        Ok(Self {
            samples: crate::samples::get_samples(conn, &action.samples())?,
            reload: action.changes_rows(),
            notices: step.notices,
        })
    }
}

/// Counts one more use for each sample, such as a drag into a music program.
pub fn record_uses(ids: &[i64]) -> AppResult<Vec<SampleDto>> {
    Db::open(&AppPaths::resolve()?)?.with_conn(|conn| {
        crate::samples::add_sample_uses(conn, ids)?;
        crate::samples::get_samples(conn, ids)
    })
}

pub fn add_library_folder(path: &Path, progress: impl FnMut(IndexProgress)) -> AppResult<()> {
    let paths = AppPaths::resolve()?;
    add_library_folder_at(&paths, path, progress)
}

fn add_library_folder_at(
    paths: &AppPaths,
    path: &Path,
    progress: impl FnMut(IndexProgress),
) -> AppResult<()> {
    let db = Db::open(paths)?;
    let path = path
        .to_str()
        .ok_or_else(|| AppError::msg("Folder path is not valid Unicode"))?;
    let outcome = db.with_conn(|conn| {
        conn.immediate_transaction(|conn| crate::library::add_root(conn, path))
    })?;
    match outcome {
        AddRootOutcome::Added(root) => {
            crate::indexer::index_root(&db, root.id, progress)?;
            Ok(())
        }
        AddRootOutcome::Overlap {
            reason,
            new_label,
            existing_label,
        } => {
            let message = match reason {
                OverlapReason::Nested => format!("{new_label} is already inside {existing_label}."),
                OverlapReason::ContainsExisting => {
                    format!("{new_label} contains the library folder {existing_label}.")
                }
            };
            Err(AppError::msg(message))
        }
    }
}

pub enum TagChange {
    Create(String),
    Update(i64, TagEdit),
    Delete { id: i64, cascade: bool },
}

pub fn read_tags() -> AppResult<Vec<TagNode>> {
    let paths = AppPaths::locate()?;
    if !paths.db_path.try_exists()? {
        return Ok(Vec::new());
    }
    let mut conn = open_read_only(&paths.db_path)?;
    crate::tags::list_tags(&mut conn)
}

pub fn change_tag(change: TagChange) -> AppResult<(Vec<TagNode>, Option<i64>)> {
    let paths = AppPaths::resolve()?;
    change_tag_at(&paths, change)
}

fn change_tag_at(paths: &AppPaths, change: TagChange) -> AppResult<(Vec<TagNode>, Option<i64>)> {
    let db = Db::open(paths)?;
    db.with_conn(|conn| {
        conn.immediate_transaction(|conn| {
            let selected = match change {
                TagChange::Create(path) => Some(crate::tags::create_tag(conn, &path, None)?.id),
                TagChange::Update(id, edit) => {
                    crate::tags::update_tag(conn, id, &edit)?;
                    Some(id)
                }
                TagChange::Delete { id, cascade } => {
                    crate::tags::delete_tag(conn, id, cascade)?;
                    None
                }
            };
            Ok((crate::tags::list_tags(conn)?, selected))
        })
    })
}

fn open_read_only(path: &Path) -> AppResult<SqliteConnection> {
    use std::fmt::Write as _;

    let mut uri = String::from("file:");
    for byte in path.as_os_str().as_encoded_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b':' | b'-' | b'.' | b'_') {
            uri.push(char::from(*byte));
        } else {
            write!(uri, "%{byte:02X}").map_err(|error| AppError::msg(error.to_string()))?;
        }
    }
    uri.push_str("?mode=ro");
    let mut conn = SqliteConnection::establish(&uri)?;
    crate::db::wait_for_sqlite_writer(&mut conn)?;
    Ok(conn)
}

#[cfg(target_os = "macos")]
pub fn animate_window_resize(
    content_view: *mut std::ffi::c_void,
    width: f64,
    height: f64,
) -> AppResult<()> {
    crate::macos_window::animate_resize(content_view, width, height)
}

#[cfg(target_os = "macos")]
pub fn prefers_reduced_motion() -> bool {
    objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

pub fn preview_pcm(cache: &Mutex<DecodeCache>, path: &Path) -> AppResult<Arc<DecodedAudio>> {
    match classify_path(path) {
        Availability::Local => {
            crate::audio::decode_cache::get_or_decode(cache, path).map(|(pcm, _)| pcm)
        }
        Availability::Cloud => Err(AppError::msg("Sample is online-only")),
        Availability::Missing => Err(AppError::msg("Sample file is missing")),
    }
}

pub fn snap_preview_region(
    cache: &Mutex<DecodeCache>,
    path: &Path,
    (start, end): (f64, f64),
) -> AppResult<(f64, f64)> {
    let pcm = preview_pcm(cache, path)?;
    let snapped = (
        crate::audio::zero_cross::nearest(&pcm, start),
        crate::audio::zero_cross::nearest(&pcm, end),
    );
    if snapped.1 > snapped.0 {
        Ok(snapped)
    } else {
        Ok((start, end))
    }
}

pub struct PreviewAudio {
    path: PathBuf,
    mtime: Option<i64>,
    output: crate::audio::player::PlayConvertSnapshot,
    converted: Option<Arc<[f32]>>,
    pub duration: Option<f64>,
}

impl PreviewAudio {
    pub fn request(player: &mut PlayerEngine, path: PathBuf) -> AppResult<Self> {
        let mtime = source_mtime_ms(&path);
        let output = player.snapshot_for_play(&path, mtime)?;
        Ok(Self {
            path,
            mtime,
            output,
            converted: None,
            duration: None,
        })
    }

    pub fn prepare(mut self, cache: &Mutex<DecodeCache>) -> AppResult<Self> {
        if !self.output.cache_hit {
            let pcm = preview_pcm(cache, &self.path)?;
            self.duration = Some(pcm.duration_ms() / 1000.);
            self.converted = Some(
                convert_for_device(&pcm, self.output.out_channels, self.output.out_rate).into(),
            );
        }
        Ok(self)
    }

    pub fn install(
        self,
        player: &mut PlayerEngine,
        start: f64,
        sample_type: SamplePlayType,
        selection: Option<(f64, f64)>,
    ) -> AppResult<()> {
        player.install_play(
            &self.path,
            self.mtime,
            self.converted,
            self.output,
            start,
            sample_type,
            selection,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use diesel::connection::SimpleConnection;

    #[test]
    fn clip_folder_prompt_remembers_pending_and_keep_cache_across_opens() {
        let directory = tempfile::tempdir().unwrap();
        let paths = AppPaths::for_test(directory.path());
        let read = || {
            read_clip_location(
                &mut open_read_only(&paths.db_path).unwrap(),
                &paths.clips_dir,
            )
            .unwrap()
            .prompt
        };
        let write = |prompt| {
            Db::open(&paths)
                .unwrap()
                .with_conn(|conn| write_clip_folder_prompt(conn, &paths.clips_dir, prompt))
                .unwrap()
        };
        drop(Db::open(&paths).unwrap());
        assert_eq!(read(), ClipFolderPrompt::Unseen);
        assert_eq!(write(ClipFolderPrompt::Pending).directory, paths.clips_dir);
        assert_eq!(read(), ClipFolderPrompt::Pending);
        assert_eq!(write(ClipFolderPrompt::Answered).directory, paths.clips_dir);
        assert_eq!(read(), ClipFolderPrompt::Answered);
        assert_eq!(
            write(ClipFolderPrompt::Pending).prompt,
            ClipFolderPrompt::Answered
        );
    }

    #[test]
    fn clip_folder_choice_preserves_legacy_paths_and_rejects_an_unusable_folder() {
        let directory = tempfile::tempdir().unwrap();
        let paths = AppPaths::for_test(directory.path());
        let legacy = directory.path().join("legacy clips");
        let db = Db::open(&paths).unwrap();
        let location = db
            .with_conn(|conn| {
                crate::db::settings::set(conn, "clips_dir", &serde_json::json!(&legacy))?;
                read_clip_location(conn, &paths.clips_dir)
            })
            .unwrap();
        assert_eq!(location.directory, legacy);
        assert_eq!(location.prompt, ClipFolderPrompt::Answered);

        let occupied = directory.path().join("not a folder");
        std::fs::write(&occupied, "existing file").unwrap();
        assert!(set_clip_cache_at(&paths, &occupied).is_err());
        assert_eq!(
            db.with_conn(|conn| read_clip_location(conn, &paths.clips_dir))
                .unwrap()
                .directory,
            legacy
        );

        let new_folder = directory.path().join("new clips");
        let chosen = set_clip_cache_at(&paths, &new_folder).unwrap();
        assert_eq!(chosen.directory, new_folder);
        assert_eq!(chosen.prompt, ClipFolderPrompt::Answered);
        assert_eq!(std::fs::read_dir(&new_folder).unwrap().count(), 0);
    }

    #[test]
    fn reading_a_library_from_an_older_version_migrates_it_first() {
        use diesel_migrations::MigrationHarness;

        let directory = tempfile::tempdir().expect("temporary directory");
        let paths = AppPaths::for_test(directory.path());
        let pack = directory.path().join("pack");
        std::fs::create_dir(&pack).expect("sample folder");
        std::fs::write(pack.join("kick.wav"), b"fixture file").expect("sample");
        add_library_folder_at(&paths, &pack, |_| {}).expect("index root");
        let mut older =
            SqliteConnection::establish(paths.db_path.to_str().expect("path")).expect("open");
        older
            .revert_last_migration(crate::db::MIGRATIONS)
            .expect("go back one version");
        drop(older);

        let library = read_library_at(paths).expect("read older library");
        assert_eq!(library.rows.len(), 1);
    }

    #[test]
    fn a_library_set_aside_keeps_its_data_and_the_next_read_starts_empty() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let paths = AppPaths::for_test(directory.path());
        let pack = directory.path().join("pack");
        std::fs::create_dir(&pack).expect("sample folder");
        std::fs::write(pack.join("kick.wav"), b"fixture file").expect("sample");
        add_library_folder_at(&paths, &pack, |_| {}).expect("index root");

        let now = chrono::Local::now();
        let aside = set_library_aside_at(&paths, &now).expect("set aside");
        assert!(!paths.db_path.exists());
        let mut old = open_read_only(&aside).expect("open old library");
        let kept = samples::table
            .count()
            .get_result::<i64>(&mut old)
            .expect("count");
        assert_eq!(kept, 1);
        let fresh = read_library_at(AppPaths::for_test(directory.path())).expect("read");
        assert!(fresh.rows.is_empty());
    }

    #[test]
    fn bulk_metadata_rolls_back_on_error_and_undoes_in_one_step() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let paths = AppPaths::for_test(directory.path());
        let pack = directory.path().join("pack");
        std::fs::create_dir(&pack).expect("sample folder");
        for file in ["hat.wav", "kick.wav"] {
            std::fs::write(pack.join(file), b"fixture file").expect("sample");
        }
        add_library_folder_at(&paths, &pack, |_| {}).expect("index root");
        let mut reader = open_read_only(&paths.db_path).expect("read index");
        let ids = samples::table
            .select(samples::id)
            .load::<i32>(&mut reader)
            .expect("sample ids")
            .into_iter()
            .map(i64::from)
            .collect::<Vec<_>>();
        assert_eq!(ids.len(), 2);

        let mut history = SampleHistory::default();
        let mut invalid_ids = ids.clone();
        invalid_ids.push(i64::from(i32::MAX));
        assert!(
            history
                .edit_at(&paths, &invalid_ids, SampleEdit::Favorite(true))
                .is_err()
        );
        assert!(
            crate::samples::get_samples(&mut reader, &ids)
                .expect("read samples")
                .iter()
                .all(|sample| !sample.favorite)
        );
        assert!(
            history
                .step_at(&paths, false)
                .expect("undo empty history")
                .samples
                .is_empty()
        );

        let edited = history
            .edit_at(&paths, &ids, SampleEdit::Favorite(true))
            .expect("favorite selection")
            .samples;
        assert_eq!(edited.len(), 2);
        assert!(edited.iter().all(|sample| sample.favorite));
        let undone = history
            .step_at(&paths, false)
            .expect("undo favorites")
            .samples;
        assert_eq!(undone.len(), 2);
        assert!(undone.iter().all(|sample| !sample.favorite));
        let redone = history
            .step_at(&paths, true)
            .expect("redo favorites")
            .samples;
        assert_eq!(redone.len(), 2);
        assert!(redone.iter().all(|sample| sample.favorite));
    }

    #[test]
    fn library_connection_refuses_writes_and_does_not_create_files() {
        let temp = tempfile::tempdir().expect("temporary directory");
        let path = temp.path().join("library #1.sqlite3");
        assert!(open_read_only(&path).is_err());
        assert!(!path.exists());
        {
            let mut connection = SqliteConnection::establish(path.to_str().expect("valid path"))
                .expect("create fixture");
            connection
                .batch_execute("CREATE TABLE fixture (id INTEGER)")
                .expect("create fixture table");
        }
        let mut connection = open_read_only(&path).expect("open fixture");
        assert!(
            connection
                .batch_execute("INSERT INTO fixture VALUES (1)")
                .is_err()
        );
    }

    #[test]
    fn native_import_and_favorite_persist_in_the_same_database() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let paths = AppPaths::for_test(directory.path());
        let pack = directory.path().join("pack");
        let drums = pack.join("drums");
        std::fs::create_dir_all(&drums).expect("sample folders");
        std::fs::write(drums.join("kick.wav"), b"fixture file").expect("sample");
        std::fs::write(drums.join("notes.txt"), b"fixture text").expect("ignored file");
        add_library_folder_at(&paths, &pack, |_| {}).expect("index root");
        assert!(add_library_folder_at(&paths, &drums, |_| {}).is_err());
        let mut reader = open_read_only(&paths.db_path).expect("open imported library");
        let rows = samples::table
            .select(BrowserSample::as_select())
            .load::<BrowserSample>(&mut reader)
            .expect("read samples");
        assert_eq!(rows.len(), 1);
        let kick = rows.first().expect("indexed sample");
        assert_eq!(kick.filename, "kick.wav");
        SampleHistory::default()
            .edit_at(&paths, &[i64::from(kick.id)], SampleEdit::Favorite(true))
            .expect("write favorite");
        let saved = samples::table
            .find(kick.id)
            .select(samples::favorite)
            .first::<i32>(&mut reader)
            .expect("read favorite after reopening for write");
        assert_eq!(saved, 1);
        assert_eq!(
            crate::library::folder_tree(&mut reader)
                .expect("folder tree")
                .len(),
            2,
        );
    }

    #[test]
    fn native_tag_edits_persist_and_keep_the_existing_cascade_rules() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let paths = AppPaths::for_test(directory.path());
        let (_, group) =
            change_tag_at(&paths, TagChange::Create("Percussion QA".into())).expect("create group");
        let group = group.expect("new group id");
        let (_, child) = change_tag_at(&paths, TagChange::Create("Percussion QA/Hi-hat".into()))
            .expect("create child");
        let child = child.expect("new child id");
        let (tree, _) = change_tag_at(
            &paths,
            TagChange::Update(
                child,
                TagEdit {
                    name: "Open hi-hat".into(),
                    color: Some("#99c5ff".into()),
                    parent_id: Some(group),
                    position: Some(0),
                },
            ),
        )
        .expect("rename child");
        let saved = tree
            .iter()
            .find(|tag| tag.id == group)
            .and_then(|tag| tag.children.first())
            .expect("saved child");
        assert_eq!(saved.path, "Percussion QA/Open hi-hat");
        assert_eq!(saved.color.as_deref(), Some("#99c5ff"));
        assert!(
            change_tag_at(
                &paths,
                TagChange::Delete {
                    id: group,
                    cascade: false
                }
            )
            .is_err()
        );
        let (tree, _) = change_tag_at(
            &paths,
            TagChange::Delete {
                id: group,
                cascade: true,
            },
        )
        .expect("delete group");
        assert!(!tree.iter().any(|tag| tag.id == group));
    }

    #[test]
    fn metadata_edits_are_visible_to_library_queries() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let paths = AppPaths::for_test(directory.path());
        let pack = directory.path().join("pack");
        std::fs::create_dir(&pack).expect("sample folder");
        std::fs::write(pack.join("kick.wav"), b"fixture file").expect("sample");
        add_library_folder_at(&paths, &pack, |_| {}).expect("index root");
        let mut reader = open_read_only(&paths.db_path).expect("open imported library");
        let id = samples::table
            .select(samples::id)
            .first::<i32>(&mut reader)
            .expect("sample id");
        let (_, tag) =
            change_tag_at(&paths, TagChange::Create("Percussion QA".into())).expect("create tag");
        let edit = SampleEdit::Tags(vec![TagAssignmentEdit {
            tag_id: tag.expect("tag id"),
            included: true,
        }]);
        let mut history = SampleHistory::default();
        for edit in [
            SampleEdit::Bpm(Some(174.)),
            SampleEdit::Type(Some("loop".into())),
            SampleEdit::Key(Some("Am".into())),
            edit,
        ] {
            history
                .edit_at(&paths, &[i64::from(id)], edit)
                .expect("save sample metadata");
        }
        let query = SampleQuery {
            bpm_min: Some(172.),
            bpm_max: Some(176.),
            key: Some("Am".into()),
            sample_type: Some("loop".into()),
            tag_paths: vec!["Percussion QA".into()],
            ..SampleQuery::default()
        };
        assert_eq!(
            crate::samples::matching_sample_ids(&mut reader, &query).expect("filter samples"),
            vec![id]
        );
        history
            .edit_at(&paths, &[i64::from(id)], SampleEdit::Bpm(None))
            .expect("clear BPM");
        assert_eq!(
            crate::samples::matching_sample_ids(&mut reader, &query).expect("filter samples"),
            Vec::<i32>::new()
        );
    }

    #[test]
    fn native_analysis_reports_progress_and_updates_the_index() {
        use crate::db::schema::sample_spectra::dsl as spectra;

        let directory = tempfile::tempdir().expect("temporary directory");
        let paths = AppPaths::for_test(directory.path());
        let pack = directory.path().join("pack");
        std::fs::create_dir(&pack).expect("sample folder");
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 8000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut audio = hound::WavWriter::create(pack.join("kick.wav"), spec).expect("WAV");
        for frame in 0..800 {
            audio
                .write_sample(if frame % 2 == 0 { 900_i16 } else { -900_i16 })
                .expect("PCM");
        }
        audio.finalize().expect("finish WAV");
        add_library_folder_at(&paths, &pack, |_| {}).expect("index root");
        let (sender, events) = std::sync::mpsc::channel();
        let observer = AnalysisObserver::new(move |event| {
            let _ = sender.send(event);
        });
        observer.queue_pending_at(&paths).expect("queue analysis");
        let mut changed = Vec::new();
        loop {
            match events
                .recv_timeout(std::time::Duration::from_secs(8))
                .expect("analysis event")
            {
                AnalysisEvent::Rows(ids) => changed.extend(ids),
                AnalysisEvent::Progress(progress) if progress.remaining == 0 => {
                    assert!(progress.completed);
                    assert_eq!(progress.done, 1);
                    break;
                }
                _ => {}
            }
        }
        assert_eq!(changed.len(), 1);
        let id = changed.first().expect("changed sample id");
        let mut reader = open_read_only(&paths.db_path).expect("read index");
        let sample = crate::samples::get_sample(&mut reader, *id)
            .expect("sample query")
            .expect("sample");
        assert_eq!(sample.duration_ms, Some(100.));
        assert_eq!(sample.sample_rate, Some(8000));
        assert!(inspect_cached_peaks(&paths.peaks_dir, *id).is_some());
        let band = FrequencyFilter {
            low: 3000,
            high: 4500,
            mode: FrequencyMode::Only,
        };
        let query = SampleQuery {
            frequency: Some(band),
            ..Default::default()
        };
        let matches =
            crate::samples::matching_sample_ids(&mut reader, &query).expect("frequency search");
        assert_eq!(matches, vec![i32::try_from(*id).expect("sample id")]);
        let counts = crate::samples::frequency_distribution(&mut reader, &SampleQuery::default())
            .expect("frequency distribution");
        assert_eq!((counts.analyzed, counts.total), (1, 1));

        let db = Db::open(&paths).expect("open index for backfill fixture");
        let sample_id = i32::try_from(*id).expect("sample id");
        db.with_conn(|conn| {
            diesel::delete(spectra::sample_spectra.find(sample_id)).execute(conn)?;
            diesel::update(samples::table.find(sample_id))
                .set((samples::bpm.eq(173.), samples::bpm_source.eq("user")))
                .execute(conn)?;
            Ok(())
        })
        .expect("simulate a library from before spectrum indexing");
        assert_eq!(
            analyze::list_analysis_queue_ids(&mut reader, &paths.peaks_dir).unwrap(),
            [*id]
        );
        analyze::analyze_sample(
            &db,
            &paths.peaks_dir,
            *id,
            &AnalyzeMode::Normal,
            (70., 180.),
        )
        .expect("backfill spectrum");
        let restored = crate::samples::get_sample(&mut reader, *id)
            .unwrap()
            .unwrap();
        assert_eq!(
            (restored.bpm, restored.bpm_source.as_deref()),
            (Some(173.), Some("user"))
        );
        assert_eq!(
            restored.tags.iter().map(|tag| tag.id).collect::<Vec<_>>(),
            sample.tags.iter().map(|tag| tag.id).collect::<Vec<_>>()
        );
        assert_eq!(
            crate::samples::matching_sample_ids(&mut reader, &query).unwrap(),
            [sample_id]
        );
    }
}
