use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{self, Align, Align2, Id, Rect, Stroke, Ui, pos2, vec2};
use sift_engine::browser::{
    ClipFolderPrompt, ClipLocation, clear_clip_cache, clip_cache_size, clip_location,
    keep_default_clip_cache, mark_clip_folder_pending, render_drag_clip, set_clip_cache,
};

use crate::chrome::{self, ButtonStyle, ChromeButton, Icon};
use crate::worker::Worker;

const STORAGE_ERROR: &str = "Could not access the clip folder.";
const TIP: &str = "Drag to your DAW or a folder";
const CACHE_WARNING: &str = "Audio can go missing from projects that link to clips in Sift’s cache if the cache is cleared.";

#[derive(Clone)]
enum StorageAction {
    Read,
    Inspect,
    Ask,
    Choose(PathBuf),
    Keep,
    Clear,
}

struct StorageUpdate {
    location: ClipLocation,
    bytes: Option<u64>,
}

#[derive(Clone, PartialEq)]
struct ClipRequest {
    source: PathBuf,
    range: (f64, f64),
    directory: PathBuf,
}

pub struct Clips {
    storage: Worker<StorageAction, StorageUpdate>,
    operation: Option<StorageAction>,
    location: Option<ClipLocation>,
    bytes: Option<u64>,
    error: Option<String>,
    render: Worker<ClipRequest, PathBuf>,
    requested: Option<ClipRequest>,
    rendered: Option<PathBuf>,
    pub tip: bool,
    resume: Option<(Instant, bool)>,
    choice_buttons: Option<[Id; 2]>,
}

impl Clips {
    pub fn new(ctx: &egui::Context) -> Self {
        let mut clips = Self {
            storage: Worker::new(ctx, STORAGE_ERROR, |action| {
                let result = match &action {
                    StorageAction::Read | StorageAction::Inspect => clip_location(),
                    StorageAction::Ask => mark_clip_folder_pending(),
                    StorageAction::Choose(path) => set_clip_cache(path),
                    StorageAction::Keep => keep_default_clip_cache(),
                    StorageAction::Clear => clear_clip_cache(),
                };
                let location = result.map_err(|error| error.to_string())?;
                let bytes = matches!(
                    action,
                    StorageAction::Inspect | StorageAction::Choose(_) | StorageAction::Clear
                )
                .then(|| clip_cache_size(&location.directory));
                Ok(StorageUpdate { location, bytes })
            }),
            operation: None,
            location: None,
            bytes: None,
            error: None,
            render: Worker::new(ctx, "Could not prepare the clip.", |clip: ClipRequest| {
                render_drag_clip(&clip.source, clip.range.0, clip.range.1, &clip.directory)
                    .map_err(|error| error.to_string())
            }),
            requested: None,
            rendered: None,
            tip: false,
            resume: None,
            choice_buttons: None,
        };
        clips.request(StorageAction::Read);
        clips
    }

    fn request(&mut self, action: StorageAction) -> bool {
        if self.storage.is_pending() {
            return false;
        }
        self.error = self.storage.send(action.clone()).err();
        if self.error.is_none() {
            self.operation = Some(action);
        }
        true
    }

    pub fn inspect(&mut self) -> bool {
        self.request(StorageAction::Inspect)
    }

    pub fn choose_folder(&mut self) {
        let mut picker = rfd::FileDialog::new();
        if let Some(location) = &self.location {
            picker = picker.set_directory(&location.directory);
        }
        if let Some(path) = picker.pick_folder() {
            self.request(StorageAction::Choose(path));
        }
    }

    pub fn clear_cache(&mut self) {
        if self.can_clear_cache() && self.request(StorageAction::Clear) {
            self.invalidate_render();
        }
    }

    pub fn can_clear_cache(&self) -> bool {
        !self.is_busy() && !self.render.is_pending()
    }

    pub fn is_busy(&self) -> bool {
        self.storage.is_pending()
    }

    pub fn directory(&self) -> Option<&Path> {
        self.location
            .as_ref()
            .map(|location| location.directory.as_path())
    }

    pub fn cache_bytes(&self) -> Option<u64> {
        self.bytes
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn poll(&mut self) -> Option<String> {
        if let Some(result) = self.storage.poll() {
            let operation = self.operation.take();
            match result {
                Ok(update) => {
                    let had_pending_choice = self.prompt() == ClipFolderPrompt::Pending;
                    if self.directory() != Some(&update.location.directory) {
                        self.invalidate_render();
                    }
                    self.location = Some(update.location);
                    if let Some(bytes) = update.bytes {
                        self.bytes = Some(bytes);
                    }
                    if had_pending_choice && self.prompt() == ClipFolderPrompt::Answered {
                        self.resume = Some((
                            Instant::now(),
                            matches!(operation, Some(StorageAction::Choose(_))),
                        ));
                    }
                }
                Err(error) => {
                    eprintln!("Could not update Sift’s clip folder: {error}");
                    self.error = Some(
                        match operation {
                            Some(StorageAction::Choose(_)) => {
                                "Couldn’t use that folder. Choose another or try again."
                            }
                            Some(StorageAction::Keep) => "Couldn’t save your choice. Try again.",
                            Some(StorageAction::Ask) => "Couldn’t save the pending choice. Choose a folder or keep using the cache.",
                            Some(StorageAction::Clear) => "Couldn’t clear the default cache.",
                            _ => STORAGE_ERROR,
                        }
                        .into(),
                    );
                }
            }
        }
        match self.render.poll() {
            Some(Ok(path)) => self.rendered = Some(path),
            Some(Err(error)) => return Some(error),
            None => {}
        }
        None
    }

    fn prompt(&self) -> ClipFolderPrompt {
        self.location
            .as_ref()
            .map_or_else(ClipFolderPrompt::default, |location| location.prompt)
    }

    fn invalidate_render(&mut self) {
        self.render.cancel();
        self.requested = None;
        self.rendered = None;
    }

    pub fn prepare(
        &mut self,
        selection: Option<(&Path, (f64, f64))>,
        dragging: bool,
    ) -> Result<(), String> {
        if self.prompt() != ClipFolderPrompt::Answered
            || matches!(self.operation, Some(StorageAction::Clear))
        {
            return Ok(());
        }
        let next = selection
            .zip(self.directory())
            .map(|((source, range), directory)| ClipRequest {
                source: source.to_owned(),
                range,
                directory: directory.to_owned(),
            });
        if next == self.requested {
            return Ok(());
        }
        self.invalidate_render();
        if !dragging && let Some(request) = next {
            self.render.send(request.clone())?;
            self.requested = Some(request);
        }
        Ok(())
    }

    pub fn start_drag(
        &mut self,
        source: &Path,
        range: (f64, f64),
    ) -> Result<Option<PathBuf>, String> {
        self.tip = false;
        self.resume = None;
        if self.location.is_none() {
            self.request(StorageAction::Read);
            return Err("Checking clip folder… Drag the selection again.".into());
        }
        match self.prompt() {
            ClipFolderPrompt::Unseen => {
                if self.is_busy() {
                    return Err("Checking clip folder… Drag the selection again.".into());
                }
                if let Some(location) = &mut self.location {
                    location.prompt = ClipFolderPrompt::Pending;
                }
                self.request(StorageAction::Ask);
                Ok(None)
            }
            ClipFolderPrompt::Pending => Ok(None),
            ClipFolderPrompt::Answered => {
                if let Some(request) = &self.requested
                    && request.source == source
                    && request.range == range
                    && self.directory() == Some(request.directory.as_path())
                    && let Some(path) = &self.rendered
                    && path.is_file()
                {
                    return Ok(Some(path.clone()));
                }
                if !self.render.is_pending() {
                    self.invalidate_render();
                }
                Err("Preparing clip… Drag the selection again.".into())
            }
        }
    }

    pub fn choice_focused(&self, ctx: &egui::Context) -> bool {
        self.choice_buttons.is_some_and(|buttons| {
            ctx.memory(|memory| buttons.into_iter().any(|id| memory.has_focus(id)))
        })
    }

    pub fn show(&mut self, ctx: &egui::Context, detail: Rect, has_selection: bool) {
        self.choice_buttons = None;
        if !has_selection {
            return;
        }
        if self.prompt() == ClipFolderPrompt::Pending {
            self.show_folder_card(ctx, detail);
        } else if let Some((shown, changed_folder)) = self.resume {
            let Some(left) = Duration::from_secs(5).checked_sub(shown.elapsed()) else {
                self.resume = None;
                return;
            };
            ctx.request_repaint_after(left);
            let message = if changed_folder {
                "Clip folder set. Drag the selection again."
            } else {
                "Drag the selection again."
            };
            clip_overlay(detail, "clip folder set")
                .interactable(false)
                .show(ctx, |ui| {
                    clip_frame(ui, 8).show(ui, |ui| ui.label(message));
                });
        }
    }

    fn show_folder_card(&mut self, ctx: &egui::Context, detail: Rect) {
        let colors = chrome::palette(ctx);
        let width = (detail.width() - 24.).min(392.);
        let checking = matches!(
            self.operation,
            Some(StorageAction::Choose(_) | StorageAction::Keep)
        );
        let text = if checking {
            "Checking folder…"
        } else {
            self.error().unwrap_or(CACHE_WARNING)
        };
        let enabled = !self.is_busy();
        let (keep, choose) = clip_overlay(detail, "clip folder choice")
            .default_size(vec2(width, 126.))
            .show(ctx, |ui| {
                clip_frame(ui, 12)
                    .show(ui, |ui| {
                        ui.set_width(width - 26.);
                        chrome::heading_label(ui, "Choose where dragged clips go", 15.);
                        ui.add_space(6.);
                        ui.allocate_ui_with_layout(
                            vec2(ui.available_width(), 35.),
                            egui::Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_min_height(35.);
                                let text_color = if self.error.is_some() {
                                    colors.danger
                                } else {
                                    colors.text
                                };
                                let label =
                                    ui.label(egui::RichText::new(text).size(13.).color(text_color));
                                ctx.accesskit_node_builder(label.id, |node| {
                                    node.set_live(egui::accesskit::Live::Polite);
                                });
                            },
                        );
                        ui.add_space(9.);
                        ui.horizontal(|ui| {
                            let keep =
                                ChromeButton::action("Keep using cache", ButtonStyle::Secondary);
                            let choose =
                                ChromeButton::action("Choose folder…", ButtonStyle::Primary);
                            let buttons = keep.label_width(ui.painter())
                                + choose.label_width(ui.painter())
                                + 8.;
                            ui.add_space((ui.available_width() - buttons).max(0.));
                            let keep = keep.add_enabled(ui, enabled);
                            ui.add_space(8.);
                            let choose = choose.add_enabled(ui, enabled);
                            (keep, choose)
                        })
                        .inner
                    })
                    .inner
            })
            .inner;
        self.choice_buttons = Some([keep.id, choose.id]);
        if choose.clicked() {
            self.choose_folder();
        } else if keep.clicked() {
            self.request(StorageAction::Keep);
        }
    }
}

fn clip_overlay(detail: Rect, id: &str) -> egui::Area {
    egui::Area::new(Id::unique(id))
        .order(egui::Order::Foreground)
        .movable(false)
        .pivot(Align2::RIGHT_BOTTOM)
        .fixed_pos(detail.right_top() - vec2(12., 8.))
}

fn clip_frame(ui: &Ui, margin: i8) -> egui::Frame {
    let colors = chrome::palette(ui.ctx());
    egui::Frame::new()
        .fill(colors.raised)
        .stroke(Stroke::new(1., colors.divider))
        .corner_radius(10.)
        .inner_margin(margin)
}

pub fn show_drag_tip(ui: &Ui, anchor: egui::Pos2, bounds: Rect) {
    let colors = chrome::palette(ui.ctx());
    let painter = ui.painter();
    let label = chrome::value_galley(painter, TIP, 13., colors.text);
    let padding = vec2(13., 6.);
    let icon_width = 14.;
    let icon_gap = 8.;
    let size = vec2(
        icon_width + icon_gap + label.size().x,
        icon_width.max(label.size().y),
    ) + 2. * padding;
    let left =
        (anchor.x - size.x / 2.).clamp(bounds.left(), (bounds.right() - size.x).max(bounds.left()));
    let card = Rect::from_min_size(pos2(left, anchor.y - size.y - 1.), size);
    let stroke = Stroke::new(1., colors.divider);
    painter.rect(card, 6., colors.raised, stroke, egui::StrokeKind::Inside);
    let x = anchor.x.clamp(card.left() + 6., card.right() - 6.);
    let arrow = vec![
        pos2(x - 4.5, card.bottom() - 1.),
        pos2(x, anchor.y + 4.),
        pos2(x + 4.5, card.bottom() - 1.),
    ];
    painter.add(egui::Shape::convex_polygon(
        arrow.clone(),
        colors.raised,
        Stroke::NONE,
    ));
    painter.add(egui::Shape::line(arrow, stroke));
    let content_x = card.left() + padding.x;
    chrome::icon(
        painter,
        pos2(content_x + icon_width / 2., card.center().y),
        Icon::Info,
        colors.accent,
        false,
    );
    painter.galley(
        pos2(
            content_x + icon_width + icon_gap,
            card.center().y - label.size().y / 2.,
        ),
        label,
        colors.text,
    );
    ui.ctx()
        .accesskit_node_builder(ui.scope_id().with("first clip drag tip"), |node| {
            node.set_role(egui::accesskit::Role::Status);
            node.set_label(TIP);
            node.set_live(egui::accesskit::Live::Polite);
            node.set_bounds(egui::accesskit::Rect::new(
                f64::from(card.left()),
                f64::from(card.top()),
                f64::from(card.right()),
                f64::from(card.bottom()),
            ));
        });
}
