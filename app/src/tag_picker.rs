use std::collections::BTreeMap;

use eframe::egui::{self, Rect, RichText, vec2};
use sift_engine::browser::{SampleEdit, TagAssignmentEdit, TagNode, read_tags};

use crate::chrome::{self, ButtonStyle, ChromeButton};
use crate::edits::{Edit, EditSender};
use crate::library::Sample;
use crate::tag_manager::tag_color;
use crate::worker::Worker;

pub struct TagPicker {
    ids: Vec<i64>,
    counts: BTreeMap<i64, usize>,
    query: String,
    draft: BTreeMap<i64, bool>,
    tags: Vec<TagNode>,
    load: Worker<(), Vec<TagNode>>,
    focus_search: bool,
    pub pending: Option<u64>,
    pub error: Option<String>,
}

impl TagPicker {
    pub fn open<'a>(ctx: &egui::Context, samples: impl Iterator<Item = &'a Sample>) -> Self {
        let mut ids = Vec::new();
        let mut counts = BTreeMap::new();
        for sample in samples {
            ids.push(i64::from(sample.row.id));
            for tag in &sample.tags {
                *counts.entry(tag.id).or_insert(0) += 1;
            }
        }
        let mut load = Worker::new(ctx, "Could not load tags.", |()| {
            read_tags().map_err(|error| error.to_string())
        });
        let error = load.send(()).err();
        Self {
            ids,
            counts,
            query: String::new(),
            draft: BTreeMap::new(),
            tags: Vec::new(),
            load,
            focus_search: true,
            pending: None,
            error,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, edits: &EditSender) -> bool {
        if let Some(result) = self.load.poll() {
            match result {
                Ok(tags) => self.tags = tags,
                Err(error) => self.error = Some(error),
            }
        }
        let colors = chrome::palette(ctx);
        let dialog = chrome::dialog(ctx, "sample tags").show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 32.).min(500.));
            let close = chrome::dialog_header(ui, "Add or remove tags");
            let cancel = egui::Frame::NONE
                .inner_margin(16)
                .show(ui, |ui| {
                    let count = self.ids.len();
                    let label = if count == 1 {
                        "1 sample".into()
                    } else {
                        format!("{count} samples")
                    };
                    ui.label(chrome::value_label(
                        ui.painter(),
                        &label,
                        13.,
                        colors.secondary,
                    ));
                    ui.add_space(10.);
                    let search = chrome::text_field(
                        ui,
                        &mut self.query,
                        "Find a tag",
                        vec2(ui.available_width(), 32.),
                        egui::Align2::LEFT_CENTER,
                    );
                    if std::mem::take(&mut self.focus_search) {
                        search.request_focus();
                    }
                    ui.add_space(8.);
                    let needle = self.query.trim().to_lowercase();
                    egui::ScrollArea::vertical()
                        .max_height(280.)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.add_enabled_ui(self.pending.is_none(), |ui| {
                                let rows = TagRows {
                                    counts: &self.counts,
                                    samples: count,
                                    needle: &needle,
                                };
                                rows.show(ui, &self.tags, 0, None, &mut self.draft);
                            });
                        });
                    if self.load.is_pending() {
                        ui.spinner();
                    }
                    if let Some(error) = &self.error {
                        ui.label(RichText::new(error).color(colors.danger));
                    }
                    ui.add_space(14.);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (_, rect) = ui.allocate_space(vec2(68., 32.));
                        let apply = ui
                            .add_enabled_ui(
                                !self.draft.is_empty() && self.pending.is_none(),
                                |ui| {
                                    ChromeButton {
                                        style: ButtonStyle::Primary,
                                        ..ChromeButton::labeled("Apply", None)
                                    }
                                    .show(
                                        ui,
                                        rect,
                                        "apply sample tags",
                                    )
                                },
                            )
                            .inner;
                        let enter = ui.input(|input| input.key_pressed(egui::Key::Enter));
                        if apply.clicked() || (enter && apply.enabled()) {
                            let changes = self
                                .draft
                                .iter()
                                .map(|(&tag_id, &included)| TagAssignmentEdit { tag_id, included })
                                .collect();
                            match edits
                                .send(Edit::Apply(self.ids.clone(), SampleEdit::Tags(changes)))
                            {
                                Ok(ticket) => {
                                    self.pending = Some(ticket);
                                    self.error = None;
                                }
                                Err(error) => self.error = Some(error),
                            }
                        }
                        ui.add_space(8.);
                        let (_, rect) = ui.allocate_space(vec2(62., 32.));
                        ChromeButton::labeled("Cancel", None)
                            .show(ui, rect, "cancel sample tags")
                            .clicked()
                    })
                    .inner
                })
                .inner;
            close || cancel
        });
        self.pending.is_none() && (dialog.inner || dialog.should_close())
    }
}

struct TagRows<'a> {
    counts: &'a BTreeMap<i64, usize>,
    samples: usize,
    needle: &'a str,
}

impl TagRows<'_> {
    fn show(
        &self,
        ui: &mut egui::Ui,
        nodes: &[TagNode],
        depth: usize,
        color: Option<&str>,
        draft: &mut BTreeMap<i64, bool>,
    ) {
        for node in nodes {
            let inherited = node.color.as_deref().or(color);
            if self.needle.is_empty() || node.path.to_lowercase().contains(self.needle) {
                let count = self.counts.get(&node.id).copied().unwrap_or_default();
                let original = if count == 0 {
                    Some(false)
                } else if count == self.samples {
                    Some(true)
                } else {
                    None
                };
                let value = draft.get(&node.id).copied().or(original);
                let mut checked = value == Some(true);
                let label = if self.needle.is_empty() {
                    &node.name
                } else {
                    &node.path
                };
                let colors = chrome::palette(ui.ctx());
                let ink = tag_color(colors, &node.path, inherited);
                ui.push_id(node.id, |ui| {
                    let row = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 28.));
                    let row_response = ui
                        .interact(row, ui.scope_id().with("row"), egui::Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if row_response.hovered() {
                        ui.painter().rect_filled(row, 5., colors.hover);
                    }
                    let mut toggled = row_response.clicked();
                    if toggled {
                        checked = !checked;
                    }
                    ui.horizontal(|ui| {
                        let indent = if self.needle.is_empty() {
                            depth as f32 * 14.
                        } else {
                            0.
                        };
                        ui.add_space(indent);
                        let (dot, _) = ui.allocate_exact_size(vec2(16., 28.), egui::Sense::hover());
                        ui.painter().circle_filled(dot.center(), 3., ink);
                        if ui
                            .add(
                                egui::Checkbox::new(&mut checked, label)
                                    .indeterminate(value.is_none()),
                            )
                            .changed()
                        {
                            toggled = true;
                        }
                    });
                    if toggled {
                        if Some(checked) == original {
                            draft.remove(&node.id);
                        } else {
                            draft.insert(node.id, checked);
                        }
                    }
                });
            }
            self.show(ui, &node.children, depth + 1, inherited, draft);
        }
    }
}
