//! The screen shown when the library file cannot be opened.

use eframe::egui::{self, Rect, RichText, Ui, pos2, vec2};

use crate::chrome::{self, ButtonStyle, ChromeButton};

const WIDTH: f32 = 440.;

pub enum Action {
    Retry,
    Reveal,
    StartNew,
}

pub struct LibraryError {
    detail: String,
    confirm_new: bool,
}

impl LibraryError {
    pub fn new(detail: String) -> Self {
        Self {
            detail,
            confirm_new: false,
        }
    }

    pub fn set_detail(&mut self, detail: String) {
        self.detail = detail;
    }

    fn summary(&self) -> &'static str {
        if self.detail.to_ascii_lowercase().contains("locked") {
            "Another program is using the library file. Quit other copies of Sift and try again."
        } else {
            "Your sample files are safe. Sift could not read the file that holds your tags, favorites, use counts and analysis."
        }
    }

    /// `busy` disables the buttons while the library is opening.
    pub fn show(&mut self, ui: &mut Ui, region: Rect, busy: bool) -> Option<Action> {
        let colors = chrome::palette(ui.ctx());
        let width = WIDTH.min(region.width() - 32.);
        let rect = Rect::from_min_size(
            pos2(region.center().x - width / 2., region.center().y - 90.),
            vec2(width, 220.),
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        let ui = &mut child;
        chrome::heading_label(ui, "Sift could not open your library", 20.);
        ui.add_space(8.);
        ui.label(RichText::new(self.summary()).size(14.).color(colors.muted));
        ui.add_space(6.);
        ui.add(
            egui::Label::new(RichText::new(&self.detail).size(12.).color(colors.dim))
                .selectable(true),
        );
        ui.add_space(16.);
        let mut action = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.;
            let retry = if busy { "Opening…" } else { "Try again" };
            if ChromeButton::action(retry, ButtonStyle::Primary)
                .add_enabled(ui, !busy)
                .clicked()
            {
                action = Some(Action::Retry);
            }
            let reveal = if cfg!(target_os = "macos") {
                "Show in Finder"
            } else if cfg!(target_os = "windows") {
                "Show in Explorer"
            } else {
                "Show folder"
            };
            if ChromeButton::action(reveal, ButtonStyle::Secondary)
                .add_enabled(ui, !busy)
                .clicked()
            {
                action = Some(Action::Reveal);
            }
            if ChromeButton::action("Start a new library…", ButtonStyle::Secondary)
                .add_enabled(ui, !busy)
                .clicked()
            {
                self.confirm_new = true;
            }
        });
        if self.confirm_new {
            let (close, apply) = chrome::confirm(
                ui.ctx(),
                "Start a new library?",
                "Sift renames the current library file and starts an empty one. Your sample files stay where they are. Tags, favorites, use counts and analysis stay in the old file, in the same folder as the new one.",
                "Start new library",
            );
            if apply {
                action = Some(Action::StartNew);
            }
            if close || apply {
                self.confirm_new = false;
            }
        }
        action
    }
}
