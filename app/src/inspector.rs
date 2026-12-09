use eframe::egui::{self, Align2, Rect, RichText, Ui, pos2, vec2};
use sift_engine::browser::{
    SampleDto, SampleEdit, TagAssignmentEdit, TagNode, read_sample, read_tags,
};

use crate::chrome::PopupMotion as _;
use crate::chrome::{self, ButtonStyle, ChromeButton, Icon};
use crate::library::date;
use crate::search::{flatten, key_choices, key_value};
use crate::tag_manager::{tag_color, tag_pill};
use crate::worker::Worker;

#[derive(Default)]
struct Draft {
    bpm: BpmEditor,
    key: KeyEditor,
    tag: String,
}

#[derive(Default)]
pub struct BpmEditor {
    bpm: String,
    beats: String,
    focus: bool,
}

pub struct KeyEditor {
    query: String,
    focus: bool,
}

impl Default for KeyEditor {
    fn default() -> Self {
        Self {
            query: String::new(),
            focus: true,
        }
    }
}

impl BpmEditor {
    pub fn open(value: Option<f64>) -> Self {
        Self {
            bpm: value.map_or_else(String::new, |value| format!("{value:.0}")),
            beats: String::new(),
            focus: true,
        }
    }
}

pub struct Inspector {
    id: Option<i64>,
    request: Worker<i64, (SampleDto, Vec<TagNode>)>,
    sample: Option<SampleDto>,
    tags: Vec<TagNode>,
    draft: Draft,
    error: Option<String>,
}

impl Inspector {
    pub fn new(ctx: &egui::Context) -> Self {
        Self {
            id: None,
            request: Worker::new(ctx, "Could not load sample details.", |id| {
                (|| Ok((read_sample(id)?, read_tags()?)))()
                    .map_err(|error: sift_engine::browser::AppError| error.to_string())
            }),
            sample: None,
            tags: Vec::new(),
            draft: Draft::default(),
            error: None,
        }
    }

    pub fn select(&mut self, id: Option<i64>) {
        if self.id == id {
            return;
        }
        self.id = id;
        self.sample = None;
        self.tags.clear();
        self.draft = Draft::default();
        self.error = None;
        self.request.cancel();
        if let Some(id) = id {
            self.error = self.request.send(id).err();
        }
    }

    pub fn invalidate(&mut self) {
        self.select(None);
    }

    pub fn poll(&mut self) {
        if let Some(loaded) = self.request.poll() {
            match loaded {
                Ok((sample, tags)) => {
                    self.sample = Some(sample);
                    self.tags = tags;
                }
                Err(error) => self.error = Some(error),
            }
        }
    }

    pub fn patch(&mut self, sample: &SampleDto) {
        if self.id == Some(sample.id) {
            self.sample = Some(sample.clone());
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        region: Rect,
        favorite: bool,
        folder_label: Option<String>,
        round_bpm: &mut bool,
    ) -> Option<SampleEdit> {
        let colors = chrome::palette(ui.ctx());
        ui.painter().rect_filled(region, 0., colors.raised);
        ui.painter().vline(
            region.left() + 0.5,
            region.y_range(),
            egui::Stroke::new(1., colors.divider),
        );
        let mut action = None;
        let mut pane = ui.new_child(egui::UiBuilder::new().max_rect(region.shrink(16.)));
        pane.set_clip_rect(region.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical()
            .id_salt("sample inspector")
            .show(&mut pane, |ui| {
                chrome::heading_label(ui, "Sample details", 14.);
                ui.add_space(16.);
                if let Some(error) = &self.error {
                    ui.label(error);
                }
                let Some(sample) = &self.sample else {
                    if self.error.is_none() {
                        ui.label(if self.id.is_some() {
                            "Loading sample details…"
                        } else {
                            "Select a sample"
                        });
                    }
                    return;
                };
                let (_, identity) = ui.allocate_space(vec2(ui.available_width(), 26.));
                let star =
                    Rect::from_min_max(pos2(identity.right() - 26., identity.top()), identity.max);
                chrome::filename_heading(
                    ui.painter(),
                    Rect::from_min_max(identity.min, pos2(star.left() - 6., identity.bottom())),
                    &sample.filename,
                );
                if (ChromeButton {
                    selected: favorite,
                    ..ChromeButton::icon(
                        if favorite {
                            "Remove favorite"
                        } else {
                            "Favorite"
                        },
                        Icon::Star,
                    )
                })
                .show(ui, star, "inspector favorite")
                .clicked()
                {
                    action = Some(SampleEdit::Favorite(!favorite));
                }
                if ui
                    .add(
                        egui::Label::new(
                            RichText::new(folder_label.as_deref().unwrap_or(&sample.parent_path))
                                .color(colors.muted),
                        )
                        .truncate()
                        .sense(egui::Sense::click()),
                    )
                    .on_hover_text(&sample.path)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    ui.ctx().copy_text(sample.path.clone());
                }
                ui.add_space(14.);
                let unknown = "Unknown";
                let duration = sample
                    .duration_ms
                    .map_or_else(|| unknown.into(), |ms| chrome::time(ms / 1000., false));
                let channels = match sample.channels {
                    Some(1) => "Mono".into(),
                    Some(2) => "Stereo".into(),
                    Some(count) => count.to_string(),
                    None => unknown.into(),
                };
                for (label, value) in [
                    (
                        "Format",
                        sample
                            .format
                            .as_deref()
                            .unwrap_or(&sample.extension)
                            .to_ascii_uppercase(),
                    ),
                    ("Duration", duration),
                    ("Channels", channels),
                    (
                        "Sample rate",
                        sample
                            .sample_rate
                            .map_or_else(|| unknown.into(), |value| format!("{value} Hz")),
                    ),
                    (
                        "Bit depth",
                        sample
                            .bit_depth
                            .map_or_else(|| unknown.into(), |value| format!("{value}-bit")),
                    ),
                    ("Date added", date(sample.date_added_ms)),
                    ("Date created", date(sample.date_created_ms)),
                ] {
                    ui.separator();
                    let (_, row) = ui.allocate_space(vec2(ui.available_width(), 27.));
                    chrome::text(
                        ui.painter(),
                        row.left_center(),
                        Align2::LEFT_CENTER,
                        label,
                        13.,
                        colors.secondary,
                    );
                    chrome::text(
                        ui.painter(),
                        row.right_center(),
                        Align2::RIGHT_CENTER,
                        &value,
                        13.,
                        colors.text,
                    );
                }
                ui.separator();
                ui.add_space(12.);
                ui.scope(|ui| {
                    let current_type = match sample.sample_type.as_deref() {
                        Some("loop") => "Loop",
                        Some("one-shot") => "One-shot",
                        _ => unknown,
                    };
                    let kind = field(ui, "Type", current_type);
                    let popup = egui::Popup::menu(&kind);
                    #[cfg(feature = "screenshot")]
                    let popup = crate::screenshot::open_popup(popup, ui.ctx(), "inspector-type");
                    popup.show_animated(|ui| {
                        if let Some(edit) = type_menu(ui, sample.sample_type.as_deref()) {
                            action = Some(edit);
                            ui.close();
                        }
                    });
                    let tempo = sample
                        .bpm
                        .map_or_else(|| unknown.into(), |bpm| format!("{bpm:.0}"));
                    let bpm = field(ui, "BPM", &tempo);
                    if bpm.clicked() {
                        self.draft.bpm = BpmEditor::open(sample.bpm);
                    }
                    egui::Popup::menu(&bpm)
                        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                        .show_animated(|ui| {
                            if let Some(edit) =
                                bpm_menu(ui, sample.duration_ms, &mut self.draft.bpm, round_bpm)
                            {
                                action = Some(edit);
                                ui.close();
                            }
                        });
                    let key = field(ui, "Key", sample.key_name.as_deref().unwrap_or(unknown));
                    if key.clicked() {
                        self.draft.key = KeyEditor::default();
                    }
                    egui::Popup::menu(&key)
                        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                        .show_animated(|ui| {
                            if let Some(edit) =
                                key_menu(ui, &mut self.draft.key, sample.key_name.as_deref())
                            {
                                action = Some(edit);
                                ui.close();
                            }
                        });
                    ui.add_space(5.);
                    ui.label(RichText::new("Tags").color(colors.secondary));
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(4., 4.);
                        for tag in &sample.tags {
                            if tag_pill(
                                ui,
                                &tag.path,
                                tag_color(
                                    chrome::palette(ui.ctx()),
                                    &tag.path,
                                    tag.color.as_deref(),
                                ),
                                true,
                            )
                            .on_hover_text("Remove tag")
                            .clicked()
                            {
                                action = Some(SampleEdit::Tags(vec![TagAssignmentEdit {
                                    tag_id: tag.id,
                                    included: false,
                                }]));
                            }
                        }
                    });
                    let add = menu_item(ui, "+ Add a tag");
                    if add.clicked() {
                        self.draft.tag.clear();
                    }
                    let popup = egui::Popup::menu(&add);
                    #[cfg(feature = "screenshot")]
                    let popup = crate::screenshot::open_popup(popup, ui.ctx(), "inspector-tags");
                    popup
                        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                        .show_animated(|ui| {
                            let input = chrome::text_field(
                                ui,
                                &mut self.draft.tag,
                                "Find a tag",
                                vec2(190., 28.),
                                Align2::LEFT_CENTER,
                            );
                            if add.clicked() {
                                input.request_focus();
                            }
                            let mut nodes = Vec::new();
                            flatten(&self.tags, &mut nodes);
                            let needle = self.draft.tag.trim().to_lowercase();
                            egui::ScrollArea::vertical()
                                .max_height(240.)
                                .show(ui, |ui| {
                                    for node in nodes.iter().filter(|node| {
                                        node.path.to_lowercase().contains(&needle)
                                            && !sample.tags.iter().any(|tag| tag.id == node.id)
                                    }) {
                                        if menu_item(ui, &node.path).clicked() {
                                            action =
                                                Some(SampleEdit::Tags(vec![TagAssignmentEdit {
                                                    tag_id: node.id,
                                                    included: true,
                                                }]));
                                            ui.close();
                                        }
                                    }
                                });
                        });
                });
            });
        action
    }
}

fn menu_item(ui: &mut Ui, label: &str) -> egui::Response {
    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), 26.));
    ChromeButton::labeled(label, None).show(ui, rect, label)
}

pub fn type_menu(ui: &mut Ui, current: Option<&str>) -> Option<SampleEdit> {
    ui.set_width(152.);
    let colors = chrome::palette(ui.ctx());
    for (label, value) in [
        ("Loop", Some("loop")),
        ("One-shot", Some("one-shot")),
        ("Unset", None),
    ] {
        let (_, rect) = ui.allocate_space(vec2(ui.available_width(), 26.));
        let button = (ChromeButton {
            selected: current == value,
            ..ChromeButton::labeled(label, None)
        })
        .show(ui, rect, label);
        if current == value {
            chrome::text(
                ui.painter(),
                rect.right_center() - vec2(8., 0.),
                Align2::RIGHT_CENTER,
                "✓",
                12.,
                colors.accent,
            );
        }
        if button.clicked() {
            return Some(SampleEdit::Type(value.map(str::to_owned)));
        }
    }
    None
}

pub fn key_menu(ui: &mut Ui, draft: &mut KeyEditor, current: Option<&str>) -> Option<SampleEdit> {
    let colors = chrome::palette(ui.ctx());
    ui.set_width(182.);
    let input = chrome::text_field(
        ui,
        &mut draft.query,
        "Find a key",
        vec2(ui.available_width(), 28.),
        Align2::LEFT_CENTER,
    );
    if std::mem::take(&mut draft.focus) {
        input.request_focus();
    }
    let choices = key_choices(&draft.query);
    if (input.has_focus() || input.lost_focus()) && confirm(ui) {
        let key = choices
            .first()
            .map(|(_, key)| key.clone())
            .or_else(|| key_value(&draft.query));
        if let Some(key) = key {
            return Some(SampleEdit::Key(Some(key)));
        }
    }
    ui.add_space(4.);
    let current = current.and_then(key_value);
    let result = egui::ScrollArea::vertical()
        .max_height(240.)
        .show(ui, |ui| {
            let mut selected = None;
            if choices.is_empty() {
                ui.label("No matching keys");
            }
            for (index, (label, key)) in choices.into_iter().enumerate() {
                let (_, rect) = ui.allocate_space(vec2(ui.available_width(), 25.));
                let is_current = current.as_deref() == Some(&key);
                if (ChromeButton {
                    selected: index == 0,
                    ..ChromeButton::labeled(&label, None)
                })
                .show(ui, rect, &key)
                .clicked()
                {
                    selected = Some(SampleEdit::Key(Some(key)));
                }
                if is_current {
                    chrome::text(
                        ui.painter(),
                        rect.right_center() - vec2(8., 0.),
                        Align2::RIGHT_CENTER,
                        "✓",
                        12.,
                        colors.accent,
                    );
                }
            }
            selected
        })
        .inner;
    ui.separator();
    if menu_item(ui, "Clear key").clicked() {
        Some(SampleEdit::Key(None))
    } else {
        result
    }
}

fn field(ui: &mut Ui, label: &str, value: &str) -> egui::Response {
    let colors = chrome::palette(ui.ctx());
    ui.label(RichText::new(label).color(colors.secondary));
    ui.add_space(4.);
    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), 28.));
    let response = (ChromeButton {
        style: chrome::ButtonStyle::Field,
        trailing: Some(Icon::Down),
        ..ChromeButton::labeled(value, None)
    })
    .show(ui, rect, label);
    ui.add_space(10.);
    response
}

fn positive(value: &str) -> Option<f64> {
    let parsed = value.trim().parse::<f64>().ok()?;
    (parsed.is_finite() && parsed > 0.).then_some(parsed)
}

pub fn bpm_menu(
    ui: &mut Ui,
    duration_ms: Option<f64>,
    draft: &mut BpmEditor,
    round: &mut bool,
) -> Option<SampleEdit> {
    let colors = chrome::palette(ui.ctx());
    ui.set_width(216.);
    let mut action = None;
    ui.spacing_mut().item_spacing.y = 2.;
    ui.horizontal(|ui| {
        let input = chrome::text_field(
            ui,
            &mut draft.bpm,
            "",
            vec2(54., 22.),
            Align2::CENTER_CENTER,
        );
        if std::mem::take(&mut draft.focus) {
            input.request_focus();
        }
        ui.add_space(8.);
        ui.label(RichText::new("BPM").color(colors.secondary));
        if input.lost_focus() && confirm(ui) {
            action = positive(&draft.bpm).map(|value| SampleEdit::Bpm(Some(value)));
        }
    });
    ui.separator();
    let length = duration_ms.filter(|ms| *ms > 0.);
    let (_, header) = ui.allocate_space(vec2(ui.available_width(), 18.));
    chrome::text(
        ui.painter(),
        header.left_center(),
        Align2::LEFT_CENTER,
        "FROM LENGTH",
        10.,
        colors.muted,
    );
    if let Some(length) = length {
        chrome::text(
            ui.painter(),
            header.right_center(),
            Align2::RIGHT_CENTER,
            &format!("{:.2} s", length / 1000.),
            11.,
            colors.muted,
        );
    }
    let calculate = |beats: f64, round: bool| {
        length.map(|ms| {
            let bpm = beats * 60_000. / ms;
            if round {
                bpm.round()
            } else {
                (bpm * 100.).round() / 100.
            }
        })
    };
    for beats in [4, 8, 16, 32] {
        let (_, row) = ui.allocate_space(vec2(ui.available_width(), 24.));
        let value = calculate(f64::from(beats), *round);
        let label = format!("{beats} beats");
        let response = ui
            .add_enabled_ui(value.is_some(), |ui| {
                ChromeButton::labeled(&label, None).show(ui, row, beats)
            })
            .inner;
        if let Some(value) = value {
            chrome::text(
                ui.painter(),
                row.right_center() - vec2(8., 0.),
                Align2::RIGHT_CENTER,
                &format!("→ {value}"),
                12.,
                colors.secondary,
            );
            if response.clicked() {
                action = Some(SampleEdit::Bpm(Some(value)));
            }
        }
    }
    ui.horizontal(|ui| {
        let input = chrome::text_field(
            ui,
            &mut draft.beats,
            "12",
            vec2(54., 22.),
            Align2::CENTER_CENTER,
        );
        ui.add_space(8.);
        ui.label(RichText::new("beats").color(colors.secondary));
        if let Some(value) = positive(&draft.beats).and_then(|beats| calculate(beats, *round))
            && (ChromeButton::action(&format!("→ {value}"), ButtonStyle::Secondary)
                .add(ui)
                .clicked()
                || (input.lost_focus() && confirm(ui)))
        {
            action = Some(SampleEdit::Bpm(Some(value)));
        }
    });
    ui.separator();
    ui.checkbox(round, "Round to whole numbers");
    ui.separator();
    if menu_item(ui, "Clear BPM").clicked() {
        action = Some(SampleEdit::Bpm(None));
    }
    action
}

fn confirm(ui: &Ui) -> bool {
    ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
}
