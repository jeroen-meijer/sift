use eframe::egui::{self, Align2, Rect, Stroke, Ui, pos2, vec2};

use crate::chrome::PopupMotion as _;
use crate::chrome::{self, ButtonStyle, ChromeButton, Icon};
use crate::sample_menu::{Command, SampleMenu};
use crate::waveform::{self, Display, Gesture, SnapGrid, WaveformStyle};
use sift_engine::browser::BrowserSample;

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Snap {
    Off,
    Quarter,
    Eighth,
    Sixteenth,
    ZeroCrossing,
}
impl Snap {
    pub const ALL: [Self; 5] = [
        Self::Off,
        Self::Quarter,
        Self::Eighth,
        Self::Sixteenth,
        Self::ZeroCrossing,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Quarter => "1/4",
            Self::Eighth => "1/8",
            Self::Sixteenth => "1/16",
            Self::ZeroCrossing => "Zero crossing",
        }
    }
    pub fn grid(self, bpm: Option<f64>) -> Option<SnapGrid> {
        let bpm = bpm.filter(|v| v.is_finite() && *v > 0.0)?;
        let steps_per_beat = match self {
            Self::Off | Self::ZeroCrossing => return None,
            Self::Quarter => 1,
            Self::Eighth => 2,
            Self::Sixteenth => 4,
        };
        Some(SnapGrid {
            step: 60. / bpm / f64::from(steps_per_beat),
            steps_per_bar: steps_per_beat * 4,
        })
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Transport {
    pub gain: f32,
    pub auto: bool,
    pub looping: bool,
    pub snap: Snap,
    pub output_device: String,
    pub summed_mono: bool,
    pub colored_waveforms: bool,
    pub waveform_style: WaveformStyle,
}

impl Default for Transport {
    fn default() -> Self {
        Self {
            gain: -6.,
            auto: true,
            looping: true,
            snap: Snap::Quarter,
            output_device: "default".into(),
            summed_mono: false,
            colored_waveforms: true,
            waveform_style: WaveformStyle::default(),
        }
    }
}

pub enum Action {
    Play,
    Restart,
    Favorite,
    Gain(f32),
    Loop,
    Auto,
    Snap(Snap),
    Menu(Command),
    Region(Option<(f64, f64)>),
    SaveClip,
}

pub struct Detail<'a> {
    pub sample: Option<&'a BrowserSample>,
    pub playing: bool,
    pub transport: &'a Transport,
    pub display: Display<'a>,
}

pub struct DetailResponse {
    pub action: Option<Action>,
    pub gesture: Gesture,
    pub resize: f32,
    pub waveform: Option<Rect>,
}

impl Detail<'_> {
    pub fn show(
        self,
        ui: &mut Ui,
        region: Rect,
        menu: &mut SampleMenu,
        round_bpm: &mut bool,
    ) -> DetailResponse {
        let colors = chrome::palette(ui.ctx());
        let painter = ui.painter();
        painter.rect_filled(region, 0., colors.preview);
        painter.hline(
            region.x_range(),
            region.top() + 0.5,
            Stroke::new(1.0, colors.divider),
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
        ui.painter().rect_filled(
            handle,
            2.,
            if splitter.hovered() {
                colors.dim
            } else {
                colors.divider
            },
        );
        let resize = if splitter.dragged() {
            splitter.drag_motion().y
        } else {
            0.
        };
        let Some(sample) = self.sample else {
            chrome::text(
                ui.painter(),
                region.center(),
                Align2::CENTER_CENTER,
                "Select a sample to preview",
                13.,
                colors.dim,
            );
            return DetailResponse {
                action: None,
                gesture: Gesture::default(),
                resize,
                waveform: None,
            };
        };
        let favorite = sample.favorite != 0;
        let header_y = region.top() + 21.5;
        let x = region.left() + 14.;
        let tail = region.right() - 14.;
        let selection = self.display.selection;
        let label = selection.map(|(start, end)| format!("Selection {:.3} s", end - start));
        let selection_button = label.as_deref().map(|label| ChromeButton {
            style: ButtonStyle::Field,
            trailing: Some(Icon::Down),
            ..ChromeButton::labeled(label, None)
        });
        let selection_width = selection_button
            .as_ref()
            .map_or(0., |button| button.label_width(ui.painter()));
        let name_width = chrome::filename_heading(
            ui.painter(),
            Rect::from_min_size(
                pos2(x, header_y - 12.5),
                vec2((region.width() - 86. - selection_width).max(28.), 25.),
            ),
            &sample.filename,
        );
        let more = ChromeButton::icon("Sample actions", Icon::More).show(
            ui,
            Rect::from_center_size(pos2(x + name_width + 18., header_y), vec2(24., 24.)),
            "detail menu",
        );
        let mut action = menu.show(&more, sample, false, round_bpm).map(Action::Menu);
        let star = ChromeButton {
            selected: favorite,
            ..ChromeButton::icon(
                if favorite {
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
                Rect::from_center_size(pos2(x + name_width + 44., header_y), vec2(24., 24.)),
                "detail favorite",
            )
            .clicked()
        {
            action = Some(Action::Favorite);
        }
        if let Some((control, region)) = selection_button.zip(selection) {
            let rect = Rect::from_center_size(
                pos2(tail - selection_width / 2., header_y),
                vec2(selection_width, 24.),
            );
            let button = control.show(ui, rect, "edit selection");
            if let Some(edit) = selection_menu(ui, &button, region, self.display.duration) {
                action = Some(edit);
            }
        }
        let narrow = region.width() < 705.;
        let wave_rect = Rect::from_min_max(
            pos2(x, region.top() + 41.),
            pos2(tail, region.bottom() - if narrow { 76. } else { 41. }),
        );
        let pos = self.display.position;
        let duration = self.display.duration;
        let waveform = (duration > 0. && self.display.wave.is_some()).then_some(wave_rect);
        let gesture = waveform::waveform(ui, wave_rect, self.display);

        let controls_y = region.bottom() - 20.;
        let y = controls_y - if narrow { 32. } else { 0. };
        let box_at = |x, y, w| Rect::from_center_size(pos2(x + w / 2., y), vec2(w, 27.));
        let play = if self.playing {
            ChromeButton::icon("Pause", Icon::Pause)
        } else {
            ChromeButton::icon("Play", Icon::Play)
        };
        if play.show(ui, box_at(x, y, 27.), "transport play").clicked() {
            action = Some(Action::Play);
        }
        if ChromeButton::icon("Play from start", Icon::Restart)
            .show(ui, box_at(x + 32., y, 27.), "transport restart")
            .on_hover_text("Play from start")
            .clicked()
        {
            action = Some(Action::Restart);
        }
        let loop_button = ChromeButton {
            selected: self.transport.looping,
            ..ChromeButton::icon("Loop preview", Icon::Repeat)
        };
        if loop_button
            .show(ui, box_at(x + 69., y, 27.), "transport loop")
            .on_hover_text("Loop preview")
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
            colors.secondary,
        );
        let volume_x = tail - if narrow { 181. } else { 448. };
        let slider_width = if narrow { 80. } else { 96. };
        chrome::icon(
            ui.painter(),
            pos2(volume_x, y),
            Icon::Volume,
            colors.secondary,
            false,
        );
        let gain = gain_slider(
            ui,
            Rect::from_center_size(
                pos2(volume_x + 19. + slider_width / 2., y),
                vec2(slider_width, 24.),
            ),
            self.transport.gain,
        );
        if gain != self.transport.gain {
            action = Some(Action::Gain(gain));
        }
        let gain_width = chrome::value_galley(ui.painter(), "−60.0 dB", 12., colors.secondary)
            .size()
            .x;
        let gain_label = format!(
            "{}{:.1} dB",
            if gain < 0. {
                "−"
            } else if gain > 0. {
                "+"
            } else {
                ""
            },
            gain.abs()
        );
        chrome::text(
            ui.painter(),
            pos2(volume_x + 27. + slider_width + gain_width, y),
            Align2::RIGHT_CENTER,
            &gain_label,
            12.,
            colors.secondary,
        );
        let auto = ChromeButton {
            selected: self.transport.auto,
            ..ChromeButton::labeled("Auto-preview", None)
        };
        let auto_width = auto.label_width(ui.painter());
        if auto
            .show(
                ui,
                box_at(
                    if narrow { x } else { tail - 145. - auto_width },
                    controls_y,
                    auto_width,
                ),
                "transport auto",
            )
            .clicked()
        {
            action = Some(Action::Auto);
        }
        chrome::text(
            ui.painter(),
            pos2(tail - 137., controls_y),
            Align2::LEFT_CENTER,
            "Snap",
            12.,
            colors.dim,
        );
        let snap_rect = Rect::from_center_size(pos2(tail - 50., controls_y), vec2(100., 21.));
        let control = ChromeButton {
            style: ButtonStyle::Field,
            trailing: Some(Icon::Down),
            ..ChromeButton::labeled(self.transport.snap.label(), None)
        };
        let response = control.show(ui, snap_rect, "waveform snap");
        let popup = egui::Popup::menu(&response);
        #[cfg(feature = "screenshot")]
        let popup = crate::screenshot::open_popup(popup, ui.ctx(), "waveform-snap");
        popup.show_animated(|ui| {
            for mode in Snap::ALL {
                if ui
                    .selectable_label(mode == self.transport.snap, mode.label())
                    .clicked()
                {
                    action = Some(Action::Snap(mode));
                    ui.close();
                }
            }
        });
        DetailResponse {
            action,
            gesture,
            resize,
            waveform,
        }
    }
}

fn selection_menu(
    ui: &Ui,
    button: &egui::Response,
    (start, end): (f64, f64),
    duration: f64,
) -> Option<Action> {
    let id = button.id.with("bounds");
    if button.clicked() {
        ui.data_mut(|data| data.insert_temp(id, (format!("{start:.3}"), format!("{end:.3}"))));
    }
    let popup = egui::Popup::menu(button);
    #[cfg(feature = "screenshot")]
    let popup = crate::screenshot::open_popup(popup, ui.ctx(), "waveform-selection");
    popup
        .align(egui::RectAlign::BOTTOM_END)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_animated(|ui| {
            let mut bounds = ui
                .data_mut(|data| data.get_temp::<(String, String)>(id))
                .unwrap_or_else(|| (format!("{start:.3}"), format!("{end:.3}")));
            ui.spacing_mut().item_spacing = vec2(8., 7.);
            ui.horizontal(|ui| {
                for (label, text) in [("Start", &mut bounds.0), ("End", &mut bounds.1)] {
                    ui.vertical(|ui| {
                        ui.label(label);
                        let input =
                            chrome::text_field(ui, text, "", vec2(112., 27.), Align2::LEFT_CENTER);
                        if button.clicked() && label == "Start" {
                            input.request_focus();
                        }
                    });
                }
            });
            let parsed = bounds
                .0
                .trim()
                .parse::<f64>()
                .ok()
                .zip(bounds.1.trim().parse::<f64>().ok())
                .filter(|(start, end)| *start >= 0. && *end <= duration + 0.0005 && *end > *start)
                .map(|(start, end)| (start, end.min(duration)));
            ui.data_mut(|data| data.insert_temp(id, bounds));
            let mut action = None;
            ui.horizontal(|ui| {
                if ChromeButton::action("Clear", ButtonStyle::Secondary)
                    .add(ui)
                    .clicked()
                {
                    action = Some(Action::Region(None));
                }
                if ChromeButton::action("Save clip…", ButtonStyle::Secondary)
                    .add(ui)
                    .clicked()
                {
                    action = Some(Action::SaveClip);
                }
                if let Some(region) = parsed
                    && (ui.input_mut(|input| {
                        input.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
                    }) || ChromeButton::action("Apply", ButtonStyle::Primary)
                        .add(ui)
                        .clicked())
                {
                    action = Some(Action::Region(Some(region)));
                }
            });
            if action.is_some() {
                ui.close();
            }
            action
        })
        .and_then(|dialog| dialog.inner)
}

fn gain_slider(ui: &mut Ui, rect: Rect, gain: f32) -> f32 {
    let colors = chrome::palette(ui.ctx());
    let response = ui.interact(
        rect,
        ui.scope_id().with("preview gain"),
        egui::Sense::click_and_drag(),
    );
    let track = rect.shrink2(vec2(6., 0.));
    let unity_x = track.left() + track.width() * (60. / 72.);
    let reset = response.double_clicked()
        || (response.has_focus() && ui.input(|input| input.key_pressed(egui::Key::Home)));
    let mut gain = gain;
    if reset {
        gain = 0.;
    } else if (response.dragged() || response.clicked())
        && let Some(pointer) = response.interact_pointer_pos()
    {
        let fraction = ((pointer.x - track.left()) / track.width()).clamp(0., 1.);
        gain = if (pointer.x - unity_x).abs() <= 2.5 {
            0.
        } else {
            -60. + fraction * 72.
        };
    }
    if response.has_focus() && !reset {
        if ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
            gain += 1.;
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
            gain -= 1.;
        }
    }
    gain = gain.clamp(-60., 12.);
    response.widget_info(|| egui::WidgetInfo::slider(true, f64::from(gain), "Preview gain"));
    let x = track.left() + (gain + 60.) / 72. * track.width();
    let y = rect.center().y;
    ui.painter().rect_filled(
        Rect::from_min_max(pos2(track.left(), y - 2.), pos2(track.right(), y + 2.)),
        2.,
        colors.divider,
    );
    ui.painter().rect_filled(
        Rect::from_min_max(pos2(track.left(), y - 2.), pos2(x, y + 2.)),
        2.,
        colors.accent,
    );
    ui.painter().vline(
        unity_x,
        y + 6.0..=y + 10.,
        Stroke::new(1.5, colors.secondary),
    );
    ui.painter().circle_filled(
        pos2(x, y),
        if response.hovered() || response.dragged() {
            6.
        } else {
            5.
        },
        if response.has_focus() {
            colors.focus
        } else {
            colors.text
        },
    );
    response.on_hover_text("Preview volume · Double-click or press Home for 0 dB");
    gain
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_volume_snaps_to_unity_and_can_still_reach_boost() {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(pos2(20., 20.), vec2(96., 24.));
        let mut gain = -6.;
        let mut frame = |time, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| gain = gain_slider(ui, rect, gain),
            );
            output.textures_delta.clear();
            gain
        };
        let pointer = |x, pressed| egui::Event::PointerButton {
            pos: pos2(x, rect.center().y),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(0., vec![]);
        frame(0.1, vec![pointer(98., true)]);
        assert_eq!(frame(0.2, vec![pointer(98., false)]), 0.);
        frame(1., vec![pointer(110., true)]);
        assert_eq!(frame(1.05, vec![pointer(110., false)]), 12.);
        frame(1.1, vec![pointer(110., true)]);
        assert_eq!(frame(1.15, vec![pointer(110., false)]), 0.);
    }
}
