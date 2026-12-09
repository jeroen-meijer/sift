use std::path::PathBuf;

use eframe::egui::{self, RichText, Ui, pos2, vec2};
use sift_engine::browser::{
    APPLICATION_VERSION, CatalogStatus, ClipCache, LibraryPreferences, OutputDeviceInfo,
    PlayerEngine, clear_clip_cache, clip_cache, read_library_preferences, refresh_catalog_status,
    save_library_preferences, set_clip_cache,
};

use crate::analysis::Maintenance;
use crate::chrome::{self, ButtonStyle, ChromeButton, Icon, PopupMotion as _, Theme};
use crate::detail::Transport;
use crate::table::RowDensity;
use crate::updates::UpdateCheck;
use crate::waveform::WaveformStyle;
use crate::worker::Worker;
use crate::workspace::{HoverKey, Workspace};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Category {
    Appearance,
    Playback,
    Library,
    Analysis,
    Shortcuts,
    About,
}

impl Category {
    const ALL: [Self; 6] = [
        Self::Appearance,
        Self::Playback,
        Self::Library,
        Self::Analysis,
        Self::Shortcuts,
        Self::About,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Playback => "Playback",
            Self::Library => "Library",
            Self::Analysis => "Analysis",
            Self::Shortcuts => "Shortcuts",
            Self::About => "About",
        }
    }

    fn icon(self) -> chrome::Icon {
        use chrome::Icon;
        match self {
            Self::Appearance => Icon::Gear,
            Self::Playback => Icon::Volume,
            Self::Library => Icon::Folder,
            Self::Analysis => Icon::Activity,
            Self::Shortcuts => Icon::Text,
            Self::About => Icon::Inspector,
        }
    }
}

pub struct Settings {
    category: Category,
    outputs: Vec<OutputDeviceInfo>,
    output_error: Option<String>,
    preferences: Option<LibraryPreferences>,
    library_error: Option<String>,
    new_pattern: String,
    load: Worker<(), LibraryPreferences>,
    catalog: Option<CatalogStatus>,
    catalog_job: Worker<(), CatalogStatus>,
    cache: Option<ClipCache>,
    cache_job: Worker<CacheAction, ClipCache>,
    confirm: Option<Maintenance>,
    recording_hover: bool,
}

enum CacheAction {
    Read,
    Change(PathBuf),
    Clear,
}

pub struct SettingsResult {
    pub close: bool,
    pub device_changed: bool,
    pub maintenance: Option<Maintenance>,
    pub cache_changed: bool,
}

impl Settings {
    #[cfg(feature = "screenshot")]
    pub(crate) fn screenshot_page(&mut self, scene: &str) {
        self.category = match scene {
            "settings-playback" | "audio-output" => Category::Playback,
            "settings-library" | "purge-missing" => Category::Library,
            "settings-analysis" | "reanalyze-library" => Category::Analysis,
            "settings-shortcuts" => Category::Shortcuts,
            "settings-about" | "settings-update" => Category::About,
            _ => Category::Appearance,
        };
        self.confirm = match scene {
            "reanalyze-library" => Some(Maintenance::ReanalyzeLibrary),
            "purge-missing" => Some(Maintenance::PurgeMissing(None)),
            _ => None,
        };
        if scene == "audio-output" {
            self.outputs = [
                ("default", "Default"),
                ("built-in", "Mac speakers"),
                ("usb", "USB audio interface"),
            ]
            .map(|(id, name)| OutputDeviceInfo {
                id: id.into(),
                name: name.into(),
                is_default: id == "default",
            })
            .into();
            self.output_error = None;
        }
        if self.category == Category::Analysis {
            let _ = self.catalog_job.send(());
        }
    }

    pub fn open(ctx: &egui::Context, player: &PlayerEngine) -> Self {
        let output = player.list_devices();
        let mut load = Worker::new(ctx, "Could not read library preferences.", |()| {
            read_library_preferences().map_err(|error| error.to_string())
        });
        let mut cache_job = Worker::new(ctx, "Could not access the clip cache.", |action| {
            match action {
                CacheAction::Read => clip_cache(),
                CacheAction::Change(path) => set_clip_cache(&path),
                CacheAction::Clear => clear_clip_cache(),
            }
            .map_err(|error| error.to_string())
        });
        let _ = cache_job.send(CacheAction::Read);
        let catalog_job = Worker::new(ctx, "Could not read the Splice catalog.", |()| {
            Ok(refresh_catalog_status())
        });
        Self {
            category: Category::Appearance,
            preferences: None,
            output_error: output.as_ref().err().map(ToString::to_string),
            outputs: output.unwrap_or_default(),
            new_pattern: String::new(),
            library_error: load.send(()).err(),
            load,
            catalog: None,
            catalog_job,
            cache: None,
            cache_job,
            confirm: None,
            recording_hover: false,
        }
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        workspace: &mut Workspace,
        player: &mut PlayerEngine,
        save: &mut Worker<LibraryPreferences, ()>,
        updates: &mut UpdateCheck,
        (missing, samples): (usize, usize),
    ) -> SettingsResult {
        if let Some(result) = self.load.poll() {
            match result {
                Ok(preferences) => self.preferences = Some(preferences),
                Err(error) => self.library_error = Some(error),
            }
        }
        if let Some(result) = self.catalog_job.poll() {
            match result {
                Ok(status) => self.catalog = Some(status),
                Err(error) => self.library_error = Some(error),
            }
        }
        let mut cache_changed = false;
        if let Some(result) = self.cache_job.poll() {
            match result {
                Ok(cache) => {
                    cache_changed = self.cache.is_some();
                    self.cache = Some(cache);
                }
                Err(error) => self.library_error = Some(error),
            }
        }
        let mut maintenance = None;
        let width = (ctx.content_rect().width() - 24.).min(760.);
        let body_height = (ctx.content_rect().height() - 148.).min(555.);
        let compact = width < 555.;
        let previous_theme = workspace.theme;
        let previous_preferences = self.preferences.clone();
        let colors = chrome::palette(ctx);
        let dialog = chrome::dialog(ctx, "settings").show(ctx, |ui| {
            ui.set_width(width);
            ui.set_max_width(width);
            let close = chrome::dialog_header(ui, "Settings");
            let (_, body) = ui.allocate_space(vec2(width, body_height));
            let nav = if compact {
                egui::Rect::from_min_size(body.min, vec2(width, 70.))
            } else {
                egui::Rect::from_min_size(body.min, vec2(152., body_height))
            };
            ui.painter().rect_filled(nav, 0., colors.side);
            let divider = egui::Stroke::new(1., colors.divider);
            if compact {
                ui.painter().hline(nav.x_range(), nav.bottom(), divider);
            } else {
                ui.painter().vline(nav.right(), nav.y_range(), divider);
            }
            for (index, category) in Category::ALL.into_iter().enumerate() {
                let columns = if compact { 3 } else { 1 };
                let width = (nav.width() - 16.) / columns as f32;
                let x = nav.left() + 8. + (index % columns) as f32 * width;
                let y = nav.top() + 6. + (index / columns) as f32 * 29.;
                let rect = egui::Rect::from_min_size(pos2(x, y), vec2(width - 2., 27.));
                if (ChromeButton {
                    selected: self.category == category,
                    ..ChromeButton::labeled(category.label(), Some(category.icon()))
                })
                .show(ui, rect, category.label())
                .clicked()
                {
                    if category == Category::Analysis
                        && self.catalog.is_none()
                        && !self.catalog_job.is_pending()
                        && let Err(error) = self.catalog_job.send(())
                    {
                        self.library_error = Some(error);
                    }
                    self.category = category;
                }
            }
            let start = if compact {
                pos2(body.left(), nav.bottom())
            } else {
                pos2(nav.right(), body.top())
            };
            let region = egui::Rect::from_min_max(start, body.max).shrink(16.);
            let mut pane = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(self.category.label())
                    .max_rect(region),
            );
            pane.set_clip_rect(region.intersect(ui.clip_rect()));
            let device_changed = egui::ScrollArea::vertical()
                .max_height(region.height())
                .show(&mut pane, |ui| {
                    ui.set_width(region.width());
                    chrome::heading_label(ui, self.category.label(), 19.);
                    ui.add_space(13.);
                    match self.category {
                        Category::Appearance => {
                            appearance(ui, workspace);
                        }
                        Category::Playback => {
                            return self.playback(ui, &mut workspace.transport, player);
                        }
                        Category::Library | Category::Analysis => {
                            if let Some(error) = &self.library_error {
                                ui.label(error);
                            }
                            if let Some(preferences) = &mut self.preferences {
                                if self.category == Category::Library {
                                    library(ui, preferences, &mut self.new_pattern);
                                    let missing_label =
                                        format!("{missing} missing or moved samples");
                                    setting(ui, "Missing samples", &missing_label, |ui| {
                                        if ChromeButton::action(
                                            "Remove from index",
                                            ButtonStyle::Secondary,
                                        )
                                        .add_enabled(ui, missing > 0)
                                        .clicked()
                                        {
                                            self.confirm = Some(Maintenance::PurgeMissing(None));
                                        }
                                    });
                                    setting(
                                        ui,
                                        "Use counts",
                                        "Counted each time you drag a sample into another program.",
                                        |ui| {
                                            if ChromeButton::action(
                                                "Reset all…",
                                                ButtonStyle::Secondary,
                                            )
                                            .add_enabled(ui, samples > 0)
                                            .clicked()
                                            {
                                                self.confirm = Some(Maintenance::ResetUseCounts);
                                            }
                                        },
                                    );
                                } else {
                                    analysis(ui, preferences);
                                    let enabled = preferences.splice_enabled;
                                    setting(
                                        ui,
                                        "Refresh metadata",
                                        "Match files against the local Splice catalog again.",
                                        |ui| {
                                            if ChromeButton::action(
                                                "Refresh",
                                                ButtonStyle::Secondary,
                                            )
                                            .add_enabled(ui, enabled && samples > 0)
                                            .clicked()
                                            {
                                                maintenance = Some(Maintenance::RefreshMetadata);
                                            }
                                        },
                                    );
                                    setting(
                                        ui,
                                        "Reanalyze library",
                                        "Rebuild automatically detected information and waveforms.",
                                        |ui| {
                                            if ChromeButton::action(
                                                "Reanalyze…",
                                                ButtonStyle::Secondary,
                                            )
                                            .add_enabled(ui, samples > 0)
                                            .clicked()
                                            {
                                                self.confirm = Some(Maintenance::ReanalyzeLibrary);
                                            }
                                        },
                                    );
                                }
                            } else if self.library_error.is_none() {
                                ui.label("Loading preferences…");
                            }
                            if self.category == Category::Analysis {
                                self.catalog_status(ui);
                                self.cache_settings(ui);
                            }
                        }
                        Category::Shortcuts => {
                            shortcuts(ui, &mut workspace.hover_preview, &mut self.recording_hover)
                        }
                        Category::About => about(ui, updates),
                    }
                    false
                })
                .inner;
            (close, device_changed)
        });
        if workspace.theme != previous_theme {
            chrome::apply_theme(ctx, workspace.theme);
        }
        if self.preferences != previous_preferences
            && let Some(preferences) = &self.preferences
            && let Err(error) = save.send(preferences.clone())
        {
            self.library_error = Some(error);
        }
        if let Some(action) = self.confirm {
            let (close, apply) = confirm_maintenance(ctx, action);
            if apply {
                maintenance = Some(action);
            }
            if close || apply {
                self.confirm = None;
            }
        }
        SettingsResult {
            close: self.confirm.is_none()
                && !(self.cache.is_some() && self.cache_job.is_pending())
                && (dialog.inner.0 || dialog.should_close()),
            device_changed: dialog.inner.1,
            maintenance,
            cache_changed,
        }
    }

    fn cache_settings(&mut self, ui: &mut Ui) {
        let Some(cache) = &self.cache else {
            return;
        };
        let directory = &cache.directory;
        #[cfg(feature = "screenshot")]
        let directory = if crate::screenshot::is(ui.ctx(), "settings-analysis") {
            std::path::Path::new("~/Library/Caches/dev.jfk.Sift/clips")
        } else {
            directory.as_path()
        };
        let detail = format!(
            "{} ({})",
            directory.display(),
            chrome::byte_size(cache.bytes)
        );
        let mut requested = None;
        setting(ui, "Clip cache", &detail, |ui| {
            ui.add_enabled_ui(!self.cache_job.is_pending(), |ui| {
                if ChromeButton::action("Change folder…", ButtonStyle::Secondary)
                    .add(ui)
                    .clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .set_directory(&cache.directory)
                        .pick_folder()
                {
                    requested = Some(CacheAction::Change(path));
                }
                if ChromeButton::action("Clear default cache", ButtonStyle::Secondary)
                    .add(ui)
                    .clicked()
                {
                    requested = Some(CacheAction::Clear);
                }
            });
        });
        if let Some(action) = requested {
            self.library_error = self.cache_job.send(action).err();
        }
    }

    fn catalog_status(&self, ui: &mut Ui) {
        let status = self.catalog.as_ref();
        let message = if self.catalog_job.is_pending() {
            "Checking the Splice catalog…".into()
        } else if let Some(status) = status {
            if status.ok {
                format!(
                    "{} samples in the local Splice catalog",
                    status.row_count.unwrap_or_default()
                )
            } else {
                status
                    .error
                    .clone()
                    .unwrap_or_else(|| "No local Splice catalog found.".into())
            }
        } else {
            return;
        };
        let label = ui.label(chrome::value_label(
            ui.painter(),
            &message,
            13.,
            chrome::palette(ui.ctx()).muted,
        ));
        if let Some(path) = status.and_then(|status| status.path.as_deref()) {
            label.on_hover_text(path);
        }
        ui.add_space(8.);
    }

    fn playback(
        &mut self,
        ui: &mut Ui,
        transport: &mut Transport,
        player: &mut PlayerEngine,
    ) -> bool {
        setting(
            ui,
            "Play on select",
            "Press Up or Down to select and play a sample.",
            |ui| {
                toggle(ui, "Play on select", &mut transport.auto);
            },
        );
        setting(
            ui,
            "Loop preview",
            "Repeat the sample or selection until you pause.",
            |ui| {
                if toggle(ui, "Loop preview", &mut transport.looping) {
                    player.set_loop_preview(transport.looping);
                }
            },
        );
        setting(
            ui,
            "Waveform view",
            "Show two channels or combine them into one lane.",
            |ui| {
                transport.summed_mono = chrome::segmented(
                    ui,
                    transport.summed_mono,
                    &[(false, "Stereo L/R"), (true, "Summed mono")],
                );
            },
        );
        setting(ui, "Waveforms", "", |ui| {
            transport.waveform_style = chrome::segmented(
                ui,
                transport.waveform_style,
                &[
                    (WaveformStyle::Smooth, "Smooth"),
                    (WaveformStyle::Raw, "Raw"),
                ],
            );
        });
        setting(
            ui,
            "Waveform color",
            "Spectral colors show how bass, mids, and treble are distributed.",
            |ui| {
                transport.colored_waveforms = chrome::segmented(
                    ui,
                    transport.colored_waveforms,
                    &[(true, "Spectral"), (false, "Solid")],
                );
            },
        );
        let mut device_changed = false;
        setting(ui, "Output device", "Used for sample preview.", |ui| {
            let selected = self
                .outputs
                .iter()
                .find(|output| output.id == transport.output_device);
            let (_, rect) = ui.allocate_space(vec2(ui.available_width().min(248.), 30.));
            let output_button = ChromeButton {
                style: ButtonStyle::Field,
                trailing: Some(Icon::Down),
                ..ChromeButton::labeled(selected.map_or("Default", |item| &item.name), None)
            }
            .show(ui, rect, "preview output");
            let popup = egui::Popup::menu(&output_button);
            #[cfg(feature = "screenshot")]
            let popup = crate::screenshot::open_popup(popup, ui.ctx(), "audio-output");
            popup
                .align(egui::RectAlign::BOTTOM_END)
                .show_animated(|ui| {
                    ui.set_width(rect.width());
                    for output in &self.outputs {
                        let (_, row) = ui.allocate_space(vec2(ui.available_width(), 26.));
                        if (ChromeButton {
                            selected: output.id == transport.output_device,
                            ..ChromeButton::labeled(&output.name, None)
                        })
                        .show(ui, row, &output.id)
                        .clicked()
                        {
                            match player.set_device(&output.id) {
                                Ok(()) => {
                                    transport.output_device.clone_from(&output.id);
                                    self.output_error = None;
                                    device_changed = true;
                                }
                                Err(error) => self.output_error = Some(error.to_string()),
                            }
                        }
                    }
                });
        });
        if let Some(error) = &self.output_error {
            ui.label(error);
        }
        device_changed
    }
}

fn confirm_maintenance(ctx: &egui::Context, action: Maintenance) -> (bool, bool) {
    let (title, body, confirm) = match action {
        Maintenance::ReanalyzeLibrary => (
            "Reanalyze library?",
            "Sift recalculates BPM, key, and sample type for every sample, including values you set. Sift also rebuilds waveforms. Your tags and favorites stay.",
            "Reanalyze",
        ),
        Maintenance::ResetUseCounts => (
            "Reset all use counts?",
            "Sift sets the use count of every sample back to zero. You cannot undo this.",
            "Reset all",
        ),
        Maintenance::PurgeMissing(_) | Maintenance::RefreshMetadata => (
            "Remove missing samples?",
            "Sift removes missing samples from your library along with their tags and favorite status.",
            "Remove entries",
        ),
    };
    chrome::confirm(ctx, title, body, confirm)
}

pub fn save_worker(ctx: &egui::Context) -> Worker<LibraryPreferences, ()> {
    Worker::new(ctx, "Could not save library preferences.", |preferences| {
        save_library_preferences(&preferences).map_err(|error| error.to_string())
    })
}

fn appearance(ui: &mut Ui, workspace: &mut Workspace) {
    setting(ui, "Sample row height", "", |ui| {
        workspace.row_density = chrome::segmented(ui, workspace.row_density, &RowDensity::OPTIONS);
    });
    setting(
        ui,
        "Compact view subtitles",
        "Show folder, BPM, and key below sample names.",
        |ui| {
            toggle(
                ui,
                "Compact view subtitles",
                &mut workspace.compact_subtitles,
            );
        },
    );
    let theme = &mut workspace.theme;
    ui.add_space(6.);
    chrome::heading_label(ui, "Theme", 14.);
    ui.add_space(8.);
    ui.spacing_mut().item_spacing = vec2(10., 10.);
    ui.horizontal_wrapped(|ui| {
        let width = if ui.available_width() < 370. {
            123.
        } else {
            163.
        };
        for choice in Theme::ALL {
            let (_, card) = ui.allocate_space(vec2(width, 88.));
            let palette = choice.palette();
            let response = ui
                .interact(
                    card,
                    ui.scope_id().with(choice.label()),
                    egui::Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::Role::RadioButton,
                    true,
                    *theme == choice,
                    choice.label(),
                )
            });
            let colors = chrome::palette(ui.ctx());
            ui.painter().rect_filled(card, 8., palette.raised);
            let outline = if *theme == choice {
                colors.accent
            } else if response.hovered() {
                colors.muted
            } else {
                colors.divider
            };
            ui.painter().rect_stroke(
                card,
                8.,
                egui::Stroke::new(1., outline),
                egui::StrokeKind::Inside,
            );
            let strip =
                egui::Rect::from_min_size(card.min + vec2(10., 10.), vec2(width - 20., 39.));
            ui.painter().rect_filled(strip, 5., palette.well);
            for index in 0..52 {
                let x = strip.left() + (index as f32 + 0.5) * strip.width() / 52.;
                let phase = (index as f32 * 0.15).sin().abs();
                let amp = ((index % 9) as f32 / 9. - 1.).abs() * phase * 14.;
                let ink = [
                    palette.wave_bass,
                    palette.wave_low_mid,
                    palette.wave_high_mid,
                    palette.wave_treble,
                ][index / 13];
                ui.painter().vline(
                    x,
                    (strip.center().y - amp)..=(strip.center().y + amp),
                    egui::Stroke::new(1., ink),
                );
            }
            chrome::text(
                ui.painter(),
                card.left_bottom() + vec2(10., -19.),
                egui::Align2::LEFT_CENTER,
                choice.label(),
                12.,
                palette.text,
            );
            if response.clicked() {
                *theme = choice;
            }
        }
    });
}

fn library(ui: &mut Ui, preferences: &mut LibraryPreferences, new_pattern: &mut String) {
    setting(
        ui,
        "New files in library folders",
        "Sift watches your library folders while it is open.",
        |ui| {
            let mode = chrome::segmented(
                ui,
                preferences.new_file_mode.as_str(),
                &[("auto", "Auto-index"), ("ask", "Ask first")],
            );
            if mode != preferences.new_file_mode {
                preferences.new_file_mode = mode.to_owned();
            }
        },
    );
    setting(ui, "Notify me when Sift adds files", "", |ui| {
        toggle(
            ui,
            "Notify me when Sift adds files",
            &mut preferences.notify_auto_index,
        );
    });
    ui.add_space(12.);
    chrome::heading_label(ui, "Ignore list", 14.);
    ui.add_space(5.);
    ui.label(
        RichText::new("Paths and patterns Sift skips when indexing.")
            .color(chrome::palette(ui.ctx()).muted),
    );
    ui.add_space(6.);
    let mut remove = None;
    for (index, pattern) in preferences.ignore_list.iter().enumerate() {
        setting(ui, pattern, "", |ui| {
            if ui.small_button("Remove").clicked() {
                remove = Some(index);
            }
        });
    }
    if let Some(index) = remove {
        preferences.ignore_list.remove(index);
    }
    ui.horizontal(|ui| {
        let input = chrome::text_field(
            ui,
            new_pattern,
            "Add pattern",
            vec2(176., 28.),
            egui::Align2::LEFT_CENTER,
        );
        if (ChromeButton::action("Add", ButtonStyle::Secondary)
            .add(ui)
            .clicked()
            || (input.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter))))
            && !new_pattern.trim().is_empty()
        {
            let pattern = new_pattern.trim();
            if !preferences.ignore_list.iter().any(|entry| entry == pattern) {
                preferences.ignore_list.push(pattern.to_owned());
            }
            new_pattern.clear();
        }
    });
}

fn analysis(ui: &mut Ui, preferences: &mut LibraryPreferences) {
    chrome::heading_label(ui, "BPM range preset", 14.);
    ui.label(
        RichText::new("A narrower range can reduce half- and double-time guesses.")
            .color(chrome::palette(ui.ctx()).muted),
    );
    ui.add_space(8.);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(5., 5.);
        for (min, max) in [
            (60., 150.),
            (68., 135.),
            (70., 180.),
            (90., 180.),
            (98., 195.),
        ] {
            let label = format!("{min:.0} to {max:.0}");
            if ui
                .selectable_label(
                    preferences.bpm_range_min == min && preferences.bpm_range_max == max,
                    chrome::value_label(ui.painter(), &label, 13., egui::Color32::PLACEHOLDER),
                )
                .clicked()
            {
                preferences.bpm_range_min = min;
                preferences.bpm_range_max = max;
            }
        }
    });
    ui.add_space(10.);
    setting(
        ui,
        "Use Splice metadata",
        "Prefer BPM, key, and sample type from the local Splice catalog.",
        |ui| {
            toggle(ui, "Use Splice metadata", &mut preferences.splice_enabled);
        },
    );
}

fn shortcuts(ui: &mut Ui, hover_key: &mut Option<HoverKey>, recording: &mut bool) {
    if *recording
        && let Some((key, modifiers)) = ui.input(|input| {
            input.events.iter().find_map(|event| match event {
                egui::Event::Key {
                    key,
                    modifiers,
                    pressed: true,
                    repeat: false,
                    ..
                } => Some((*key, *modifiers)),
                _ => None,
            })
        })
    {
        ui.input_mut(|input| {
            input.consume_key(modifiers, key);
        });
        if key != egui::Key::Escape {
            *hover_key = Some(HoverKey::from_press(key, modifiers));
        }
        *recording = false;
    }
    setting(
        ui,
        "Hold to preview",
        "Hold the shortcut and move the pointer over samples to play them.",
        |ui| {
            if *recording {
                ui.label("Press a shortcut");
            } else {
                if hover_key.is_some()
                    && ChromeButton::action("Clear", ButtonStyle::Secondary)
                        .add(ui)
                        .clicked()
                {
                    *hover_key = None;
                }
                if ChromeButton::action("Record", ButtonStyle::Secondary)
                    .add(ui)
                    .clicked()
                {
                    *recording = true;
                }
                let label = hover_key.as_ref().and_then(HoverKey::shortcut).map_or_else(
                    || "Unbound".into(),
                    |shortcut| ui.ctx().format_shortcut(&shortcut),
                );
                ui.label(label);
            }
        },
    );
    for (label, key) in [
        ("Move selection", "↑ or ↓"),
        ("Play from start", "Enter"),
        ("Pause or resume", "Space"),
        ("Snap selection to zero crossings", "Z"),
        ("Temporarily use free time", "Shift + drag"),
        (
            "Focus search",
            if cfg!(target_os = "macos") {
                "⌘ F"
            } else {
                "Ctrl + F"
            },
        ),
        (
            "Open Settings",
            if cfg!(target_os = "macos") {
                "⌘ ,"
            } else {
                "Ctrl + ,"
            },
        ),
        ("Favorite", "F"),
        ("Add or remove tags", "T"),
    ] {
        setting(ui, label, "", |ui| {
            egui::Frame::NONE
                .fill(chrome::palette(ui.ctx()).field)
                .corner_radius(4.)
                .inner_margin(4)
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(key)
                            .size(12.)
                            .color(chrome::palette(ui.ctx()).secondary),
                    );
                });
        });
    }
}

fn about(ui: &mut Ui, updates: &mut UpdateCheck) {
    let colors = chrome::palette(ui.ctx());
    setting(ui, "Version", "", |ui| {
        ui.label(RichText::new(APPLICATION_VERSION).color(colors.secondary));
    });
    setting(ui, "Software updates", &updates.status_text(), |ui| {
        updates.show_action(ui);
    });
    updates.show_update_details(ui);
}

fn setting(ui: &mut Ui, label: &str, description: &str, content: impl FnOnce(&mut Ui)) {
    let colors = chrome::palette(ui.ctx());
    ui.add_space(9.);
    ui.horizontal_top(|ui| {
        let width = ui.available_width();
        let label_width = width * if width < 450. { 0.44 } else { 0.52 };
        let text = ui
            .allocate_ui_with_layout(
                vec2(label_width, 26.),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(label_width);
                    ui.add(egui::Label::new(RichText::new(label).color(colors.text)).wrap());
                    if !description.is_empty() {
                        ui.add_space(2.);
                        ui.add(
                            egui::Label::new(chrome::value_label(
                                ui.painter(),
                                description,
                                11.,
                                colors.muted,
                            ))
                            .wrap(),
                        );
                    }
                },
            )
            .response
            .rect;
        ui.add_space(8.);
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), text.height()),
            egui::Layout::right_to_left(egui::Align::Center),
            content,
        );
    });
    ui.add_space(9.);
}

fn toggle(ui: &mut Ui, label: &str, value: &mut bool) -> bool {
    let (_, rect) = ui.allocate_space(vec2(34., 22.));
    let changed = chrome::switch(ui, rect, label, *value, false);
    if changed {
        *value = !*value;
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_controls_follow_their_labels_in_a_tall_scroll_area() {
        let ctx = egui::Context::default();
        let mut frame = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.set_width(480.);
            ui.set_height(550.);
            let top = ui.cursor().top();
            for label in ["Play on select", "Loop preview"] {
                setting(
                    ui,
                    label,
                    "Start playback when the selection changes.",
                    |ui| {
                        let control =
                            ChromeButton::action("Preview", ButtonStyle::Secondary).add(ui);
                        assert!(control.rect.center().y < top + 110.);
                        assert!(control.rect.right() > 450.);
                    },
                );
            }
            assert!(ui.cursor().top() < top + 125.);
        });
        frame.textures_delta.clear();
    }
}
