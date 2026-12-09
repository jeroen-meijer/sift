use std::collections::BTreeSet;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use eframe::egui::{self, Color32, RichText, Ui, pos2, vec2};
use sift_engine::browser::{TagChange, TagEdit, TagNode, change_tag, read_tags};

use crate::chrome::PopupMotion as _;
use crate::chrome::{self, ButtonStyle, CONTROL_HEIGHT, ChromeButton, Icon};
use crate::search::Filters;

type Reply = Result<(Vec<TagNode>, Option<i64>, bool), String>;

pub enum ManagerAction {
    Keep,
    Close,
    Filter(String),
}

#[derive(Clone, PartialEq)]
struct Draft {
    name: String,
    color: Option<String>,
    parent: Option<i64>,
}

impl From<&TagNode> for Draft {
    fn from(node: &TagNode) -> Self {
        Self {
            name: node.name.clone(),
            color: node.color.clone(),
            parent: node.parent_id,
        }
    }
}

pub struct TagManager {
    tags: Vec<TagNode>,
    collapsed: BTreeSet<i64>,
    search: String,
    selected: Option<i64>,
    draft: Option<Draft>,
    creating: Option<(Option<i64>, String)>,
    focus_new_name: bool,
    confirm_delete: bool,
    drop_preview: Option<TagDrop>,
    parent_search: String,
    receiver: Option<Receiver<Reply>>,
    error: Option<String>,
}

impl TagManager {
    pub fn open(ctx: &egui::Context) -> Self {
        Self {
            tags: vec![],
            collapsed: BTreeSet::new(),
            search: String::new(),
            selected: None,
            draft: None,
            creating: None,
            focus_new_name: false,
            confirm_delete: false,
            drop_preview: None,
            parent_search: String::new(),
            error: None,
            receiver: Some(run(ctx, None)),
        }
    }

    pub fn receive(&mut self, filters: &mut Filters) -> bool {
        let Some(receiver) = &self.receiver else {
            return false;
        };
        let result = match receiver.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Err("Could not load tags.".into()),
        };
        self.receiver = None;
        match result {
            Ok((tags, selected, edited)) => {
                filters.update_tag_paths(&self.tags, &tags);
                self.tags = tags;
                self.selected = selected;
                self.draft = selected.and_then(|id| find(&self.tags, id).map(Draft::from));
                self.creating = None;
                self.confirm_delete = false;
                self.error = None;
                edited
            }
            Err(error) => {
                self.error = Some(error);
                false
            }
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> ManagerAction {
        #[cfg(feature = "screenshot")]
        if matches!(
            crate::screenshot::scene(ctx),
            Some("tag-manager" | "tag-parent" | "delete-tag")
        ) && self.selected.is_none()
            && let Some(id) = self
                .tags
                .iter()
                .find(|tag| tag.name == "Drums")
                .map(|tag| tag.id)
        {
            self.pick(Some(id));
            self.confirm_delete = crate::screenshot::is(ctx, "delete-tag");
        }
        let colors = chrome::palette(ctx);
        let width = (ctx.content_rect().width() - 48.).clamp(340., 790.);
        let body_height = (ctx.content_rect().height() - 144.).clamp(250., 490.);
        let narrow = width < 510.;
        let busy = self.receiver.is_some();
        let mut filter = None;
        let dialog = chrome::dialog(ctx, "manage tags").show(ctx, |ui| {
            ui.set_width(width);
            ui.set_max_width(width);
            ui.set_min_height(body_height + 44.);
            let close = chrome::dialog_header(ui, "Tag management");
            if let Some(error) = &self.error {
                ui.label(RichText::new(error).color(colors.muted));
            }
            if busy {
                ui.label("Working…");
            }
            let (_, body) = ui.allocate_space(vec2(width, body_height));
            let tree = if narrow {
                (self.selected.is_none() || self.creating.is_some()).then_some(body)
            } else {
                let tree_width = 260_f32.min(width * 0.42);
                Some(egui::Rect::from_min_size(
                    body.min,
                    vec2(tree_width, body_height),
                ))
            };
            if let Some(tree) = tree {
                ui.painter().rect_filled(tree, 0., colors.side);
                ui.painter().vline(
                    tree.right() - 0.5,
                    tree.y_range(),
                    egui::Stroke::new(1., colors.divider),
                );
                let inset = tree.shrink(8.);
                let mut pane =
                    ui.new_child(egui::UiBuilder::new().id_salt("tag list").max_rect(inset));
                if busy {
                    pane.disable();
                }
                pane.set_clip_rect(tree.intersect(ui.clip_rect()));
                self.tree(&mut pane, inset.width(), inset.height());
            }
            if !narrow || tree.is_none() {
                let left = tree.map_or(body.left(), |tree| tree.right());
                let bounds = egui::Rect::from_min_max(pos2(left, body.top()), body.max).shrink(20.);
                let mut pane = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt("tag editor")
                        .max_rect(bounds),
                );
                if busy {
                    pane.disable();
                }
                pane.set_clip_rect(bounds.intersect(ui.clip_rect()));
                egui::ScrollArea::vertical()
                    .max_height(bounds.height())
                    .show(&mut pane, |ui| {
                        if narrow
                            && ChromeButton::action("Back to tags", ButtonStyle::Secondary)
                                .add(ui)
                                .clicked()
                        {
                            self.pick(None);
                        }
                        filter = self.editor(ui);
                    });
            }
            close
        });
        if self.confirm_delete
            && let Some(node) = self.selected.and_then(|id| find(&self.tags, id))
        {
            let children = !node.children.is_empty();
            let affected = if children { " and its child tags" } else { "" };
            let body = format!(
                "Delete {}{affected} from your library? Sift removes these tags from samples.",
                node.path
            );
            let (close, delete) = chrome::confirm(ctx, "Delete tag?", &body, "Delete tag");
            if delete {
                self.receiver = Some(run(
                    ctx,
                    Some(TagChange::Delete {
                        id: node.id,
                        cascade: children,
                    }),
                ));
            }
            if close || delete {
                self.confirm_delete = false;
            }
            return ManagerAction::Keep;
        }
        if let Some(path) = filter {
            return ManagerAction::Filter(path);
        }
        if !busy && (dialog.inner || dialog.should_close()) {
            if self.dirty() {
                self.error = Some("Save or discard your changes first.".into());
            } else {
                return ManagerAction::Close;
            }
        }
        ManagerAction::Keep
    }

    fn tree(&mut self, ui: &mut Ui, width: f32, height: f32) {
        let colors = chrome::palette(ui.ctx());
        chrome::text_field(
            ui,
            &mut self.search,
            "Find a tag",
            vec2(width - 16., 30.),
            egui::Align2::LEFT_CENTER,
        );
        ui.add_space(6.);
        let needle = self.search.trim().to_lowercase();
        let rows = tag_rows(&self.tags, colors, &self.collapsed, &needle);
        let mut pick = None;
        let mut branch = None;
        let mut create = None;
        let mut moved = None;
        let mut next_drop = None;
        let can_move = !self.dirty() && self.creating.is_none();
        let parent = self.creating.as_ref().and_then(|(id, _)| *id);
        let mut focus_new = std::mem::take(&mut self.focus_new_name);
        egui::ScrollArea::vertical()
            .id_salt("tag tree")
            .min_scrolled_height(height - 34.)
            .max_height(height - 34.)
            .show(ui, |ui| {
                let pointer = ui
                    .input(|input| input.pointer.interact_pos())
                    .filter(|pos| ui.clip_rect().contains(*pos));
                let mut gap = None;
                let prior = self.drop_preview;
                for (index, &(node, depth, color)) in rows.iter().enumerate() {
                    if let Some(rect) = drop_gap(ui, width, index, prior) {
                        gap = Some(rect);
                    }
                    let (_, row) = ui.allocate_space(vec2(width - 8., CONTROL_HEIGHT));
                    let indent = depth.min(5) as f32 * 13.;
                    let start = row.left() + indent;
                    if self.selected == Some(node.id) || ui.rect_contains_pointer(row) {
                        ui.painter().rect_filled(row, 4., colors.selected);
                    }
                    let has_children = !node.children.is_empty();
                    if has_children {
                        let open = !self.collapsed.contains(&node.id);
                        let caret = egui::Rect::from_center_size(
                            pos2(start + 10., row.center().y),
                            vec2(20., 24.),
                        );
                        if ChromeButton::icon(
                            if open { "Collapse tag" } else { "Expand tag" },
                            if open { Icon::Down } else { Icon::Right },
                        )
                        .show(ui, caret, (node.id, "caret"))
                        .clicked()
                        {
                            branch = Some(node.id);
                        }
                    }
                    let mut label = egui::Rect::from_min_max(
                        pos2(start + 20., row.top()),
                        pos2(row.right() - 55., row.bottom()),
                    );
                    label.min.x += 8.;
                    let response = ChromeButton::labeled(&node.name, None).show_with_sense(
                        ui,
                        label,
                        node.id,
                        egui::Sense::click_and_drag(),
                    );
                    if response.clicked() {
                        pick = Some(node.id);
                    }
                    response.dnd_set_drag_payload(node.id);
                    if can_move
                        && let Some(source) = egui::DragAndDrop::payload::<i64>(ui.ctx())
                        && let Some(source_node) = find(&self.tags, *source)
                        && let Some(pointer) = pointer.filter(|pos| row.contains(*pos))
                        && let Some((parent, position)) = drop_destination(
                            &self.tags,
                            source_node,
                            node,
                            (pointer.y - row.top()) / row.height(),
                        )
                    {
                        let inside = parent == Some(node.id);
                        let before = !inside && pointer.y < row.center().y;
                        let boundary = drop_boundary(&rows, index, before);
                        next_drop = Some(TagDrop {
                            source: *source,
                            parent,
                            position,
                            boundary,
                            indent: if needle.is_empty() {
                                depth + usize::from(inside)
                            } else {
                                0
                            },
                        });
                    }
                    ui.painter()
                        .circle_filled(pos2(label.left() + 2., row.center().y), 3.5, color);
                    chrome::text(
                        ui.painter(),
                        pos2(row.right() - 27., row.center().y),
                        egui::Align2::RIGHT_CENTER,
                        &node.sample_count.to_string(),
                        11.,
                        colors.muted,
                    );
                    let plus = egui::Rect::from_center_size(
                        pos2(row.right() - 11., row.center().y),
                        vec2(22., 24.),
                    );
                    if (ui.rect_contains_pointer(row) || self.selected == Some(node.id))
                        && ChromeButton::icon("Add child tag", Icon::Plus)
                            .show(ui, plus, (node.id, "add"))
                            .clicked()
                    {
                        create = Some(Some(node.id));
                    }
                    if parent == Some(node.id)
                        && let Some((_, name)) = &mut self.creating
                    {
                        moved = create_row(ui, width, Some(&node.path), name, &mut focus_new);
                    }
                }
                if let Some(rect) = drop_gap(ui, width, rows.len(), prior) {
                    gap = Some(rect);
                }
                if next_drop.is_none()
                    && can_move
                    && pointer
                        .zip(gap)
                        .is_some_and(|(point, gap)| gap.contains(point))
                {
                    next_drop = prior.filter(|drop| {
                        egui::DragAndDrop::payload::<i64>(ui.ctx())
                            .is_some_and(|source| *source == drop.source)
                    });
                }
                if ui.input(|input| input.pointer.primary_released())
                    && let Some(drop) = next_drop.take()
                    && egui::DragAndDrop::take_payload::<i64>(ui.ctx())
                        .is_some_and(|id| *id == drop.source)
                    && let Some(source) = find(&self.tags, drop.source)
                {
                    moved = Some(TagChange::Update(
                        source.id,
                        TagEdit {
                            name: source.name.clone(),
                            color: source.color.clone(),
                            parent_id: drop.parent,
                            position: Some(drop.position),
                        },
                    ));
                    if let Some(parent) = drop.parent {
                        self.collapsed.remove(&parent);
                    }
                }
                if let Some((None, name)) = &mut self.creating {
                    moved = create_row(ui, width, None, name, &mut focus_new);
                } else {
                    let (_, row) = ui.allocate_space(vec2(width - 8., CONTROL_HEIGHT));
                    if ChromeButton::labeled("New tag", Some(Icon::Plus))
                        .show(ui, row, "new tag")
                        .clicked()
                    {
                        create = Some(None);
                    }
                }
            });
        if self.drop_preview != next_drop {
            self.drop_preview = next_drop;
            ui.ctx().request_repaint();
        }
        if let Some(id) = branch
            && !self.collapsed.remove(&id)
        {
            self.collapsed.insert(id);
        }
        if let Some(id) = pick {
            self.pick(Some(id));
        }
        if let Some(parent) = create
            && self.pick(None)
        {
            self.creating = Some((parent, String::new()));
            self.focus_new_name = true;
            self.search.clear();
            if let Some(parent) = parent {
                self.collapsed.remove(&parent);
            }
        }
        if let Some(change) = moved {
            self.receiver = Some(run(ui.ctx(), Some(change)));
        }
    }

    fn dirty(&self) -> bool {
        self.selected
            .and_then(|id| find(&self.tags, id))
            .zip(self.draft.as_ref())
            .is_some_and(|(node, draft)| Draft::from(node) != *draft)
    }

    fn pick(&mut self, id: Option<i64>) -> bool {
        if self.dirty() {
            self.error = Some("Save or discard your changes first.".into());
            return false;
        }
        self.selected = id;
        self.draft = id.and_then(|id| find(&self.tags, id).map(Draft::from));
        self.confirm_delete = false;
        self.creating = None;
        self.error = None;
        true
    }

    fn editor(&mut self, ui: &mut Ui) -> Option<String> {
        let colors = chrome::palette(ui.ctx());
        let Some((node, draft)) = self
            .selected
            .and_then(|id| find(&self.tags, id))
            .zip(self.draft.as_mut())
        else {
            ui.label(RichText::new("Select a tag to edit it.").color(colors.muted));
            return None;
        };
        chrome::heading_label(ui, &node.path, 19.);
        let count = if node.sample_count == 1 {
            "1 sample".into()
        } else {
            format!("{} samples", node.sample_count)
        };
        let unchanged = *draft == Draft::from(node);
        let filter = ui
            .horizontal(|ui| {
                ui.label(chrome::value_label(ui.painter(), &count, 13., colors.muted));
                ui.add_space(12.);
                ChromeButton::action("Filter library", ButtonStyle::Secondary)
                    .add_enabled(ui, unchanged)
                    .clicked()
            })
            .inner;
        if filter {
            return Some(node.path.clone());
        }
        ui.add_space(12.);
        ui.label(RichText::new("Name").color(colors.secondary));
        ui.add_space(6.);
        chrome::text_field(
            ui,
            &mut draft.name,
            "",
            vec2(ui.available_width().min(360.), 32.),
            egui::Align2::LEFT_CENTER,
        );
        ui.add_space(12.);
        ui.label(RichText::new("Parent").color(colors.secondary));
        ui.add_space(6.);
        let parent = draft.parent.and_then(|id| find(&self.tags, id));
        let (_, control) = ui.allocate_space(vec2(ui.available_width().min(360.), 32.));
        let button = (ChromeButton {
            style: chrome::ButtonStyle::Field,
            trailing: Some(Icon::Down),
            ..ChromeButton::labeled(parent.map_or("Top level", |parent| &parent.path), None)
        })
        .show(ui, control, "tag parent");
        if button.clicked() {
            self.parent_search.clear();
        }
        let popup = egui::Popup::menu(&button);
        #[cfg(feature = "screenshot")]
        let popup = crate::screenshot::open_popup(popup, ui.ctx(), "tag-parent");
        popup
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show_animated(|ui| {
                ui.set_width(control.width().min(300.));
                let input = chrome::text_field(
                    ui,
                    &mut self.parent_search,
                    "Find a parent tag",
                    vec2(ui.available_width(), 30.),
                    egui::Align2::LEFT_CENTER,
                );
                if button.clicked() {
                    input.request_focus();
                }
                let needle = self.parent_search.trim().to_lowercase();
                let mut candidates = Vec::new();
                crate::search::flatten(&self.tags, &mut candidates);
                egui::ScrollArea::vertical()
                    .max_height(240.)
                    .show(ui, |ui| {
                        let roots = std::iter::once((None, "Top level"));
                        let folders = candidates
                            .into_iter()
                            .filter(|candidate| {
                                candidate.id != node.id
                                    && !candidate
                                        .path
                                        .strip_prefix(&node.path)
                                        .is_some_and(|rest| rest.starts_with('/'))
                                    && candidate.path.to_lowercase().contains(&needle)
                            })
                            .map(|candidate| (Some(candidate.id), candidate.path.as_str()));
                        for (id, label) in roots.chain(folders) {
                            let (_, rect) = ui.allocate_space(vec2(ui.available_width(), 28.));
                            if (ChromeButton {
                                selected: draft.parent == id,
                                ..ChromeButton::labeled(label, Some(Icon::Tag))
                            })
                            .show(ui, rect, ("parent", id))
                            .clicked()
                            {
                                draft.parent = id;
                                ui.close();
                            }
                        }
                    });
            });
        ui.add_space(12.);
        ui.label(RichText::new("Color").color(colors.secondary));
        ui.add_space(6.);
        if ui.radio(draft.color.is_none(), "Automatic").clicked() {
            draft.color = None;
        }
        ui.horizontal_wrapped(|ui| {
            let palette = chrome::palette(ui.ctx());
            let swatches = [
                palette.tag_drums,
                palette.tag_synths,
                palette.tag_fx,
                palette.tag_field,
                palette.tag_ambience,
                palette.tag_vocals,
                palette.tag_genre,
            ];
            for (i, color) in swatches.into_iter().enumerate() {
                let value = format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b());
                let (rect, response) = ui.allocate_exact_size(vec2(25., 27.), egui::Sense::click());
                ui.painter().circle_filled(rect.center(), 8., color);
                if draft.color.as_ref() == Some(&value) {
                    ui.painter().circle_stroke(
                        rect.center(),
                        10.,
                        egui::Stroke::new(1., colors.text),
                    );
                }
                if response.on_hover_text(format!("Color {}", i + 1)).clicked() {
                    draft.color = Some(value);
                }
            }
        });
        ui.add_space(8.);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Preview").color(colors.muted));
            ui.add_space(6.);
            let path = parent.map_or_else(
                || draft.name.clone(),
                |parent| format!("{}/{}", parent.path, draft.name),
            );
            let inherited = std::iter::successors(parent, |node| {
                node.parent_id.and_then(|id| find(&self.tags, id))
            })
            .find_map(|node| node.color.as_deref());
            let color = tag_color(
                chrome::palette(ui.ctx()),
                &path,
                draft.color.as_deref().or(inherited),
            );
            tag_pill(ui, &draft.name, color, false);
        });
        ui.add_space(12.);
        let can_save = *draft != Draft::from(node)
            && !draft.name.trim().is_empty()
            && !draft.name.contains('/');
        if ChromeButton::action("Save", ButtonStyle::Primary)
            .add_enabled(ui, can_save)
            .clicked()
        {
            let update = TagEdit {
                name: draft.name.clone(),
                color: draft.color.clone(),
                parent_id: draft.parent,
                position: None,
            };
            self.receiver = Some(run(ui.ctx(), Some(TagChange::Update(node.id, update))));
        }
        if *draft != Draft::from(node)
            && ChromeButton::action("Discard changes", ButtonStyle::Secondary)
                .add(ui)
                .clicked()
        {
            *draft = Draft::from(node);
            self.error = None;
        }
        ui.separator();
        let siblings = node
            .parent_id
            .and_then(|id| find(&self.tags, id))
            .map_or(self.tags.as_slice(), |parent| &parent.children);
        if let Some(position) = siblings.iter().position(|other| other.id == node.id) {
            ui.horizontal(|ui| {
                ui.label("Order");
                ui.add_space(8.);
                for (title, next) in [
                    ("Move up", position.checked_sub(1)),
                    (
                        "Move down",
                        (position + 1 < siblings.len()).then_some(position + 1),
                    ),
                ] {
                    if ChromeButton::action(title, ButtonStyle::Secondary)
                        .add_enabled(ui, unchanged && next.is_some())
                        .clicked()
                        && let Some(next) = next
                    {
                        self.receiver = Some(run(
                            ui.ctx(),
                            Some(TagChange::Update(
                                node.id,
                                TagEdit {
                                    name: node.name.clone(),
                                    color: node.color.clone(),
                                    parent_id: node.parent_id,
                                    position: Some(next),
                                },
                            )),
                        ));
                    }
                    ui.add_space(5.);
                }
            });
        }
        if ChromeButton::action("Delete…", ButtonStyle::Secondary)
            .add_enabled(ui, unchanged)
            .clicked()
        {
            self.confirm_delete = true;
        }
        None
    }
}

fn create_row(
    ui: &mut Ui,
    width: f32,
    prefix: Option<&str>,
    name: &mut String,
    focus: &mut bool,
) -> Option<TagChange> {
    ui.horizontal(|ui| {
        if prefix.is_some() {
            ui.add_space(22.);
        }
        let response = chrome::text_field(
            ui,
            name,
            "New tag name",
            vec2(width - 92., 28.),
            egui::Align2::LEFT_CENTER,
        );
        if std::mem::take(focus) {
            response.request_focus();
        }
        if (ChromeButton::action("Add", ButtonStyle::Secondary)
            .add(ui)
            .clicked()
            || response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
            && !name.trim().is_empty()
            && !name.contains('/')
        {
            let path = prefix.map_or_else(
                || name.trim().to_owned(),
                |prefix| format!("{prefix}/{}", name.trim()),
            );
            Some(TagChange::Create(path))
        } else {
            None
        }
    })
    .inner
}

fn run(ctx: &egui::Context, action: Option<TagChange>) -> Receiver<Reply> {
    let (sender, receiver) = mpsc::channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let edited = action.is_some();
        let result = action.map_or_else(|| read_tags().map(|tags| (tags, None)), change_tag);
        let _ = sender.send(
            result
                .map(|(tags, selected)| (tags, selected, edited))
                .map_err(|error| error.to_string()),
        );
        ctx.request_repaint();
    });
    receiver
}

fn find(tags: &[TagNode], id: i64) -> Option<&TagNode> {
    tags.iter().find_map(|tag| {
        if tag.id == id {
            Some(tag)
        } else {
            find(&tag.children, id)
        }
    })
}

fn stored_color(stored: Option<&str>) -> Option<Color32> {
    if let Some(color) = stored.and_then(|hex| hex.strip_prefix('#'))
        && color.len() == 6
        && let Ok(value) = u32::from_str_radix(color, 16)
    {
        let [_, r, g, b] = value.to_be_bytes();
        return Some(Color32::from_rgb(r, g, b));
    }
    None
}

pub fn tag_color(palette: &crate::palettes::Palette, path: &str, stored: Option<&str>) -> Color32 {
    stored_color(stored).unwrap_or_else(|| root_color(palette, path))
}

fn root_color(palette: &crate::palettes::Palette, path: &str) -> Color32 {
    match path.split('/').next().unwrap_or_default() {
        "Drums" => palette.tag_drums,
        "Synths" => palette.tag_synths,
        "FX" => palette.tag_fx,
        "Field" => palette.tag_field,
        "Ambience" => palette.tag_ambience,
        "Vocals" => palette.tag_vocals,
        "Genre" => palette.tag_genre,
        _ => palette.tag_fallback,
    }
}

pub fn tag_pill(ui: &mut Ui, label: &str, color: Color32, removable: bool) -> egui::Response {
    let colors = chrome::palette(ui.ctx());
    let label_width = ui
        .painter()
        .layout_no_wrap(
            label.to_owned(),
            egui::FontId::proportional(12.),
            colors.text,
        )
        .size()
        .x;
    let width = (label_width + if removable { 32. } else { 14. }).min(ui.available_width());
    let (rect, response) = ui.allocate_exact_size(
        vec2(width, 22.),
        if removable {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    ui.painter().rect_filled(
        rect,
        5.,
        chrome::palette(ui.ctx())
            .tag_ground
            .lerp_to_gamma(color, 0.34),
    );
    let label_rect = egui::Rect::from_min_max(
        rect.min + vec2(7., 0.),
        rect.max - vec2(if removable { 18. } else { 7. }, 0.),
    );
    chrome::fitted_text(
        ui.painter(),
        label_rect,
        label,
        false,
        12.,
        colors.text.lerp_to_gamma(color, 0.13),
    );
    if removable {
        chrome::icon(
            ui.painter(),
            rect.right_center() - vec2(9., 0.),
            Icon::Close,
            colors.secondary,
            false,
        );
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Remove tag {label}"))
        });
        return response;
    }
    response
}

pub fn tag_rows<'a>(
    tags: &'a [TagNode],
    palette: &crate::palettes::Palette,
    collapsed: &BTreeSet<i64>,
    needle: &str,
) -> Vec<(&'a TagNode, usize, Color32)> {
    let mut rows = Vec::new();
    flatten(
        tags,
        palette,
        0,
        palette.tag_fallback,
        collapsed,
        needle,
        &mut rows,
    );
    rows
}

fn flatten<'a>(
    tags: &'a [TagNode],
    palette: &crate::palettes::Palette,
    depth: usize,
    color: Color32,
    collapsed: &BTreeSet<i64>,
    needle: &str,
    rows: &mut Vec<(&'a TagNode, usize, Color32)>,
) {
    for tag in tags {
        let color = if depth > 0 {
            stored_color(tag.color.as_deref()).unwrap_or(color)
        } else {
            tag_color(palette, &tag.path, tag.color.as_deref())
        };
        if needle.is_empty() || tag.path.to_lowercase().contains(needle) {
            rows.push((tag, depth, color));
        }
        if !collapsed.contains(&tag.id) || !needle.is_empty() {
            flatten(
                &tag.children,
                palette,
                depth + 1,
                color,
                collapsed,
                needle,
                rows,
            );
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct TagDrop {
    source: i64,
    parent: Option<i64>,
    position: usize,
    boundary: usize,
    indent: usize,
}

fn drop_boundary(rows: &[(&TagNode, usize, Color32)], index: usize, before: bool) -> usize {
    if before {
        return index;
    }
    let node = rows[index].0;
    let after = index + 1;
    rows[after..]
        .iter()
        .position(|(tag, _, _)| {
            !tag.path
                .strip_prefix(&node.path)
                .is_some_and(|rest| rest.starts_with('/'))
        })
        .map_or(rows.len(), |offset| after + offset)
}

fn drop_gap(ui: &mut Ui, width: f32, boundary: usize, drop: Option<TagDrop>) -> Option<egui::Rect> {
    let here = drop.filter(|drop| drop.boundary == boundary);
    let progress = ui.ctx().animate_bool_with_time(
        ui.scope_id().with(("tag drop gap", boundary)),
        here.is_some(),
        0.11,
    );
    if progress <= 0. {
        return None;
    }
    let (_, rect) = ui.allocate_space(vec2(width - 8., 13. * progress));
    if let Some(drop) = here {
        let x = rect.left() + 24. + drop.indent.min(5) as f32 * 13.;
        let y = rect.center().y;
        let accent = chrome::palette(ui.ctx()).accent;
        ui.painter()
            .hline(x..=(rect.right() - 5.), y, egui::Stroke::new(1.5, accent));
        ui.painter().circle_filled(pos2(x, y), 2., accent);
        return Some(rect);
    }
    None
}

fn drop_destination(
    tags: &[TagNode],
    source: &TagNode,
    target: &TagNode,
    at: f32,
) -> Option<(Option<i64>, usize)> {
    if source.id == target.id
        || target
            .path
            .strip_prefix(&source.path)
            .is_some_and(|suffix| suffix.starts_with('/'))
    {
        return None;
    }
    let inside = (0.25..0.75).contains(&at);
    let parent = if inside {
        Some(target.id)
    } else {
        target.parent_id
    };
    let siblings = parent
        .and_then(|id| find(tags, id))
        .map_or(tags, |node| &node.children);
    if siblings
        .iter()
        .any(|tag| tag.id != source.id && tag.name.eq_ignore_ascii_case(&source.name))
    {
        return None;
    }
    let mut others = siblings.iter().filter(|tag| tag.id != source.id);
    let position = if inside {
        others.count()
    } else {
        others.position(|tag| tag.id == target.id)? + usize::from(at >= 0.75)
    };
    Some((parent, position))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filtered_tag_rows_keep_inherited_colors_when_the_parent_is_hidden() {
        let mut override_tag = tag(3, "Drums/Hats", Some(1), vec![]);
        override_tag.color = Some("#68a954".into());
        let mut group = tag(
            1,
            "Drums",
            None,
            vec![tag(2, "Drums/Kick", Some(1), vec![]), override_tag],
        );
        group.color = Some("#a16e9d".into());
        let tags = [group];
        let palette = chrome::Theme::Cobalt.palette();
        let collapsed = BTreeSet::from([1]);
        let kick = tag_rows(&tags, palette, &collapsed, "kick");
        let hats = tag_rows(&tags, palette, &collapsed, "hats");
        assert_eq!(
            (kick[0].0.id, kick[0].2),
            (2, Color32::from_rgb(161, 110, 157))
        );
        assert_eq!(
            (hats[0].0.id, hats[0].2),
            (3, Color32::from_rgb(104, 169, 84))
        );
    }

    #[test]
    fn after_a_group_opens_the_gap_below_its_visible_children() {
        let children = vec![tag(2, "Drums/Kick", Some(1), Vec::new())];
        let group = tag(1, "Drums", None, children);
        let sibling = tag(3, "Drumsynth", None, Vec::new());
        let rows = [
            (&group, 0, Color32::WHITE),
            (&group.children[0], 1, Color32::WHITE),
            (&sibling, 0, Color32::WHITE),
        ];
        assert_eq!(drop_boundary(&rows, 0, true), 0);
        assert_eq!(drop_boundary(&rows, 0, false), 2);
        assert_eq!(drop_boundary(&rows, 2, false), 3);
    }

    fn tag(id: i64, path: &str, parent_id: Option<i64>, children: Vec<TagNode>) -> TagNode {
        TagNode {
            id,
            path: path.into(),
            name: path.rsplit('/').next().unwrap().into(),
            parent_id,
            children,
            sample_count: 0,
            color: None,
        }
    }

    #[test]
    fn dragging_into_a_group_and_below_it_have_different_destinations() {
        let tree = [
            tag(1, "Drums", None, vec![tag(2, "Drums/Rim", Some(1), vec![])]),
            tag(3, "Bass", None, vec![]),
        ];
        let (target, source) = (&tree[0], &tree[1]);
        assert_eq!(
            drop_destination(&tree, source, target, 0.1),
            Some((None, 0))
        );
        assert_eq!(
            drop_destination(&tree, source, target, 0.5),
            Some((Some(1), 1))
        );
        assert_eq!(
            drop_destination(&tree, source, target, 0.9),
            Some((None, 1))
        );
        assert_eq!(
            drop_destination(&tree, target, &target.children[0], 0.5),
            None
        );
    }
}
