use eframe::egui::{
    self, Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Painter, Pos2, Rect,
    Response, Shape, Stroke, Ui, pos2, vec2,
};
use egui::epaint::text::{FontTweak, FontsView, VariationCoords};
use egui::text::{LayoutJob, TextFormat};
use std::{ops::Range, sync::Arc};

use crate::palettes::{COBALT, COBALT_OLED, GRAPHITE, INK, NOCTURNE, Palette, SNOW};
pub const CONTROL_HEIGHT: f32 = 32.;
pub const CONTROL_GAP: f32 = 8.;
const BUTTON_TEXT: f32 = 13.;
const POPUP_SECONDS: f32 = 0.085;

pub fn vertical_rows(
    ui: &Ui,
    id: &str,
    height: f32,
    row_height: f32,
    reveal: Option<usize>,
) -> egui::ScrollArea {
    let area = egui::ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink([false, false])
        .max_height(height);
    let Some(row) = reveal else {
        return area;
    };
    let id = ui.make_persistent_id(egui::IdSalt::new(id));
    let state = egui::scroll_area::State::load(ui.ctx(), id).unwrap_or_default();
    let offset = state.clamped_offset().y;
    let top = row as f32 * (row_height + ui.spacing().item_spacing.y);
    let next = offset.min(top).max(top + row_height - height);
    if next == offset && state.velocity().y == 0. && state.overscroll().y == 0. {
        return area;
    }
    // A reveal can target rows beyond the scroll bounds from the previous frame.
    egui::scroll_area::State::default().store(ui.ctx(), id);
    area.vertical_scroll_offset(next)
}

#[derive(Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Theme {
    #[default]
    Cobalt,
    CobaltOled,
    Nocturne,
    Ink,
    Graphite,
    Snow,
}

impl Theme {
    pub const ALL: [Self; 6] = [
        Self::Cobalt,
        Self::CobaltOled,
        Self::Nocturne,
        Self::Ink,
        Self::Graphite,
        Self::Snow,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Cobalt => "Cobalt",
            Self::CobaltOled => "Cobalt OLED",
            Self::Nocturne => "Nocturne",
            Self::Ink => "Monospace Ink",
            Self::Graphite => "Graphite",
            Self::Snow => "Monospace Snow",
        }
    }

    pub fn palette(self) -> &'static Palette {
        match self {
            Self::Cobalt => &COBALT,
            Self::CobaltOled => &COBALT_OLED,
            Self::Nocturne => &NOCTURNE,
            Self::Ink => &INK,
            Self::Graphite => &GRAPHITE,
            Self::Snow => &SNOW,
        }
    }
}

pub fn palette(ctx: &egui::Context) -> &'static Palette {
    ctx.data(|data| data.get_temp::<Theme>(egui::Id::unique("Sift theme")))
        .unwrap_or_default()
        .palette()
}

pub fn setup(ctx: &egui::Context) {
    let system_font = if cfg!(target_os = "macos") {
        std::fs::read("/System/Library/Fonts/SFNS.ttf").ok()
    } else if cfg!(target_os = "windows") {
        std::env::var_os("WINDIR").and_then(|dir| {
            std::fs::read(std::path::PathBuf::from(dir).join("Fonts/segoeui.ttf")).ok()
        })
    } else {
        None
    };
    if let Some(font) = system_font {
        let mut fonts = FontDefinitions::default();
        let system = FontData::from_owned(font);
        let system = if cfg!(target_os = "macos") {
            system.tweak(FontTweak {
                coords: VariationCoords::new([(b"opsz", 17.)]),
                ..Default::default()
            })
        } else {
            system
        };
        fonts
            .font_data
            .insert("System UI".into(), std::sync::Arc::new(system));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "System UI".into());
        ctx.set_fonts(fonts);
    }
}

pub fn apply_theme(ctx: &egui::Context, theme: Theme) {
    let colors = theme.palette();
    ctx.data_mut(|data| data.insert_temp(egui::Id::unique("Sift theme"), theme));
    let system = if theme == Theme::Snow {
        egui::Theme::Light
    } else {
        egui::Theme::Dark
    };
    ctx.set_theme(system);
    let motion = crate::workspace::wants_motion();
    ctx.style_mut_of(system, |style| {
        style.animation_time = if motion { POPUP_SECONDS } else { f32::EPSILON };
        style.spacing.item_spacing = vec2(0., 0.);
        style.spacing.menu_margin = 10.into();
        style.spacing.scroll.bar_width = 8.0;
        style.spacing.scroll.bar_inner_margin = 0.0;
        style.spacing.scroll.bar_outer_margin = 0.0;
        style.visuals.panel_fill = colors.results;
        style.visuals.extreme_bg_color = colors.field;
        style.visuals.window_fill = colors.control;
        style.visuals.window_stroke = Stroke::new(1.0, colors.divider);
        style.visuals.menu_corner_radius = 8.into();
        style.visuals.widgets.inactive.bg_fill = colors.control;
        style.visuals.widgets.inactive.weak_bg_fill = colors.control;
        style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, colors.divider);
        style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, colors.secondary);
        style.visuals.widgets.hovered.bg_fill = colors.hover;
        style.visuals.widgets.hovered.weak_bg_fill = colors.hover;
        style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, colors.divider);
        style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, colors.text);
        style.visuals.widgets.active.bg_fill = colors.active;
        style.visuals.widgets.active.weak_bg_fill = colors.active;
        style.visuals.widgets.active.bg_stroke = Stroke::new(1.0, colors.divider);
        style.visuals.widgets.active.fg_stroke = Stroke::new(1.0, colors.accent);
        style.visuals.selection.bg_fill = colors.active;
        style.visuals.override_text_color = Some(colors.text);
    });
}

pub fn text(p: &Painter, position: Pos2, align: Align2, label: &str, size: f32, ink: Color32) {
    let galley = value_galley(p, label, size, ink);
    p.galley(align.anchor_size(position, galley.size()).min, galley, ink);
}

pub fn value_galley(p: &Painter, label: &str, size: f32, ink: Color32) -> Arc<egui::Galley> {
    p.layout_job(value_label(p, label, size, ink))
}

pub fn value_label(p: &Painter, label: &str, size: f32, ink: Color32) -> LayoutJob {
    label_job(
        p,
        label,
        TextFormat::simple(FontId::proportional(size), ink),
    )
}

fn label_job(p: &Painter, label: &str, format: TextFormat) -> LayoutJob {
    if label.bytes().any(|byte| byte.is_ascii_digit()) {
        p.fonts_mut(|fonts| tabular_job(fonts, label, format))
    } else {
        LayoutJob::single_section(label.to_owned(), format)
    }
}

fn tabular_job(fonts: &mut FontsView<'_>, label: &str, format: TextFormat) -> LayoutJob {
    let widths = std::array::from_fn::<_, 10, _>(|digit| {
        let digit = char::from(b'0' + digit as u8);
        if format.coords.as_ref().is_empty() {
            fonts.glyph_width(&format.font_id, digit)
        } else {
            fonts
                .layout_job(LayoutJob::single_section(digit.to_string(), format.clone()))
                .size()
                .x
        }
    });
    let digit_width = widths.into_iter().fold(0., f32::max);
    let mut job = LayoutJob::default();
    let mut start = 0;
    let mut trailing = 0.;
    for (index, digit) in label
        .bytes()
        .enumerate()
        .filter(|(_, byte)| byte.is_ascii_digit())
    {
        if start < index {
            job.append(&label[start..index], trailing, format.clone());
            trailing = 0.;
        }
        let inset = (digit_width - widths[usize::from(digit - b'0')]) / 2.;
        start = index + 1;
        job.append(&label[index..start], trailing + inset, format.clone());
        trailing = inset;
    }
    job.append(&label[start..], trailing, format);
    job
}

pub fn byte_size(bytes: u64) -> String {
    let mut value = bytes as f64;
    for unit in ["B", "KB", "MB", "GB", "TB"] {
        if value < 1024. || unit == "TB" {
            return if unit != "B" && value < 10. {
                format!("{value:.1} {unit}")
            } else {
                format!("{value:.0} {unit}")
            };
        }
        value /= 1024.;
    }
    format!("{bytes} B")
}

pub trait PopupMotion {
    fn show_animated<R>(self, content: impl FnOnce(&mut Ui) -> R)
    -> Option<egui::InnerResponse<R>>;
}

impl PopupMotion for egui::Popup<'_> {
    fn show_animated<R>(
        self,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> Option<egui::InnerResponse<R>> {
        let anchor = self.get_anchor_rect();
        let result = self.show(content)?;
        #[cfg(feature = "screenshot")]
        crate::screenshot::track_popup(&result.response);
        let opens_above =
            anchor.is_some_and(|anchor| result.response.rect.center().y < anchor.center().y);
        animate_popup(
            &result.response,
            vec2(0., if opens_above { 4. } else { -4. }),
        );
        Some(result)
    }
}

pub fn submenu<R>(
    ui: &Ui,
    anchor: &Response,
    content: impl FnOnce(&mut Ui) -> R,
) -> Option<egui::InnerResponse<R>> {
    let result = egui::menu::SubMenu::new().show(ui, anchor, content)?;
    let opens_left = result.response.rect.center().x < anchor.rect.center().x;
    animate_popup(
        &result.response,
        vec2(if opens_left { 5. } else { -5. }, 0.),
    );
    Some(result)
}

fn animate_popup(response: &Response, offset: egui::Vec2) {
    let ctx = &response.ctx;
    let duration = ctx.global_style().animation_time;
    if duration <= f32::EPSILON {
        return;
    }
    let layer = response.layer_id;
    if let Some(started) =
        egui::AreaState::load(ctx, layer.id).and_then(|state| state.last_became_visible_at)
    {
        let age = ctx.input(|input| (input.time - started) as f32 + input.predicted_dt * 0.5);
        let remaining = (1. - age / duration).clamp(0., 1.);
        if remaining > 0. {
            ctx.transform_layer_shapes_after_rounding(
                layer,
                egui::emath::TSTransform::from_translation(offset * remaining.powi(2)),
            );
            ctx.request_repaint();
        }
    }
}

pub fn text_field(
    ui: &mut Ui,
    text: &mut String,
    hint: &str,
    size: egui::Vec2,
    align: Align2,
) -> Response {
    let colors = palette(ui.ctx());
    ui.scope(|ui| {
        let background = ui.painter().add(egui::Shape::Noop);
        let mut layout = |ui: &Ui, value: &dyn egui::TextBuffer, wrap_width| {
            let mut job = value_label(ui.painter(), value.as_str(), 13., Color32::PLACEHOLDER);
            job.wrap.max_width = wrap_width;
            ui.painter().layout_job(job)
        };
        let response = ui.add_sized(
            size,
            egui::TextEdit::singleline(text)
                .hint_text(value_label(ui.painter(), hint, 13., colors.muted))
                .font(FontId::proportional(13.))
                .layouter(&mut layout)
                .align(align)
                .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(8, 0))),
        );
        let fill = field_fill(colors, response.has_focus(), response.hovered());
        ui.painter().set(
            background,
            egui::Shape::rect_filled(response.rect, 6., fill),
        );
        response
    })
    .inner
}

pub fn field_fill(colors: &Palette, focused: bool, hovered: bool) -> Color32 {
    let tint = if focused {
        0.055
    } else if hovered {
        0.025
    } else {
        0.
    };
    colors.field.lerp_to_gamma(colors.text, tint)
}

/// A menu row with a check mark, `label` and a muted `detail` line beneath it. Returns true
/// when the user toggles it. A disabled row shows its state but cannot change.
pub fn check_row(ui: &mut Ui, label: &str, detail: &str, checked: bool, enabled: bool) -> bool {
    let colors = palette(ui.ctx());
    let (_, row) = ui.allocate_space(vec2(ui.available_width(), 42.));
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let response = ui.interact(row, ui.scope_id().with(("check row", label)), sense);
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, checked, label));
    let response = if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    };
    let p = ui.painter();
    if enabled && (response.hovered() || response.has_focus()) {
        p.rect_filled(row, 5., colors.hover);
    }
    let ink = if enabled { colors.text } else { colors.muted };
    let mark = pos2(row.left() + 15., row.top() + 13.);
    if checked {
        let tick = [
            mark + vec2(-4.5, 0.),
            mark + vec2(-1.5, 3.5),
            mark + vec2(4.5, -3.5),
        ];
        p.add(egui::Shape::line(tick.to_vec(), Stroke::new(1.4, ink)));
    }
    text(
        p,
        pos2(row.left() + 32., mark.y),
        Align2::LEFT_CENTER,
        label,
        14.,
        ink,
    );
    text(
        p,
        pos2(row.left() + 32., row.top() + 30.),
        Align2::LEFT_CENTER,
        detail,
        12.,
        colors.muted,
    );
    response.clicked()
}

/// The width a labeled `switch` needs for `label`.
pub fn switch_width(p: &Painter, label: &str) -> f32 {
    (value_galley(p, label, 11., Color32::WHITE).size().x + 30.).ceil()
}

pub fn switch(ui: &mut Ui, region: Rect, label: &str, checked: bool, show_label: bool) -> bool {
    let colors = palette(ui.ctx());
    let response = ui
        .interact(region, ui.scope_id().with(label), egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, checked, label));
    let track = if show_label {
        vec2(17., 9.)
    } else {
        vec2(34., 19.)
    };
    let center = region.left_center() + vec2(if show_label { 11. } else { track.x / 2. }, 0.);
    let fill = if checked {
        colors.accent_fill
    } else {
        colors.dim
    };
    ui.painter().rect_filled(
        Rect::from_center_size(center, track),
        track.y / 2.,
        if response.hovered() {
            fill.lerp_to_gamma(colors.text, 0.14)
        } else {
            fill
        },
    );
    let offset = track.x / 2. - track.y / 2.;
    ui.painter().circle_filled(
        center + vec2(if checked { offset } else { -offset }, 0.),
        track.y / 2. - 2.,
        Color32::WHITE,
    );
    if show_label {
        text(
            ui.painter(),
            region.left_center() + vec2(24., 0.),
            Align2::LEFT_CENTER,
            label,
            11.,
            if checked || response.hovered() {
                colors.accent
            } else {
                colors.secondary
            },
        );
    }
    response.clicked()
}

/// A segmented control sized to its labels. Returns the chosen value.
pub fn segmented<T: Copy + PartialEq>(ui: &mut Ui, value: T, options: &[(T, &str)]) -> T {
    segmented_in(ui, None, value, options)
}

/// A segmented control that fills the available width. Returns the chosen value.
pub fn segmented_full<T: Copy + PartialEq>(ui: &mut Ui, value: T, options: &[(T, &str)]) -> T {
    let width = ui.available_width();
    segmented_in(ui, Some(width), value, options)
}

const SEGMENT_PADDING: f32 = 2.;
const SEGMENT_HEIGHT: f32 = 24.;
const SEGMENT_TEXT: f32 = 13.;

fn segmented_in<T: Copy + PartialEq>(
    ui: &mut Ui,
    width: Option<f32>,
    value: T,
    options: &[(T, &str)],
) -> T {
    let colors = palette(ui.ctx());
    let inset = 1. + SEGMENT_PADDING;
    let gaps = SEGMENT_PADDING * options.len().saturating_sub(1) as f32;
    let natural: Vec<f32> = options
        .iter()
        .map(|(_, label)| {
            ui.painter()
                .layout_no_wrap(
                    (*label).to_owned(),
                    FontId::proportional(SEGMENT_TEXT),
                    colors.text,
                )
                .size()
                .x
                + 16.
        })
        .collect();
    let content: f32 = natural.iter().sum();
    let track_width = width
        .unwrap_or(content + gaps + inset * 2.)
        .min(ui.available_width());
    let spare = (track_width - inset * 2. - gaps - content) / options.len().max(1) as f32;
    let (_, track) = ui.allocate_space(vec2(track_width, SEGMENT_HEIGHT + inset * 2.));
    let p = ui.painter();
    p.rect_filled(track, 7., colors.field);
    p.rect_stroke(
        track,
        7.,
        Stroke::new(1., colors.divider),
        egui::StrokeKind::Inside,
    );
    let mut x = track.left() + inset;
    let mut selection = value;
    for ((option, label), natural) in options.iter().zip(natural) {
        let rect = Rect::from_min_size(
            egui::pos2(x, track.top() + inset),
            vec2((natural + spare).max(1.), SEGMENT_HEIGHT),
        );
        x = rect.right() + SEGMENT_PADDING;
        let response = hit(ui, rect, ui.scope_id().with(("segment", *label)), label);
        let selected = *option == value;
        let p = ui.painter();
        if selected {
            p.rect_filled(rect, 5., colors.active);
        }
        if response.has_focus() {
            p.rect_stroke(
                rect,
                5.,
                Stroke::new(1., colors.focus),
                egui::StrokeKind::Inside,
            );
        }
        let ink = if selected {
            colors.accent
        } else if response.hovered() {
            colors.text
        } else {
            colors.secondary
        };
        text(
            p,
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            SEGMENT_TEXT,
            ink,
        );
        if response.clicked() {
            selection = *option;
        }
    }
    selection
}

/// A count in a filled circle centered just inside `corner`, the top-right corner of the
/// button it counts for. Draws nothing for zero.
pub fn count_badge(p: &Painter, corner: Pos2, count: usize) {
    if count == 0 {
        return;
    }
    let colors = palette(p.ctx());
    let label = count.to_string();
    let galley = p.layout_no_wrap(label, FontId::proportional(11.), colors.on_accent_fill);
    let size = vec2((galley.size().x + 8.).max(16.), 16.);
    let badge = Rect::from_center_size(corner + vec2(-2., 2.), size);
    p.rect_filled(badge, 8., colors.accent_fill);
    p.galley(
        badge.center() - galley.size() / 2.,
        galley,
        colors.on_accent_fill,
    );
}

/// The distance from the top of a line of text to the middle of its capital letters, so
/// text can be centered on what the eye reads rather than on the line height.
fn cap_center(p: &Painter, size: f32) -> f32 {
    let galley = p.layout_no_wrap("H".to_owned(), FontId::proportional(size), Color32::WHITE);
    galley.mesh_bounds.center().y
}

/// A part of a filter chip in the search field: the label with the filter's icon, or the
/// remove button when `label` is `None`. Drawn in the accent color, as active filters are.
pub fn chip_button(
    ui: &mut Ui,
    rect: Rect,
    label: Option<&str>,
    glyph: Icon,
    id: impl egui::AsIdSalt,
) -> Response {
    let colors = palette(ui.ctx());
    let response = hit(
        ui,
        rect,
        ui.scope_id().with(id),
        label.unwrap_or("Remove filter"),
    );
    let p = ui.painter();
    if response.hovered() || response.has_focus() {
        p.rect_filled(rect, 4., colors.pressed);
    }
    match label {
        Some(label) => {
            icon(
                p,
                rect.left_center() + vec2(15., 0.),
                glyph,
                colors.accent,
                false,
            );
            let text_rect = Rect::from_min_max(rect.min + vec2(29., 0.), rect.max - vec2(6., 0.));
            let job = value_label(p, label, SEGMENT_TEXT, colors.accent);
            let galley = p.layout_job(job);
            let top = rect.center().y - cap_center(p, SEGMENT_TEXT);
            p.with_clip_rect(text_rect)
                .galley(pos2(text_rect.left(), top), galley, colors.accent);
        }
        None => icon(p, rect.center(), glyph, colors.accent, false),
    }
    response
}

pub fn choice_tile(
    ui: &Ui,
    rect: Rect,
    label: &str,
    detail: Option<&str>,
    selected: bool,
    emphasized: bool,
) -> Response {
    let response = hit(ui, rect, ui.scope_id().with(label), label);
    let colors = palette(ui.ctx());
    let painter = ui.painter();
    let hot = response.hovered() || response.has_focus();
    painter.rect_filled(
        rect,
        5.,
        if selected {
            colors.active
        } else if hot {
            colors.hover
        } else {
            colors.control
        },
    );
    painter.rect_stroke(
        rect,
        5.,
        Stroke::new(
            1.,
            if selected {
                colors.accent
            } else {
                colors.divider
            },
        ),
        egui::StrokeKind::Inside,
    );
    let ink = if selected {
        colors.accent
    } else if hot {
        colors.text
    } else if emphasized {
        colors.secondary
    } else {
        colors.muted
    };
    text(
        painter,
        rect.center() - vec2(0., if detail.is_some() { 4. } else { 0. }),
        Align2::CENTER_CENTER,
        label,
        11.5,
        ink,
    );
    if let Some(detail) = detail {
        text(
            painter,
            rect.center() + vec2(0., 8.),
            Align2::CENTER_CENTER,
            detail,
            9.,
            colors.muted,
        );
    }
    response
}

pub fn dialog_header(ui: &mut Ui, title: &str) -> bool {
    let colors = palette(ui.ctx());
    let (_, header) = ui.allocate_space(vec2(ui.available_width(), 44.));
    let title_pos = header.left_center() + vec2(16., 0.);
    heading(
        ui.painter(),
        title_pos,
        Align2::LEFT_CENTER,
        title,
        15.,
        colors.text,
    );
    ui.painter().hline(
        header.x_range(),
        header.bottom() - 0.5,
        Stroke::new(1., colors.divider),
    );
    let close = Rect::from_center_size(header.right_center() - vec2(26., 0.), vec2(26., 26.));
    ChromeButton::icon("Close", Icon::Close)
        .show(ui, close, "dialog close")
        .clicked()
}

pub fn dialog(ctx: &egui::Context, title: &str) -> egui::Modal {
    let colors = palette(ctx);
    egui::Modal::new(egui::Id::unique(title)).frame(
        egui::Frame::window(&ctx.style_of(ctx.theme()))
            .fill(colors.raised)
            .stroke(Stroke::new(1., colors.divider))
            .corner_radius(10.)
            .inner_margin(0),
    )
}

pub fn disclosure(ui: &mut Ui, label: &str, body: impl FnOnce(&mut Ui)) {
    let id = ui.make_persistent_id(label);
    let mut state =
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
    let chevron = if state.is_open() {
        Icon::Down
    } else {
        Icon::Right
    };
    if ChromeButton::labeled(label, Some(chevron))
        .add(ui)
        .clicked()
    {
        state.toggle(ui);
    }
    state.show_body_unindented(ui, |ui| {
        ui.add_space(6.);
        body(ui);
    });
}

pub fn dialog_actions(ui: &mut Ui, primary: ChromeButton<'_>, secondary: &str) -> (bool, bool) {
    action_row(ui, primary, true, secondary)
}

fn action_row(
    ui: &mut Ui,
    primary: ChromeButton<'_>,
    primary_enabled: bool,
    secondary: &str,
) -> (bool, bool) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 8.;
        let apply = primary.add_enabled(ui, primary_enabled).clicked();
        let cancel = ChromeButton::action(secondary, ButtonStyle::Secondary)
            .add(ui)
            .clicked();
        (cancel, apply)
    })
    .inner
}

pub fn confirm(ctx: &egui::Context, title: &str, message: &str, action: &str) -> (bool, bool) {
    confirm_with(ctx, title, action, true, |ui| {
        ui.label(message);
    })
}

/// A confirmation dialog with `body` above its buttons. The action button stays disabled
/// until `ready`. Returns `(close, confirm)`.
pub fn confirm_with(
    ctx: &egui::Context,
    title: &str,
    action: &str,
    ready: bool,
    body: impl FnOnce(&mut Ui),
) -> (bool, bool) {
    let response = dialog(ctx, title).show(ctx, |ui| {
        ui.set_width((ctx.content_rect().width() - 32.).min(440.));
        let close = dialog_header(ui, title);
        let (cancel, apply) = egui::Frame::NONE
            .inner_margin(16)
            .show(ui, |ui| {
                body(ui);
                ui.add_space(16.);
                action_row(
                    ui,
                    ChromeButton::action(action, ButtonStyle::Destructive),
                    ready,
                    "Cancel",
                )
            })
            .inner;
        (close || cancel, apply)
    });
    (
        response.inner.0 || response.should_close(),
        response.inner.1,
    )
}
pub fn heading(p: &Painter, position: Pos2, align: Align2, label: &str, size: f32, ink: Color32) {
    let galley = p.layout_job(LayoutJob::single_section(
        label.to_owned(),
        heading_format(size, ink),
    ));
    p.galley(align.anchor_size(position, galley.size()).min, galley, ink);
}

pub fn heading_label(ui: &mut Ui, label: &str, size: f32) {
    let colors = palette(ui.ctx());
    let painter = ui.painter();
    let galley = painter.layout_job(label_job(painter, label, heading_format(size, colors.text)));
    let (_, rect) = ui.allocate_space(galley.size());
    ui.painter().galley(rect.min, galley, colors.text);
}

pub fn heading_format(size: f32, ink: Color32) -> TextFormat {
    TextFormat {
        coords: VariationCoords::new([(b"wght", 650.), (b"opsz", size.max(17.))]),
        ..TextFormat::simple(FontId::proportional(size), ink)
    }
}

pub fn fitted_text(p: &Painter, rect: Rect, name: &str, filename: bool, size: f32, ink: Color32) {
    if filename {
        fitted_filename(p, rect, name, size, ink, &[]);
    } else {
        paint_fitted(p, rect, value_label(p, name, size, ink), ink);
    }
}

pub fn fitted_heading(p: &Painter, rect: Rect, label: &str, size: f32, ink: Color32) {
    let format = TextFormat {
        coords: VariationCoords::new([(b"wght", 600.), (b"opsz", 17.)]),
        ..TextFormat::simple(FontId::proportional(size), ink)
    };
    paint_fitted(
        p,
        rect,
        LayoutJob::single_section(label.to_owned(), format),
        ink,
    );
}

pub fn fitted_filename(
    p: &Painter,
    rect: Rect,
    name: &str,
    size: f32,
    ink: Color32,
    matches: &[Range<usize>],
) {
    let format = TextFormat::simple(FontId::proportional(size), ink);
    paint_fitted(
        p,
        rect,
        filename_job(name, format, palette(p.ctx()), matches),
        ink,
    );
}

pub fn filename_heading(p: &Painter, rect: Rect, name: &str) -> f32 {
    let colors = palette(p.ctx());
    let format = heading_format(14., colors.text);
    let width = p
        .layout_job(LayoutJob::single_section(name.to_owned(), format.clone()))
        .size()
        .x
        .ceil()
        + 2.;
    let rect = Rect::from_min_size(rect.min, vec2(width.min(rect.width()), rect.height()));
    paint_fitted(
        p,
        rect,
        filename_job(name, format, colors, &[]),
        colors.text,
    );
    rect.width()
}

fn filename_job(
    name: &str,
    format: TextFormat,
    colors: &Palette,
    matches: &[Range<usize>],
) -> LayoutJob {
    let extension_start = name
        .rfind('.')
        .filter(|&start| start > 0)
        .unwrap_or(name.len());
    let extension = TextFormat {
        color: colors.dim,
        ..format.clone()
    };
    let matched = TextFormat {
        color: colors.selected_text,
        background: colors.focus.gamma_multiply(0.34),
        background_corner_radius: 2.into(),
        ..format.clone()
    };
    let append_unmatched = |job: &mut LayoutJob, start, end| {
        let boundary = extension_start.clamp(start, end);
        if start < boundary {
            job.append(&name[start..boundary], 0., format.clone());
        }
        if boundary < end {
            job.append(&name[boundary..end], 0., extension.clone());
        }
    };
    let mut job = LayoutJob::default();
    let mut start = 0;
    for hit in matches {
        append_unmatched(&mut job, start, hit.start);
        job.append(&name[hit.clone()], 0., matched.clone());
        start = hit.end;
    }
    append_unmatched(&mut job, start, name.len());
    job
}

fn paint_fitted(p: &Painter, rect: Rect, mut job: LayoutJob, ink: Color32) {
    if rect.width() <= 0. {
        return;
    }
    job.wrap.max_width = rect.width();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = p.layout_job(job);
    p.with_clip_rect(rect).galley(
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
    FolderOpen,
    List,
    Search,
    Star,
    Plus,
    Up,
    Down,
    Right,
    Restart,
    History,
    Info,
    Repeat,
    Volume,
    More,
    Filters,
    Activity,
    ExpandView,
    CompactView,
    Gear,
    Close,
    Tag,
    Tempo,
    Spectrum,
    Music,
    Shape,
    Inspector,
    Download,
    Open,
    Link,
    Text,
    Eye,
    EyeOff,
    Dice,
    Trash,
}

pub fn icon(p: &Painter, c: Pos2, icon: Icon, ink: Color32, filled: bool) {
    icon_turned(p, c, icon, ink, filled, 0.);
}

/// Draws `icon` rotated clockwise by `turn` full turns around its center.
pub fn icon_turned(p: &Painter, c: Pos2, icon: Icon, ink: Color32, filled: bool, turn: f32) {
    let (sin, cos) = (std::f32::consts::TAU * turn).sin_cos();
    let at = |x: f32, y: f32| c + vec2(x * cos - y * sin, x * sin + y * cos);
    let line = Stroke::new(1.1, ink);
    let poly = |points: &[(f32, f32)]| {
        p.add(Shape::line(
            points.iter().map(|&(x, y)| at(x, y)).collect(),
            line,
        ));
    };
    match icon {
        Icon::Spectrum => {
            for (x, height) in [(-5., 3.), (-2.5, 6.), (0., 4.), (2.5, 5.), (5., 2.)] {
                p.line_segment([at(x, 5.), at(x, 5. - height * 1.5)], line);
            }
        }
        Icon::Up => {
            poly(&[(-4., -1.), (0., -5.), (4., -1.)]);
            p.line_segment([at(0., -5.), at(0., 5.)], line);
        }
        Icon::Download => {
            poly(&[(-6., 1.), (-6., 6.), (6., 6.), (6., 1.)]);
            poly(&[(-3., -1.), (0., 2.), (3., -1.)]);
            p.line_segment([at(0., -6.), at(0., 2.)], line);
        }
        Icon::Open => {
            poly(&[(0., -5.), (-5., -5.), (-5., 5.), (5., 5.), (5., 0.)]);
            poly(&[(1., -6.), (6., -6.), (6., -1.)]);
            p.line_segment([at(0., 0.), at(6., -6.)], line);
        }
        Icon::Link => {
            poly(&[
                (-2., 0.),
                (1., -4.),
                (4., -5.),
                (6., -3.),
                (5., 0.),
                (3., 2.),
            ]);
            poly(&[
                (2., 0.),
                (-1., 4.),
                (-4., 5.),
                (-6., 3.),
                (-5., 0.),
                (-3., -2.),
            ]);
        }
        Icon::Text => {
            poly(&[(-5., -4.), (5., -4.), (5., 4.), (-5., 4.), (-5., -4.)]);
            p.line_segment([at(0., -6.), at(0., 6.)], line);
        }
        Icon::Eye | Icon::EyeOff => {
            poly(&[
                (-7., 0.),
                (-4., -3.6),
                (0., -5.),
                (4., -3.6),
                (7., 0.),
                (4., 3.6),
                (0., 5.),
                (-4., 3.6),
                (-7., 0.),
            ]);
            p.circle_stroke(c, 2.2, line);
            if matches!(icon, Icon::EyeOff) {
                p.line_segment([at(-6., 6.), at(6., -6.)], line);
            }
        }
        Icon::Dice => {
            let mut outline = Vec::new();
            for (corner_x, corner_y, start) in [
                (3.5, 3.5, 0.),
                (-3.5, 3.5, 90.),
                (-3.5, -3.5, 180.),
                (3.5, -3.5, 270.),
            ] {
                for step in 0..=4 {
                    let angle = (start + 22.5 * step as f32).to_radians();
                    outline.push(at(corner_x + 3. * angle.cos(), corner_y + 3. * angle.sin()));
                }
            }
            outline.push(outline[0]);
            p.add(Shape::line(outline, line));
            for (x, y) in [(-3.4, -3.4), (3.4, -3.4), (0., 0.), (-3.4, 3.4), (3.4, 3.4)] {
                p.circle_filled(at(x, y), 1.1, ink);
            }
        }
        Icon::Trash => {
            p.line_segment([at(-6., -3.5), at(6., -3.5)], line);
            poly(&[(-2., -3.5), (-2., -6.), (2., -6.), (2., -3.5)]);
            poly(&[(-4.8, -3.5), (-4., 6.), (4., 6.), (4.8, -3.5)]);
            p.line_segment([at(-1.6, -1.), at(-1.6, 3.5)], line);
            p.line_segment([at(1.6, -1.), at(1.6, 3.5)], line);
        }
        Icon::Inspector => {
            p.rect_stroke(
                Rect::from_min_max(at(-6., -5.), at(6., 5.)),
                0.8,
                line,
                egui::StrokeKind::Inside,
            );
            p.line_segment([at(2., -4.5), at(2., 4.5)], line);
        }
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
        Icon::FolderOpen => {
            poly(&[
                (-6., 4.),
                (-6., -4.),
                (-1., -4.),
                (1., -2.),
                (6., -2.),
                (6., -1.),
            ]);
            poly(&[(-6., 4.), (-3., -0.5), (7., -0.5), (4., 4.), (-6., 4.)]);
        }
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
        Icon::Down => poly(&[(-4., -2.), (0., 2.), (4., -2.)]),
        Icon::Right => poly(&[(-2., -4.), (2., 0.), (-2., 4.)]),
        Icon::Close => {
            poly(&[(-4., -4.), (4., 4.)]);
            poly(&[(4., -4.), (-4., 4.)]);
        }
        Icon::Tag => {
            poly(&[
                (-6., -6.),
                (0., -6.),
                (6., 0.),
                (0., 6.),
                (-6., 0.),
                (-6., -6.),
            ]);
            p.circle_filled(at(-3.2, -3.2), 0.9, ink);
        }
        Icon::Tempo => {
            poly(&[(-6., 6.), (6., 6.), (1., -6.), (-2., -6.), (-6., 6.)]);
            poly(&[(-2., 2.), (6., -4.)]);
        }
        Icon::Music => {
            poly(&[(-2., 4.), (-2., -4.), (5., -6.), (5., 1.)]);
            p.circle_stroke(at(-4., 4.), 2., line);
            p.circle_stroke(at(3., 1.), 2., line);
        }
        Icon::Shape => {
            poly(&[(-7., 4.), (-3., -4.), (1., 4.), (-7., 4.)]);
            p.circle_stroke(at(4., -3.), 2.5, line);
            poly(&[(2., 2.), (7., 2.), (7., 6.), (2., 6.), (2., 2.)]);
        }
        Icon::Gear => {
            p.circle_stroke(c, 2.4, line);
            let points = (0..24)
                .map(|i| {
                    let angle = std::f32::consts::TAU * i as f32 / 24.;
                    let radius = if i % 4 < 2 { 6.7 } else { 5.2 };
                    at(angle.cos() * radius, angle.sin() * radius)
                })
                .collect::<Vec<_>>();
            p.add(Shape::closed_line(points, line));
        }
        Icon::ExpandView | Icon::CompactView => {
            for x in [-1., 1.] {
                for y in [-1., 1.] {
                    if matches!(icon, Icon::ExpandView) {
                        poly(&[(2. * x, 5. * y), (5. * x, 5. * y), (5. * x, 2. * y)]);
                    } else {
                        poly(&[(2. * x, 5. * y), (2. * x, 2. * y), (5. * x, 2. * y)]);
                    }
                    poly(&[(2. * x, 2. * y), (5. * x, 5. * y)]);
                }
            }
        }
        Icon::Repeat => {
            for direction in [-1_f32, 1.] {
                let points = |x, y| (direction * x, direction * y);
                poly(&[
                    points(-5.5, 0.),
                    points(-5.5, -2.),
                    points(-4., -3.5),
                    points(5.5, -3.5),
                ]);
                poly(&[points(3., -6.), points(5.5, -3.5), points(3., -1.)]);
            }
        }
        Icon::Restart => {
            p.line_segment([at(-4.5, -5.), at(-4.5, 5.)], line);
            poly(&[(3.5, -4.5), (-1., 0.), (3.5, 4.5)]);
        }
        Icon::History => {
            p.circle_stroke(c, 5.5, line);
            poly(&[(0., -3.), (0., 0.), (2.5, 1.5)]);
        }
        Icon::Info => {
            p.circle_stroke(c, 6., line);
            p.circle_filled(at(0., -2.5), 0.75, ink);
            poly(&[(0., -0.5), (0., 3.)]);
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonStyle {
    Plain,
    Field,
    Secondary,
    Primary,
    Destructive,
}

pub struct ChromeButton<'a> {
    pub label: &'a str,
    pub glyph: Option<Icon>,
    pub glyph_ink: Option<Color32>,
    /// Overrides the label color, such as red for a menu item that deletes.
    pub label_ink: Option<Color32>,
    pub icon_only: bool,
    pub selected: bool,
    pub style: ButtonStyle,
    pub trailing: Option<Icon>,
    /// Clockwise rotation of the glyph in full turns.
    pub turn: f32,
}

impl<'a> ChromeButton<'a> {
    pub fn icon(label: &'a str, glyph: Icon) -> Self {
        Self {
            label,
            glyph: Some(glyph),
            glyph_ink: None,
            label_ink: None,
            icon_only: true,
            selected: false,
            style: ButtonStyle::Plain,
            trailing: None,
            turn: 0.,
        }
    }

    pub fn labeled(label: &'a str, glyph: Option<Icon>) -> Self {
        Self {
            label,
            glyph,
            glyph_ink: None,
            label_ink: None,
            icon_only: false,
            selected: false,
            style: ButtonStyle::Plain,
            trailing: None,
            turn: 0.,
        }
    }

    pub fn action(label: &'a str, style: ButtonStyle) -> Self {
        Self {
            style,
            ..Self::labeled(label, None)
        }
    }

    pub fn add(self, ui: &mut Ui) -> Response {
        let width = self.label_width(ui.painter()).max(58.);
        let (id, rect) = ui.allocate_space(vec2(width, 30.));
        self.show(ui, rect, id)
    }

    pub fn add_enabled(self, ui: &mut Ui, enabled: bool) -> Response {
        ui.add_enabled_ui(enabled, |ui| self.add(ui)).inner
    }

    pub fn show(self, ui: &mut Ui, rect: Rect, auto_id: impl egui::AsIdSalt) -> Response {
        self.show_with_sense(ui, rect, auto_id, egui::Sense::click())
    }

    pub fn show_with_sense(
        self,
        ui: &mut Ui,
        rect: Rect,
        auto_id: impl egui::AsIdSalt,
        sense: egui::Sense,
    ) -> Response {
        let response = button_response(ui, rect, ui.scope_id().with(auto_id), self.label, sense);
        self.paint(
            ui.painter(),
            rect,
            rect,
            response.is_pointer_button_down_on(),
            response.hovered(),
            response.has_focus(),
        );
        response
    }

    pub fn label_width(&self, p: &Painter) -> f32 {
        let left = if self.glyph.is_some() { 29. } else { 9. };
        let right = if self.trailing.is_some() { 26. } else { 9. };
        self.text_width(p).ceil() + left + right + 2.
    }

    fn text_width(&self, p: &Painter) -> f32 {
        value_galley(p, self.label, BUTTON_TEXT, Color32::PLACEHOLDER)
            .size()
            .x
    }

    fn paint(
        &self,
        p: &Painter,
        rect: Rect,
        content: Rect,
        pressed: bool,
        hovered: bool,
        focused: bool,
    ) {
        let colors = palette(p.ctx());
        let fill = if self.style == ButtonStyle::Primary {
            if pressed {
                colors.primary_fill.lerp_to_gamma(Color32::BLACK, 0.13)
            } else if hovered {
                colors.primary_fill.lerp_to_gamma(colors.text, 0.06)
            } else {
                colors.primary_fill
            }
        } else if self.style == ButtonStyle::Destructive {
            colors.control.lerp_to_gamma(
                colors.danger,
                if pressed {
                    0.26
                } else if hovered {
                    0.19
                } else {
                    0.11
                },
            )
        } else if pressed {
            colors.pressed
        } else if hovered {
            colors.hover
        } else if self.selected {
            if matches!(
                self.glyph,
                Some(Icon::Folder | Icon::FolderOpen | Icon::List)
            ) {
                colors.selected
            } else {
                colors.active
            }
        } else if self.style == ButtonStyle::Field {
            colors.control
        } else if self.style == ButtonStyle::Secondary {
            colors.well
        } else {
            Color32::TRANSPARENT
        };
        let radius = if self.style == ButtonStyle::Plain {
            5.
        } else {
            8.
        };
        p.rect_filled(rect, radius, fill);
        if focused && self.style == ButtonStyle::Primary {
            p.rect_stroke(
                rect.shrink(2.),
                radius - 2.,
                Stroke::new(1., colors.primary_text),
                egui::StrokeKind::Inside,
            );
        } else if self.style == ButtonStyle::Field || focused {
            p.rect_stroke(
                rect,
                radius,
                Stroke::new(1., if focused { colors.dim } else { colors.divider }),
                egui::StrokeKind::Inside,
            );
        }
        let ink = if self.style == ButtonStyle::Primary {
            colors.primary_text
        } else if self.selected {
            colors.accent
        } else {
            colors.secondary
        };
        if let Some(trailing) = self.trailing {
            icon(
                p,
                content.right_center() - vec2(13., 0.),
                trailing,
                colors.dim,
                matches!(trailing, Icon::Star),
            );
        }
        if let Some(glyph) = self.glyph {
            let center = if self.icon_only {
                content.center()
            } else {
                content.left_center() + vec2(15., 0.)
            };
            icon_turned(
                p,
                center,
                glyph,
                self.glyph_ink.unwrap_or(ink),
                self.selected,
                self.turn,
            );
        }
        if !self.icon_only {
            let mut label = content;
            label.min.x += if self.glyph.is_some() { 29. } else { 9. };
            label.max.x -= if self.trailing.is_some() { 26. } else { 9. };
            let label_ink = if let Some(ink) = self.label_ink {
                ink
            } else if self.style == ButtonStyle::Primary {
                colors.primary_text
            } else if self.style == ButtonStyle::Destructive {
                colors.danger
            } else if hovered || pressed || self.selected && self.glyph.is_some() {
                colors.text
            } else if self.selected {
                colors.accent
            } else {
                colors.secondary
            };
            if matches!(
                self.style,
                ButtonStyle::Primary | ButtonStyle::Secondary | ButtonStyle::Destructive
            ) {
                let mut job = value_label(p, self.label, BUTTON_TEXT, label_ink);
                job.wrap.max_width = label.width().max(0.);
                job.wrap.max_rows = 1;
                job.wrap.break_anywhere = true;
                let galley = p.layout_job(job);
                let bounds = galley.mesh_bounds;
                if bounds.is_positive() {
                    let offset = pos2(
                        (label.center().x - bounds.center().x).max(label.left() - bounds.left()),
                        label.center().y - bounds.center().y,
                    );
                    p.with_clip_rect(label).galley(offset, galley, label_ink);
                }
            } else {
                fitted_text(p, label, self.label, false, BUTTON_TEXT, label_ink);
            }
        }
    }
}

fn hit(ui: &Ui, rect: Rect, id: egui::Id, label: &str) -> Response {
    button_response(ui, rect, id, label, egui::Sense::click())
}

fn button_response(ui: &Ui, rect: Rect, id: egui::Id, label: &str, sense: egui::Sense) -> Response {
    let response = ui
        .interact(rect, id, sense)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, response.enabled(), label));
    response
}

fn folder_parts(row: Rect, depth: usize) -> (Rect, Rect) {
    let indent = if depth == 0 {
        0.
    } else {
        8. + (depth - 1) as f32 * 13.
    };
    let left = (row.left() + indent + 2.).min(row.right() - 47.);
    (
        Rect::from_min_size(pos2(left, row.top()), vec2(20., row.height())),
        Rect::from_min_max(pos2(left + 20., row.top()), row.max),
    )
}

pub fn folder_row(
    ui: &Ui,
    row: Rect,
    id: egui::Id,
    caption: &str,
    depth: usize,
    open: Option<bool>,
    (selected, favorite): (bool, bool),
) -> (Response, Option<Response>) {
    let colors = palette(ui.ctx());
    let (caret, content) = folder_parts(row, depth);
    let caret_hit = open.map(|open| {
        hit(
            ui,
            caret,
            id.with("caret"),
            if open {
                "Collapse folder"
            } else {
                "Expand folder"
            },
        )
    });
    let mut label_hit = row;
    if open.is_some() {
        label_hit.min.x = caret.right();
    }
    let label_hit = hit(ui, label_hit, id.with("label"), caption).on_hover_text(caption);
    ChromeButton {
        selected,
        trailing: favorite.then_some(Icon::Star),
        ..ChromeButton::labeled(
            caption,
            Some(if open == Some(true) {
                Icon::FolderOpen
            } else {
                Icon::Folder
            }),
        )
    }
    .paint(
        ui.painter(),
        row,
        content,
        label_hit.is_pointer_button_down_on()
            || caret_hit
                .as_ref()
                .is_some_and(Response::is_pointer_button_down_on),
        label_hit.hovered() || caret_hit.as_ref().is_some_and(Response::hovered),
        label_hit.has_focus() || caret_hit.as_ref().is_some_and(Response::has_focus),
    );
    if let Some(open) = open {
        let angle = ui
            .ctx()
            .animate_bool_with_time(id.with("angle"), open, 0.08)
            * std::f32::consts::FRAC_PI_2;
        let rotate = egui::emath::Rot2::from_angle(angle);
        ui.painter().add(Shape::line(
            [vec2(-1.5, -3.), vec2(1.5, 0.), vec2(-1.5, 3.)]
                .map(|offset| caret.center() + rotate * offset)
                .to_vec(),
            Stroke::new(1.1, colors.dim),
        ));
    }
    (label_hit, caret_hit)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dialog_actions_space_buttons_and_center_their_visible_labels() {
        let ctx = egui::Context::default();
        setup(&ctx);
        let colors = palette(&ctx);
        let mut output = ctx.run_ui(Default::default(), |ui| {
            dialog_actions(
                ui,
                ChromeButton::action("Install and restart", ButtonStyle::Primary),
                "Later",
            );
        });
        output.textures_delta.clear();
        let button_rect = |label, fill| {
            let rect = output
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    egui::Shape::Rect(shape) if shape.fill == fill => Some(shape.rect),
                    _ => None,
                })
                .unwrap();
            let text = output
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(shape) if shape.galley.text() == label => {
                        Some(shape.visual_bounding_rect())
                    }
                    _ => None,
                })
                .unwrap();
            assert!(text.center().distance(rect.center()) <= 1., "{label}");
            rect
        };
        let later = button_rect("Later", colors.well);
        let install = button_rect("Install and restart", colors.primary_fill);
        assert_eq!(install.left() - later.right(), 8.);
    }

    #[test]
    fn revealing_a_virtual_row_after_expansion_keeps_it_fully_in_view() {
        let ctx = egui::Context::default();
        let target = 22;
        let frame = |count, reveal| {
            let mut observed = None;
            let mut output =
                ctx.run_ui(egui::RawInput::default(), |ui| {
                    ui.spacing_mut().item_spacing.y = 4.;
                    ui.spacing_mut().scroll.kinetic.rubber_band = true;
                    let result = vertical_rows(ui, "folders", 135., CONTROL_HEIGHT, reveal)
                        .show_rows(ui, CONTROL_HEIGHT, count, |ui, rows| {
                            let mut target_rect = None;
                            for row in rows {
                                let (_, rect) = ui.allocate_space(vec2(180., CONTROL_HEIGHT));
                                if row == target {
                                    target_rect = Some(rect);
                                }
                            }
                            target_rect
                        });
                    observed = Some((result.inner, result.inner_rect, result.state.velocity().y));
                });
            output.textures_delta.clear();
            observed.unwrap()
        };
        frame(8, None);
        for reveal in [Some(target), None, None] {
            let (row, viewport, velocity) = frame(26, reveal);
            assert!(viewport.contains_rect(row.expect("rendered the requested row")));
            assert_eq!(velocity, 0.);
        }
    }
    use egui::epaint::text::ByteRangeExt;

    #[test]
    fn cobalt_oled_keeps_cobalt_accents_over_darker_surfaces() {
        let cobalt = Theme::Cobalt.palette();
        let oled = Theme::CobaltOled.palette();
        assert_eq!([oled.results, oled.field, oled.well], [Color32::BLACK; 3]);
        for (cobalt, oled) in [
            (cobalt.title, oled.title),
            (cobalt.side, oled.side),
            (cobalt.raised, oled.raised),
            (cobalt.control, oled.control),
            (cobalt.hover, oled.hover),
            (cobalt.divider, oled.divider),
        ] {
            assert!(oled.r() > 0 && oled.r() < cobalt.r());
        }
        assert_eq!(oled.accent, cobalt.accent);
        assert_eq!(oled.accent_fill, cobalt.accent_fill);
        assert_eq!(oled.primary_fill, cobalt.primary_fill);
        assert_eq!(oled.primary_text, cobalt.primary_text);
        assert_eq!(oled.text, cobalt.text);
    }

    #[test]
    fn filename_highlights_keep_the_rest_of_the_extension_muted() {
        let colors = Theme::Cobalt.palette();
        let format = TextFormat::simple(FontId::proportional(13.), colors.text);
        let matches = 5..7;
        let job = filename_job("kick.wav", format, colors, std::slice::from_ref(&matches));
        let sections: Vec<_> = job
            .sections
            .iter()
            .map(|section| {
                (
                    &job.text[section.byte_range.as_usize()],
                    section.format.color,
                    section.format.background,
                )
            })
            .collect();
        assert_eq!(
            sections,
            [
                ("kick", colors.text, Color32::TRANSPARENT),
                (".", colors.dim, Color32::TRANSPARENT),
                (
                    "wa",
                    colors.selected_text,
                    colors.focus.gamma_multiply(0.34)
                ),
                ("v", colors.dim, Color32::TRANSPARENT),
            ]
        );
    }

    #[test]
    fn text_field_states_stay_close_to_their_idle_color_in_every_theme() {
        let distance = |a: Color32, b: Color32| {
            a.to_array()
                .into_iter()
                .zip(b.to_array())
                .map(|(a, b)| a.abs_diff(b))
                .max()
                .unwrap()
        };
        for theme in Theme::ALL {
            let palette = theme.palette();
            let idle = field_fill(palette, false, false);
            let hover = field_fill(palette, false, true);
            let focus = field_fill(palette, true, false);
            assert_eq!(idle, palette.field);
            assert!(0 < distance(idle, hover) && distance(idle, hover) < distance(idle, focus));
            assert!(distance(idle, focus) <= 14, "{}", theme.label());
            assert_eq!(focus, field_fill(palette, true, true));
        }
    }

    #[test]
    fn tabular_text_keeps_the_separator_and_total_in_place() {
        let ctx = egui::Context::default();
        setup(&ctx);
        let mut output = ctx.run_ui(Default::default(), |ui| {
            for (before, after, suffix) in [
                ("00:01.11 / 00:22.33", "00:08.88 / 00:22.33", '/'),
                ("−11.1 dB", "−88.8 dB", 'd'),
                ("11.1", "88.8", '.'),
            ] {
                let before = value_galley(ui.painter(), before, 12., Color32::GREEN);
                let after = value_galley(ui.painter(), after, 12., Color32::GREEN);
                let position = |galley: &egui::Galley| {
                    galley.rows[0]
                        .glyphs
                        .iter()
                        .find(|glyph| glyph.chr == suffix)
                        .unwrap()
                        .pos
                        .x
                };
                assert!((before.size().x - after.size().x).abs() < 0.01);
                assert_eq!(position(&before), position(&after));
            }
        });
        output.textures_delta.clear();
    }

    #[test]
    fn tabular_menu_button_keeps_its_width_as_the_selection_changes() {
        let ctx = egui::Context::default();
        setup(&ctx);
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let width = |label| {
                ChromeButton {
                    trailing: Some(Icon::Down),
                    ..ChromeButton::labeled(label, None)
                }
                .label_width(ui.painter())
            };
            assert_eq!(width("Selection 1.111 s"), width("Selection 8.888 s"));
            assert!(width("Selection 11.111 s") > width("Selection 1.111 s"));
        });
        output.textures_delta.clear();
    }

    #[test]
    fn popup_motion_moves_the_paint_without_moving_the_hit_target() {
        let ctx = egui::Context::default();
        let theme = ctx.theme();
        let anchor = Rect::from_min_size(pos2(80., 60.), vec2(30., 20.));
        let frame = |id, time, duration| {
            ctx.style_mut_of(theme, |style| style.animation_time = duration);
            let mut resting_top = 0.;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    time: Some(time),
                    ..Default::default()
                },
                |ui| {
                    let popup =
                        egui::Popup::new(egui::Id::unique(id), ctx.clone(), anchor, ui.layer_id())
                            .frame(egui::Frame::NONE)
                            .show_animated(|ui| {
                                let (_, rect) = ui.allocate_space(vec2(90., 40.));
                                resting_top = rect.top();
                                ui.painter().rect_filled(rect, 0., Color32::GREEN);
                            });
                    assert!(popup.is_some());
                },
            );
            output.textures_delta.clear();
            let painted_top = output
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    Shape::Rect(rect) if rect.fill.g() > 0 && rect.fill.r() == 0 => Some((
                        clipped
                            .transform_after_tessellation
                            .mul_rect(rect.rect)
                            .top(),
                        rect.fill.a(),
                    )),
                    _ => None,
                });
            (resting_top, painted_top)
        };
        frame("popup motion test", 0., POPUP_SECONDS);
        let (hit, paint) = frame("popup motion test", 0.016, POPUP_SECONDS);
        let (position, alpha) = paint.unwrap();
        assert!(position < hit);
        assert!((1..255).contains(&alpha), "opening opacity {alpha}");
        let (settled_hit, paint) = frame("popup motion test", 0.12, POPUP_SECONDS);
        assert_eq!((settled_hit, 255), paint.unwrap());
        assert_eq!(hit, settled_hit);
        frame("reduced motion test", 0.14, f32::EPSILON);
        let (hit, paint) = frame("reduced motion test", 0.156, f32::EPSILON);
        assert_eq!((hit, 255), paint.unwrap());
    }

    #[test]
    fn caret_and_label_stay_inside_the_highlight_at_any_folder_depth() {
        let row = Rect::from_min_size(pos2(9., 10.), vec2(188., CONTROL_HEIGHT));
        for depth in [0, 1, 2, 100] {
            let (caret, text) = folder_parts(row, depth);
            assert!(row.contains_rect(caret));
            assert!(row.contains_rect(text));
            assert_eq!(caret.right(), text.left());
            assert!(text.width() >= 27.);
        }
    }
}
