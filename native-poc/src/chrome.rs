use eframe::egui::{
    self, Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Painter, Pos2, Rect,
    Response, Shape, Stroke, Ui, pos2, vec2,
};

pub const RESULTS: Color32 = Color32::from_rgb(17, 18, 21);
pub const TITLE: Color32 = Color32::from_rgb(28, 30, 34);
pub const SIDE: Color32 = Color32::from_rgb(25, 26, 30);
pub const TOOLBAR: Color32 = Color32::from_rgb(21, 22, 25);
pub const PREVIEW: Color32 = Color32::from_rgb(26, 27, 32);
pub const WELL: Color32 = Color32::from_rgb(16, 17, 21);
pub const CONTROL: Color32 = Color32::from_rgb(32, 34, 39);
pub const HOVER: Color32 = Color32::from_rgb(37, 39, 46);
pub const SELECTED: Color32 = Color32::from_rgb(36, 39, 46);
pub const DIVIDER: Color32 = Color32::from_rgb(46, 48, 55);
pub const HAIRLINE: Color32 = Color32::from_rgb(35, 37, 43);
pub const TEXT: Color32 = Color32::from_rgb(237, 238, 241);
pub const SECONDARY: Color32 = Color32::from_rgb(184, 187, 196);
pub const DIM: Color32 = Color32::from_rgb(129, 133, 143);
pub const ACCENT: Color32 = Color32::from_rgb(153, 197, 255);
pub const ACTIVE: Color32 = Color32::from_rgb(30, 44, 66);

pub fn setup(ctx: &egui::Context) {
    if cfg!(target_os = "macos")
        && let Ok(font) = std::fs::read("/System/Library/Fonts/SFNS.ttf")
    {
        let mut fonts = FontDefinitions::default();
        fonts.font_data.insert(
            "System UI".into(),
            std::sync::Arc::new(FontData::from_owned(font)),
        );
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "System UI".into());
        ctx.set_fonts(fonts);
    }
    ctx.set_theme(egui::Theme::Dark);
    ctx.style_mut_of(egui::Theme::Dark, |style| {
        style.spacing.item_spacing = vec2(0., 0.);
        style.spacing.scroll.bar_width = 8.0;
        style.spacing.scroll.bar_inner_margin = 0.0;
        style.spacing.scroll.bar_outer_margin = 0.0;
        style.visuals.panel_fill = RESULTS;
        style.visuals.extreme_bg_color = WELL;
        style.visuals.window_fill = CONTROL;
        style.visuals.window_stroke = Stroke::new(1.0, DIVIDER);
        style.visuals.widgets.inactive.bg_fill = CONTROL;
        style.visuals.widgets.inactive.weak_bg_fill = CONTROL;
        style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, DIVIDER);
        style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, SECONDARY);
        style.visuals.widgets.hovered.bg_fill = HOVER;
        style.visuals.widgets.hovered.weak_bg_fill = HOVER;
        style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, DIVIDER);
        style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT);
        style.visuals.widgets.active.bg_fill = ACTIVE;
        style.visuals.widgets.active.weak_bg_fill = ACTIVE;
        style.visuals.widgets.active.bg_stroke = Stroke::new(1.0, DIVIDER);
        style.visuals.widgets.active.fg_stroke = Stroke::new(1.0, ACCENT);
        style.visuals.selection.bg_fill = ACTIVE;
        style.visuals.override_text_color = Some(TEXT);
    });
}

pub fn text(p: &Painter, position: Pos2, align: Align2, label: &str, size: f32, ink: Color32) {
    p.text(position, align, label, FontId::proportional(size), ink);
}

pub fn fitted_text(p: &Painter, rect: Rect, name: &str, filename: bool, size: f32, ink: Color32) {
    let (stem, extension) = if filename {
        name.rsplit_once('.')
            .filter(|(stem, _)| !stem.is_empty())
            .map_or((name, ""), |(stem, ext)| {
                (stem, &name[stem.len()..stem.len() + ext.len() + 1])
            })
    } else {
        (name, "")
    };
    let mut job = egui::text::LayoutJob {
        wrap: egui::text::TextWrapping {
            max_width: rect.width(),
            max_rows: 1,
            break_anywhere: true,
            ..Default::default()
        },
        ..Default::default()
    };
    job.append(
        stem,
        0.,
        egui::TextFormat::simple(FontId::proportional(size), ink),
    );
    job.append(
        extension,
        0.,
        egui::TextFormat::simple(FontId::proportional(size), DIM),
    );
    let galley = p.layout_job(job);
    p.galley(
        pos2(rect.left(), rect.center().y - galley.size().y / 2.),
        galley,
        ink,
    );
}

#[derive(Clone, Copy)]
pub enum Icon {
    Play,
    Pause,
    Folder,
    List,
    Search,
    Star,
    Plus,
    Chevron,
    Down,
    Reset,
    Repeat,
    Volume,
    More,
    Filters,
    Activity,
}

pub fn icon(p: &Painter, c: Pos2, icon: Icon, ink: Color32, filled: bool) {
    let at = |x, y| c + vec2(x, y);
    let line = Stroke::new(1.1, ink);
    let poly = |points: &[(f32, f32)]| {
        p.add(Shape::line(
            points.iter().map(|&(x, y)| at(x, y)).collect(),
            line,
        ));
    };
    match icon {
        Icon::Play => {
            p.add(Shape::convex_polygon(
                vec![at(-3.6, -5.), at(4.5, 0.), at(-3.6, 5.)],
                ink,
                Stroke::NONE,
            ));
        }
        Icon::Pause => {
            for x in [-2.4, 2.4] {
                p.rect_filled(Rect::from_center_size(at(x, 0.), vec2(2.4, 9.4)), 0.75, ink);
            }
        }
        Icon::Folder => poly(&[
            (-6., -4.),
            (-1., -4.),
            (1., -2.),
            (6., -2.),
            (6., 4.),
            (-6., 4.),
            (-6., -4.),
        ]),
        Icon::List => {
            for y in [-4., 0., 4.] {
                p.circle_filled(at(-5.4, y), 0.7, ink);
                p.line_segment([at(-2.7, y), at(6.2, y)], line);
            }
        }
        Icon::Search => {
            p.circle_stroke(at(-1., -1.), 4.4, line);
            poly(&[(2.4, 2.4), (6., 6.)]);
        }
        Icon::Star => {
            let points: Vec<_> = (0..10)
                .map(|i| {
                    let angle =
                        std::f32::consts::TAU * i as f32 / 10. - std::f32::consts::FRAC_PI_2;
                    let r = if i % 2 == 0 { 6.3 } else { 2.9 };
                    at(angle.cos() * r, angle.sin() * r)
                })
                .collect();
            if filled {
                for i in 0..10 {
                    p.add(Shape::convex_polygon(
                        vec![c, points[i], points[(i + 1) % 10]],
                        ink,
                        Stroke::NONE,
                    ));
                }
            }
            p.add(Shape::closed_line(points, line));
        }
        Icon::Plus => {
            poly(&[(-5., 0.), (5., 0.)]);
            poly(&[(0., -5.), (0., 5.)]);
        }
        Icon::Chevron => poly(&[(-2.5, -4.), (1.5, 0.), (-2.5, 4.)]),
        Icon::Down => poly(&[(-4., -2.), (0., 2.), (4., -2.)]),
        Icon::Repeat => {
            poly(&[(-5., -1.), (-5., -3.5), (5., -3.5), (2.7, -5.7)]);
            poly(&[(5., 1.), (5., 3.5), (-5., 3.5), (-2.7, 5.7)]);
            poly(&[(5., -3.5), (2.7, -1.2)]);
            poly(&[(-5., 3.5), (-2.7, 1.2)]);
        }
        Icon::Reset => {
            let pts: Vec<_> = (0..17)
                .map(|i| {
                    let a = 2.45 + i as f32 / 16. * 5.3;
                    at(a.cos() * 5.4, a.sin() * 5.4)
                })
                .collect();
            p.add(Shape::line(pts, line));
            poly(&[(-5., -5.), (-5., -1.), (-1., -1.)]);
        }
        Icon::Volume => {
            poly(&[
                (-6., -2.),
                (-3., -2.),
                (1., -5.),
                (1., 5.),
                (-3., 2.),
                (-6., 2.),
                (-6., -2.),
            ]);
            poly(&[(3., -2.), (4., 0.), (3., 2.)]);
            poly(&[(5., -4.), (6.5, 0.), (5., 4.)]);
        }
        Icon::More => {
            for x in [-4., 0., 4.] {
                p.circle_filled(at(x, 0.), 0.8, ink);
            }
        }
        Icon::Filters => {
            poly(&[(-6., -3.), (-3., -3.)]);
            poly(&[(0., -3.), (6., -3.)]);
            poly(&[(-6., 3.), (0., 3.)]);
            poly(&[(3., 3.), (6., 3.)]);
            p.circle_stroke(at(-1.5, -3.), 1.4, line);
            p.circle_stroke(at(1.5, 3.), 1.4, line);
        }
        Icon::Activity => poly(&[
            (-7., 0.),
            (-4., 0.),
            (-2., -5.),
            (1., 5.),
            (4., 0.),
            (7., 0.),
        ]),
    }
}

pub struct ChromeButton<'a> {
    pub label: &'a str,
    pub glyph: Option<Icon>,
    pub icon_only: bool,
    pub selected: bool,
    pub boxed: bool,
}

impl<'a> ChromeButton<'a> {
    pub fn icon(label: &'a str, glyph: Icon) -> Self {
        Self {
            label,
            glyph: Some(glyph),
            icon_only: true,
            selected: false,
            boxed: false,
        }
    }

    pub fn labeled(label: &'a str, glyph: Option<Icon>) -> Self {
        Self {
            label,
            glyph,
            icon_only: false,
            selected: false,
            boxed: false,
        }
    }

    pub fn show(self, ui: &mut Ui, rect: Rect, auto_id: impl egui::AsIdSalt) -> Response {
        let response = ui
            .interact(rect, ui.scope_id().with(auto_id), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, self.label));
        let p = ui.painter();
        let fill = if response.is_pointer_button_down_on() {
            ACTIVE
        } else if response.hovered() {
            HOVER
        } else if self.selected {
            if matches!(self.glyph, Some(Icon::Folder | Icon::List)) {
                SELECTED
            } else {
                ACTIVE
            }
        } else if self.boxed {
            CONTROL
        } else {
            Color32::TRANSPARENT
        };
        p.rect_filled(rect, 5., fill);
        if self.boxed || response.has_focus() {
            p.rect_stroke(
                rect,
                5.,
                Stroke::new(1., if response.has_focus() { DIM } else { DIVIDER }),
                egui::StrokeKind::Inside,
            );
        }
        let ink = if self.selected { ACCENT } else { SECONDARY };
        if let Some(glyph) = self.glyph {
            let center = if self.icon_only {
                rect.center()
            } else {
                pos2(rect.left() + 13., rect.center().y)
            };
            icon(p, center, glyph, ink, self.selected);
        }
        if !self.icon_only {
            let mut label = rect;
            label.min.x += if self.glyph.is_some() { 27. } else { 7. };
            label.max.x -= 5.0;
            fitted_text(
                p,
                label,
                self.label,
                false,
                12.5,
                if self.selected && self.glyph.is_some() {
                    TEXT
                } else if self.selected {
                    ACCENT
                } else {
                    SECONDARY
                },
            );
        }
        response
    }
}

pub fn time(seconds: f64, padded: bool) -> String {
    let centis = (seconds * 100.0).round().max(0.0) as u64;
    let (m, s, fraction) = (centis / 6000, centis / 100 % 60, centis % 100);
    if padded {
        format!("{m:02}:{s:02}.{fraction:02}")
    } else {
        format!("{m}:{s:02}.{fraction:02}")
    }
}
