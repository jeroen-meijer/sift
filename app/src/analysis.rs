use std::collections::BTreeSet;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use eframe::egui;
use sift_engine::browser::{
    AnalysisEvent, AnalysisObserver, AnalysisProgress, AnalyzeMode, CustomOpts, FolderEdit,
    SampleDto, read_analyzed_samples,
};

use crate::{chrome, worker::Worker};

pub struct Analysis {
    events: Receiver<Result<AnalysisEvent, String>>,
    patch: Worker<Vec<i32>, Vec<SampleDto>>,
    changed: BTreeSet<i32>,
    patch_at: Option<Instant>,
    dispatch: Sender<LibraryWork>,
    progress: Option<AnalysisProgress>,
    scanning: Option<u64>,
    finished: Option<Instant>,
    reload: bool,
    new_files: BTreeSet<String>,
    indexed: usize,
}

enum LibraryWork {
    Start,
    Analyze(Vec<i64>, AnalyzeMode),
    AddFiles(Vec<String>),
    SkipFiles(Vec<String>),
    Maintenance(Maintenance),
    Folder(FolderEdit),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Maintenance {
    RefreshMetadata,
    ReanalyzeLibrary,
    PurgeMissing(Option<i64>),
    ResetUseCounts,
}

impl Analysis {
    #[cfg(feature = "screenshot")]
    pub(crate) fn screenshot_new_files(&mut self) {
        self.new_files.extend(
            ["Night Bus Bass.wav", "Room Tone.wav", "Soft Rain Pad.wav"].map(str::to_owned),
        );
    }

    pub fn new(ctx: &egui::Context) -> Self {
        let (sender, events) = mpsc::channel();
        let progress = sender.clone();
        let ui = ctx.clone();
        let observer = AnalysisObserver::new(move |event| {
            let _ = progress.send(Ok(event));
            ui.request_repaint();
        });
        let (dispatch, jobs) = mpsc::channel();
        let ui = ctx.clone();
        std::thread::spawn(move || {
            let mut watch = None;
            while let Ok(request) = jobs.recv() {
                let result = match request {
                    LibraryWork::Analyze(ids, mode) => observer.reanalyze(ids, mode),
                    LibraryWork::Start => {
                        watch = None;
                        observer.watch_library().and_then(|current| {
                            watch = current;
                            observer.queue_pending()
                        })
                    }
                    LibraryWork::AddFiles(paths) => observer.index_files(&paths),
                    LibraryWork::Maintenance(action) => match action {
                        Maintenance::RefreshMetadata => observer.refresh_metadata(),
                        Maintenance::ReanalyzeLibrary => observer.reanalyze_library(),
                        Maintenance::PurgeMissing(sample) => observer.purge_missing(sample),
                        Maintenance::ResetUseCounts => observer.reset_use_counts(),
                    },
                    LibraryWork::Folder(edit) => observer.edit_folder(edit),
                    LibraryWork::SkipFiles(paths) => {
                        if let Some(watch) = &watch {
                            watch.skip(paths);
                        }
                        Ok(())
                    }
                };
                if let Err(error) = result {
                    let _ = sender.send(Err(error.to_string()));
                    ui.request_repaint();
                }
            }
        });
        let patch = Worker::new(
            ctx,
            "Could not refresh analyzed samples.",
            |ids: Vec<i32>| read_analyzed_samples(&ids).map_err(|error| error.to_string()),
        );
        Self {
            events,
            patch,
            changed: BTreeSet::new(),
            patch_at: None,
            dispatch,
            progress: None,
            scanning: None,
            finished: None,
            reload: false,
            new_files: BTreeSet::new(),
            indexed: 0,
        }
    }

    pub fn watch_roots(&self) -> Result<(), String> {
        self.send(LibraryWork::Start)
    }

    pub fn maintain(&self, action: Maintenance) -> Result<(), String> {
        self.send(LibraryWork::Maintenance(action))
    }

    pub fn edit_folder(&self, edit: FolderEdit) -> Result<(), String> {
        self.send(LibraryWork::Folder(edit))
    }

    pub fn reanalyze(&self, ids: Vec<i64>, options: Option<CustomOpts>) -> Result<(), String> {
        if ids.is_empty() {
            return Ok(());
        }
        self.send(LibraryWork::Analyze(
            ids,
            options.map_or(AnalyzeMode::Normal, AnalyzeMode::Custom),
        ))
    }

    fn send(&self, job: LibraryWork) -> Result<(), String> {
        self.dispatch
            .send(job)
            .map_err(|_| "Could not start the library update.".into())
    }

    pub fn take_reload(&mut self) -> bool {
        std::mem::take(&mut self.reload)
    }

    pub fn take_indexed(&mut self) -> usize {
        std::mem::take(&mut self.indexed)
    }

    pub fn show_new_files(
        &mut self,
        ui: &mut egui::Ui,
        viewport: egui::Rect,
    ) -> Result<(), String> {
        if self.new_files.is_empty() {
            return Ok(());
        }
        let count = self.new_files.len();
        let label = if count == 1 {
            "1 new sample".into()
        } else {
            format!("{count} new samples")
        };
        let width = viewport.width().min(320.) - 24.;
        let overlay = egui::Area::new(egui::Id::unique("new library files"))
            .order(egui::Order::Foreground)
            .fixed_pos(viewport.right_bottom() - egui::vec2(width + 16., 100.))
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style())
                    .show(ui, |ui| {
                        ui.set_width(width - 20.);
                        chrome::heading_label(ui, &label, 14.);
                        ui.add_space(8.);
                        ui.horizontal(|ui| {
                            let (_, index) = ui.allocate_space(egui::vec2(88., 29.));
                            if (chrome::ChromeButton {
                                style: chrome::ButtonStyle::Primary,
                                ..chrome::ChromeButton::labeled("Add to Sift", None)
                            })
                            .show(ui, index, "index new files")
                            .clicked()
                            {
                                return Some(true);
                            }
                            ui.add_space(5.);
                            let (_, skip) = ui.allocate_space(egui::vec2(45., 29.));
                            chrome::ChromeButton::labeled("Skip", None)
                                .show(ui, skip, "skip new files")
                                .clicked()
                                .then_some(false)
                        })
                        .inner
                    })
                    .inner
            })
            .inner;
        if let Some(index) = overlay {
            let paths = self.new_files.iter().cloned().collect();
            self.send(if index {
                LibraryWork::AddFiles(paths)
            } else {
                LibraryWork::SkipFiles(paths)
            })?;
            self.new_files.clear();
        }
        Ok(())
    }

    pub fn status(&self) -> Option<(&'static str, String, f32)> {
        if let Some(scanned) = self.scanning {
            return Some(("Scanning folders…", format!("{scanned} files scanned"), 0.));
        }
        let progress = self.progress.as_ref()?;
        let name = if progress.remaining > 0 {
            "Analyzing samples…"
        } else if progress.completed {
            "Analysis complete"
        } else {
            "Analysis finished"
        };
        let subtitle = format!("{} / {}", progress.done, progress.total);
        let fraction = (progress.done as f32 / progress.total.max(1) as f32).clamp(0., 1.);
        Some((name, subtitle, fraction))
    }

    pub fn poll(&mut self, ctx: &egui::Context) -> Result<Option<Vec<SampleDto>>, String> {
        let now = Instant::now();
        for event in self.events.try_iter() {
            match event? {
                AnalysisEvent::Started(total) => {
                    if total == 0 {
                        self.progress = None;
                    }
                    self.finished = None;
                }
                AnalysisEvent::Progress(progress) => {
                    self.finished =
                        (progress.remaining == 0).then_some(now + Duration::from_secs(2));
                    self.progress = Some(progress);
                }
                AnalysisEvent::Rows(ids) => {
                    self.changed
                        .extend(ids.into_iter().filter_map(|id| i32::try_from(id).ok()));
                    self.patch_at
                        .get_or_insert(now + Duration::from_millis(450));
                }
                AnalysisEvent::LibraryChanged => self.reload = true,
                AnalysisEvent::NewFiles(paths) => self.new_files.extend(paths),
                AnalysisEvent::IndexedFiles(count) => self.indexed += count,
                AnalysisEvent::Scanning(scanned) => self.scanning = scanned,
            }
        }
        if let Some(deadline) = self.finished {
            if now >= deadline {
                self.progress = None;
                self.finished = None;
            } else {
                ctx.request_repaint_after(deadline - now);
            }
        }
        let completed = self.patch.poll().transpose()?;
        if let Some(at) = self.patch_at {
            if at <= now && !self.patch.is_pending() {
                self.patch_at = None;
                self.patch
                    .send(std::mem::take(&mut self.changed).into_iter().collect())?;
            } else if at > now {
                ctx.request_repaint_after(at - now);
            }
        }
        Ok(completed)
    }
}

pub struct CustomAnalysis {
    ids: Vec<i64>,
    options: CustomOpts,
    range: (f64, f64),
}

impl CustomAnalysis {
    pub fn open(ids: Vec<i64>) -> Self {
        Self {
            ids,
            options: CustomOpts {
                bpm_range: None,
                rerun_bpm: true,
                rerun_key: true,
                rerun_type: true,
                overwrite_tags: false,
            },
            range: (70., 180.),
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> (bool, bool) {
        let colors = chrome::palette(ctx);
        use egui::{RichText, vec2};
        let dialog = chrome::dialog(ctx, "custom analysis").show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 32.).min(492.));
            let close = chrome::dialog_header(ui, "Custom analysis");
            let (cancel, run) = egui::Frame::NONE
                .inner_margin(16)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 10.;
                    let description = if self.ids.len() == 1 {
                        "Choose which values to recalculate for this sample.".into()
                    } else {
                        format!(
                            "Choose which values to recalculate for {} samples.",
                            self.ids.len()
                        )
                    };
                    ui.label(chrome::value_label(
                        ui.painter(),
                        &description,
                        13.,
                        colors.text,
                    ));
                    ui.checkbox(&mut self.options.rerun_bpm, "Recalculate BPM");
                    ui.checkbox(&mut self.options.rerun_key, "Detect key again");
                    ui.checkbox(&mut self.options.rerun_type, "Detect sample type again");
                    ui.checkbox(&mut self.options.overwrite_tags, "Replace automatic tags");
                    ui.separator();
                    ui.label(RichText::new("BPM range").color(colors.secondary));
                    ui.add_enabled_ui(self.options.rerun_bpm, |ui| {
                        ui.style_mut().drag_value_text_style = egui::TextStyle::Monospace;
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                vec2(70., 28.),
                                egui::DragValue::new(&mut self.range.0).range(20. ..=999.),
                            );
                            ui.label("to");
                            ui.add_sized(
                                vec2(70., 28.),
                                egui::DragValue::new(&mut self.range.1).range(20. ..=999.),
                            );
                        });
                        ui.label(RichText::new("For this analysis only").color(colors.muted));
                    });
                    let ready = (self.options.rerun_bpm
                        || self.options.rerun_key
                        || self.options.rerun_type
                        || self.options.overwrite_tags)
                        && (!self.options.rerun_bpm || self.range.0 <= self.range.1);
                    ui.separator();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (_, run) = ui.allocate_space(vec2(111., 30.));
                        let analyze = ui
                            .add_enabled_ui(ready, |ui| {
                                (chrome::ChromeButton {
                                    style: chrome::ButtonStyle::Primary,
                                    ..chrome::ChromeButton::labeled("Analyze sample", None)
                                })
                                .show(ui, run, "analyze")
                            })
                            .inner
                            .clicked();
                        let (_, cancel) = ui.allocate_space(vec2(65., 30.));
                        let cancel = chrome::ChromeButton::labeled("Cancel", None)
                            .show(ui, cancel, "cancel")
                            .clicked();
                        (cancel, analyze)
                    })
                    .inner
                })
                .inner;
            (close || cancel, run)
        });
        (dialog.inner.0 || dialog.should_close(), dialog.inner.1)
    }

    pub fn run(mut self, analysis: &Analysis) -> Result<(), String> {
        self.options.bpm_range = Some(self.range);
        analysis.reanalyze(self.ids, Some(self.options))
    }
}
