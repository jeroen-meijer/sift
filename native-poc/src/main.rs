mod chrome;
mod detail;
mod library;
mod media;
mod table;
mod waveform;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Rect, Stroke, Ui, pos2, vec2};
use sift_lib::native_browser::{
    BrowserLibrary, PlayerEngine, SamplePlayType, preview_audio, read_library,
};

use chrome::{ChromeButton, Icon};
use detail::{Action, Detail, Snap, Transport};
use library::{Column, Library};
use media::{Media, Preview};
use table::{Table, TableAction};
use waveform::Display;

const APP_NAME: &str = "Sift Native POC";

fn main() -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default()
        .with_app_id("dev.jfk.sift.native-poc")
        .with_title(APP_NAME)
        .with_inner_size([1320., 800.])
        .with_min_inner_size([940., 610.]);
    if cfg!(target_os = "macos") {
        viewport = viewport
            .with_fullsize_content_view(true)
            .with_title_shown(false)
            .with_titlebar_shown(false);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let folder = std::env::args_os().nth(1).map(PathBuf::from);
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(|cc| {
            if let Some(window) = cc.winit_window() {
                window.set_visible(true);
                window.request_redraw();
            }
            Ok(Box::new(Browser::new(&cc.egui_ctx, folder)))
        }),
    )
}

type LibraryLoad = Receiver<Result<Library, String>>;

struct Browser {
    library: Library,
    loading: Option<LibraryLoad>,
    chosen: Option<usize>,
    visible: Vec<usize>,
    query: String,
    folder: Option<PathBuf>,
    expanded: BTreeSet<PathBuf>,
    favorites: bool,
    sort: (Column, bool),
    bpm: (Option<f64>, Option<f64>),
    bpm_draft: [String; 2],
    media: Media,
    preview: Option<Box<Preview>>,
    player: PlayerEngine,
    transport: Transport,
    queued_play: bool,
    can_resume: bool,
    position: f64,
    playing: bool,
    selection: Option<(f64, f64)>,
    detail_height: f32,
    message: String,
    ensure_selection_visible: bool,
    reset_scroll: bool,
    first_frame: Option<Instant>,
}

impl Browser {
    fn new(ctx: &egui::Context, folder: Option<PathBuf>) -> Self {
        chrome::setup(ctx);
        let mut player = PlayerEngine::new();
        player.set_gain_db(-12.);
        player.set_loop_preview(true);
        let mut browser = Self {
            library: Library::from_index(BrowserLibrary {
                rows: vec![],
                roots: vec![],
                peaks_dir: PathBuf::new(),
            }),
            loading: None,
            chosen: None,
            visible: vec![],
            query: String::new(),
            folder: None,
            expanded: BTreeSet::new(),
            favorites: false,
            sort: (Column::Created, true),
            bpm: (None, None),
            bpm_draft: Default::default(),
            media: Media::new(ctx),
            preview: None,
            player,
            transport: Transport {
                gain: -12.,
                auto: false,
                looping: true,
                snap: Snap::Eighth,
            },
            queued_play: false,
            can_resume: false,
            position: 0.,
            playing: false,
            selection: None,
            detail_height: 258.,
            message: String::new(),
            ensure_selection_visible: false,
            reset_scroll: false,
            first_frame: std::env::var_os("SIFT_POC_PROFILE").map(|_| Instant::now()),
        };
        browser.load_library(ctx, folder);
        browser
    }

    fn load_library(&mut self, ctx: &egui::Context, folder: Option<PathBuf>) {
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        let profile = std::env::var_os("SIFT_POC_PROFILE").is_some();
        std::thread::spawn(move || {
            let start = Instant::now();
            let result = folder.map_or_else(
                || {
                    read_library()
                        .map(Library::from_index)
                        .map_err(|error| error.to_string())
                },
                |folder| Ok(Library::from_folder(folder)),
            );
            if profile && let Ok(library) = &result {
                eprintln!(
                    "library: {} samples in {:.1} ms",
                    library.samples.len(),
                    start.elapsed().as_secs_f64() * 1000.
                );
            }
            let _ = sender.send(result);
            ctx.request_repaint();
        });
        self.loading = Some(receiver);
        self.message = "Opening library…".into();
    }

    fn set_library(&mut self, library: Library) {
        self.clear_selection();
        self.media.reset();
        self.expanded = library.roots.iter().cloned().collect();
        self.library = library;
        self.folder = None;
        self.favorites = false;
        self.bpm = (None, None);
        self.bpm_draft = Default::default();
        self.query.clear();
        self.message.clear();
        self.refresh();
    }

    fn refresh(&mut self) {
        self.visible = self.library.sorted_matches(
            &self.query,
            self.folder.as_deref(),
            self.favorites,
            self.bpm,
            self.sort.0,
            self.sort.1,
        );
        self.reset_scroll = true;
        if self
            .chosen
            .is_none_or(|selected| !self.visible.contains(&selected))
        {
            if let Some(first) = self.visible.first().copied() {
                self.select(first, false);
            } else {
                self.clear_selection();
            }
        }
    }

    fn clear_selection(&mut self) {
        self.player.stop();
        self.chosen = None;
        self.preview = None;
        self.position = 0.;
        self.selection = None;
        self.queued_play = false;
        self.can_resume = false;
        self.playing = false;
    }

    fn select(&mut self, index: usize, play: bool) {
        if self.chosen == Some(index) {
            if play {
                self.play_toggle();
            }
            return;
        }
        self.clear_selection();
        self.chosen = Some(index);
        let sample = &self.library.samples[index];
        if sample.row.missing != 0 || sample.row.availability != "local" {
            self.message = "Sample file is unavailable".into();
            return;
        }
        self.queued_play = play;
        self.message = "Loading waveform…".into();
        self.media.load(index, sample, &self.library.peaks_dir);
    }

    fn duration(&self) -> f64 {
        self.preview
            .as_ref()
            .map(|preview| preview.pcm.duration_ms())
            .or_else(|| {
                self.chosen
                    .and_then(|i| self.library.samples[i].row.duration_ms)
            })
            .unwrap_or_default()
            / 1000.
    }

    fn start(&mut self, position: f64) {
        let Some(index) = self.chosen else {
            return;
        };
        let Some(preview) = &self.preview else {
            self.queued_play = true;
            return;
        };
        let sample = &self.library.samples[index];
        let position = position.clamp(0., self.duration().max(0.));
        let sample_type = SamplePlayType::from_str_opt(sample.row.sample_type.as_deref());
        let result = preview_audio(
            &mut self.player,
            &sample.path,
            &preview.pcm,
            position,
            sample_type,
            self.selection,
        );
        match result {
            Ok(()) => {
                self.position = position;
                self.can_resume = true;
                self.playing = true;
            }
            Err(error) => {
                self.message = error.to_string();
            }
        }
    }

    fn play_toggle(&mut self) {
        if self.playing {
            self.player.pause();
            self.playing = false;
        } else if self.can_resume && self.position < self.duration() - 0.001 {
            if let Err(error) = self.player.resume() {
                self.message = error.to_string();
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
        let row = &mut self.library.samples[i].row;
        row.favorite = i32::from(row.favorite == 0);
        if self.favorites {
            self.refresh();
        }
    }

    fn handle_keys(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx();
        let search = ui.scope_id().with("search samples");
        if ctx.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
            ctx.memory_mut(|mem| mem.request_focus(search));
        }
        if ctx.memory(|mem| {
            mem.has_focus(search) || mem.has_focus(ui.scope_id().with("preview gain"))
        }) || egui::Popup::is_any_open(ctx)
        {
            return;
        }
        let (up, down, enter, space, esc) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowUp),
                i.key_pressed(egui::Key::ArrowDown),
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Space),
                i.key_pressed(egui::Key::Escape),
            )
        });
        if (up || down) && !self.visible.is_empty() {
            let current = self
                .visible
                .iter()
                .position(|i| Some(*i) == self.chosen)
                .unwrap_or_default();
            let row = if up {
                current.saturating_sub(1)
            } else {
                (current + 1).min(self.visible.len() - 1)
            };
            self.select(self.visible[row], self.transport.auto);
            self.ensure_selection_visible = true;
        }
        if enter {
            self.start(self.selection.map_or(0., |r| r.0));
        }
        if space {
            self.play_toggle();
        }
        if esc {
            self.selection = None;
            self.player.set_region(None);
        }
    }

    fn paint_sidebar(&mut self, ui: &mut Ui, region: Rect) {
        ui.painter().rect_filled(region, 0., chrome::SIDE);
        ui.painter().vline(
            region.right() - 0.5,
            region.y_range(),
            Stroke::new(1., chrome::DIVIDER),
        );
        let all = ChromeButton {
            selected: self.folder.is_none(),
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
            self.folder = None;
            self.refresh();
        }
        let divider = |ui: &Ui, y| {
            ui.painter().hline(
                region.left() + 17.0..=region.right() - 17.0,
                y,
                Stroke::new(1., chrome::HAIRLINE),
            )
        };
        divider(ui, region.top() + 59.);
        chrome::text(
            ui.painter(),
            region.min + vec2(18., 90.),
            Align2::LEFT_CENTER,
            "Folders",
            12.,
            chrome::SECONDARY,
        );
        if ChromeButton::icon("Open folder", Icon::Plus)
            .show(
                ui,
                Rect::from_center_size(
                    pos2(region.right() - 22., region.top() + 90.),
                    vec2(24., 24.),
                ),
                "open folder",
            )
            .clicked()
            && let Some(folder) = rfd::FileDialog::new().pick_folder()
        {
            self.load_library(ui.ctx(), Some(folder));
        }

        let footer = region.bottom() - 58.;
        divider(ui, footer);
        chrome::icon(
            ui.painter(),
            pos2(region.left() + 24., footer + 25.),
            Icon::Activity,
            chrome::SECONDARY,
            false,
        );
        chrome::text(
            ui.painter(),
            pos2(region.left() + 41., footer + 19.),
            Align2::LEFT_CENTER,
            if self.loading.is_some() {
                "Opening library…"
            } else {
                "Library indexed"
            },
            12.5,
            chrome::SECONDARY,
        );
        chrome::text(
            ui.painter(),
            pos2(region.left() + 41., footer + 35.),
            Align2::LEFT_CENTER,
            &format!("{} samples", self.library.samples.len()),
            11.,
            chrome::DIM,
        );
        let tree = Rect::from_min_max(
            region.min + vec2(8., 108.),
            pos2(region.right() - 8., footer - 6.),
        );
        let mut choices = Vec::new();
        for root in &self.library.roots {
            self.folder_rows(root, 0, &mut choices);
        }
        let mut toggle = None;
        let mut select = None;
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(tree).id_salt("folder tree"),
            |ui| {
                ui.set_clip_rect(tree);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height(tree.height())
                    .show_rows(ui, 31., choices.len(), |ui, range| {
                        for (path, depth) in &choices[range] {
                            let (_, row) = ui.allocate_space(vec2(tree.width() - 8., 31.));
                            let offset = 13.0 + *depth as f32 * 10.;
                            let open = self.expanded.contains(*path);
                            let selected = self.folder.as_ref() == Some(path);
                            let caption = library::label(path);
                            let button = ChromeButton {
                                selected,
                                ..ChromeButton::labeled(&caption, Some(Icon::Folder))
                            };
                            let control = Rect::from_min_max(row.min + vec2(offset, 0.), row.max);
                            if button.show(ui, control, ("folder", path)).clicked() {
                                select = Some((*path).clone());
                            }
                            if self.library.children.contains_key(path.as_path())
                                && ChromeButton::icon(
                                    if open { "Collapse" } else { "Expand" },
                                    if open { Icon::Down } else { Icon::Chevron },
                                )
                                .show(
                                    ui,
                                    Rect::from_center_size(
                                        pos2(row.left() + offset - 3., row.center().y),
                                        vec2(16., 21.),
                                    ),
                                    ("expand", path),
                                )
                                .clicked()
                            {
                                toggle = Some((*path).clone());
                            }
                        }
                    });
            },
        );
        if let Some(path) = toggle {
            if !self.expanded.remove(&path) {
                self.expanded.insert(path);
            }
        }
        if let Some(path) = select {
            self.folder = Some(path);
            self.refresh();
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

    fn paint_toolbar(&mut self, ui: &mut Ui, region: Rect) {
        let p = ui.painter();
        p.rect_filled(region, 0., chrome::TOOLBAR);
        p.hline(
            region.x_range(),
            region.top() + 53.5,
            Stroke::new(1., chrome::DIVIDER),
        );
        p.hline(
            region.x_range(),
            region.bottom() - 0.5,
            Stroke::new(1., chrome::DIVIDER),
        );
        let bar_y = region.top() + 12.;
        let left = region.left() + 12.;
        let right = region.right() - 12.;
        let rect = |x, w| Rect::from_min_size(pos2(x, bar_y), vec2(w, 32.));
        let scope = self
            .folder
            .as_deref()
            .map_or_else(|| "All samples".into(), library::label);
        let scope_rect = rect(left, 138.);
        let scope_button = ChromeButton {
            boxed: true,
            ..ChromeButton::labeled(&scope, Some(Icon::Folder))
        };
        let scope_button = scope_button.show(ui, scope_rect, "folder scope");
        chrome::icon(
            ui.painter(),
            pos2(scope_rect.right() - 14., scope_rect.center().y),
            Icon::Down,
            chrome::DIM,
            false,
        );
        let mut new_scope = None;
        egui::Popup::menu(&scope_button).show(|ui| {
            if ui.button("All samples").clicked() {
                new_scope = Some(None);
                ui.close();
            }
            for root in &self.library.roots {
                if ui.button(library::label(root)).clicked() {
                    new_scope = Some(Some(root.clone()));
                    ui.close();
                }
            }
        });
        if let Some(scope) = new_scope {
            self.folder = scope;
            self.refresh();
        }
        let search = rect(left + 146., right - left - 146. - 134.);
        let search_id = ui.scope_id().with("search samples");
        let focused = ui.ctx().memory(|mem| mem.has_focus(search_id));
        let hovering = ui.rect_contains_pointer(search);
        ui.painter().rect_filled(
            search,
            8.,
            if focused {
                chrome::DIVIDER
            } else if hovering {
                chrome::PREVIEW
            } else {
                chrome::WELL
            },
        );
        ui.painter().rect_stroke(
            search,
            8.,
            Stroke::new(1., chrome::DIVIDER),
            egui::StrokeKind::Inside,
        );
        chrome::icon(
            ui.painter(),
            search.left_center() + vec2(14., 0.),
            Icon::Search,
            chrome::DIM,
            false,
        );
        let edit = Rect::from_min_max(search.min + vec2(28., 1.), search.max - vec2(7., 1.));
        let response = ui.put(
            edit,
            egui::TextEdit::singleline(&mut self.query)
                .id(search_id)
                .hint_text("Search samples")
                .desired_width(edit.width())
                .font(egui::FontId::proportional(13.5))
                .frame(egui::Frame::NONE)
                .align(Align2::LEFT_CENTER)
                .margin(egui::Margin::ZERO),
        );
        if response.changed() {
            self.refresh();
        }
        let filter = ChromeButton {
            boxed: true,
            selected: self.bpm != (None, None),
            ..ChromeButton::labeled("Filters", Some(Icon::Filters))
        };
        let filter_button = filter.show(ui, rect(right - 126., 86.), "filters");
        let mut apply = false;
        egui::Popup::menu(&filter_button).show(|ui| {
            ui.set_min_width(170.);
            ui.style_mut().spacing.item_spacing = vec2(7., 6.);
            ui.label("BPM range");
            ui.horizontal(|ui| {
                for (value, label) in self.bpm_draft.iter_mut().zip(["Minimum", "Maximum"]) {
                    ui.add(
                        egui::TextEdit::singleline(value)
                            .hint_text(label)
                            .desired_width(74.),
                    );
                }
            });
            if ui.button("Apply").clicked() {
                apply = true;
                ui.close();
            }
            if ui.button("Clear").clicked() {
                self.bpm_draft = Default::default();
                apply = true;
                ui.close();
            }
        });
        if apply {
            self.bpm = (
                self.bpm_draft[0].parse().ok(),
                self.bpm_draft[1].parse().ok(),
            );
            self.refresh();
        }
        let favorites = ChromeButton {
            boxed: true,
            selected: self.favorites,
            ..ChromeButton::icon("Favorites only", Icon::Star)
        };
        if favorites
            .show(ui, rect(right - 32., 32.), "favorites")
            .clicked()
        {
            self.favorites = !self.favorites;
            self.refresh();
        }

        let status = if self.loading.is_some() {
            "Opening library…".into()
        } else if self.library.samples.is_empty() && !self.message.is_empty() {
            "Open a folder to browse samples".into()
        } else {
            match self.visible.len() {
                1 => "1 sample".into(),
                count => format!("{count} samples"),
            }
        };
        chrome::text(
            ui.painter(),
            pos2(left, region.bottom() - 14.),
            Align2::LEFT_CENTER,
            &status,
            12.,
            chrome::DIM,
        );
    }

    fn handle_preview(
        &mut self,
        action: Option<Action>,
        gesture: waveform::Gesture,
        beat: Option<f64>,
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
                self.transport.gain = gain;
                self.player.set_gain_db(gain);
            }
            Some(Action::Loop) => {
                self.transport.looping = !self.transport.looping;
                self.player.set_loop_preview(self.transport.looping);
            }
            Some(Action::Auto) => self.transport.auto = !self.transport.auto,
            Some(Action::Snap(snap)) => self.transport.snap = snap,
            None => {}
        }
        if let Some(position) = gesture.seek {
            self.selection = None;
            self.player.set_region(None);
            if self.playing {
                self.player.seek(position);
            } else {
                self.position = position;
                self.can_resume = false;
            }
        } else if let Some((a, b)) = gesture.drag {
            let snap = |v: f64| {
                beat.map_or(v, |step| (v / step).round() * step)
                    .clamp(0., self.duration())
            };
            let (start, end) = (snap(a), snap(b));
            self.selection = (end - start > 0.001).then_some((start, end));
            self.player.set_region(self.selection);
        }
    }
}

impl eframe::App for Browser {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(result) = self
            .loading
            .as_ref()
            .and_then(|receiver| receiver.try_recv().ok())
        {
            self.loading = None;
            match result {
                Ok(library) => self.set_library(library),
                Err(error) => self.message = error,
            }
        }
        if let Some((index, result)) = self.media.poll()
            && self.chosen == Some(index)
        {
            match result {
                Ok(preview) => {
                    self.preview = Some(preview);
                    self.message.clear();
                    if std::mem::take(&mut self.queued_play) {
                        self.start(0.);
                    }
                }
                Err(error) => {
                    self.message = error;
                    self.queued_play = false;
                }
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
        if let Some(start) = self.first_frame.take() {
            eprintln!(
                "first frame: {:.1} ms",
                start.elapsed().as_secs_f64() * 1000.
            );
            if let Some(window) = frame.winit_window() {
                eprintln!(
                    "window: {:?}, {:?}",
                    window.is_visible(),
                    window.inner_size()
                );
            }
        }
        let view = ui.max_rect();
        let title = Rect::from_min_size(view.min, vec2(view.width(), 44.));
        ui.painter().rect_filled(title, 0., chrome::TITLE);
        ui.painter().hline(
            title.x_range(),
            title.bottom() - 0.5,
            Stroke::new(1., chrome::DIVIDER),
        );
        chrome::text(
            ui.painter(),
            title.min + vec2(if cfg!(target_os = "macos") { 87. } else { 14. }, 22.),
            Align2::LEFT_CENTER,
            "Sift",
            14.,
            chrome::TEXT,
        );
        let title_drag = Rect::from_min_max(title.min + vec2(78., 0.), title.max);
        let response = ui.interact(
            title_drag,
            ui.scope_id().with("title bar"),
            egui::Sense::click_and_drag(),
        );
        if response.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if response.double_clicked() {
            let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
        }
        ui.painter().rect_filled(
            Rect::from_min_max(pos2(view.left(), title.bottom()), view.max),
            0.,
            chrome::RESULTS,
        );
        self.paint_sidebar(
            ui,
            Rect::from_min_max(
                pos2(view.left(), title.bottom()),
                pos2(view.left() + 212., view.bottom()),
            ),
        );
        let left = view.left() + 212.;
        let top = title.bottom() + 82.;
        self.paint_toolbar(
            ui,
            Rect::from_min_max(pos2(left, title.bottom()), pos2(view.right(), top)),
        );
        self.handle_keys(ui);
        let detail_y = view.bottom() - self.detail_height.min((view.height() - 235.).max(142.));
        let duration = self.duration();
        let table = Table {
            library: &self.library,
            matches: &self.visible,
            selected: self.chosen,
            sort: self.sort,
            position: if duration > 0. {
                self.position / duration
            } else {
                0.
            },
            playing: self.playing,
            ensure_selection_visible: std::mem::take(&mut self.ensure_selection_visible),
            reset_scroll: std::mem::take(&mut self.reset_scroll),
        };
        match table.show(
            ui,
            Rect::from_min_max(pos2(left, top), pos2(view.right(), detail_y)),
            &mut self.media,
        ) {
            Some(TableAction::Sort(column)) => {
                self.sort = (column, column == self.sort.0 && !self.sort.1);
                self.refresh();
            }
            Some(TableAction::Select(index)) => self.select(index, self.transport.auto),
            Some(TableAction::Play(index)) => self.select(index, true),
            Some(TableAction::Favorite(index)) => self.favorite(index),
            None => {}
        }
        let selected = self.chosen.map(|i| &self.library.samples[i].row);
        let beat = self.transport.snap.secs(selected.and_then(|row| row.bpm));
        let detail = Detail {
            filename: selected.map_or("", |row| row.filename.as_str()),
            favorite: selected.is_some_and(|row| row.favorite != 0),
            playing: self.playing,
            transport: &self.transport,
            display: Display {
                wave: self.preview.as_ref().map(|p| &p.wave),
                duration: self.duration(),
                position: self.position,
                selection: self.selection,
                beat,
                message: &self.message,
            },
        };
        let (action, gesture, resize) =
            detail.show(ui, Rect::from_min_max(pos2(left, detail_y), view.max));
        if resize != 0. {
            self.detail_height =
                (self.detail_height - resize).clamp(142., (view.height() - 235.).max(142.));
        }
        self.handle_preview(action, gesture, beat);
    }
}
