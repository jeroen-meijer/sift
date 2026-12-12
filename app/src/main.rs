#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod analysis;
mod chrome;
mod clips;
mod curation;
mod detail;
mod edits;
mod file_drag;
mod folder_menu;
mod inspector;
mod library;
mod library_error;
mod media;
mod palettes;
mod sample_menu;
#[cfg(feature = "screenshot")]
mod screenshot;
mod search;
mod settings;
mod table;
mod tag_manager;
mod tag_picker;
mod updates;
mod waveform;
mod worker;
mod workspace;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Rect, Stroke, Ui, pos2, vec2};
use sift_engine::browser::{
    BrowserLibrary, FolderEdit, FolderNode, HiddenFilter, LibraryPreferences, PlayerEngine,
    PreviewAudio, SampleEdit, SamplePlayType, SampleQuery, add_library_folder, library_file,
    matching_samples, read_library, save_clip, set_library_aside,
};
use sift_engine::profile_log;

use analysis::{Analysis, CustomAnalysis, Maintenance};
use chrome::PopupMotion as _;
use chrome::{ButtonStyle, CONTROL_GAP, CONTROL_HEIGHT, ChromeButton, Icon};
use clips::Clips;
use detail::{Action, Detail, Snap};
use edits::{Edit, Edits};
use inspector::Inspector;
use library::Library;
use media::Media;
use sample_menu::{Command, SampleMenu};
use search::Omnibox;
use settings::Settings;
use table::{ScrollRows, Table, TableAction};
use tag_manager::{ManagerAction, TagManager};
use tag_picker::TagPicker;
use updates::UpdateCheck;
use waveform::{Display, Wave};
use worker::Worker;
use workspace::{SIDEBAR_MAX_WIDTH, SIDEBAR_MIN_WIDTH, View, Workspace};

const APP_NAME: &str = "Sift";

fn take_preview_keys(input: &mut egui::InputState) -> (bool, bool) {
    let modifiers = input.modifiers;
    (
        input.consume_key(modifiers, egui::Key::Enter),
        input.consume_key(modifiers, egui::Key::Space),
    )
}

fn sidebar_edge(ui: &Ui, region: Rect, preferred_width: &mut f32) -> (f32, bool) {
    const BROWSER_MIN_WIDTH: f32 = 400.;
    let max_width =
        (region.width() - BROWSER_MIN_WIDTH).clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH);
    let width = preferred_width.min(max_width);
    let edge = region.left() + width;
    let handle = Rect::from_min_max(
        pos2(edge - 4., region.top()),
        pos2(edge + 4., region.bottom()),
    );
    let response = ui
        .interact(
            handle,
            ui.scope_id().with("resize folder sidebar"),
            egui::Sense::drag(),
        )
        .on_hover_and_drag_cursor(egui::CursorIcon::ResizeHorizontal);
    let grab = response.id.with("edge offset");
    if response.drag_started()
        && let Some(origin) = ui.input(|input| input.pointer.press_origin())
    {
        ui.data_mut(|data| data.insert_temp(grab, edge - origin.x));
    }
    if (response.dragged() || response.drag_stopped())
        && let Some(pointer) = response.interact_pointer_pos()
        && let Some(offset) = ui.data_mut(|data| data.get_temp::<f32>(grab))
    {
        *preferred_width = (pointer.x + offset - region.left()).clamp(SIDEBAR_MIN_WIDTH, max_width);
    }
    if response.drag_stopped() {
        ui.data_mut(|data| data.remove::<f32>(grab));
    }
    (
        region.left() + preferred_width.min(max_width),
        response.hovered() || response.dragged(),
    )
}

fn main() -> eframe::Result {
    #[cfg(feature = "screenshot")]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--screenshot-list")
    {
        screenshot::list();
        return Ok(());
    }
    profile_log::init();
    let mut viewport = egui::ViewportBuilder::default()
        .with_app_id("dev.jfk.sift")
        .with_title(APP_NAME)
        .with_inner_size(View::Full.default_size());
    // macOS draws the Dock icon from the app bundle. Empty icon data keeps eframe from
    // replacing it with egui's default icon.
    if cfg!(target_os = "macos") {
        viewport = viewport.with_icon(egui::IconData::default());
    } else if let Ok(icon) =
        eframe::icon_data::from_png_bytes(include_bytes!("../../assets/brand/icon.png"))
    {
        viewport = viewport.with_icon(icon);
    }
    if cfg!(target_os = "macos") {
        viewport = viewport
            .with_fullsize_content_view(true)
            .with_title_shown(false)
            .with_titlebar_shown(false);
    }
    let options = eframe::NativeOptions {
        viewport,
        persist_window: false,
        ..Default::default()
    };
    let folder = std::env::args_os().nth(1).map(PathBuf::from);
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(|cc| {
            let workspace = Workspace::load();
            workspace.restore_window(&cc.egui_ctx);
            if let Some(window) = cc.winit_window() {
                window.set_visible(true);
                window.request_redraw();
            }
            Ok(Box::new(Browser::new(&cc.egui_ctx, workspace, folder)))
        }),
    )
}

enum LibraryEvent {
    Scanned(u64),
    Loaded(Result<Library, String>),
}

struct Browser {
    library: Library,
    loading: Option<Receiver<LibraryEvent>>,
    scanned: Option<u64>,
    notice: Option<String>,
    /// Set when the library could not be opened at all, which replaces the main view.
    library_error: Option<library_error::LibraryError>,
    edits: Edits,
    chosen: Option<usize>,
    selected_ids: BTreeSet<i32>,
    visible: Vec<usize>,
    workspace: Workspace,
    expanded: BTreeSet<PathBuf>,
    folder_to_reveal: Option<PathBuf>,
    search_job: Worker<SampleQuery, (SampleQuery, Vec<i32>)>,
    search_started: Instant,
    displayed_query: Option<SampleQuery>,
    export_job: Worker<ClipExport, ()>,
    clips: Clips,
    omnibox: Omnibox,
    media: Media,
    wave: Option<Arc<Wave>>,
    audio_duration: Option<f64>,
    player: PlayerEngine,
    updates: UpdateCheck,
    settings: Option<Settings>,
    save_preferences: Worker<LibraryPreferences, ()>,
    tag_manager: Option<TagManager>,
    tag_picker: Option<TagPicker>,
    remove_folder: Option<FolderNode>,
    remove_sample: Option<i64>,
    trash_dialog: Option<curation::TrashDialog>,
    toast: Option<curation::Toast>,
    /// A shuffled order lasts for the session and ends when the user sorts.
    shuffle_seed: Option<u32>,
    shuffle_spin: Option<Instant>,
    /// Toast text for each saved edit, shown once the edit succeeds.
    pending_toasts: std::collections::BTreeMap<u64, String>,
    needs_reload: bool,
    inspector: Inspector,
    sample_menu: SampleMenu,
    analysis: Analysis,
    custom_analysis: Option<CustomAnalysis>,
    changing_view: bool,
    previous_view_size: Option<egui::Vec2>,
    view_revealed_at: Option<Instant>,
    pending_start: Option<f64>,
    can_resume: bool,
    position: f64,
    playing: bool,
    selection: Option<(f64, f64)>,
    message: String,
    scroll_rows: ScrollRows,
    first_frame: bool,
    window_focused: bool,
    #[cfg(feature = "screenshot")]
    screenshot: Option<screenshot::Capture>,
}

struct ClipExport {
    source: PathBuf,
    region: (f64, f64),
    destination: PathBuf,
}

impl Browser {
    fn new(ctx: &egui::Context, workspace: Workspace, folder: Option<PathBuf>) -> Self {
        chrome::setup(ctx);
        chrome::apply_theme(ctx, workspace.theme);
        let mut player = PlayerEngine::new();
        player.set_gain_db(workspace.transport.gain);
        player.set_loop_preview(workspace.transport.looping);
        let output_notice = player
            .set_device(&workspace.transport.output_device)
            .err()
            .map(|error| error.to_string());
        let mut browser = Self {
            library: Library::from_index(BrowserLibrary::default()),
            loading: None,
            scanned: None,
            notice: output_notice,
            library_error: None,
            edits: Edits::new(ctx),
            chosen: None,
            selected_ids: BTreeSet::new(),
            visible: vec![],
            workspace,
            expanded: BTreeSet::new(),
            folder_to_reveal: None,
            search_job: Worker::new(ctx, "Could not search the library.", |query| {
                matching_samples(&query)
                    .map(|ids| (query, ids))
                    .map_err(|error| error.to_string())
            }),
            search_started: Instant::now(),
            displayed_query: None,
            clips: Clips::new(ctx),
            export_job: Worker::new(ctx, "Could not save the clip.", |clip: ClipExport| {
                save_clip(
                    &clip.source,
                    clip.region.0,
                    clip.region.1,
                    &clip.destination,
                )
                .map_err(|error| error.to_string())
            }),
            omnibox: Omnibox::new(ctx),
            media: Media::new(ctx),
            wave: None,
            audio_duration: None,
            player,
            updates: UpdateCheck::new(ctx),
            settings: None,
            save_preferences: settings::save_worker(ctx),
            tag_manager: None,
            tag_picker: None,
            remove_folder: None,
            remove_sample: None,
            trash_dialog: None,
            toast: None,
            shuffle_seed: None,
            shuffle_spin: None,
            pending_toasts: std::collections::BTreeMap::new(),
            needs_reload: false,
            inspector: Inspector::new(ctx),
            sample_menu: SampleMenu::default(),
            analysis: Analysis::new(ctx),
            custom_analysis: None,
            changing_view: false,
            previous_view_size: None,
            view_revealed_at: None,
            pending_start: None,
            can_resume: false,
            position: 0.,
            playing: false,
            selection: None,
            message: String::new(),
            scroll_rows: ScrollRows::Keep,
            first_frame: true,
            window_focused: true,
            #[cfg(feature = "screenshot")]
            screenshot: screenshot::Capture::from_env(),
        };
        browser.load_library(ctx, folder);
        browser
    }

    fn load_library(&mut self, ctx: &egui::Context, folder: Option<PathBuf>) {
        if self.loading.is_some() {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        self.scanned = folder.as_ref().map(|_| 0);
        self.notice = None;
        std::thread::spawn(move || {
            let start = Instant::now();
            let result = (|| {
                if let Some(folder) = folder {
                    add_library_folder(&folder, |progress| {
                        if !progress.done {
                            let _ = sender.send(LibraryEvent::Scanned(progress.scanned));
                            ctx.request_repaint();
                        }
                    })?;
                }
                read_library().map(Library::from_index)
            })()
            .map_err(|error| error.to_string());
            if let Ok(library) = &result {
                profile_log::event(
                    "library.read",
                    start.elapsed(),
                    &format!("samples={}", library.samples.len()),
                );
            }
            let _ = sender.send(LibraryEvent::Loaded(result));
            ctx.request_repaint();
        });
        self.loading = Some(receiver);
    }

    fn choose_library_folder(&mut self, ctx: &egui::Context) {
        if self.loading.is_none()
            && let Some(folder) = rfd::FileDialog::new().pick_folder()
        {
            self.load_library(ctx, Some(folder));
        }
    }

    fn show_settings(&mut self, ctx: &egui::Context) {
        let Some(settings) = &mut self.settings else {
            return;
        };
        let previous_density = self.workspace.row_density;
        let previous_subtitles = self.workspace.compact_subtitles;
        let result = settings.show(
            ctx,
            &mut self.workspace,
            &mut self.player,
            &mut self.save_preferences,
            &mut self.updates,
            settings::SettingsLibrary {
                missing: self
                    .library
                    .samples
                    .iter()
                    .filter(|sample| sample.row.missing != 0)
                    .count(),
                samples: self.library.samples.len(),
                clips: &mut self.clips,
            },
        );
        if (self.workspace.row_density != previous_density
            || self.workspace.compact_subtitles != previous_subtitles)
            && let Err(error) = self.workspace.save()
        {
            self.notice = Some(format!("Could not save appearance settings: {error}"));
        }
        if result.device_changed {
            self.media.cancel_play();
            self.pending_start = None;
            self.playing = false;
            self.can_resume = false;
        }
        if let Some(action) = result.maintenance
            && let Err(error) = self.analysis.maintain(action)
        {
            self.notice = Some(error);
        }
        if result.close {
            self.settings = None;
        }
    }

    fn show_tag_manager(&mut self, ctx: &egui::Context) {
        let Some(manager) = &mut self.tag_manager else {
            return;
        };
        let refreshed = manager.receive(&mut self.workspace.filters);
        match manager.show(ctx) {
            ManagerAction::Keep => {}
            ManagerAction::Close => self.tag_manager = None,
            ManagerAction::Filter(path) => {
                self.workspace.filters.set_tag(path, false);
                self.tag_manager = None;
                self.refresh();
            }
        }
        if refreshed {
            self.inspector.invalidate();
            self.load_library(ctx, None);
        }
    }

    fn fade_workspace(&mut self, ui: &Ui, region: Rect) {
        let colors = chrome::palette(ui.ctx());
        let Some(started) = self.view_revealed_at else {
            return;
        };
        let t = (started.elapsed().as_secs_f32() / 0.14).clamp(0., 1.);
        if t < 1. {
            ui.painter()
                .rect_filled(region, 0., colors.results.gamma_multiply(0.26 * (1. - t)));
            ui.ctx().request_repaint();
        } else {
            self.view_revealed_at = None;
        }
    }

    fn show_library_error(&mut self, ui: &mut Ui, region: Rect) {
        let busy = self.loading.is_some();
        let Some(screen) = &mut self.library_error else {
            return;
        };
        let Some(action) = screen.show(ui, region, busy) else {
            return;
        };
        let reopen = match action {
            library_error::Action::Retry => Ok(true),
            library_error::Action::Reveal => library_file()
                .map_err(|error| error.to_string())
                .and_then(|file| {
                    sample_menu::open_path(&file, true).map_err(|error| error.to_string())
                })
                .map(|()| false),
            library_error::Action::StartNew => set_library_aside()
                .map(|_| {
                    self.clips = Clips::new(ui.ctx());
                    true
                })
                .map_err(|error| error.to_string()),
        };
        match reopen {
            Ok(true) => self.load_library(ui.ctx(), None),
            Ok(false) => {}
            Err(error) => screen.set_detail(error),
        }
    }

    fn first_launch(&mut self, ui: &mut Ui, region: Rect) {
        let colors = chrome::palette(ui.ctx());
        let x = region.center().x - 164.;
        let y = region.center().y - 66.;
        let p = ui.painter();
        chrome::icon(
            p,
            pos2(x + 10., y + 11.),
            Icon::FolderOpen,
            colors.accent,
            false,
        );
        chrome::heading(
            p,
            pos2(x, y + 39.),
            Align2::LEFT_CENTER,
            "Add a sample folder",
            20.,
            colors.text,
        );
        chrome::text(
            p,
            pos2(x, y + 64.),
            Align2::LEFT_CENTER,
            "Browse and listen to the audio files in your folders.",
            14.,
            colors.muted,
        );
        if let Some(notice) = &self.notice {
            let rect = Rect::from_min_size(pos2(x, y + 127.), vec2(328., 32.));
            chrome::fitted_text(p, rect, notice, false, 12., colors.muted);
        }
        if let Some(scanned) = self.scanned {
            chrome::text(
                p,
                pos2(x, y + 103.),
                Align2::LEFT_CENTER,
                &format!("Scanning folders ({scanned} files found)"),
                13.,
                colors.muted,
            );
        } else if self.loading.is_some() {
            chrome::text(
                p,
                pos2(x, y + 103.),
                Align2::LEFT_CENTER,
                "Opening library…",
                13.,
                colors.muted,
            );
        } else {
            let add = ChromeButton {
                style: ButtonStyle::Primary,
                ..ChromeButton::labeled("Choose a folder…", None)
            };
            if add
                .show(
                    ui,
                    Rect::from_min_size(pos2(x, y + 86.), vec2(131., CONTROL_HEIGHT)),
                    "choose first folder",
                )
                .clicked()
            {
                self.choose_library_folder(ui.ctx());
            }
        }
    }

    fn set_library(&mut self, library: Library) {
        let roots_changed = self.library.roots != library.roots;
        let retained = self.chosen.and_then(|index| {
            let old = &self.library.samples[index];
            let next = library.sample_index(old.row.id)?;
            let sample = &library.samples[next];
            (old.path == sample.path
                && old.row.missing == sample.row.missing
                && old.row.availability == sample.row.availability)
                .then_some(next)
        });
        if retained.is_none() {
            self.clear_selection();
        } else {
            self.chosen = retained;
        }
        self.media.reset_waveforms();
        self.visible.retain_mut(|index| {
            if let Some(mapped) = library.sample_index(self.library.samples[*index].row.id) {
                *index = mapped;
                true
            } else {
                false
            }
        });
        self.expanded.retain(|path| library.folder(path).is_some());
        self.expanded.extend(
            library
                .roots
                .iter()
                .filter(|path| !self.library.roots.contains(path))
                .cloned(),
        );
        self.library = library;
        self.inspector.invalidate();
        if let Some(path) = self.workspace.folder.clone() {
            if self.library.folder(&path).is_some() {
                self.expand_folder_ancestors(&path);
            } else {
                self.workspace.folder = None;
                self.folder_to_reveal = None;
            }
        }
        self.refresh();
        if roots_changed && let Err(error) = self.analysis.watch_roots() {
            self.notice = Some(error);
        }
    }

    fn refresh(&mut self) {
        let query = self.workspace.filters.query(
            &self.workspace.search,
            self.workspace.folder.as_deref(),
            self.workspace.favorites,
            self.workspace.sort,
            self.shuffle_seed,
        );
        self.search_started = Instant::now();
        if let Err(error) = self.search_job.send(query) {
            self.notice = Some(error);
        }
    }

    fn clear_selection(&mut self) {
        self.media.clear_selection();
        self.player.stop();
        self.chosen = None;
        self.wave = None;
        self.audio_duration = None;
        self.position = 0.;
        self.selection = None;
        self.clips.tip = false;
        self.pending_start = None;
        self.can_resume = false;
        self.playing = false;
    }

    fn select(&mut self, index: usize, play: bool) {
        self.selected_ids = BTreeSet::from([self.library.samples[index].row.id]);
        self.focus_sample(index, play);
    }

    fn select_row(&mut self, index: usize, modifiers: egui::Modifiers) {
        let id = self.library.samples[index].row.id;
        if modifiers.command {
            if !self.selected_ids.remove(&id) {
                self.selected_ids.insert(id);
            }
        } else if modifiers.shift
            && let Some(from) = self
                .visible
                .iter()
                .position(|row| Some(*row) == self.chosen)
            && let Some(to) = self.visible.iter().position(|row| *row == index)
        {
            self.selected_ids.extend(
                self.visible[from.min(to)..=from.max(to)]
                    .iter()
                    .map(|&row| self.library.samples[row].row.id),
            );
        } else {
            self.selected_ids = BTreeSet::from([id]);
            if self.chosen == Some(index) {
                self.start(self.selection.map_or(0., |r| r.0));
                return;
            }
        }
        self.focus_sample(index, self.workspace.transport.auto);
    }

    fn sample_targets(&self, index: usize) -> impl Iterator<Item = &library::Sample> {
        let use_selection = self
            .selected_ids
            .contains(&self.library.samples[index].row.id);
        let visible = self.visible.iter().copied();
        let hidden_target = (!self.visible.contains(&index)).then_some(index);
        visible.chain(hidden_target).filter_map(move |row| {
            let sample = &self.library.samples[row];
            (row == index || use_selection && self.selected_ids.contains(&sample.row.id))
                .then_some(sample)
        })
    }

    fn focus_sample(&mut self, index: usize, play: bool) {
        if self.chosen == Some(index) {
            return;
        }
        self.clear_selection();
        self.chosen = Some(index);
        let sample = &self.library.samples[index];
        if sample.row.missing != 0 || sample.row.availability != "local" {
            self.message = "Sample file is unavailable".into();
            return;
        }
        self.load_selected_waveform(index);
        if let Some(row) = self.visible.iter().position(|visible| *visible == index) {
            let nearby = self.visible[row.saturating_sub(2)..(row + 3).min(self.visible.len())]
                .iter()
                .filter(|visible| **visible != index)
                .map(|visible| &self.library.samples[*visible]);
            self.media.warm_nearby(nearby, &self.library.peaks_dir);
        }
        if play {
            self.start(0.);
        }
    }

    fn load_selected_waveform(&mut self, index: usize) {
        match self
            .media
            .load_wave(&self.library.samples[index], &self.library.peaks_dir)
        {
            Ok(Some(wave)) => {
                self.wave = Some(wave);
                self.message.clear();
            }
            Ok(None) if self.wave.is_none() => self.message = "Loading waveform…".into(),
            Ok(None) => {}
            Err(error) => self.message = error,
        }
    }

    fn duration(&self) -> f64 {
        self.audio_duration
            .or_else(|| self.wave.as_ref().map(|wave| wave.duration))
            .or_else(|| {
                self.chosen
                    .and_then(|i| self.library.samples[i].row.duration_ms)
                    .map(|ms| ms / 1000.)
            })
            .unwrap_or_default()
    }

    fn start(&mut self, position: f64) {
        let Some(index) = self.chosen else {
            return;
        };
        let sample = &self.library.samples[index];
        if sample.row.missing != 0 || sample.row.availability != "local" {
            self.notice = Some("Sample audio is unavailable.".into());
            return;
        }
        self.media.cancel_play();
        self.pending_start = None;
        self.player.stop();
        self.playing = false;
        self.can_resume = false;
        self.notice = None;
        let result = PreviewAudio::request(&mut self.player, sample.path.clone())
            .map_err(|error| error.to_string())
            .and_then(|audio| self.media.prepare_play(audio));
        match result {
            Ok(()) => self.pending_start = Some(position),
            Err(error) => self.notice = Some(error),
        }
    }

    fn play_toggle(&mut self) {
        if self.pending_start.take().is_some() {
            self.media.cancel_play();
        } else if self.playing {
            self.player.pause();
            self.playing = false;
        } else if self.can_resume && self.position < self.duration() - 0.001 {
            if let Err(error) = self.player.resume() {
                self.notice = Some(error.to_string());
            } else {
                self.playing = true;
            }
        } else {
            let start = if self.position >= self.duration() - 0.001 {
                0.
            } else {
                self.position
            };
            self.start(start);
        }
    }

    fn favorite(&mut self, i: usize) {
        let row = &self.library.samples[i].row;
        self.edit_samples(
            vec![i64::from(row.id)],
            SampleEdit::Favorite(row.favorite == 0),
        );
    }

    fn edit_samples(&mut self, ids: Vec<i64>, edit: SampleEdit) {
        self.send_edit(Edit::Apply(ids, edit), None);
    }

    /// Sends an edit. `toast` is shown with an Undo button once the edit has been saved.
    fn send_edit(&mut self, edit: Edit, toast: Option<String>) {
        match self.edits.sender.send(edit) {
            Ok(ticket) => {
                if let Some(toast) = toast {
                    self.pending_toasts.insert(ticket, toast);
                }
            }
            Err(error) => self.notice = Some(error),
        }
    }

    /// The nearest row outside `ids`, preferring the one below, in the current order.
    fn neighbor_outside(&self, ids: &[i64]) -> Option<usize> {
        let listed = |row: &&usize| {
            let id = i64::from(self.library.samples[**row].row.id);
            !ids.contains(&id)
        };
        let last = self
            .visible
            .iter()
            .rposition(|row| ids.contains(&i64::from(self.library.samples[*row].row.id)))?;
        self.visible
            .get(last + 1..)
            .and_then(|below| below.iter().find(listed))
            .or_else(|| self.visible.iter().rev().find(listed))
            .copied()
    }

    fn hide_samples(&mut self, ids: Vec<i64>, hide: bool) {
        let leaves = match self.workspace.filters.hidden() {
            HiddenFilter::Hide => hide,
            HiddenFilter::Only => !hide,
            HiddenFilter::Show => false,
        };
        if leaves && let Some(next) = self.neighbor_outside(&ids) {
            self.select(next, false);
        }
        let toast = format!(
            "{} {}",
            if hide { "Hid" } else { "Unhid" },
            curation::count_label(ids.len())
        );
        self.send_edit(Edit::Apply(ids, SampleEdit::Hidden(hide)), Some(toast));
    }

    fn reset_uses(&mut self, ids: Vec<i64>) {
        let used = ids
            .into_iter()
            .filter(|id| {
                i32::try_from(*id)
                    .ok()
                    .and_then(|id| self.library.sample_index(id))
                    .is_some_and(|index| self.library.samples[index].row.use_count > 0)
            })
            .collect::<Vec<_>>();
        if used.is_empty() {
            return;
        }
        let toast = format!("Reset use count for {}", curation::count_label(used.len()));
        self.send_edit(Edit::Apply(used, SampleEdit::ResetUses), Some(toast));
    }

    /// One sample goes to the Trash at once, since Undo brings it back. A batch asks first.
    fn request_trash(&mut self, samples: Vec<(i64, String)>) {
        match samples.as_slice() {
            [] => {}
            [(id, name)] => {
                let toast = format!("Moved {name} to the Trash");
                self.trash_samples(vec![*id], toast);
            }
            _ => self.trash_dialog = Some(curation::TrashDialog::new(samples)),
        }
    }

    fn trash_samples(&mut self, ids: Vec<i64>, toast: String) {
        if let Some(next) = self.neighbor_outside(&ids) {
            self.select(next, false);
        }
        self.send_edit(Edit::Trash(ids), Some(toast));
    }

    /// Undo or redo. Either one makes the toast's Undo button stale, so the toast goes.
    fn step_history(&mut self, redo: bool) {
        self.toast = None;
        self.send_edit(Edit::History { redo }, None);
    }

    fn sample_command(
        &mut self,
        ctx: &egui::Context,
        index: usize,
        command: Command,
        single: bool,
    ) {
        let row = &self.library.samples[index].row;
        let targets = || {
            self.sample_targets(index)
                .filter(move |sample| !single || sample.row.id == row.id)
        };
        let ids = || targets().map(|sample| i64::from(sample.row.id)).collect();
        let local_ids = || {
            targets()
                .filter(|sample| sample.row.missing == 0 && sample.row.availability == "local")
                .map(|sample| i64::from(sample.row.id))
                .collect::<Vec<_>>()
        };
        match command {
            Command::Open | Command::Reveal if row.missing == 0 => {
                self.notice = sample_menu::open_path(
                    std::path::Path::new(&row.path),
                    matches!(command, Command::Reveal),
                )
                .err()
                .map(|error| error.to_string());
            }
            Command::Open | Command::Reveal => {}
            Command::CopyPath => ctx.copy_text(
                targets()
                    .map(|sample| sample.row.path.as_str())
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            Command::CopyFilename => ctx.copy_text(
                targets()
                    .map(|sample| sample.row.filename.as_str())
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            Command::Favorite => self.edit_samples(ids(), SampleEdit::Favorite(row.favorite == 0)),
            Command::Tags => {
                self.tag_picker = Some(TagPicker::open(ctx, targets()));
            }
            Command::Edit(edit) => self.edit_samples(ids(), edit),
            Command::ToggleHidden => {
                let hide = targets().any(|sample| sample.row.hidden == 0);
                self.hide_samples(ids(), hide);
            }
            Command::ResetUses => self.reset_uses(ids()),
            Command::Trash => {
                let samples = targets()
                    .map(|sample| (i64::from(sample.row.id), sample.row.filename.clone()))
                    .collect();
                self.request_trash(samples);
            }
            Command::Reanalyze => self.notice = self.analysis.reanalyze(local_ids(), None).err(),
            Command::CustomAnalysis => {
                let ids = local_ids();
                if !ids.is_empty() {
                    self.custom_analysis = Some(CustomAnalysis::open(ids));
                }
            }
            Command::RemoveMissing => self.remove_sample = Some(i64::from(row.id)),
            Command::SetBpm | Command::SetKey => self.sample_menu.start_quick_edit(row, command),
            Command::CycleType => self.edit_samples(
                ids(),
                SampleEdit::Type(match row.sample_type.as_deref() {
                    Some("loop") => Some("one-shot".into()),
                    Some("one-shot") => None,
                    _ => Some("loop".into()),
                }),
            ),
            Command::Similar => {
                self.workspace
                    .filters
                    .similar(row.bpm, row.key_name.as_deref());
                self.refresh();
            }
            Command::Parent => {
                self.reveal_folder(ctx, PathBuf::from(&row.parent_path));
                self.workspace.filters = search::Filters::default();
                self.workspace.search.clear();
                self.workspace.favorites = false;
                self.select(index, false);
                self.scroll_rows = ScrollRows::RevealSelection;
                self.refresh();
            }
        }
    }

    fn modal_open(&self) -> bool {
        self.updates.prompt_open()
            || self.settings.is_some()
            || self.tag_manager.is_some()
            || self.tag_picker.is_some()
            || self.remove_folder.is_some()
            || self.remove_sample.is_some()
            || self.trash_dialog.is_some()
            || self.custom_analysis.is_some()
    }

    fn library_keys_blocked(&self, ui: &Ui) -> bool {
        ui.memory(|mem| {
            mem.has_focus(Omnibox::input_id(ui))
                || mem.has_focus(ui.scope_id().with("preview gain"))
        }) || self.omnibox.blocks_library_keys()
            || self.sample_menu.quick_is_open()
            || egui::Popup::is_any_open(ui.ctx())
    }

    fn hover_preview_held(&self, ui: &Ui) -> bool {
        !self.modal_open()
            && !self.library_keys_blocked(ui)
            && self
                .workspace
                .hover_preview
                .as_ref()
                .is_some_and(|key| ui.input(|input| key.held(input)))
    }

    fn handle_keys(&mut self, ui: &mut Ui) {
        if self.modal_open() || self.hover_preview_held(ui) {
            return;
        }
        let ctx = ui.ctx();
        let search = Omnibox::input_id(ui);
        let search_focused = ctx.memory(|memory| memory.has_focus(search));
        let search_command = ctx.input_mut(|input| {
            input.consume_key(egui::Modifiers::COMMAND, egui::Key::F)
                || !search_focused
                    && input.modifiers.is_none()
                    && input.consume_key(egui::Modifiers::NONE, egui::Key::Slash)
        });
        if search_command {
            self.omnibox.focus_search(ui);
        }
        if self.library_keys_blocked(ui) {
            return;
        }
        if let Some(index) = self.chosen
            && let Some(command) = sample_menu::shortcut(ui)
        {
            self.sample_command(ctx, index, command, false);
            return;
        }
        if ctx.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::A)) {
            self.selected_ids = self
                .visible
                .iter()
                .map(|&i| self.library.samples[i].row.id)
                .collect();
            return;
        }
        let history = ctx.input_mut(|input| {
            if input.consume_key(
                egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT),
                egui::Key::Z,
            ) {
                Some(true)
            } else {
                input
                    .consume_key(egui::Modifiers::COMMAND, egui::Key::Z)
                    .then_some(false)
            }
        });
        if let Some(redo) = history {
            self.step_history(redo);
            return;
        }
        let clip_choice_focused = self.clips.choice_focused(ctx);
        let (up, down, restart, toggle, esc) = ctx.input_mut(|i| {
            let modifiers = i.modifiers;
            let (restart, toggle) = if clip_choice_focused {
                (false, false)
            } else {
                take_preview_keys(i)
            };
            (
                i.consume_key(modifiers, egui::Key::ArrowUp),
                i.consume_key(modifiers, egui::Key::ArrowDown),
                restart,
                toggle,
                i.key_pressed(egui::Key::Escape),
            )
        });
        if (up || down) && !self.visible.is_empty() {
            ctx.memory_mut(|mem| mem.move_focus(egui::FocusDirection::None));
            let current = self.visible.iter().position(|i| Some(*i) == self.chosen);
            let row = current.map_or(0, |row| {
                if up {
                    row.saturating_sub(1)
                } else {
                    (row + 1).min(self.visible.len() - 1)
                }
            });
            let modifiers = ctx.input(|input| input.modifiers);
            if modifiers.shift {
                self.select_row(self.visible[row], modifiers);
            } else {
                self.select(self.visible[row], self.workspace.transport.auto);
            }
            self.scroll_rows = ScrollRows::RevealSelection;
        }
        if restart {
            self.start(self.selection.map_or(0., |r| r.0));
        }
        if toggle {
            self.play_toggle();
        }
        if esc {
            self.set_region(None);
        }
        if ctx.input(|input| input.key_pressed(egui::Key::Z)) {
            self.snap_region();
        }
    }

    fn set_region(&mut self, region: Option<(f64, f64)>) {
        self.media.cancel_snap();
        self.selection = region;
        if region.is_none() {
            self.clips.tip = false;
        }
        self.player.set_region(region);
    }

    fn snap_region(&mut self) {
        if let (Some(index), Some(region)) = (self.chosen, self.selection)
            && let Err(error) = self
                .media
                .snap_region(self.library.samples[index].path.clone(), region)
        {
            self.notice = Some(error);
        }
    }

    fn save_clip(&mut self) {
        let (Some(index), Some(region)) = (self.chosen, self.selection) else {
            return;
        };
        if self.export_job.is_pending() {
            return;
        }
        let sample = &self.library.samples[index];
        let stem = sample
            .path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("Sample");
        let Some(destination) = rfd::FileDialog::new()
            .set_file_name(format!("{stem} clip.wav"))
            .add_filter("WAV audio", &["wav"])
            .save_file()
        else {
            return;
        };
        match self.export_job.send(ClipExport {
            source: sample.path.clone(),
            region,
            destination,
        }) {
            Ok(()) => self.notice = Some("Saving clip…".into()),
            Err(error) => self.notice = Some(error),
        }
    }

    /// Starts a drag of files into another program. Each sample in `ids` counts as used
    /// once the other program accepts the drop.
    fn drag_files(&mut self, frame: &eframe::Frame, paths: Vec<PathBuf>, ids: Vec<i64>) {
        let edits = self.edits.sender.clone();
        let counted = move || {
            // The edits worker only stops when Sift quits.
            let _ = edits.send(Edit::Uses(ids.clone()));
        };
        if let Err(error) = file_drag::start(frame, paths, counted) {
            self.notice = Some(error);
        }
    }

    fn paint_sidebar(&mut self, ui: &mut Ui, region: Rect) {
        let colors = chrome::palette(ui.ctx());
        ui.painter().rect_filled(region, 0., colors.side);
        let all = ChromeButton {
            selected: self.workspace.folder.is_none(),
            ..ChromeButton::labeled("All samples", Some(Icon::List))
        };
        if all
            .show(
                ui,
                Rect::from_min_size(region.min + vec2(9., 12.), vec2(region.width() - 18., 32.)),
                "all samples",
            )
            .clicked()
        {
            self.workspace.folder = None;
            self.refresh();
        }
        let divider = |ui: &Ui, y| {
            ui.painter().hline(
                region.left() + 17.0..=region.right() - 17.0,
                y,
                Stroke::new(1., colors.hairline),
            )
        };
        divider(ui, region.top() + 59.);
        chrome::heading(
            ui.painter(),
            region.min + vec2(18., 90.),
            Align2::LEFT_CENTER,
            "Folders",
            12.,
            colors.secondary,
        );
        if ChromeButton::icon("Add library", Icon::Plus)
            .show(
                ui,
                Rect::from_center_size(
                    pos2(region.right() - 22., region.top() + 90.),
                    vec2(24., 24.),
                ),
                "open folder",
            )
            .clicked()
        {
            self.choose_library_folder(ui.ctx());
        }

        let tools_top = region.bottom() - 80.;
        let footer = tools_top - 55.;
        divider(ui, footer);
        divider(ui, tools_top);
        let tool_row = |offset| {
            Rect::from_min_size(
                pos2(region.left() + 9., tools_top + 8. + offset),
                vec2(region.width() - 18., CONTROL_HEIGHT),
            )
        };
        if ChromeButton::labeled("Manage tags", Some(Icon::Tag))
            .show(ui, tool_row(0.), "manage tags")
            .clicked()
        {
            self.tag_manager = Some(TagManager::open(ui.ctx()));
        }
        if ChromeButton::labeled("Settings", Some(Icon::Gear))
            .show(ui, tool_row(CONTROL_HEIGHT), "sidebar settings")
            .clicked()
        {
            self.settings = Some(Settings::open(ui.ctx(), &self.player));
        }
        let activity = self.analysis.status();
        if self.scanned.is_some() || activity.is_some() {
            let (left, fraction) = if self.scanned.is_some() {
                ui.ctx().request_repaint();
                (
                    ui.input(|input| (input.time * 0.75).rem_euclid(1.0)) as f32 * 0.72,
                    0.28,
                )
            } else {
                let progress = activity.as_ref().map_or(0., |(_, _, fraction)| *fraction);
                (
                    0.,
                    ui.ctx().animate_value_with_time(
                        ui.scope_id().with("analysis progress"),
                        progress,
                        0.18,
                    ),
                )
            };
            let track = Rect::from_min_size(
                pos2(region.left() + 17., tools_top - 5.),
                vec2(region.width() - 34., 2.),
            );
            let segment = track.width() * fraction;
            let x = track.left() + left * track.width();
            ui.painter().rect_filled(track, 1., colors.divider);
            ui.painter().rect_filled(
                Rect::from_min_size(pos2(x, track.top()), vec2(segment, track.height())),
                1.,
                colors.accent,
            );
        }
        chrome::icon(
            ui.painter(),
            pos2(region.left() + 24., footer + 25.),
            Icon::Activity,
            colors.secondary,
            false,
        );
        chrome::text(
            ui.painter(),
            pos2(region.left() + 41., footer + 19.),
            Align2::LEFT_CENTER,
            if self.scanned.is_some() {
                "Scanning folders…"
            } else if self.loading.is_some() {
                "Opening library…"
            } else if let Some((title, _, _)) = &activity {
                title
            } else {
                "Library indexed"
            },
            12.5,
            colors.secondary,
        );
        chrome::text(
            ui.painter(),
            pos2(region.left() + 41., footer + 35.),
            Align2::LEFT_CENTER,
            &self.scanned.map_or_else(
                || {
                    activity.as_ref().map_or_else(
                        || format!("{} samples", self.library.samples.len()),
                        |(_, status, _)| status.clone(),
                    )
                },
                |count| format!("{count} files scanned"),
            ),
            11.,
            colors.dim,
        );
        let tree = Rect::from_min_max(
            region.min + vec2(8., 108.),
            pos2(region.right() - 8., footer - 6.),
        );
        let reveal = self.folder_to_reveal.take();
        let mut choices = Vec::new();
        for root in &self.library.roots {
            self.folder_rows(root, 0, &mut choices);
        }
        let reveal = reveal
            .filter(|path| self.workspace.folder.as_ref() == Some(path))
            .and_then(|path| choices.iter().position(|(choice, _)| **choice == path));
        let mut toggle = None;
        let mut select = None;
        let mut action = None;
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(tree).id_salt("folder tree"),
            |ui| {
                ui.set_clip_rect(tree);
                chrome::vertical_rows(ui, "folders", tree.height(), CONTROL_HEIGHT, reveal)
                    .show_rows(ui, CONTROL_HEIGHT, choices.len(), |ui, range| {
                        for (path, depth) in &choices[range] {
                            let (_, row) = ui.allocate_space(vec2(tree.width(), CONTROL_HEIGHT));
                            let open = self
                                .library
                                .children
                                .contains_key(path.as_path())
                                .then(|| self.expanded.contains(*path));
                            let selected = self.workspace.folder.as_ref() == Some(path);
                            let Some(folder) = self.library.folder(path) else {
                                continue;
                            };
                            let (label, caret) = chrome::folder_row(
                                ui,
                                row,
                                ui.scope_id().with(("folder", path)),
                                &folder.name,
                                *depth,
                                open,
                                (selected, folder.favorite),
                            );
                            let context_anchor = caret
                                .clone()
                                .map_or_else(|| label.clone(), |caret| label.clone().union(caret));
                            if let Some(selected_action) =
                                folder_menu::show(&context_anchor, folder, open)
                            {
                                action = Some((folder.clone(), selected_action));
                            }
                            if label.clicked() {
                                select = Some((*path).clone());
                                if open == Some(false) || selected && open == Some(true) {
                                    toggle = Some((*path).clone());
                                }
                            }
                            if caret.is_some_and(|caret| caret.clicked()) {
                                toggle = Some((*path).clone());
                            }
                        }
                    });
            },
        );
        if let Some(path) = toggle {
            let deep = ui.input(|input| input.modifiers.alt);
            let open = !self.expanded.contains(&path);
            self.expand_folder(path, open, deep);
        }
        if let Some(path) = select {
            self.workspace.folder = Some(path);
            self.refresh();
        }
        if let Some((folder, action)) = action {
            match action {
                folder_menu::Action::Reveal => {
                    self.notice = sample_menu::open_path(std::path::Path::new(&folder.path), true)
                        .err()
                        .map(|error| error.to_string())
                }
                folder_menu::Action::CopyPath => ui.ctx().copy_text(folder.path),
                folder_menu::Action::CopyName => ui.ctx().copy_text(folder.name),
                folder_menu::Action::Expand { open, nested } => {
                    self.expand_folder(PathBuf::from(folder.path), open, nested)
                }
                folder_menu::Action::Edit(edit) => {
                    self.notice = self.analysis.edit_folder(edit).err()
                }
                folder_menu::Action::RemoveRoot => self.remove_folder = Some(folder),
            }
        }
    }

    fn reveal_folder(&mut self, ctx: &egui::Context, path: PathBuf) {
        self.expand_folder_ancestors(&path);
        self.folder_to_reveal = Some(path.clone());
        self.workspace.folder = Some(path);
        ctx.request_repaint();
    }

    fn expand_folder_ancestors(&mut self, path: &std::path::Path) {
        self.expanded.extend(
            path.ancestors()
                .skip(1)
                .filter(|parent| self.library.children.contains_key(*parent))
                .map(std::path::Path::to_owned),
        );
    }

    fn expand_folder(&mut self, path: PathBuf, open: bool, nested: bool) {
        if open && nested {
            self.expanded.extend(
                self.library
                    .children
                    .keys()
                    .filter(|child| child.starts_with(&path))
                    .cloned(),
            );
        } else if open {
            self.expanded.insert(path);
        } else if nested {
            self.expanded.retain(|child| !child.starts_with(&path));
        } else {
            self.expanded.remove(&path);
        }
    }

    fn folder_rows<'a>(
        &'a self,
        path: &'a PathBuf,
        depth: usize,
        rows: &mut Vec<(&'a PathBuf, usize)>,
    ) {
        rows.push((path, depth));
        if self.expanded.contains(path)
            && let Some(children) = self.library.children.get(path)
        {
            for child in children {
                self.folder_rows(child, depth + 1, rows);
            }
        }
    }

    /// The dice button. A click shuffles the order, another click shuffles again with a new
    /// seed. While shuffled, a stop badge shows on hover or keyboard focus.
    fn paint_shuffle(&mut self, ui: &mut Ui, rect: Rect) {
        const SPIN_SECONDS: f32 = 0.5;
        let colors = chrome::palette(ui.ctx());
        let active = self.shuffle_seed.is_some();
        let spin = self
            .shuffle_spin
            .map(|start| start.elapsed().as_secs_f32() / SPIN_SECONDS)
            .filter(|progress| *progress < 1.);
        if spin.is_none() {
            self.shuffle_spin = None;
        } else {
            ui.ctx().request_repaint();
        }
        let turn = spin.map_or(0., |progress| 1. - (1. - progress).powi(3));
        let button = ChromeButton {
            style: ButtonStyle::Field,
            selected: active,
            turn,
            ..ChromeButton::icon(
                if active {
                    "Shuffle again"
                } else {
                    "Shuffle the results"
                },
                Icon::Dice,
            )
        };
        let response = button.show(ui, rect, "shuffle");
        if response.clicked() {
            self.shuffle_seed = Some(curation::new_seed());
            self.shuffle_spin = workspace::wants_motion().then(Instant::now);
            self.refresh();
        }
        if !active {
            return;
        }
        let badge = Rect::from_center_size(rect.right_top() + vec2(-1., 1.), vec2(16., 16.));
        let near = ui
            .input(|input| input.pointer.hover_pos())
            .is_some_and(|pointer| rect.expand(6.).contains(pointer));
        let stop_id = ui.scope_id().with("stop shuffle");
        if !(near || response.has_focus() || ui.memory(|memory| memory.has_focus(stop_id))) {
            return;
        }
        let stop = ui
            .interact(badge, stop_id, egui::Sense::click())
            .on_hover_text("Stop shuffling");
        let p = ui.painter();
        p.circle_filled(badge.center(), 8., colors.raised);
        p.circle_stroke(
            badge.center(),
            8.,
            Stroke::new(
                1.,
                if stop.hovered() || stop.has_focus() {
                    colors.dim
                } else {
                    colors.divider
                },
            ),
        );
        chrome::icon(p, badge.center(), Icon::Close, colors.secondary, false);
        if stop.clicked() {
            self.shuffle_seed = None;
            self.shuffle_spin = None;
            self.refresh();
        }
    }

    fn paint_toolbar(&mut self, ui: &mut Ui, region: Rect) {
        let colors = chrome::palette(ui.ctx());
        let p = ui.painter();
        p.rect_filled(region, 0., colors.toolbar);
        let chip_rows = self.omnibox.extra_height();
        p.hline(
            region.x_range(),
            region.top() + 53.5 + chip_rows,
            Stroke::new(1., colors.divider),
        );
        p.hline(
            region.x_range(),
            region.bottom() - 0.5,
            Stroke::new(1., colors.divider),
        );
        let bar_y = region.top() + 11.;
        let left = region.left() + 12.;
        let right = region.right() - 12.;
        let rect = |x, w| Rect::from_min_size(pos2(x, bar_y), vec2(w, CONTROL_HEIGHT));
        let scope = self.workspace.folder.as_deref().map_or_else(
            || "All samples".into(),
            |path| self.library.scope_label(path),
        );
        let compact = region.width() < 560.;
        let scope_width = (chrome::value_galley(p, &scope, 13., colors.text).size().x
            + if compact { 35. } else { 55. })
        .clamp(
            if compact { 105. } else { 139. },
            if compact { 146. } else { 215. },
        );
        let scope_rect = rect(left + CONTROL_HEIGHT + CONTROL_GAP, scope_width);
        let folder = self.workspace.folder.as_deref();
        let parent = folder
            .and_then(std::path::Path::parent)
            .filter(|path| self.library.folder(path).is_some());
        let up_label = parent.map_or_else(
            || "Up to All samples".into(),
            |path| format!("Up to {}", self.library.scope_label(path)),
        );
        let up = ChromeButton {
            style: ButtonStyle::Field,
            ..ChromeButton::icon(
                if folder.is_some() {
                    &up_label
                } else {
                    "Go up one folder"
                },
                Icon::Up,
            )
        };
        let up_ui = egui::UiBuilder::new().id_salt("folder navigation");
        let up_ui = if folder.is_some() {
            up_ui
        } else {
            up_ui.disabled()
        };
        let mut new_scope = ui
            .scope_builder(up_ui, |ui| {
                up.show(ui, rect(left, CONTROL_HEIGHT), "parent folder")
                    .on_hover_text(&up_label)
                    .clicked()
            })
            .inner
            .then(|| parent.map(std::path::Path::to_owned));
        let scope_button = ChromeButton {
            style: ButtonStyle::Field,
            trailing: Some(Icon::Down),
            ..ChromeButton::labeled(&scope, (!compact).then_some(Icon::Folder))
        };
        let scope_button = scope_button
            .show(ui, scope_rect, "folder scope")
            .on_hover_text(
                self.workspace
                    .folder
                    .as_ref()
                    .map_or_else(|| scope.to_owned(), |path| path.display().to_string()),
            );
        let popup = egui::Popup::menu(&scope_button);
        #[cfg(feature = "screenshot")]
        let popup = screenshot::open_popup(popup, ui.ctx(), "folder-picker");
        popup.show_animated(|ui| {
            let (_, row) = ui.allocate_space(vec2(238., CONTROL_HEIGHT));
            if ChromeButton::labeled("All samples", None)
                .show(ui, row, "all samples")
                .clicked()
            {
                new_scope = Some(None);
                ui.close();
            }
            egui::ScrollArea::vertical().max_height(350.).show_rows(
                ui,
                CONTROL_HEIGHT,
                self.library.folders.len(),
                |ui, range| {
                    for folder in &self.library.folders[range] {
                        let (_, row) = ui.allocate_space(vec2(238., CONTROL_HEIGHT));
                        let path = std::path::Path::new(&folder.path);
                        let button = ChromeButton {
                            selected: self.workspace.folder.as_deref() == Some(path),
                            ..ChromeButton::labeled(&folder.name, Some(Icon::Folder))
                        };
                        let indent = folder.depth.min(6) as f32 * 12.;
                        if button
                            .show(
                                ui,
                                Rect::from_min_max(row.min + vec2(indent, 0.), row.max),
                                &folder.path,
                            )
                            .on_hover_text(&folder.path)
                            .clicked()
                        {
                            new_scope = Some(Some(path.to_owned()));
                            ui.close();
                        }
                    }
                },
            );
        });
        if let Some(scope) = new_scope {
            if let Some(path) = scope {
                self.reveal_folder(ui.ctx(), path);
            } else {
                self.workspace.folder = None;
                self.folder_to_reveal = None;
            }
            self.refresh();
        }
        let filter_width =
            ChromeButton::labeled("Filters", Some(Icon::Filters)).label_width(ui.painter());
        let favorites_left = right - CONTROL_HEIGHT;
        let shuffle_left = favorites_left - CONTROL_GAP - CONTROL_HEIGHT;
        let filters_left = shuffle_left - CONTROL_GAP - filter_width;
        let search_left = scope_rect.right() + CONTROL_GAP;
        let search = Rect::from_min_size(
            pos2(search_left, bar_y),
            vec2(
                filters_left - CONTROL_GAP - search_left,
                CONTROL_HEIGHT + chip_rows,
            ),
        );
        let scope = self.workspace.folder.as_deref();
        if self.omnibox.show(
            ui,
            (search, rect(filters_left, filter_width)),
            compact,
            (
                &mut self.workspace.search,
                &mut self.workspace.filters,
                &mut self.workspace.recent_searches,
            ),
            (&self.library, scope, self.workspace.favorites),
        ) {
            self.refresh();
        }
        let favorites = ChromeButton {
            style: ButtonStyle::Field,
            selected: self.workspace.favorites,
            ..ChromeButton::icon("Favorites only", Icon::Star)
        };
        if favorites
            .show(ui, rect(favorites_left, CONTROL_HEIGHT), "favorites")
            .clicked()
        {
            self.workspace.favorites = !self.workspace.favorites;
            self.refresh();
        }
        self.paint_shuffle(ui, rect(shuffle_left, CONTROL_HEIGHT));

        let status = if let Some(notice) = &self.notice {
            notice.clone()
        } else if let Some(scanned) = self.scanned {
            format!("Scanning folders ({scanned} files found)")
        } else if self.loading.is_some() {
            "Opening library…".into()
        } else if compact && let Some((title, activity, _)) = self.analysis.status() {
            format!("{title} ({activity})")
        } else if self.library.samples.is_empty() && !self.message.is_empty() {
            "Open a folder to browse samples".into()
        } else {
            match self.visible.len() {
                1 => "1 sample".into(),
                count => format!("{count} samples"),
            }
        };
        let caption = Rect::from_min_max(
            pos2(left, region.top() + 54. + chip_rows),
            pos2(right, region.bottom()),
        );
        let mut status_bounds = caption;
        if compact && let Some(label) = self.omnibox.compact_preview(&self.workspace.filters) {
            let width = ChromeButton::labeled(&label, None)
                .label_width(ui.painter())
                .min(caption.width() / 2.);
            let preview = Rect::from_center_size(
                caption.right_center() - vec2(width / 2., 0.),
                vec2(width, 22.),
            );
            ui.painter().rect_filled(preview, 5., colors.active);
            chrome::fitted_text(
                ui.painter(),
                preview.shrink2(vec2(8., 0.)),
                &label,
                false,
                12.,
                colors.text,
            );
            status_bounds.max.x = preview.left() - CONTROL_GAP;
        }
        chrome::fitted_text(
            ui.painter(),
            status_bounds,
            &status,
            false,
            12.,
            colors.muted,
        );
    }

    fn handle_preview(
        &mut self,
        ctx: &egui::Context,
        action: Option<Action>,
        gesture: waveform::Gesture,
    ) {
        match action {
            Some(Action::Play) => self.play_toggle(),
            Some(Action::Restart) => self.start(self.selection.map_or(0., |r| r.0)),
            Some(Action::Favorite) => {
                if let Some(i) = self.chosen {
                    self.favorite(i);
                }
            }
            Some(Action::Gain(gain)) => {
                self.workspace.transport.gain = gain;
                self.player.set_gain_db(gain);
            }
            Some(Action::Loop) => {
                self.workspace.transport.looping = !self.workspace.transport.looping;
                self.player
                    .set_loop_preview(self.workspace.transport.looping);
            }
            Some(Action::Auto) => self.workspace.transport.auto = !self.workspace.transport.auto,
            Some(Action::Snap(snap)) => {
                self.workspace.transport.snap = snap;
                if snap == Snap::ZeroCrossing {
                    self.snap_region();
                }
            }
            Some(Action::Menu(command)) => {
                if let Some(index) = self.chosen {
                    self.sample_command(ctx, index, command, true);
                }
            }
            Some(Action::Region(region)) => self.set_region(region),
            Some(Action::SaveClip) => self.save_clip(),
            None => {}
        }
        if let Some(position) = gesture.seek {
            self.set_region(None);
            if self.pending_start.is_some() {
                self.pending_start = Some(position);
            } else if self.playing {
                self.player.seek(position);
            } else {
                self.start(position);
            }
        } else if let Some((start, end)) = gesture.drag {
            self.set_region((end - start > 0.001).then_some((start, end)));
            if gesture.released {
                if !gesture.free_time && self.workspace.transport.snap == Snap::ZeroCrossing {
                    self.snap_region();
                }
                if file_drag::supported()
                    && self.selection.is_some()
                    && !self.workspace.clip_drag_tip_seen
                {
                    self.clips.tip = true;
                    ctx.request_repaint();
                }
            }
        }
    }
}

impl eframe::App for Browser {
    fn on_exit(&mut self) {
        if let Err(error) = self.workspace.save() {
            eprintln!("Could not save Sift's workspace: {error}");
        }
    }

    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.updates
            .poll(ctx, self.workspace.dismissed_update.as_ref());
        if let Some(error) = self.clips.poll() {
            self.notice = Some(error);
        }
        if let Some(Err(error)) = self.save_preferences.poll() {
            self.notice = Some(error);
        }
        match self.analysis.poll(ctx) {
            Ok(Some(rows)) if !rows.is_empty() => {
                self.omnibox.invalidate_frequency_counts();
                for row in rows {
                    if let Some(index) = self.library.patch_metadata(row) {
                        let sample = &self.library.samples[index];
                        self.media.invalidate_waveform(index, sample.row.id);
                        if self.chosen == Some(index) {
                            self.inspector.invalidate();
                            if sample.row.missing == 0 && sample.row.availability == "local" {
                                self.load_selected_waveform(index);
                            }
                        }
                    }
                }
                self.refresh();
            }
            Err(error) => self.notice = Some(error),
            _ => {}
        }
        if self.loading.is_none()
            && (self.analysis.take_reload() | std::mem::take(&mut self.needs_reload))
        {
            self.load_library(ctx, None);
        }
        let indexed = self.analysis.take_indexed();
        if indexed > 0 {
            self.notice = Some(format!(
                "Added {indexed} new {}",
                if indexed == 1 { "sample" } else { "samples" }
            ));
        }
        if let Some(result) = self.export_job.poll() {
            self.notice = result.err();
        }
        self.inspector.poll();
        let mut edited = false;
        for edit in self.edits.replies.try_iter() {
            let applies_tags = self
                .tag_picker
                .as_ref()
                .is_some_and(|picker| picker.pending == Some(edit.ticket));
            match edit.result {
                Ok(outcome) => {
                    if applies_tags {
                        self.tag_picker = None;
                    }
                    let changed = outcome.reload || !outcome.samples.is_empty();
                    for sample in outcome.samples {
                        self.inspector.patch(&sample);
                        edited |= self.library.patch_metadata(sample).is_some();
                    }
                    self.needs_reload |= outcome.reload;
                    if let Some(toast) = self.pending_toasts.remove(&edit.ticket)
                        && changed
                    {
                        self.toast = Some(curation::Toast::new(toast));
                    }
                    if !outcome.notices.is_empty() {
                        self.notice = Some(outcome.notices.join(" "));
                    }
                }
                Err(error) => {
                    self.pending_toasts.remove(&edit.ticket);
                    if let Some(picker) = &mut self.tag_picker
                        && applies_tags
                    {
                        picker.pending = None;
                        picker.error = Some(error);
                    } else {
                        self.notice = Some(error);
                    }
                }
            }
        }
        if edited {
            self.refresh();
        }
        if std::mem::take(&mut self.changing_view) {
            self.workspace.view = self.workspace.view.other();
            if workspace::animate_resize(frame, ctx, self.workspace.window_size()) {
                self.workspace.apply_min_size(ctx);
                self.view_revealed_at = Some(Instant::now());
            } else {
                self.workspace.restore_window(ctx);
            }
        }
        let mut loaded = None;
        if let Some(receiver) = &self.loading {
            loop {
                match receiver.try_recv() {
                    Ok(LibraryEvent::Scanned(count)) => self.scanned = Some(count),
                    Ok(LibraryEvent::Loaded(result)) => {
                        loaded = Some(result);
                        break;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        loaded = Some(Err("Could not open the library.".into()));
                        break;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                }
            }
        }
        if let Some(result) = loaded {
            self.loading = None;
            self.scanned = None;
            match result {
                Ok(library) => {
                    self.library_error = None;
                    self.set_library(library);
                }
                Err(error) if self.library.roots.is_empty() => match &mut self.library_error {
                    Some(screen) => screen.set_detail(error),
                    None => self.library_error = Some(library_error::LibraryError::new(error)),
                },
                Err(error) => self.notice = Some(error),
            }
        }
        if let Some(result) = self.search_job.poll() {
            match result {
                Ok((query, ids)) => {
                    if self.displayed_query.as_ref() != Some(&query) {
                        let matches = ids.iter().copied().collect::<BTreeSet<_>>();
                        self.selected_ids.retain(|id| matches.contains(id));
                    }
                    self.visible = ids
                        .iter()
                        .filter_map(|&id| self.library.sample_index(id))
                        .collect();
                    if query.frequency.is_some() {
                        profile_log::event(
                            "frequency.search_visible",
                            self.search_started.elapsed(),
                            &format!("rows={}", self.visible.len()),
                        );
                    }
                    if self.displayed_query.as_ref() != Some(&query)
                        && self.scroll_rows == ScrollRows::Keep
                    {
                        self.scroll_rows = ScrollRows::Reset;
                    }
                    self.displayed_query = Some(query);
                    if self.chosen.is_none()
                        && let Some(first) = self.visible.first().copied()
                    {
                        self.select(first, false);
                    }
                }
                Err(error) => self.notice = Some(error),
            }
        }
        self.media.poll_thumbnails();
        if let Some(result) = self.media.poll_snap() {
            match result {
                Ok(region) => self.set_region(Some(region)),
                Err(error) => self.notice = Some(error),
            }
        }
        if let Some(result) = self.media.poll_wave() {
            match result {
                Ok(wave) => {
                    self.wave = Some(wave);
                    self.message.clear();
                }
                Err(error) => self.message = error,
            }
        }
        if let Some(result) = self.media.poll_play()
            && let Some(start) = self.pending_start.take()
            && let Some(index) = self.chosen
        {
            let sample_type = SamplePlayType::from_str_opt(
                self.library.samples[index].row.sample_type.as_deref(),
            );
            match result.and_then(|audio| {
                self.audio_duration = audio.duration.or(self.audio_duration);
                audio
                    .install(&mut self.player, start, sample_type, self.selection)
                    .map_err(|error| error.to_string())
            }) {
                Ok(()) => {
                    self.position = start;
                    self.can_resume = true;
                    self.playing = true;
                }
                Err(error) => self.notice = Some(error),
            }
        }
        if self.playing {
            let (pos, active) = self.player.playback_state();
            self.position = pos;
            self.playing = active;
            if active {
                ctx.request_repaint_after(Duration::from_millis(32));
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        #[cfg(feature = "screenshot")]
        screenshot::prepare_frame(self, ui.ctx());
        let colors = chrome::palette(ui.ctx());
        if std::mem::take(&mut self.first_frame) {
            profile_log::milestone("boot.first_frame", "");
        }
        let focused = ui.input(|input| input.focused);
        if self.window_focused != focused {
            self.window_focused = focused;
            sift_engine::browser::set_analyze_workers_for_focus(focused);
        }
        let view = ui.max_rect();
        frame.set_traffic_lights_position(ui.ctx(), egui::Rangef::new(0., 44.), 15.);
        let mode = self.workspace.view;
        if self.previous_view_size != Some(view.size())
            && self.view_revealed_at.is_none()
            && !ui.input(|input| input.viewport().maximized.unwrap_or(false))
        {
            self.previous_view_size = None;
            self.workspace.record_size(view.size());
        }
        let title = Rect::from_min_size(view.min, vec2(view.width(), 44.));
        ui.painter().rect_filled(title, 0., colors.title);
        ui.painter().hline(
            title.x_range(),
            title.bottom() - 0.5,
            Stroke::new(1., colors.divider),
        );
        chrome::heading(
            ui.painter(),
            title.min + vec2(if cfg!(target_os = "macos") { 87. } else { 14. }, 22.),
            Align2::LEFT_CENTER,
            "Sift",
            14.,
            colors.text,
        );
        let (mode_label, mode_icon) = match mode {
            View::Full => ("Compact view", Icon::CompactView),
            View::Compact => ("Full view", Icon::ExpandView),
        };
        let mode_button = ChromeButton::labeled(mode_label, Some(mode_icon));
        let width = mode_button.label_width(ui.painter());
        let switch = Rect::from_center_size(
            title.right_center() - vec2(42. + width / 2., 0.),
            vec2(width, 26.),
        );
        let inspector_button =
            Rect::from_center_size(title.right_center() - vec2(21., 0.), vec2(26., 26.));
        if (ChromeButton {
            selected: self.workspace.inspector_open,
            ..ChromeButton::icon(
                if self.workspace.inspector_open {
                    "Hide sample details"
                } else {
                    "Show sample details"
                },
                Icon::Inspector,
            )
        })
        .show(ui, inspector_button, "sample inspector")
        .clicked()
        {
            self.workspace.inspector_open = !self.workspace.inspector_open;
        }
        if mode_button.show(ui, switch, "switch view").clicked() {
            self.previous_view_size = Some(view.size());
            if workspace::wants_motion() {
                self.changing_view = true;
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::Maximized(false));
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::MinInnerSize(
                        View::Compact.min_size(),
                    ));
            } else {
                self.workspace.view = mode.other();
                self.workspace.restore_window(ui.ctx());
            }
            ui.ctx().request_repaint();
        }
        if self.settings.is_none()
            && self.tag_manager.is_none()
            && !self.updates.prompt_open()
            && ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::Comma))
        {
            self.settings = Some(Settings::open(ui.ctx(), &self.player));
        }
        let control_to_left = |right: egui::Pos2| {
            let size = inspector_button.size();
            Rect::from_center_size(right - vec2(size.x / 2. + 4., 0.), size)
        };
        let update = control_to_left(switch.left_center());
        let controls_left = if self.updates.show_toolbar_button(ui, update) {
            update.left_center()
        } else {
            switch.left_center()
        };
        let drag_right = if mode == View::Compact || self.library.roots.is_empty() {
            let menu = control_to_left(controls_left);
            let response =
                ChromeButton::icon("Library actions", Icon::More).show(ui, menu, "library actions");
            let mut add = false;
            let mut open_settings = false;
            let mut manage_tags = false;
            let popup = egui::Popup::menu(&response);
            #[cfg(feature = "screenshot")]
            let popup = screenshot::open_popup(popup, ui.ctx(), "library-actions");
            popup.show_animated(|ui| {
                let (_, row) = ui.allocate_space(vec2(150., CONTROL_HEIGHT));
                if ChromeButton::labeled("Add library…", Some(Icon::FolderOpen))
                    .show(ui, row, "add library")
                    .clicked()
                {
                    add = true;
                    ui.close();
                }
                let (_, row) = ui.allocate_space(vec2(150., CONTROL_HEIGHT));
                if ChromeButton::labeled("Settings", Some(Icon::Gear))
                    .show(ui, row, "compact settings")
                    .clicked()
                {
                    open_settings = true;
                    ui.close();
                }
                if !self.library.roots.is_empty() {
                    let (_, row) = ui.allocate_space(vec2(150., CONTROL_HEIGHT));
                    if ChromeButton::labeled("Manage tags", Some(Icon::Tag))
                        .show(ui, row, "compact tags")
                        .clicked()
                    {
                        manage_tags = true;
                        ui.close();
                    }
                }
            });
            if add {
                self.choose_library_folder(ui.ctx());
            }
            if open_settings {
                self.settings = Some(Settings::open(ui.ctx(), &self.player));
            }
            if manage_tags {
                self.tag_manager = Some(TagManager::open(ui.ctx()));
            }
            menu.left()
        } else {
            controls_left.x
        };
        let title_drag =
            Rect::from_min_max(title.min + vec2(78., 0.), pos2(drag_right, title.bottom()));
        let response = ui.interact(
            title_drag,
            ui.scope_id().with("title bar"),
            egui::Sense::click_and_drag(),
        );
        if response.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if mode == View::Full && response.double_clicked() {
            let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
        }
        ui.painter().rect_filled(
            Rect::from_min_max(pos2(view.left(), title.bottom()), view.max),
            0.,
            colors.results,
        );
        if self.library.roots.is_empty() {
            let region = Rect::from_min_max(pos2(view.left(), title.bottom()), view.max);
            if self.library_error.is_some() {
                self.show_library_error(ui, region);
            } else {
                self.first_launch(ui, region);
            }
            self.fade_workspace(
                ui,
                Rect::from_min_max(pos2(view.left(), title.bottom()), view.max),
            );
            self.show_overlays(ui, view);
            return;
        }
        let right = if self.workspace.inspector_open {
            let selected = self.chosen.map(|i| &self.library.samples[i].row);
            self.inspector.select(selected.map(|row| i64::from(row.id)));
            let left = if mode == View::Compact {
                view.left()
            } else {
                view.right() - 258.
            };
            if let Some(edit) = self.inspector.show(
                ui,
                Rect::from_min_max(pos2(left, title.bottom()), view.max),
                selected.is_some_and(|row| row.favorite != 0),
                selected.map(|row| {
                    self.library
                        .scope_label(std::path::Path::new(&row.parent_path))
                }),
                &mut self.workspace.round_bpm,
            ) && let Some(row) = selected
            {
                self.edit_samples(vec![i64::from(row.id)], edit);
            }
            if mode == View::Compact {
                self.fade_workspace(ui, Rect::from_min_max(pos2(left, title.bottom()), view.max));
                self.show_overlays(ui, view);
                return;
            }
            left
        } else {
            self.inspector.select(None);
            view.right()
        };
        let left = if mode == View::Full && view.width() >= 900. {
            let (left, resizing) = sidebar_edge(
                ui,
                Rect::from_min_max(
                    pos2(view.left(), title.bottom()),
                    pos2(right, view.bottom()),
                ),
                &mut self.workspace.sidebar_width,
            );
            self.paint_sidebar(
                ui,
                Rect::from_min_max(pos2(view.left(), title.bottom()), pos2(left, view.bottom())),
            );
            ui.painter().vline(
                left - 0.5,
                title.bottom()..=view.bottom(),
                Stroke::new(1., if resizing { colors.dim } else { colors.divider }),
            );
            left
        } else {
            view.left()
        };
        let top = title.bottom() + 90. + self.omnibox.extra_height();
        self.paint_toolbar(
            ui,
            Rect::from_min_max(pos2(left, title.bottom()), pos2(right, top)),
        );
        self.handle_keys(ui);
        let detail_y = view.bottom()
            - self
                .workspace
                .waveform_height
                .min((view.height() - 235.).max(142.));
        let duration = self.duration();
        let table = Table {
            library: &self.library,
            matches: &self.visible,
            selected: self.chosen,
            selected_ids: &self.selected_ids,
            sort: self.shuffle_seed.is_none().then_some(self.workspace.sort),
            position: if duration > 0. {
                self.position / duration
            } else {
                0.
            },
            playing: self.playing,
            hover_preview: self.hover_preview_held(ui),
            scroll_rows: std::mem::take(&mut self.scroll_rows),
            compact: mode == View::Compact,
            spectral: self.workspace.transport.colored_waveforms,
            waveform_style: self.workspace.transport.waveform_style,
            filters: &self.workspace.filters,
            density: self.workspace.row_density,
            compact_subtitles: self.workspace.compact_subtitles,
            search: self
                .displayed_query
                .as_ref()
                .and_then(|query| query.text.as_deref())
                .unwrap_or_default(),
        };
        match table.show(
            ui,
            Rect::from_min_max(pos2(left, top), pos2(right, detail_y)),
            &mut self.media,
            &mut self.sample_menu,
            &mut self.workspace.round_bpm,
            &mut self.workspace.columns,
        ) {
            Some(TableAction::Sort(column)) => {
                let current = self.workspace.sort;
                let same = column == current.0 && self.shuffle_seed.is_none();
                self.workspace.sort = (
                    column,
                    if same {
                        !current.1
                    } else {
                        column == library::Column::Uses
                    },
                );
                self.shuffle_seed = None;
                self.refresh();
            }
            Some(TableAction::Select(index, modifiers)) => self.select_row(index, modifiers),
            Some(TableAction::HoverPreview(index)) => self.focus_sample(index, true),
            Some(TableAction::Context(index)) => {
                if !self
                    .selected_ids
                    .contains(&self.library.samples[index].row.id)
                {
                    self.select(index, false);
                }
            }
            Some(TableAction::Play(index)) if self.chosen == Some(index) => self.play_toggle(),
            Some(TableAction::Play(index)) => self.select(index, true),
            Some(TableAction::PlayFromWaveform(index, position)) => {
                self.select(index, false);
                self.set_region(None);
                self.start(position);
            }
            Some(TableAction::Drag(index)) => {
                if !self
                    .selected_ids
                    .contains(&self.library.samples[index].row.id)
                {
                    self.select(index, false);
                }
                let (paths, ids): (Vec<_>, Vec<_>) = self
                    .sample_targets(index)
                    .filter(|sample| sample.row.missing == 0 && sample.row.availability == "local")
                    .map(|sample| (sample.path.clone(), i64::from(sample.row.id)))
                    .unzip();
                self.drag_files(frame, paths, ids);
            }
            Some(TableAction::Favorite(index)) => self.favorite(index),
            Some(TableAction::Menu(index, command)) => {
                self.sample_command(ui.ctx(), index, command, false)
            }
            None => {}
        }
        let selected = self.chosen.map(|i| &self.library.samples[i].row);
        let grid = self
            .workspace
            .transport
            .snap
            .grid(selected.and_then(|row| row.bpm));
        let detail = Detail {
            sample: selected,
            playing: self.playing,
            transport: &self.workspace.transport,
            display: Display {
                wave: self.wave.as_deref(),
                duration: self.duration(),
                position: self.position,
                selection: self.selection,
                clip_drag_enabled: file_drag::supported() && !self.modal_open(),
                grid,
                message: &self.message,
                mono: self.workspace.transport.summed_mono,
                spectral: self.workspace.transport.colored_waveforms,
                style: self.workspace.transport.waveform_style,
            },
        };
        let detail_rect = Rect::from_min_max(pos2(left, detail_y), pos2(right, view.bottom()));
        let detail = detail.show(
            ui,
            detail_rect,
            &mut self.sample_menu,
            &mut self.workspace.round_bpm,
        );
        if let Some(index) = self.chosen
            && let Some(edit) = self.sample_menu.show_quick_edit(
                ui,
                Rect::from_min_size(pos2(left + 48., top + 32.), vec2(1., 1.)),
                &self.library.samples[index].row,
                &mut self.workspace.round_bpm,
            )
        {
            self.sample_command(ui.ctx(), index, Command::Edit(edit), false);
        }
        if detail.resize != 0. {
            self.workspace.waveform_height = (self.workspace.waveform_height - detail.resize)
                .clamp(142., (view.height() - 235.).max(142.));
        }
        let popup_open = egui::Popup::is_any_open(ui.ctx());
        if detail.gesture.started || popup_open || self.modal_open() {
            self.clips.tip = false;
        }
        if detail.gesture.drag_clip
            && !popup_open
            && !self.modal_open()
            && let Some((index, selection)) = self.chosen.zip(self.selection)
        {
            let sample = &self.library.samples[index];
            let id = i64::from(sample.row.id);
            match self.clips.start_drag(&sample.path, selection) {
                Ok(Some(path)) => self.drag_files(frame, vec![path], vec![id]),
                Ok(None) => {}
                Err(error) => self.notice = Some(error),
            }
        }
        let released = detail.gesture.released;
        self.handle_preview(ui.ctx(), detail.action, detail.gesture);
        if file_drag::supported() {
            let selection = self
                .selection
                .filter(|_| detail.waveform.is_some() && !self.media.snap_pending());
            let clip = self
                .chosen
                .zip(selection)
                .map(|(index, selection)| (self.library.samples[index].path.as_path(), selection));
            if let Err(error) = self
                .clips
                .prepare(clip, ui.input(|input| input.pointer.primary_down()))
            {
                self.notice = Some(error);
            }
            if !popup_open && !self.modal_open() {
                if self.clips.tip
                    && !released
                    && let Some((waveform, selection)) = detail.waveform.zip(selection)
                    && let Some(anchor) =
                        waveform::clip_tip_anchor(waveform, self.duration(), selection)
                {
                    clips::show_drag_tip(ui, anchor, detail_rect.shrink(8.));
                    if !self.workspace.clip_drag_tip_seen {
                        self.workspace.clip_drag_tip_seen = true;
                        if let Err(error) = self.workspace.save() {
                            eprintln!("Could not save Sift's clip tip preference: {error}");
                        }
                    }
                }
                self.clips.show(
                    ui.ctx(),
                    detail_rect,
                    self.selection.is_some() && detail.waveform.is_some(),
                );
            }
        }
        self.fade_workspace(
            ui,
            Rect::from_min_max(pos2(view.left(), title.bottom()), view.max),
        );
        self.show_overlays(ui, view);
    }
}

impl Browser {
    fn show_overlays(&mut self, ui: &mut Ui, region: Rect) {
        self.show_settings(ui.ctx());
        self.show_tag_manager(ui.ctx());
        if self
            .tag_picker
            .as_mut()
            .is_some_and(|picker| picker.show(ui.ctx(), &self.edits.sender))
        {
            self.tag_picker = None;
        }
        if let Some(folder) = &self.remove_folder {
            let (close, remove) = folder_menu::confirm_removal(ui.ctx(), folder);
            if remove {
                self.notice = self
                    .analysis
                    .edit_folder(FolderEdit::Remove(folder.root_id))
                    .err();
            }
            if close || remove {
                self.remove_folder = None;
            }
        }
        if let Some(id) = self.remove_sample {
            if let Some(sample) = i32::try_from(id)
                .ok()
                .and_then(|id| self.library.sample_index(id))
                .map(|index| &self.library.samples[index])
                .filter(|sample| sample.row.missing != 0)
            {
                let (close, remove) = chrome::confirm(
                    ui.ctx(),
                    "Remove missing sample?",
                    &format!(
                        "Remove {} from your library along with its tags and favorite status?",
                        sample.row.filename
                    ),
                    "Remove sample",
                );
                if remove {
                    self.notice = self
                        .analysis
                        .maintain(Maintenance::PurgeMissing(Some(id)))
                        .err();
                }
                if close || remove {
                    self.remove_sample = None;
                }
            } else {
                self.remove_sample = None;
            }
        }
        if let Some(dialog) = &self.trash_dialog {
            let (close, confirm) = dialog.show(ui.ctx());
            if confirm {
                let ids = dialog.ids.clone();
                let toast = format!("Moved {} to the Trash", curation::count_label(ids.len()));
                self.trash_dialog = None;
                self.trash_samples(ids, toast);
            } else if close {
                self.trash_dialog = None;
            }
        }
        if let Some(toast) = &self.toast {
            let (expired, undo) = toast.show(ui, region);
            if undo {
                self.step_history(false);
            } else if expired {
                self.toast = None;
            }
        }
        if let Err(error) = self.analysis.show_new_files(ui, region) {
            self.notice = Some(error);
        }
        if let Some(dialog) = &mut self.custom_analysis {
            let (close, run) = dialog.show(ui.ctx());
            if run && let Some(dialog) = self.custom_analysis.take() {
                self.notice = dialog.run(&self.analysis).err();
            } else if close {
                self.custom_analysis = None;
            }
        }
        if self.tag_manager.is_none()
            && self.tag_picker.is_none()
            && self.remove_folder.is_none()
            && self.remove_sample.is_none()
            && self.trash_dialog.is_none()
            && self.custom_analysis.is_none()
            && let Some(version) = self.updates.show_prompt(ui.ctx())
            && self
                .workspace
                .dismissed_update
                .as_ref()
                .is_none_or(|dismissed| version.cmp_precedence(dismissed).is_gt())
        {
            self.workspace.dismissed_update = Some(version);
            if let Err(error) = self.workspace.save() {
                eprintln!("Could not save Sift's update choice: {error}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidebar_drag_resizes_within_the_available_width() {
        let ctx = egui::Context::default();
        let mut width = workspace::SIDEBAR_DEFAULT_WIDTH;
        let mut frame = |available, events| {
            let mut edge = 0.;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    let region = Rect::from_min_size(pos2(0., 0.), vec2(available, 600.));
                    edge = sidebar_edge(ui, region, &mut width).0;
                },
            );
            output.textures_delta.clear();
            edge
        };
        let pointer = |x, pressed| egui::Event::PointerButton {
            pos: pos2(x, 100.),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let movement = |x| egui::Event::PointerMoved(pos2(x, 100.));
        assert_eq!(frame(1000., vec![]), 212.);
        assert_eq!(
            frame(1000., vec![movement(210.), pointer(210., true)]),
            212.
        );
        assert_eq!(frame(1000., vec![movement(390.)]), 392.);
        assert_eq!(frame(1000., vec![movement(620.)]), SIDEBAR_MAX_WIDTH);
        assert_eq!(frame(1000., vec![movement(120.)]), SIDEBAR_MIN_WIDTH);
        assert_eq!(
            frame(1000., vec![movement(350.), pointer(350., false)]),
            352.
        );
        assert_eq!(frame(642., vec![]), 242.);
        assert_eq!(frame(1000., vec![]), 352.);
    }

    #[test]
    fn preview_keys_do_not_click_the_focused_sample_row() {
        let ctx = egui::Context::default();
        let row_id = egui::Id::unique("focused sample row");
        let mut frame = ctx.run_ui(egui::RawInput::default(), |ui| {
            let (_, rect) = ui.allocate_space(vec2(180., 35.));
            ui.interact(rect, row_id, egui::Sense::click())
                .request_focus();
        });
        frame.textures_delta.clear();

        for (key, expected) in [
            (egui::Key::Space, (false, true)),
            (egui::Key::Enter, (true, false)),
        ] {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    events: vec![egui::Event::Key {
                        key,
                        physical_key: Some(key),
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    }],
                    ..Default::default()
                },
                |ui| {
                    assert!(ui.memory(|memory| memory.has_focus(row_id)));
                    assert_eq!(ui.input_mut(take_preview_keys), expected);
                    let (_, rect) = ui.allocate_space(vec2(180., 35.));
                    assert!(!ui.interact(rect, row_id, egui::Sense::click()).clicked());
                },
            );
            frame.textures_delta.clear();
        }
    }
}
