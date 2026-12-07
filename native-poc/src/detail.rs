use eframe::egui::{self, Align2, Rect, Stroke, Ui, pos2, vec2};

use crate::chrome::{self, ACCENT, ChromeButton, DIM, DIVIDER, Icon, PREVIEW, SECONDARY, TEXT};
use crate::waveform::{self, Display, Gesture};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Snap {
    Off,
    Quarter,
    Eighth,
    Sixteenth,
}
impl Snap {
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Quarter => "1/4",
            Self::Eighth => "1/8",
            Self::Sixteenth => "1/16",
        }
    }
    pub fn secs(self, bpm: Option<f64>) -> Option<f64> {
        bpm.filter(|v| *v > 0.0).and_then(|bpm| {
            let beat = 60. / bpm;
            match self {
                Self::Off => None,
                Self::Quarter => Some(beat),
                Self::Eighth => Some(beat / 2.),
                Self::Sixteenth => Some(beat / 4.),
            }
        })
    }
}

pub struct Transport {
    pub gain: f32,
    pub auto: bool,
    pub looping: bool,
    pub snap: Snap,
}

pub enum Action {
    Play,
    Restart,
    Favorite,
    Gain(f32),
    Loop,
    Auto,
    Snap(Snap),
}

pub struct Detail<'a> {
    pub filename: &'a str,
    pub favorite: bool,
    pub playing: bool,
    pub transport: &'a Transport,
    pub display: Display<'a>,
}

impl Detail<'_> {
    pub fn show(self, ui: &mut Ui, region: Rect) -> (Option<Action>, Gesture, f32) {
        let painter = ui.painter();
        painter.rect_filled(region, 0., PREVIEW);
        painter.hline(
            region.x_range(),
            region.top() + 0.5,
            Stroke::new(1.0, DIVIDER),
        );
        let grab = Rect::from_min_size(region.min, vec2(region.width(), 12.));
        let splitter = ui
            .interact(
                grab,
                ui.scope_id().with("preview-resize"),
                egui::Sense::drag(),
            )
            .on_hover_cursor(egui::CursorIcon::ResizeVertical);
        let handle = Rect::from_center_size(pos2(grab.center().x, grab.top() + 7.5), vec2(34., 3.));
        ui.painter()
            .rect_filled(handle, 2., if splitter.hovered() { DIM } else { DIVIDER });
        let resize = if splitter.dragged() {
            splitter.drag_motion().y
        } else {
            0.
        };
        if self.filename.is_empty() {
            chrome::text(
                ui.painter(),
                region.center(),
                Align2::CENTER_CENTER,
                "Select a sample to preview",
                13.,
                DIM,
            );
            return (None, Gesture::default(), resize);
        }
        let header_y = region.top() + 21.5;
        let x = region.left() + 14.;
        let tail = region.right() - 14.;
        let name_width =
            ((self.filename.chars().count() as f32 * 7.2).max(85.) + 7.).min(region.width() - 120.);
        chrome::fitted_text(
            ui.painter(),
            Rect::from_center_size(pos2(x + name_width / 2., header_y), vec2(name_width, 25.)),
            self.filename,
            true,
            14.4,
            TEXT,
        );
        let more = egui::Popup::menu(&ChromeButton::icon("Sample actions", Icon::More).show(
            ui,
            Rect::from_center_size(pos2(x + name_width + 8., header_y), vec2(24., 24.)),
            "detail menu",
        ));
        more.show(|ui| {
            if ui.button("Copy filename").clicked() {
                ui.ctx().copy_text(self.filename.to_owned());
                ui.close();
            }
        });
        let mut action = None;
        let star = ChromeButton {
            selected: self.favorite,
            ..ChromeButton::icon(
                if self.favorite {
                    "Remove favorite"
                } else {
                    "Favorite"
                },
                Icon::Star,
            )
        };
        if star
            .show(
                ui,
                Rect::from_center_size(pos2(x + name_width + 36., header_y), vec2(24., 24.)),
                "detail favorite",
            )
            .clicked()
        {
            action = Some(Action::Favorite);
        }
        let wave_rect = Rect::from_min_max(
            pos2(x, region.top() + 41.),
            pos2(tail, region.bottom() - 48.),
        );
        let pos = self.display.position;
        let duration = self.display.duration;
        let gesture = waveform::waveform(ui, wave_rect, self.display);

        let y = region.bottom() - 21.;
        let box_at = |x, w| Rect::from_center_size(pos2(x + w / 2., y), vec2(w, 27.));
        let play = if self.playing {
            ChromeButton::icon("Pause", Icon::Pause)
        } else {
            ChromeButton::icon("Play", Icon::Play)
        };
        if play.show(ui, box_at(x, 27.), "transport play").clicked() {
            action = Some(Action::Play);
        }
        if ChromeButton::icon("Play from start", Icon::Reset)
            .show(ui, box_at(x + 32., 27.), "transport restart")
            .clicked()
        {
            action = Some(Action::Restart);
        }
        let loop_button = ChromeButton {
            selected: self.transport.looping,
            ..ChromeButton::icon("Loop preview", Icon::Repeat)
        };
        if loop_button
            .show(ui, box_at(x + 69., 27.), "transport loop")
            .clicked()
        {
            action = Some(Action::Loop);
        }
        chrome::text(
            ui.painter(),
            pos2(x + 104., y),
            Align2::LEFT_CENTER,
            &format!(
                "{} / {}",
                chrome::time(pos, true),
                chrome::time(duration, true)
            ),
            12.,
            SECONDARY,
        );
        let volume_x = tail - 448.;
        chrome::icon(
            ui.painter(),
            pos2(volume_x, y),
            Icon::Volume,
            SECONDARY,
            false,
        );
        let gain = gain_slider(
            ui,
            Rect::from_center_size(pos2(volume_x + 62., y), vec2(96., 24.)),
            self.transport.gain,
        );
        if gain != self.transport.gain {
            action = Some(Action::Gain(gain));
        }
        chrome::text(
            ui.painter(),
            pos2(volume_x + 120., y),
            Align2::LEFT_CENTER,
            &format!("{gain:.1} dB"),
            12.,
            SECONDARY,
        );
        let auto = ChromeButton {
            selected: self.transport.auto,
            ..ChromeButton::labeled("Auto-preview", None)
        };
        if auto
            .show(ui, box_at(tail - 234., 89.), "transport auto")
            .clicked()
        {
            action = Some(Action::Auto);
        }
        chrome::text(
            ui.painter(),
            pos2(tail - 137., y),
            Align2::LEFT_CENTER,
            "Snap",
            12.,
            DIM,
        );
        let snap_rect = Rect::from_center_size(pos2(tail - 50., y), vec2(100., 21.));
        let control = ChromeButton {
            boxed: true,
            ..ChromeButton::labeled(self.transport.snap.label(), None)
        };
        let response = control.show(ui, snap_rect, "waveform snap");
        chrome::icon(ui.painter(), pos2(tail - 12., y), Icon::Down, DIM, false);
        egui::Popup::menu(&response).show(|ui| {
            for mode in [Snap::Off, Snap::Quarter, Snap::Eighth, Snap::Sixteenth] {
                if ui
                    .selectable_label(mode == self.transport.snap, mode.label())
                    .clicked()
                {
                    action = Some(Action::Snap(mode));
                    ui.close();
                }
            }
        });
        (action, gesture, resize)
    }
}

fn gain_slider(ui: &mut Ui, rect: Rect, gain: f32) -> f32 {
    let response = ui.interact(
        rect,
        ui.scope_id().with("preview gain"),
        egui::Sense::click_and_drag(),
    );
    let mut gain = gain;
    if (response.dragged() || response.clicked())
        && let Some(pointer) = response.interact_pointer_pos()
    {
        let fraction = ((pointer.x - rect.left()) / rect.width()).clamp(0., 1.);
        gain = -60. + fraction * 72.;
    }
    if response.has_focus() {
        if ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
            gain += 1.;
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
            gain -= 1.;
        }
    }
    gain = gain.clamp(-60., 12.);
    response.widget_info(|| egui::WidgetInfo::slider(true, f64::from(gain), "Preview gain"));
    let x = rect.left() + (gain + 60.) / 72. * rect.width();
    let y = rect.center().y;
    ui.painter()
        .hline(rect.x_range(), y, Stroke::new(3., DIVIDER));
    ui.painter().hline(
        rect.left()..=x,
        y,
        Stroke::new(3., ACCENT.gamma_multiply(0.7)),
    );
    ui.painter().circle_filled(pos2(x, y), 6., TEXT);
    gain
}
