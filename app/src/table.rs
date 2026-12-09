use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use eframe::egui::{self, Align2, Rect, Stroke, Ui, pos2, vec2};
use sift_engine::browser::search_tokens;

use crate::chrome::PopupMotion as _;
use crate::chrome::{self, ChromeButton, Icon};
use crate::library::{Column, Library};
use crate::media::Media;
use crate::sample_menu::{Command, SampleMenu};
use crate::search::Filters;
use crate::waveform;

const HEADER_HEIGHT: f32 = 34.;
const ROW_SCROLL_ID: &str = "sample rows";
const HIDDEN_OPACITY: f32 = 0.5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum RowDensity {
    #[default]
    Standard,
    Compact,
    Tiny,
}

impl RowDensity {
    pub const OPTIONS: [(Self, &'static str); 3] = [
        (Self::Standard, "Standard"),
        (Self::Compact, "Compact"),
        (Self::Tiny, "Tiny"),
    ];

    fn height(self) -> f32 {
        match self {
            Self::Standard => 35.,
            Self::Compact => 29.,
            Self::Tiny => 24.,
        }
    }

    fn caption_split(self, compact_view: bool) -> Option<f32> {
        match (compact_view, self) {
            (true, Self::Standard) => Some(19.),
            (true, Self::Compact) => Some(16.),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum ScrollRows {
    #[default]
    Keep,
    Reset,
    RevealSelection,
}

impl ScrollRows {
    fn area(self, ui: &Ui, height: f32, row_height: f32, row: Option<usize>) -> egui::ScrollArea {
        let reveal = if self == Self::RevealSelection {
            row
        } else {
            None
        };
        let area = chrome::vertical_rows(ui, ROW_SCROLL_ID, height, row_height, reveal);
        if self == Self::Reset {
            area.vertical_scroll_offset(0.)
        } else {
            area
        }
    }
}

pub enum TableAction {
    Sort(Column),
    Select(usize, egui::Modifiers),
    Context(usize),
    HoverPreview(usize),
    Play(usize),
    PlayFromWaveform(usize, f64),
    Drag(usize),
    Favorite(usize),
    Menu(usize, Command),
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ColumnLayout {
    order: Vec<Column>,
    full: ColumnPrefs,
    compact: ColumnPrefs,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct ColumnPrefs {
    hidden: BTreeSet<Column>,
    widths: BTreeMap<Column, f32>,
}

impl Default for ColumnLayout {
    fn default() -> Self {
        Self {
            order: Column::ALL.to_vec(),
            full: ColumnPrefs {
                hidden: BTreeSet::from([
                    Column::Source,
                    Column::Type,
                    Column::Tags,
                    Column::Folder,
                    Column::Added,
                    Column::Created,
                    Column::Uses,
                ]),
                widths: BTreeMap::new(),
            },
            compact: ColumnPrefs {
                hidden: BTreeSet::from([
                    Column::Source,
                    Column::Type,
                    Column::Bpm,
                    Column::Key,
                    Column::Added,
                    Column::Created,
                    Column::Uses,
                    Column::Tags,
                    Column::Folder,
                ]),
                widths: BTreeMap::new(),
            },
        }
    }
}

impl ColumnLayout {
    fn preferences(&self, compact: bool) -> &ColumnPrefs {
        if compact { &self.compact } else { &self.full }
    }

    fn preferences_mut(&mut self, compact: bool) -> &mut ColumnPrefs {
        if compact {
            &mut self.compact
        } else {
            &mut self.full
        }
    }

    fn visible(&self, compact: bool) -> Vec<Column> {
        let hidden = &self.preferences(compact).hidden;
        let mut columns = Vec::new();
        for &column in self.order.iter().chain(&Column::ALL) {
            if (column == Column::Name || !hidden.contains(&column)) && !columns.contains(&column) {
                columns.push(column);
            }
        }
        columns
    }

    fn width(&self, column: Column, compact: bool) -> f32 {
        self.preferences(compact)
            .widths
            .get(&column)
            .copied()
            .filter(|width| width.is_finite())
            .unwrap_or_else(|| column.default_width(compact))
            .clamp(column.minimum_width(compact), 600.)
    }

    fn minimum(&self, compact: bool) -> f32 {
        self.visible(compact)
            .iter()
            .map(|column| self.width(*column, compact))
            .sum::<f32>()
            + 76.
    }

    fn reorder(&mut self, moved: Column, next: Option<Column>) {
        let mut order = Vec::new();
        for column in self.order.iter().chain(&Column::ALL) {
            if !order.contains(column) {
                order.push(*column);
            }
        }
        order.retain(|column| *column != moved);
        let index = next
            .and_then(|next| order.iter().position(|column| *column == next))
            .unwrap_or(order.len());
        order.insert(index, moved);
        self.order = order;
    }
}

const COLUMNS_MENU_WIDTH: f32 = 300.;

struct Columns {
    cells: Vec<(Column, Rect)>,
}

impl Columns {
    fn new(row: Rect, layout: &ColumnLayout, compact: bool) -> Self {
        let start = row.left() + 38.0;
        let visible = layout.visible(compact);
        let fixed = visible
            .iter()
            .filter(|column| **column != Column::Name)
            .map(|&column| layout.width(column, compact))
            .sum::<f32>();
        let name_width = (row.width() - 76. - fixed).max(Column::Name.minimum_width(compact));
        let mut x = start;
        let cells = visible
            .into_iter()
            .map(|column| {
                let width = if column == Column::Name {
                    name_width
                } else {
                    layout.width(column, compact)
                };
                let cell = Rect::from_min_size(
                    pos2(x, row.top()),
                    vec2((width - 6.).max(0.), row.height()),
                );
                x += width;
                (column, cell)
            })
            .collect();
        Self { cells }
    }

    fn favorite(row: Rect) -> Rect {
        Rect::from_center_size(pos2(row.right() - 21., row.center().y), vec2(23., 23.))
    }

    fn for_row(&self, row: Rect) -> impl Iterator<Item = (Column, Rect)> {
        self.cells.iter().map(move |&(column, cell)| {
            (
                column,
                Rect::from_min_max(
                    pos2(cell.left(), row.top()),
                    pos2(cell.right(), row.bottom()),
                ),
            )
        })
    }
}

pub struct Table<'a> {
    pub library: &'a Library,
    pub matches: &'a [usize],
    pub selected: Option<usize>,
    pub selected_ids: &'a BTreeSet<i32>,
    /// The sorted column and whether it sorts descending. `None` while results are shuffled.
    pub sort: Option<(Column, bool)>,
    pub position: f64,
    pub playing: bool,
    pub hover_preview: bool,
    pub scroll_rows: ScrollRows,
    pub compact: bool,
    pub spectral: bool,
    pub waveform_style: waveform::WaveformStyle,
    pub filters: &'a Filters,
    pub search: &'a str,
    pub density: RowDensity,
    pub compact_subtitles: bool,
}

fn filename_matches(filename: &str, tokens: &[&str]) -> Vec<Range<usize>> {
    if tokens.is_empty() {
        return Vec::new();
    }
    let filename = filename.to_ascii_lowercase();
    let mut ranges: Vec<_> = tokens
        .iter()
        .flat_map(|&token| {
            filename
                .match_indices(token)
                .map(move |(start, hit)| start..start + hit.len())
        })
        .collect();
    ranges.sort_unstable_by_key(|range| range.start);
    let mut merged: Vec<Range<usize>> = Vec::new();
    for range in ranges {
        if let Some(last) = merged.last_mut()
            && range.start <= last.end
        {
            last.end = last.end.max(range.end);
        } else {
            merged.push(range);
        }
    }
    merged
}

impl Table<'_> {
    pub fn show(
        &self,
        ui: &mut Ui,
        region: Rect,
        media: &mut Media,
        menu: &mut SampleMenu,
        round_bpm: &mut bool,
        layout: &mut ColumnLayout,
    ) -> Option<TableAction> {
        let content_width = layout.minimum(self.compact).max(region.width() - 8.);
        let horizontal = content_width + 8. > region.width() + 0.5;
        let mut show =
            |ui: &mut Ui, region| self.render(ui, region, media, menu, round_bpm, layout);
        if horizontal {
            return ui
                .scope_builder(
                    egui::UiBuilder::new()
                        .id_salt("table viewport")
                        .max_rect(region),
                    |ui| {
                        ui.set_clip_rect(region.intersect(ui.clip_rect()));
                        egui::ScrollArea::horizontal()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                let (_, table) = ui
                                    .allocate_space(vec2(content_width + 8., region.height() - 8.));
                                show(ui, table)
                            })
                            .inner
                    },
                )
                .inner;
        }
        show(ui, region)
    }

    fn render(
        &self,
        ui: &mut Ui,
        region: Rect,
        media: &mut Media,
        menu: &mut SampleMenu,
        round_bpm: &mut bool,
        layout: &mut ColumnLayout,
    ) -> Option<TableAction> {
        let colors = chrome::palette(ui.ctx());
        let row_height = self.density.height();
        let show_caption = self.compact && self.compact_subtitles;
        let caption_split = self.density.caption_split(show_caption);
        let query = self.search.to_ascii_lowercase();
        let tokens: Vec<_> = search_tokens(&query).collect();
        let header = Rect::from_min_size(region.min, vec2(region.width(), HEADER_HEIGHT));
        ui.painter().rect_filled(header, 0., colors.side);
        ui.painter().hline(
            header.x_range(),
            header.bottom() - 0.5,
            Stroke::new(1., colors.divider),
        );
        let content_width = region.width() - 8.;
        let columns = Columns::new(
            Rect::from_min_size(header.min, vec2(content_width, HEADER_HEIGHT)),
            layout,
            self.compact,
        );
        let mut action = None;
        let mut header_menu = ui.interact(
            header,
            ui.scope_id().with("column settings"),
            egui::Sense::click(),
        );
        let reorder_id = header_menu.id.with("column reorder");
        let (press, pointer, down, released) = ui.input(|input| {
            (
                input.pointer.button_pressed(egui::PointerButton::Primary),
                input.pointer.interact_pos(),
                input.pointer.primary_down(),
                input.pointer.primary_released(),
            )
        });
        for &(column, rect) in &columns.cells {
            let mut label = column.label().to_owned();
            if let Some((sorted, descending)) = self.sort
                && column == sorted
            {
                label.push_str(if descending { " ↓" } else { " ↑" });
            }
            let label_rect = rect.shrink2(vec2(5., 0.));
            chrome::fitted_heading(ui.painter(), label_rect, &label, 12., colors.muted);
            {
                let response = ui
                    .interact(
                        rect.shrink2(vec2(5., 0.)),
                        ui.scope_id().with(column),
                        egui::Sense::click_and_drag(),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, column.label())
                });
                if response.clicked() && column.sortable() {
                    action = Some(TableAction::Sort(column));
                }
                if press
                    && response.is_pointer_button_down_on()
                    && let Some(origin) = pointer
                {
                    ui.data_mut(|data| data.insert_temp(reorder_id, (column, origin)));
                }
                header_menu = header_menu.union(response);
            }
            resize_handle(ui, rect, column, &columns, layout, self.compact);
        }
        let drag = ui.data_mut(|data| {
            let drag = data.get_temp::<(Column, egui::Pos2)>(reorder_id);
            if !down || released {
                data.remove::<(Column, egui::Pos2)>(reorder_id);
            }
            drag
        });
        if let Some(((moved, origin), pointer)) = drag.zip(pointer)
            && origin.distance(pointer) >= 5.
            && header.intersect(ui.clip_rect()).contains(pointer)
        {
            let next = columns
                .cells
                .iter()
                .find(|(column, rect)| *column != moved && pointer.x < rect.center().x);
            let line = next.map_or_else(
                || {
                    columns
                        .cells
                        .last()
                        .map_or(header.right(), |(_, rect)| rect.right() + 4.)
                },
                |(_, rect)| rect.left(),
            );
            ui.painter()
                .vline(line, header.y_range(), Stroke::new(1.5, colors.accent));
            if released {
                layout.reorder(moved, next.map(|(column, _)| *column));
                action = None;
            } else {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            }
        }
        let popup = egui::Popup::context_menu(&header_menu);
        #[cfg(feature = "screenshot")]
        let popup = if crate::screenshot::is(ui.ctx(), "columns") {
            popup.open(true).at_position(header_menu.rect.center())
        } else {
            popup
        };
        popup
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show_animated(|ui| {
                ui.set_width(COLUMNS_MENU_WIDTH);
                chrome::heading_label(ui, "Columns", 13.);
                ui.add_space(5.);
                let prefs = layout.preferences_mut(self.compact);
                for column in Column::ALL {
                    let visible = !prefs.hidden.contains(&column);
                    if chrome::check_row(
                        ui,
                        column.label(),
                        column.description(),
                        visible,
                        column != Column::Name,
                    ) {
                        if visible {
                            prefs.hidden.insert(column);
                        } else {
                            prefs.hidden.remove(&column);
                        }
                    }
                }
            });
        let body = Rect::from_min_max(pos2(region.left(), header.bottom()), region.right_bottom());
        if self.matches.is_empty() {
            chrome::text(
                ui.painter(),
                body.center(),
                Align2::CENTER_CENTER,
                if self.library.samples.is_empty() {
                    "Open a folder to browse samples"
                } else {
                    "No matching samples"
                },
                13.,
                colors.dim,
            );
            return action;
        }

        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(body)
                .id_salt("sample-scroll"),
            |ui| {
                ui.set_clip_rect(body.intersect(ui.clip_rect()));
                ui.set_min_width(region.width());
                let selected_row = (self.scroll_rows == ScrollRows::RevealSelection)
                    .then(|| {
                        self.matches
                            .iter()
                            .position(|row| Some(*row) == self.selected)
                    })
                    .flatten();
                self.scroll_rows
                    .area(ui, body.height(), row_height, selected_row)
                    .show_rows(ui, row_height, self.matches.len(), |ui, range| {
                        ui.set_min_width(content_width);
                        for i in range {
                            let index = self.matches[i];
                            let (_, row) = ui.allocate_space(vec2(content_width, row_height));
                            let star_rect = Columns::favorite(row);
                            let sample = &self.library.samples[index];
                            let selected = self.selected_ids.contains(&sample.row.id);
                            let focused = Some(index) == self.selected;
                            if focused {
                                menu.anchor_quick_edit(row);
                            }
                            let favorite = sample.row.favorite != 0;
                            let hit = Rect::from_min_max(
                                row.min + vec2(34., 0.),
                                pos2(star_rect.left(), row.bottom()),
                            );
                            let response = ui.interact(
                                hit,
                                ui.scope_id().with(("sample", index)),
                                egui::Sense::click_and_drag(),
                            );
                            if selected_row == Some(i) {
                                response.request_focus();
                            }
                            response.widget_info(|| {
                                egui::WidgetInfo::selected(
                                    egui::Role::ListBoxOption,
                                    true,
                                    selected,
                                    &sample.row.filename,
                                )
                            });
                            let hidden = sample.row.hidden != 0;
                            let mut p = ui.painter().clone();
                            if hidden {
                                p.multiply_opacity(HIDDEN_OPACITY);
                            }
                            let fill = if selected || focused {
                                Some(colors.selected)
                            } else if response.hovered() {
                                Some(colors.hover)
                            } else {
                                None
                            };
                            if let Some(fill) = fill {
                                p.rect_filled(
                                    Rect::from_min_max(row.min, pos2(body.right(), row.bottom())),
                                    0.,
                                    fill,
                                );
                            }
                            p.hline(
                                body.x_range(),
                                row.bottom() - 0.5,
                                Stroke::new(1., colors.hairline),
                            );
                            if selected {
                                p.rect_filled(
                                    Rect::from_min_size(row.min, vec2(2., row_height)),
                                    0.,
                                    colors.dim,
                                );
                            }

                            let mut waveform_position = None;
                            for (column, cell) in columns.for_row(row) {
                                let row_data = &sample.row;
                                let value = match column {
                                    Column::Name => {
                                        let name = caption_split.map_or(cell, |split| {
                                            Rect::from_min_size(cell.min, vec2(cell.width(), split))
                                        });
                                        chrome::fitted_filename(
                                            &p,
                                            name,
                                            &row_data.filename,
                                            13.,
                                            colors.text,
                                            &filename_matches(&row_data.filename, &tokens),
                                        );
                                        if show_caption {
                                            let folder = self.library.folder(std::path::Path::new(
                                                &row_data.parent_path,
                                            ));
                                            let mut metadata = folder
                                                .map_or_else(String::new, |node| node.name.clone());
                                            if let Some(bpm) = row_data.bpm {
                                                if !metadata.is_empty() {
                                                    metadata.push_str(", ");
                                                }
                                                metadata.push_str(&format!("{bpm:.0} BPM"));
                                            }
                                            if let Some(key) = &row_data.key_name {
                                                if !metadata.is_empty() {
                                                    metadata.push_str(", ");
                                                }
                                                metadata.push_str(key);
                                            }
                                            if caption_split.is_some() {
                                                let caption = Rect::from_min_max(
                                                    pos2(cell.left(), name.bottom()),
                                                    cell.max,
                                                );
                                                chrome::fitted_text(
                                                    &p, caption, &metadata, false, 11., colors.dim,
                                                );
                                            } else if !metadata.is_empty() {
                                                response.clone().on_hover_text(metadata);
                                            }
                                        }
                                        continue;
                                    }
                                    Column::Wave => {
                                        let rect = Rect::from_center_size(
                                            cell.center(),
                                            vec2(cell.width(), (row_height - 8.).min(24.)),
                                        );
                                        let wave =
                                            media.thumbnail(index, sample, &self.library.peaks_dir);
                                        let duration = wave
                                            .as_ref()
                                            .map(|wave| wave.duration)
                                            .or_else(|| row_data.duration_ms.map(|ms| ms / 1000.));
                                        waveform_position = response
                                            .hover_pos()
                                            .filter(|&pointer| {
                                                rect.width() > 0.
                                                    && rect.contains(pointer)
                                                    && sample.row.missing == 0
                                                    && sample.row.availability == "local"
                                            })
                                            .zip(duration.filter(|duration| {
                                                duration.is_finite() && *duration > 0.
                                            }))
                                            .map(|(pointer, duration)| {
                                                (
                                                    pointer.x,
                                                    duration
                                                        * f64::from(
                                                            (pointer.x - rect.left())
                                                                / rect.width(),
                                                        ),
                                                )
                                            });
                                        let progress = focused
                                            .then_some(self.position)
                                            .filter(|progress| *progress > 0.);
                                        waveform::thumbnail(
                                            &p,
                                            rect,
                                            wave.as_deref(),
                                            progress,
                                            self.spectral,
                                            self.waveform_style,
                                        );
                                        if let Some((x, _)) = waveform_position {
                                            p.vline(
                                                x,
                                                rect.y_range(),
                                                Stroke::new(1., colors.text),
                                            );
                                            ui.ctx()
                                                .set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }
                                        continue;
                                    }
                                    Column::Bpm => row_data
                                        .bpm
                                        .map_or_else(|| "-".into(), |v| format!("{}", v.round())),
                                    Column::Key => {
                                        row_data.key_name.clone().unwrap_or_else(|| "-".into())
                                    }
                                    Column::Folder => self
                                        .library
                                        .scope_label(std::path::Path::new(&row_data.parent_path)),
                                    Column::Type => match row_data.sample_type.as_deref() {
                                        Some("loop") => "Loop".into(),
                                        Some("one-shot") => "One-shot".into(),
                                        _ => "-".into(),
                                    },
                                    Column::Source => {
                                        if row_data.catalog_source.as_deref() == Some("splice") {
                                            splice_mark(ui, cell);
                                        }
                                        continue;
                                    }
                                    Column::Tags => {
                                        let mut left = cell.left();
                                        for tag in &sample.tags {
                                            let room = cell.right() - left;
                                            if room < 24. {
                                                break;
                                            }
                                            let bounds = Rect::from_min_size(
                                                pos2(left, cell.center().y - 11.),
                                                vec2(room, 22.),
                                            );
                                            let mut pill = ui.new_child(
                                                egui::UiBuilder::new()
                                                    .id_salt(("column tag", index, tag.id))
                                                    .max_rect(bounds),
                                            );
                                            pill.set_clip_rect(bounds.intersect(ui.clip_rect()));
                                            if hidden {
                                                pill.multiply_opacity(HIDDEN_OPACITY);
                                            }
                                            let color = crate::tag_manager::tag_color(
                                                colors,
                                                &tag.path,
                                                tag.color.as_deref(),
                                            );
                                            let response = crate::tag_manager::tag_pill(
                                                &mut pill, &tag.path, color, false,
                                            )
                                            .on_hover_text(&tag.path);
                                            left += response.rect.width() + 4.;
                                        }
                                        continue;
                                    }
                                    Column::Uses => match row_data.use_count {
                                        0 => "-".into(),
                                        count => count.to_string(),
                                    },
                                    Column::Added => sample.added.clone(),
                                    Column::Created => sample.created.clone(),
                                    Column::Time => row_data.duration_ms.map_or_else(
                                        || "-".into(),
                                        |ms| chrome::time(ms / 1000., false),
                                    ),
                                };
                                let badge = match column {
                                    Column::Bpm => self.filters.tempo_match_badge(row_data.bpm),
                                    Column::Key => self
                                        .filters
                                        .is_relative_match(row_data.key_name.as_deref())
                                        .then_some("rel"),
                                    _ => None,
                                };
                                if let Some(badge) = badge {
                                    let label =
                                        chrome::value_galley(&p, &value, 12.5, colors.secondary);
                                    let badge_galley = p.layout_no_wrap(
                                        badge.into(),
                                        egui::FontId::proportional(9.5),
                                        colors.accent,
                                    );
                                    let width = badge_galley.size().x + 8.;
                                    let left = cell.left() + label.size().x + 5.;
                                    if left + width <= cell.right() {
                                        let rect = Rect::from_min_size(
                                            pos2(left, cell.center().y - 7.),
                                            vec2(width, 14.),
                                        );
                                        let label_position =
                                            cell.left_center() - vec2(0., label.size().y / 2.);
                                        p.galley(label_position, label, colors.secondary);
                                        p.rect_filled(rect, 4., colors.active);
                                        p.galley(
                                            rect.center() - badge_galley.size() / 2.,
                                            badge_galley,
                                            colors.accent,
                                        );
                                        continue;
                                    }
                                }
                                chrome::fitted_text(
                                    &p,
                                    cell,
                                    &value,
                                    false,
                                    12.5,
                                    if value == "-" {
                                        colors.dim
                                    } else {
                                        colors.secondary
                                    },
                                );
                            }
                            if response.drag_started()
                                && ui.input(|input| input.pointer.primary_down())
                                && crate::file_drag::supported()
                                && sample.row.missing == 0
                                && sample.row.availability == "local"
                            {
                                action = Some(TableAction::Drag(index));
                            } else if response.clicked_by(egui::PointerButton::Primary)
                                && let Some((_, position)) = waveform_position
                            {
                                action = Some(TableAction::PlayFromWaveform(index, position));
                            } else if response.double_clicked() {
                                action = Some(TableAction::Play(index));
                            } else if response.clicked() {
                                action = Some(TableAction::Select(index, click_modifiers(ui)));
                            } else if response.secondary_clicked() {
                                action = Some(TableAction::Context(index));
                            } else if self.hover_preview
                                && !focused
                                && response.hovered()
                                && waveform_position.is_none()
                                && sample.row.missing == 0
                                && sample.row.availability == "local"
                                && action.is_none()
                            {
                                action = Some(TableAction::HoverPreview(index));
                            }
                            if let Some(command) =
                                menu.show(&response, &sample.row, true, round_bpm)
                            {
                                action = Some(TableAction::Menu(index, command));
                            }
                            let (play_label, icon) = if focused && self.playing {
                                ("Pause", Icon::Pause)
                            } else {
                                ("Play", Icon::Play)
                            };
                            if ChromeButton::icon(play_label, icon)
                                .show(
                                    ui,
                                    Rect::from_center_size(
                                        pos2(row.left() + 17., row.center().y),
                                        vec2(25., row_height.min(26.)),
                                    ),
                                    ("play", index),
                                )
                                .clicked()
                            {
                                action = Some(TableAction::Play(index));
                            }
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
                            let star_response = ui
                                .interact(
                                    star_rect,
                                    ui.scope_id().with(("favorite", index)),
                                    egui::Sense::click(),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            star_response.widget_info(|| {
                                egui::WidgetInfo::selected(
                                    egui::Role::CheckBox,
                                    true,
                                    favorite,
                                    star.label,
                                )
                            });
                            let ink = if favorite {
                                colors.accent
                            } else if star_response.hovered() {
                                colors.secondary
                            } else {
                                colors.hairline
                            };
                            if hidden && !favorite && !star_response.hovered() {
                                chrome::icon(
                                    ui.painter(),
                                    star_rect.center(),
                                    Icon::EyeOff,
                                    colors.dim,
                                    false,
                                );
                            } else {
                                chrome::icon(
                                    ui.painter(),
                                    star_rect.center(),
                                    Icon::Star,
                                    ink,
                                    favorite,
                                );
                            }
                            if star_response.clicked() {
                                action = Some(TableAction::Favorite(index));
                            }
                        }
                    });
            },
        );
        action
    }
}

fn click_modifiers(ui: &Ui) -> egui::Modifiers {
    ui.input(|input| {
        input
            .events
            .iter()
            .rev()
            .find_map(|event| match event {
                egui::Event::PointerButton {
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers,
                    ..
                } => Some(*modifiers),
                _ => None,
            })
            .unwrap_or(input.modifiers)
    })
}

fn resize_handle(
    ui: &mut Ui,
    rect: Rect,
    column: Column,
    columns: &Columns,
    layout: &mut ColumnLayout,
    compact: bool,
) {
    if !column.resizable() {
        return;
    }
    let before_name = columns
        .cells
        .iter()
        .take_while(|(candidate, _)| *candidate != Column::Name)
        .any(|(candidate, _)| *candidate == column);
    let x = if before_name {
        rect.right() + 3.
    } else {
        rect.left() - 3.
    };
    let handle = Rect::from_center_size(pos2(x, rect.center().y), vec2(8., rect.height() - 8.));
    let response = ui
        .interact(
            handle,
            ui.scope_id().with(("resize column", column)),
            egui::Sense::drag(),
        )
        .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    let interaction = response.id.with("original width");
    if response.drag_started()
        && let Some(origin) = ui.input(|input| input.pointer.press_origin())
    {
        let width = layout.width(column, compact);
        ui.data_mut(|data| data.insert_temp(interaction, (origin.x, width)));
    }
    if response.dragged() || response.drag_stopped() {
        let start = ui.data_mut(|data| data.get_temp::<(f32, f32)>(interaction));
        if let Some(((origin, width), pointer)) = start.zip(response.interact_pointer_pos()) {
            let change = (pointer.x - origin) * if before_name { 1. } else { -1. };
            let next = (width + change).clamp(column.minimum_width(compact), 600.);
            layout.preferences_mut(compact).widths.insert(column, next);
            ui.ctx().request_repaint();
        }
    }
    if response.drag_stopped() {
        ui.data_mut(|data| data.remove::<(f32, f32)>(interaction));
    }
    if response.hovered() || response.dragged() {
        let colors = chrome::palette(ui.ctx());
        ui.painter().vline(
            x,
            handle.y_range(),
            Stroke::new(
                1.,
                if response.dragged() {
                    colors.accent
                } else {
                    colors.muted
                },
            ),
        );
    }
}

fn splice_mark(ui: &mut Ui, cell: Rect) {
    let id = egui::Id::unique("Splice source mark");
    let texture = ui
        .ctx()
        .data_mut(|data| data.get_temp::<egui::TextureHandle>(id));
    let texture = texture.or_else(|| {
        let image =
            eframe::icon_data::from_png_bytes(include_bytes!("../../assets/brand/splice-mark.png"))
                .ok()?;
        let size = [image.width as usize, image.height as usize];
        let texture = ui.ctx().load_texture(
            "Splice source mark",
            egui::ColorImage::from_rgba_unmultiplied(size, &image.rgba),
            egui::TextureOptions::LINEAR,
        );
        ui.ctx()
            .data_mut(|data| data.insert_temp(id, texture.clone()));
        Some(texture)
    });
    if let Some(texture) = texture {
        let rect = Rect::from_center_size(cell.center(), vec2(16., 16.));
        ui.painter()
            .rect_filled(rect, 4., egui::Color32::from_black_alpha(184));
        ui.painter().image(
            texture.id(),
            rect.shrink(2.),
            Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
            egui::Color32::WHITE,
        );
        ui.interact(rect, ui.next_auto_id(), egui::Sense::hover())
            .on_hover_text("Splice");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filename_highlights_use_the_same_words_and_case_rules_as_the_index() {
        let filename = "Élan_Rim-rim.WAV";
        let query = "wa-Élan.RIM".to_ascii_lowercase();
        let tokens: Vec<_> = search_tokens(&query).collect();
        let matches = filename_matches(filename, &tokens);
        assert_eq!(
            matches
                .into_iter()
                .map(|range| &filename[range])
                .collect::<Vec<_>>(),
            ["Élan", "Rim", "rim", "WA"]
        );
        assert_eq!(
            filename_matches("amen", &["am", "men"]).as_slice(),
            std::slice::from_ref(&(0..4))
        );
        assert!(filename_matches(filename, &["élan"]).is_empty());
        assert!(filename_matches(filename, &[]).is_empty());
    }

    #[test]
    fn reversing_direction_keeps_a_visible_selection_at_the_current_offset() {
        for (density, _) in RowDensity::OPTIONS {
            let ctx = egui::Context::default();
            let row_height = density.height();
            let height = row_height * 4.5;
            let frame = |request: ScrollRows, row: Option<usize>| {
                let mut observed = None;
                let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                    ui.spacing_mut().item_spacing.y = 0.;
                    let area = request.area(ui, height, row_height, row).show_rows(
                        ui,
                        row_height,
                        50,
                        |ui, rows| {
                            for _ in rows {
                                ui.allocate_space(vec2(300., row_height));
                            }
                        },
                    );
                    observed = Some((area.state.clamped_offset().y, area.inner_rect.height()));
                });
                output.textures_delta.clear();
                observed.unwrap()
            };
            frame(ScrollRows::Reset, None);
            let (offset, viewport_height) = frame(ScrollRows::RevealSelection, Some(15));
            assert_eq!(offset, 16. * row_height - viewport_height);
            assert_eq!(frame(ScrollRows::RevealSelection, Some(14)).0, offset);
            assert_eq!(frame(ScrollRows::RevealSelection, Some(0)).0, 0.);
        }
    }

    #[test]
    fn full_window_resize_moves_only_the_name_width() {
        let layout = ColumnLayout::default();
        let small = Columns::new(
            Rect::from_min_size(pos2(0., 0.), vec2(720., RowDensity::Standard.height())),
            &layout,
            false,
        );
        let large = Columns::new(
            Rect::from_min_size(pos2(0., 0.), vec2(1090., RowDensity::Standard.height())),
            &layout,
            false,
        );
        assert_eq!(large.cells[0].1.width() - small.cells[0].1.width(), 370.);
        for (a, b) in small.cells[1..].iter().zip(&large.cells[1..]) {
            assert_eq!(a.1.width(), b.1.width());
            assert_eq!(b.1.left() - a.1.left(), 370.);
        }
    }

    #[test]
    fn compact_list_fits_the_minimum_width() {
        let row = Rect::from_min_size(pos2(0., 0.), vec2(432., RowDensity::Standard.height()));
        let columns = Columns::new(row, &ColumnLayout::default(), true);
        assert_eq!(
            columns
                .cells
                .iter()
                .filter(|(_, cell)| cell.width() > 0.)
                .count(),
            3
        );
        assert!(columns.cells.last().unwrap().1.right() < Columns::favorite(row).left());
    }

    #[test]
    fn column_order_is_shared_and_visibility_and_widths_are_per_view() {
        let mut layout = ColumnLayout::default();
        layout.reorder(Column::Time, Some(Column::Name));
        layout.full.hidden.remove(&Column::Tags);
        layout.full.widths.insert(Column::Wave, 225.);
        let saved = serde_json::to_string(&layout).unwrap();
        let restored: ColumnLayout = serde_json::from_str(&saved).unwrap();

        assert_eq!(restored.visible(false)[0], Column::Time);
        assert_eq!(restored.visible(true)[0], Column::Time);
        assert!(restored.visible(false).contains(&Column::Tags));
        assert!(!restored.visible(true).contains(&Column::Tags));
        assert_eq!(restored.width(Column::Wave, false), 225.);
        assert_eq!(
            restored.width(Column::Wave, true),
            Column::Wave.default_width(true)
        );
    }
}
