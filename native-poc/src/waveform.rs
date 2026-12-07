use eframe::egui::{self, Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, pos2};

use crate::chrome::{self, DIM, DIVIDER, TEXT, WELL};
use sift_lib::native_browser::PeakData;

const BANDS: [[f32; 3]; 4] = [
    [240., 107., 96.],
    [207., 157., 104.],
    [105., 160., 227.],
    [122., 181., 208.],
];

pub struct Wave {
    frames: Vec<Vec<(f32, f32)>>,
    colors: Vec<Color32>,
}

impl Wave {
    pub fn from_peaks(peaks: &PeakData) -> Self {
        let channels = usize::from(peaks.channels).max(1);
        let mut frames = vec![Vec::new(); channels.min(2)];
        for chunk in peaks.peaks.chunks_exact(channels * 2) {
            for (lane, samples) in frames.iter_mut().zip(chunk.chunks_exact(2)) {
                lane.push((samples[0], samples[1]));
            }
        }
        let colors = peaks.colors.chunks_exact(4).map(spectral_color).collect();
        Self { frames, colors }
    }

    pub fn paint(&self, painter: &Painter, rect: Rect, channel: usize) {
        let Some(samples) = self.frames.get(channel).filter(|bins| !bins.is_empty()) else {
            return;
        };
        let columns = (rect.width() * painter.ctx().pixels_per_point())
            .ceil()
            .max(1.) as usize;
        let bins = columns.min(samples.len());
        let mid = rect.center().y;
        let scale = rect.height() * 0.46;
        let mut mesh = Mesh::default();
        for col in 0..bins {
            let from = col * samples.len() / bins;
            let to = ((col + 1) * samples.len() / bins).max(from + 1);
            let mut min = 1.0_f32;
            let mut max = -1.0_f32;
            for &(lo, hi) in &samples[from..to] {
                min = min.min(lo);
                max = max.max(hi);
            }
            let color = self.colors.get((from + to) / 2).copied().unwrap_or(DIM);
            let x = rect.left() + rect.width() * col as f32 / bins as f32;
            let end = rect.left() + rect.width() * (col + 1) as f32 / bins as f32;
            let top = mid - max * scale;
            let bottom = (mid - min * scale).max(top + 0.45);
            mesh.add_colored_rect(Rect::from_min_max(pos2(x, top), pos2(end, bottom)), color);
        }
        painter.add(Shape::mesh(mesh));
    }
}

fn spectral_color(weights: &[u8]) -> Color32 {
    let weights: Vec<_> = weights
        .iter()
        .map(|&w| (f32::from(w) / 255.0).powf(3.5))
        .collect();
    let sum = weights.iter().sum::<f32>();
    if sum == 0.0 {
        return DIM;
    }
    let mut rgb = [0.0; 3];
    for (weight, band) in weights.iter().zip(BANDS) {
        for (result, color) in rgb.iter_mut().zip(band) {
            *result += weight * color / sum;
        }
    }
    let avg = rgb.iter().sum::<f32>() / 3.0;
    let [r, g, b] = rgb.map(|value| (avg + (value - avg) * 1.65).round().clamp(0.0, 255.0) as u8);
    Color32::from_rgb(r, g, b)
}

pub fn thumbnail(p: &Painter, rect: Rect, wave: Option<&Wave>, progress: Option<f64>) {
    if let Some(position) = progress {
        let x = rect.left() + rect.width() * position.clamp(0.0, 1.0) as f32;
        p.rect_filled(
            Rect::from_min_max(rect.min, pos2(x, rect.bottom())),
            4.0,
            chrome::ACTIVE,
        );
        p.vline(x, rect.y_range(), Stroke::new(1.0, chrome::ACCENT));
    }
    if let Some(wave) = wave {
        wave.paint(p, rect.shrink2(egui::vec2(0., 1.)), 0);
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
    pub seek: Option<f64>,
    pub drag: Option<(f64, f64)>,
}

pub struct Display<'a> {
    pub wave: Option<&'a Wave>,
    pub duration: f64,
    pub position: f64,
    pub selection: Option<(f64, f64)>,
    pub beat: Option<f64>,
    pub message: &'a str,
}

pub fn waveform(ui: &mut egui::Ui, rect: Rect, display: Display<'_>) -> Gesture {
    let response = ui
        .interact(
            rect,
            ui.scope_id().with("waveform"),
            egui::Sense::click_and_drag(),
        )
        .on_hover_cursor(egui::CursorIcon::Crosshair);
    let p = ui.painter();
    p.rect_filled(rect, 7.0, WELL);
    p.rect_stroke(
        rect,
        7.0,
        Stroke::new(1.0, DIVIDER),
        egui::StrokeKind::Inside,
    );
    let body = Rect::from_min_max(
        pos2(rect.left() + 1., rect.top() + 15.),
        rect.right_bottom() - egui::vec2(1., 1.),
    );
    p.hline(body.x_range(), body.top(), Stroke::new(1.0, DIVIDER));
    if display.duration <= 0.0 || display.wave.is_none() {
        chrome::text(
            p,
            body.center(),
            egui::Align2::CENTER_CENTER,
            display.message,
            12.0,
            DIM,
        );
        return Gesture::default();
    }
    let duration = display.duration;
    let x = |time: f64| body.left() + body.width() * (time / duration).clamp(0.0, 1.0) as f32;
    let time =
        |pos: Pos2| f64::from(((pos.x - body.left()) / body.width()).clamp(0., 1.)) * duration;
    let step = step_secs(duration, body.width());
    let grid = display.beat.filter(|secs| *secs >= duration / 250.0);
    if let Some(beat) = grid {
        for i in 1..=(duration / beat) as usize {
            p.vline(x(i as f64 * beat), body.y_range(), Stroke::new(1., DIVIDER));
        }
    }
    for tick in 0..=(duration / step) as usize {
        let seconds = tick as f64 * step;
        chrome::text(
            p,
            pos2(x(seconds) + 3., rect.top() + 7.5),
            egui::Align2::LEFT_CENTER,
            &chrome::time(seconds, false),
            9.,
            DIM,
        );
    }
    if let Some(wave) = display.wave {
        let lanes = wave.frames.len();
        let h = body.height() / lanes as f32;
        for i in 0..lanes {
            let lane = Rect::from_min_size(
                body.min + egui::vec2(0., i as f32 * h),
                egui::vec2(body.width(), h),
            );
            if i > 0 {
                p.hline(lane.x_range(), lane.top(), Stroke::new(1.0, DIVIDER));
            }
            wave.paint(&p.with_clip_rect(lane.intersect(ui.clip_rect())), lane, i);
            if lanes == 2 {
                chrome::text(
                    p,
                    lane.min + egui::vec2(6., 11.),
                    egui::Align2::LEFT_CENTER,
                    if i == 0 { "L" } else { "R" },
                    9.,
                    DIM,
                );
            }
        }
    }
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
            Stroke::new(1., chrome::ACCENT),
            egui::StrokeKind::Inside,
        );
        for edge in [selected.left(), selected.right()] {
            p.rect_filled(
                Rect::from_center_size(pos2(edge, selected.center().y), egui::vec2(3.5, 23.)),
                1.5,
                chrome::ACCENT,
            );
        }
    }
    let play_x = x(display.position).clamp(body.left(), body.right() - 0.75);
    p.vline(play_x, body.y_range(), Stroke::new(1., TEXT));
    p.add(Shape::convex_polygon(
        vec![
            pos2(play_x - 4.0, body.top()),
            pos2(play_x + 4.0, body.top()),
            pos2(play_x, body.top() + 4.0),
        ],
        TEXT,
        Stroke::NONE,
    ));

    let mut gesture = Gesture::default();
    if let Some(pointer) = ui.input(|input| input.pointer.interact_pos()) {
        if response.clicked() {
            gesture.seek = Some(time(pointer));
        } else if response.dragged() || response.drag_stopped() {
            if let Some(origin) = ui.input(|input| input.pointer.press_origin()) {
                let (a, b) = (time(origin), time(pointer));
                gesture.drag = Some((a.min(b), a.max(b)));
            }
        }
    }
    gesture
}
