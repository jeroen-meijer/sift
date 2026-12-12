use eframe::egui::{self, Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, pos2};

use crate::chrome;
use sift_engine::browser::PeakData;

#[derive(Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WaveformStyle {
    #[default]
    Smooth,
    Raw,
}

pub struct Wave {
    pub duration: f64,
    frames: Vec<Vec<(f32, f32)>>,
    colors: Vec<Option<[f32; 4]>>,
}

impl Wave {
    pub fn heap_bytes(&self) -> usize {
        self.frames.capacity() * std::mem::size_of::<Vec<(f32, f32)>>()
            + self
                .frames
                .iter()
                .map(|lane| lane.capacity() * std::mem::size_of::<(f32, f32)>())
                .sum::<usize>()
            + self.colors.capacity() * std::mem::size_of::<Option<[f32; 4]>>()
    }

    pub fn from_peaks(peaks: &PeakData) -> Self {
        let channels = usize::from(peaks.channels).max(1);
        let mut frames = vec![Vec::new(); channels.min(2)];
        for chunk in peaks.peaks.chunks_exact(channels * 2) {
            for (lane, &[min, max]) in frames.iter_mut().zip(chunk.as_chunks::<2>().0) {
                lane.push((min, max));
            }
        }
        let colors = peaks
            .colors
            .as_chunks::<4>()
            .0
            .iter()
            .map(spectral_weights)
            .collect();
        Self {
            frames,
            colors,
            duration: peaks.duration_ms / 1000.,
        }
    }

    fn paint(
        &self,
        painter: &Painter,
        rect: Rect,
        channel: Option<usize>,
        spectral: bool,
        style: WaveformStyle,
    ) {
        let colors = chrome::palette(painter.ctx());
        let Some(samples) = self
            .frames
            .get(channel.unwrap_or(0))
            .filter(|bins| !bins.is_empty())
        else {
            return;
        };
        let other_channel = if channel.is_none() {
            self.frames.get(1)
        } else {
            None
        };
        let pixels_per_point = painter.ctx().pixels_per_point();
        let columns = (rect.width() * pixels_per_point).ceil().max(1.) as usize;
        let bins = columns.min(samples.len());
        let mid = rect.center().y;
        let scale = rect.height() * 0.46;
        let mut mesh = Mesh::default();
        for col in 0..bins {
            let from = col * samples.len() / bins;
            let to = ((col + 1) * samples.len() / bins).max(from + 1);
            let mut min = 1.0_f32;
            let mut max = -1.0_f32;
            for (offset, &(mut lo, mut hi)) in samples[from..to].iter().enumerate() {
                if let Some((other_lo, other_hi)) =
                    other_channel.and_then(|lane| lane.get(from + offset))
                {
                    lo = (lo + other_lo) * 0.5;
                    hi = (hi + other_hi) * 0.5;
                }
                min = min.min(lo);
                max = max.max(hi);
            }
            let color = if spectral {
                self.colors
                    .get((from + to) / 2)
                    .and_then(|bands| *bands)
                    .map_or(colors.dim, |weights| spectral_color(weights, colors))
            } else {
                colors.wave_ink
            };
            let x = rect.left() + rect.width() * col as f32 / bins as f32;
            let end = rect.left() + rect.width() * (col + 1) as f32 / bins as f32;
            let top = mid - max * scale;
            let bottom = mid - min * scale;
            match style {
                WaveformStyle::Smooth => {
                    let pixel = pixels_per_point.recip();
                    let center = (top + bottom) * 0.5;
                    let top = top.min(center - pixel * 0.35);
                    let bottom = bottom.max(center + pixel * 0.35);
                    if col == 0 {
                        push_envelope_column(&mut mesh, x, top, bottom, pixel, color);
                    }
                    push_envelope_column(&mut mesh, (x + end) * 0.5, top, bottom, pixel, color);
                    if col + 1 == bins {
                        push_envelope_column(&mut mesh, end, top, bottom, pixel, color);
                    }
                }
                WaveformStyle::Raw => {
                    let bounds =
                        Rect::from_min_max(pos2(x, top), pos2(end, bottom.max(top + 0.45)));
                    mesh.add_colored_rect(bounds, color);
                }
            }
        }
        painter.add(Shape::mesh(mesh));
    }
}

fn push_envelope_column(
    mesh: &mut Mesh,
    x: f32,
    top: f32,
    bottom: f32,
    feather: f32,
    color: Color32,
) {
    let current = mesh.vertices.len() as u32;
    for (y, ink) in [
        (top - feather, Color32::TRANSPARENT),
        (top, color),
        (bottom, color),
        (bottom + feather, Color32::TRANSPARENT),
    ] {
        mesh.colored_vertex(pos2(x, y), ink);
    }
    if current >= 4 {
        for offset in 0..3 {
            let left = current - 4 + offset;
            let right = current + offset;
            mesh.add_triangle(left, right, left + 1);
            mesh.add_triangle(right, right + 1, left + 1);
        }
    }
}

fn spectral_weights(weights: &[u8; 4]) -> Option<[f32; 4]> {
    let weights = weights.map(|w| (f32::from(w) / 255.0).powf(3.5));
    let sum = weights.iter().sum::<f32>();
    if sum == 0.0 {
        return None;
    }
    Some(weights.map(|weight| weight / sum))
}

fn spectral_color(weights: [f32; 4], palette: &crate::palettes::Palette) -> Color32 {
    let bands = [
        palette.wave_bass,
        palette.wave_low_mid,
        palette.wave_high_mid,
        palette.wave_treble,
    ];
    let mut rgb = [0.0; 3];
    for (weight, band) in weights.iter().zip(bands) {
        for (result, color) in rgb.iter_mut().zip([band.r(), band.g(), band.b()]) {
            *result += weight * f32::from(color);
        }
    }
    let avg = rgb.iter().sum::<f32>() / 3.0;
    let [r, g, b] = rgb.map(|value| (avg + (value - avg) * 1.65).round().clamp(0.0, 255.0) as u8);
    Color32::from_rgb(r, g, b)
}

pub fn thumbnail(
    p: &Painter,
    rect: Rect,
    wave: Option<&Wave>,
    progress: Option<f64>,
    spectral: bool,
    style: WaveformStyle,
) {
    let colors = chrome::palette(p.ctx());
    if let Some(position) = progress {
        let x = rect.left() + rect.width() * position.clamp(0.0, 1.0) as f32;
        p.rect_filled(
            Rect::from_min_max(rect.min, pos2(x, rect.bottom())),
            4.0,
            colors.active,
        );
        p.vline(x, rect.y_range(), Stroke::new(1.0, colors.accent));
    }
    if let Some(wave) = wave {
        wave.paint(p, rect.shrink2(egui::vec2(0., 1.)), None, spectral, style);
    }
}

fn step_secs(duration: f64, width: f32) -> f64 {
    let target = duration / (f64::from(width) / 190.0).clamp(2.0, 8.0);
    let scale = 10_f64.powf(target.max(0.0001).log10().floor());
    [1.0, 2.0, 5.0, 10.0]
        .iter()
        .map(|factor| factor * scale)
        .find(|step| *step >= target)
        .unwrap_or(scale)
}

#[derive(Default)]
pub struct Gesture {
    pub started: bool,
    pub seek: Option<f64>,
    pub drag: Option<(f64, f64)>,
    pub drag_clip: bool,
    pub released: bool,
    pub free_time: bool,
}

#[derive(Clone, Copy)]
pub struct SnapGrid {
    pub step: f64,
    pub steps_per_bar: u32,
}

impl SnapGrid {
    fn nearest(self, seconds: f64) -> f64 {
        (seconds / self.step).round() * self.step
    }

    fn marks(self, duration: f64) -> impl Iterator<Item = (f64, bool)> {
        let count = if self.step >= duration / 250. {
            (duration / self.step) as u32
        } else {
            0
        };
        (1..=count).map(move |i| (f64::from(i) * self.step, i % self.steps_per_bar == 0))
    }
}

pub struct Display<'a> {
    pub wave: Option<&'a Wave>,
    pub duration: f64,
    pub position: f64,
    pub selection: Option<(f64, f64)>,
    pub clip_drag_enabled: bool,
    pub grid: Option<SnapGrid>,
    pub message: &'a str,
    pub mono: bool,
    pub spectral: bool,
    pub style: WaveformStyle,
}

#[derive(Clone, Copy)]
struct SelectionDrag {
    origin: Pos2,
    action: DragAction,
}

#[derive(Clone, Copy)]
enum DragAction {
    Range { fixed: f64 },
    Clip,
}

const SELECTION_EDGE: f32 = 7.;

fn waveform_body(rect: Rect) -> Rect {
    Rect::from_min_max(
        pos2(rect.left() + 1., rect.top() + 15.),
        rect.right_bottom() - egui::vec2(1., 1.),
    )
}

fn time_x(body: Rect, duration: f64, time: f64) -> f32 {
    body.left() + body.width() * (time / duration).clamp(0., 1.) as f32
}

pub fn clip_tip_anchor(rect: Rect, duration: f64, (start, end): (f64, f64)) -> Option<Pos2> {
    let body = waveform_body(rect);
    let left = time_x(body, duration, start);
    let right = time_x(body, duration, end);
    (right - left > 2. * SELECTION_EDGE).then(|| pos2((left + right) / 2., body.top()))
}

pub fn waveform(ui: &mut egui::Ui, rect: Rect, display: Display<'_>) -> Gesture {
    let colors = chrome::palette(ui.ctx());
    let response = ui
        .interact(
            rect,
            ui.scope_id().with("waveform"),
            egui::Sense::click_and_drag(),
        )
        .on_hover_cursor(egui::CursorIcon::Crosshair);
    let p = ui.painter();
    p.rect_filled(rect, 7.0, colors.well);
    p.rect_stroke(
        rect,
        7.0,
        Stroke::new(1.0, colors.divider),
        egui::StrokeKind::Inside,
    );
    let body = waveform_body(rect);
    p.hline(body.x_range(), body.top(), Stroke::new(1.0, colors.divider));
    if display.duration <= 0.0 || display.wave.is_none() {
        chrome::text(
            p,
            body.center(),
            egui::Align2::CENTER_CENTER,
            display.message,
            12.0,
            colors.dim,
        );
        return Gesture::default();
    }
    let duration = display.duration;
    let x = |time| time_x(body, duration, time);
    let fixed_edge = |pointer_x: f32, (start, end): (f64, f64)| {
        let left = (pointer_x - x(start)).abs();
        let right = (pointer_x - x(end)).abs();
        (left.min(right) <= SELECTION_EDGE).then_some(if left <= right { end } else { start })
    };
    let time =
        |pos: Pos2| f64::from(((pos.x - body.left()) / body.width()).clamp(0., 1.)) * duration;
    let free_time = ui.input(|input| input.modifiers.shift);
    let active_grid = display.grid.filter(|_| !free_time);
    let snap_time = |seconds| {
        active_grid
            .map_or(seconds, |grid| grid.nearest(seconds))
            .clamp(0., duration)
    };
    let step = step_secs(duration, body.width());
    if let Some(grid) = display.grid {
        for (seconds, bar) in grid.marks(duration) {
            let ink = if bar {
                colors.wave_grid_bar
            } else {
                colors.wave_grid
            };
            p.vline(x(seconds), body.y_range(), Stroke::new(1., ink));
        }
    }
    let mut previous_right = body.left();
    for tick in 0..=(duration / step) as usize {
        let seconds = tick as f64 * step;
        let label = chrome::value_galley(p, &chrome::time(seconds, false), 9., colors.dim);
        let left = (x(seconds) + 3.).min(body.right() - label.size().x - 3.);
        if left < previous_right {
            continue;
        }
        previous_right = left + label.size().x + 3.;
        let position = egui::Align2::LEFT_CENTER
            .anchor_size(pos2(left, rect.top() + 7.5), label.size())
            .min;
        p.galley(position, label, colors.dim);
    }
    if let Some(wave) = display.wave {
        let lanes = if display.mono { 1 } else { wave.frames.len() };
        let h = body.height() / lanes as f32;
        for i in 0..lanes {
            let lane = Rect::from_min_size(
                body.min + egui::vec2(0., i as f32 * h),
                egui::vec2(body.width(), h),
            );
            if i > 0 {
                p.hline(lane.x_range(), lane.top(), Stroke::new(1.0, colors.divider));
            }
            wave.paint(
                &p.with_clip_rect(lane.intersect(ui.clip_rect())),
                lane,
                (!display.mono).then_some(i),
                display.spectral,
                display.style,
            );
            if lanes == 2 {
                chrome::text(
                    p,
                    lane.min + egui::vec2(6., 11.),
                    egui::Align2::LEFT_CENTER,
                    if i == 0 { "L" } else { "R" },
                    9.,
                    colors.dim,
                );
            }
        }
    }
    let hover = response.hover_pos();
    if let Some((a, b)) = display.selection {
        let selected = Rect::from_min_max(pos2(x(a), body.top()), pos2(x(b), body.bottom()));
        p.rect_filled(
            selected,
            0.,
            Color32::from_rgba_unmultiplied(118, 166, 242, 40),
        );
        p.rect_stroke(
            selected,
            0.,
            Stroke::new(1., colors.accent),
            egui::StrokeKind::Inside,
        );
        for edge in [selected.left(), selected.right()] {
            p.rect_filled(
                Rect::from_center_size(pos2(edge, selected.center().y), egui::vec2(3.5, 23.)),
                1.5,
                colors.accent,
            );
        }
        if let Some(pointer) = hover {
            if fixed_edge(pointer.x, (a, b)).is_some() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            } else if display.clip_drag_enabled && selected.contains(pointer) && !free_time {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
        }
    }
    if let Some(pointer) = hover.filter(|pointer| body.contains(*pointer))
        && !response.is_pointer_button_down_on()
    {
        p.vline(
            x(snap_time(time(pointer))),
            body.y_range(),
            Stroke::new(1., colors.text.gamma_multiply(0.42)),
        );
    }
    let play_x = x(display.position).clamp(body.left(), body.right() - 0.75);
    p.vline(play_x, body.y_range(), Stroke::new(1., colors.text));
    p.add(Shape::convex_polygon(
        vec![
            pos2(play_x - 4.0, body.top()),
            pos2(play_x + 4.0, body.top()),
            pos2(play_x, body.top() + 4.0),
        ],
        colors.text,
        Stroke::NONE,
    ));

    let anchor = response.id.with("selection anchor");
    let (pressed, pointer, down, released) = ui.input(|input| {
        let pressed = input.events.iter().rev().find_map(|event| match event {
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                ..
            } => Some(*pos),
            _ => None,
        });
        (
            pressed,
            input.pointer.interact_pos(),
            input.pointer.primary_down(),
            input.pointer.primary_released(),
        )
    });
    let pressed = pressed.filter(|origin| {
        response.interact_rect.contains(*origin)
            && ui.ctx().layer_id_at(*origin) == Some(response.layer_id)
            && (response.is_pointer_button_down_on() || response.contains_pointer() || released)
    });
    let event = Gesture {
        started: pressed.is_some(),
        ..Gesture::default()
    };
    if let Some(origin) = pressed {
        let action = display.selection.map_or_else(
            || DragAction::Range {
                fixed: time(origin),
            },
            |(start, end)| {
                if let Some(fixed) = fixed_edge(origin.x, (start, end)) {
                    DragAction::Range { fixed }
                } else if display.clip_drag_enabled
                    && !free_time
                    && origin.x > x(start)
                    && origin.x < x(end)
                {
                    DragAction::Clip
                } else {
                    DragAction::Range {
                        fixed: time(origin),
                    }
                }
            },
        );
        ui.data_mut(|data| data.insert_temp(anchor, SelectionDrag { origin, action }));
    }
    let selection_drag = ui.data_mut(|data| {
        let drag = data.get_temp::<SelectionDrag>(anchor);
        if !down || released {
            data.remove::<SelectionDrag>(anchor);
        }
        drag.filter(|_| down || released)
    });
    let Some((drag, pointer)) = selection_drag.zip(pointer) else {
        return event;
    };
    if drag.origin.distance(pointer) >= 4. {
        match drag.action {
            DragAction::Range { fixed } => {
                let moving = time(pointer);
                Gesture {
                    drag: Some((snap_time(fixed.min(moving)), snap_time(fixed.max(moving)))),
                    released,
                    free_time,
                    ..event
                }
            }
            DragAction::Clip => {
                ui.data_mut(|data| data.remove::<SelectionDrag>(anchor));
                Gesture {
                    drag_clip: !released,
                    ..event
                }
            }
        }
    } else if released && response.clicked() {
        Gesture {
            seek: Some(snap_time(time(pointer))),
            ..event
        }
    } else {
        event
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detail::Snap;
    use egui::{Event, Modifiers, PointerButton, RawInput, vec2};

    #[test]
    fn clip_tip_targets_the_center_only_when_the_range_has_a_grab_area() {
        let rect = Rect::from_min_size(pos2(10., 10.), vec2(402., 140.));
        assert_eq!(clip_tip_anchor(rect, 10., (2., 4.)), Some(pos2(131., 25.)));
        assert_eq!(
            clip_tip_anchor(rect, 10., (9.5, 10.)),
            Some(pos2(401., 25.))
        );
        assert!(clip_tip_anchor(rect, 10., (2., 2.3)).is_none());
    }

    #[test]
    fn smooth_envelope_connects_disjoint_peak_ranges_without_moving_extrema() {
        let mut mesh = Mesh::default();
        push_envelope_column(&mut mesh, 5., 10., 12., 1., Color32::WHITE);
        push_envelope_column(&mut mesh, 6., 20., 24., 1., Color32::WHITE);
        assert_eq!(mesh.vertices[1].pos, pos2(5., 10.));
        assert_eq!(mesh.vertices[2].pos, pos2(5., 12.));
        assert_eq!(mesh.vertices[5].pos, pos2(6., 20.));
        assert_eq!(mesh.vertices[6].pos, pos2(6., 24.));
        assert_eq!(&mesh.indices[6..12], &[1, 5, 2, 5, 6, 2]);
    }

    #[test]
    fn snap_grid_accents_each_four_beat_bar_at_every_resolution() {
        for (snap, steps_per_bar) in [(Snap::Quarter, 4), (Snap::Eighth, 8), (Snap::Sixteenth, 16)]
        {
            let grid = snap.grid(Some(120.)).unwrap();
            let marks = grid.marks(6.).collect::<Vec<_>>();
            assert_eq!(marks.len(), 3 * steps_per_bar);
            assert_eq!(
                marks
                    .iter()
                    .filter(|(_, bar)| *bar)
                    .map(|(seconds, _)| *seconds)
                    .collect::<Vec<_>>(),
                [2., 4., 6.],
            );
            assert_eq!(grid.marks(grid.step * 251.).count(), 0);
        }
        assert!(Snap::Off.grid(Some(120.)).is_none());
        assert!(Snap::ZeroCrossing.grid(Some(120.)).is_none());
        assert!(Snap::Quarter.grid(None).is_none());
    }

    fn preview_frame(
        context: &egui::Context,
        input: RawInput,
        selection: Option<(f64, f64)>,
        grid: Option<SnapGrid>,
    ) -> (Gesture, egui::CursorIcon, Vec<egui::epaint::ClippedShape>) {
        let wave = Wave {
            duration: 10.,
            frames: vec![vec![(-0.2, 0.3)]],
            colors: vec![],
        };
        let rect = Rect::from_min_size(pos2(10., 10.), vec2(400., 140.));
        let mut gesture = Gesture::default();
        let mut output = context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(500., 200.))),
                ..input
            },
            |ui| {
                gesture = waveform(
                    ui,
                    rect,
                    Display {
                        wave: Some(&wave),
                        duration: wave.duration,
                        position: 0.,
                        selection,
                        clip_drag_enabled: selection.is_some(),
                        grid,
                        message: "",
                        mono: false,
                        spectral: true,
                        style: WaveformStyle::Smooth,
                    },
                );
            },
        );
        output.textures_delta.clear();
        (gesture, output.platform_output.cursor_icon, output.shapes)
    }

    #[test]
    fn drag_commits_the_waveform_selection_on_release() {
        let context = egui::Context::default();
        let frame = |events| {
            preview_frame(
                &context,
                RawInput {
                    events,
                    ..Default::default()
                },
                None,
                None,
            )
            .0
        };
        frame(vec![]);
        let start = pos2(110., 50.);
        let end = pos2(240., 55.);
        let pointer = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(vec![Event::PointerMoved(start), pointer(start, true)]);
        let released = frame(vec![Event::PointerMoved(end), pointer(end, false)]);
        assert!(released.released);
        let (a, b) = released.drag.expect("selection bounds");
        assert!((a - 2.5).abs() < 0.03 && (b - 5.75).abs() < 0.03);
    }

    #[test]
    fn selection_edges_show_a_horizontal_resize_cursor() {
        use egui::CursorIcon::{Crosshair, Grab, ResizeHorizontal};
        let context = egui::Context::default();
        let selection = Some((2.5, 5.));
        preview_frame(&context, RawInput::default(), selection, None);
        for (x, cursor) in [
            (60., Crosshair),
            (110., ResizeHorizontal),
            (150., Grab),
            (210., ResizeHorizontal),
        ] {
            let events = vec![Event::PointerMoved(pos2(x, 65.))];
            assert_eq!(
                preview_frame(
                    &context,
                    RawInput {
                        events,
                        ..Default::default()
                    },
                    selection,
                    None
                )
                .1,
                cursor
            );
        }
    }

    fn hover_line(
        context: &egui::Context,
        shapes: Vec<egui::epaint::ClippedShape>,
    ) -> Option<[Pos2; 2]> {
        let guide_ink = chrome::palette(context).text.gamma_multiply(0.42);
        shapes.into_iter().find_map(|painted| match painted.shape {
            Shape::LineSegment { points, stroke } if stroke.color == guide_ink => Some(points),
            _ => None,
        })
    }

    #[test]
    fn hover_guide_follows_the_pointer_and_stays_out_of_the_ruler_and_drag() {
        let context = egui::Context::default();
        let guide = |events| {
            let (_, _, shapes) = preview_frame(
                &context,
                RawInput {
                    events,
                    ..Default::default()
                },
                None,
                None,
            );
            hover_line(&context, shapes)
        };
        guide(vec![]);
        for x in [80., 180.] {
            assert_eq!(
                guide(vec![Event::PointerMoved(pos2(x, 65.))]),
                Some([pos2(x, 25.), pos2(x, 149.)]),
            );
        }
        assert!(guide(vec![Event::PointerMoved(pos2(180., 18.))]).is_none());
        assert!(guide(vec![Event::PointerMoved(pos2(440., 65.))]).is_none());
        let start = pos2(180., 65.);
        assert!(
            guide(vec![
                Event::PointerMoved(start),
                Event::PointerButton {
                    pos: start,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ])
            .is_none()
        );
        assert!(guide(vec![Event::PointerMoved(pos2(260., 65.))]).is_none());
    }

    #[test]
    fn click_seeks_to_the_hover_guide_with_or_without_snap() {
        let context = egui::Context::default();
        let pointer = pos2(128., 65.);
        let raw_time = (128. - 11.) / 398. * 10.;
        let quarter = Snap::Quarter.grid(Some(120.));
        for (grid, modifiers, expected) in [
            (quarter, Modifiers::NONE, 3.),
            (quarter, Modifiers::SHIFT, raw_time),
            (None, Modifiers::NONE, raw_time),
        ] {
            let frame = |events| {
                preview_frame(
                    &context,
                    RawInput {
                        events,
                        ..Default::default()
                    },
                    None,
                    grid,
                )
            };
            frame(vec![]);
            let (_, _, shapes) = frame(vec![
                Event::ModifiersChanged(modifiers),
                Event::PointerMoved(pointer),
            ]);
            let [top, _] = hover_line(&context, shapes).unwrap();
            assert!((top.x - (11. + 398. * (expected / 10.) as f32)).abs() < 0.001);
            let button = |pressed| Event::PointerButton {
                pos: pointer,
                button: PointerButton::Primary,
                pressed,
                modifiers,
            };
            frame(vec![button(true)]);
            let (released, _, _) = frame(vec![button(false)]);
            assert!((released.seek.unwrap() - expected).abs() < 0.00001);
        }
    }
}
