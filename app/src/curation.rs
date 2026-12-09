//! Hiding, trashing and shuffling samples: the Trash dialog and the Undo toast.

use std::time::{Duration, Instant};

use eframe::egui::{self, Rect, Ui, pos2, vec2};

use crate::chrome::{self, ChromeButton};

const TRASH_DELAY: Duration = Duration::from_secs(3);
const TOAST_LIFETIME: Duration = Duration::from_secs(6);
const NAMES_SHOWN: usize = 3;

/// The seed for a new shuffled order.
pub fn new_seed() -> u32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |elapsed| {
            elapsed.subsec_nanos() ^ elapsed.as_secs() as u32
        })
}

pub struct TrashDialog {
    pub ids: Vec<i64>,
    names: Vec<String>,
    opened: Instant,
}

impl TrashDialog {
    pub fn new(samples: Vec<(i64, String)>) -> Self {
        let (ids, names) = samples.into_iter().unzip();
        Self {
            ids,
            names,
            opened: Instant::now(),
        }
    }

    fn remaining(&self) -> Option<u64> {
        TRASH_DELAY
            .checked_sub(self.opened.elapsed())
            .map(|left| left.as_secs() + 1)
    }

    /// Returns `(close, confirm)`. Enter confirms once the countdown is over.
    pub fn show(&self, ctx: &egui::Context) -> (bool, bool) {
        let colors = chrome::palette(ctx);
        let remaining = self.remaining();
        if remaining.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        let title = format!("Move {} samples to the Trash?", self.ids.len());
        let action = remaining.map_or_else(
            || "Move to Trash".to_owned(),
            |seconds| format!("Move to Trash ({seconds})"),
        );
        let ready = remaining.is_none();
        let (close, confirm) = chrome::confirm_with(ctx, &title, &action, ready, |ui| {
            ui.label(
                "Their files move to the Trash, and Sift removes them from your library with their tags, favorites and use counts. You can undo this until you quit Sift.",
            );
            ui.add_space(10.);
            for name in self.names.iter().take(NAMES_SHOWN) {
                ui.label(egui::RichText::new(name).color(colors.secondary));
            }
            if self.names.len() > NAMES_SHOWN {
                let more = format!("and {} more", self.names.len() - NAMES_SHOWN);
                ui.label(egui::RichText::new(more).color(colors.dim));
            }
        });
        let enter = ready && ctx.input(|input| input.key_pressed(egui::Key::Enter));
        (close, confirm || enter)
    }
}

/// A short message with an Undo button, such as "Hid 3 samples".
pub struct Toast {
    message: String,
    shown: Instant,
}

impl Toast {
    pub fn new(message: String) -> Self {
        Self {
            message,
            shown: Instant::now(),
        }
    }

    /// Returns `(expired, undo)`.
    pub fn show(&self, ui: &mut Ui, region: Rect) -> (bool, bool) {
        let left = TOAST_LIFETIME.checked_sub(self.shown.elapsed());
        let Some(left) = left else {
            return (true, false);
        };
        ui.ctx().request_repaint_after(left);
        let undo = egui::Area::new(egui::Id::unique("undo toast"))
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::CENTER_BOTTOM)
            .fixed_pos(pos2(region.center().x, region.bottom() - 72.))
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style())
                    .show(ui, |ui| {
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.label(&self.message);
                            ui.add_space(8.);
                            let (_, rect) = ui.allocate_space(vec2(52., 26.));
                            ChromeButton::labeled("Undo", None)
                                .show(ui, rect, "undo toast action")
                                .clicked()
                        })
                        .inner
                    })
                    .inner
            })
            .inner;
        (false, undo)
    }
}

pub fn count_label(count: usize) -> String {
    if count == 1 {
        "1 sample".into()
    } else {
        format!("{count} samples")
    }
}
