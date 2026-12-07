use eframe::egui::{self, Align2, Rect, Stroke, Ui, pos2, vec2};

use crate::chrome::{
    self, ACCENT, ChromeButton, DIM, DIVIDER, HAIRLINE, HOVER, Icon, SECONDARY, SELECTED, SIDE,
    TEXT,
};
use crate::library::{Column, Library};
use crate::media::Media;
use crate::waveform;

pub const ROW_HEIGHT: f32 = 35.;
const HEADER_HEIGHT: f32 = 34.;

pub enum TableAction {
    Sort(Column),
    Select(usize),
    Play(usize),
    Favorite(usize),
}

struct Columns {
    names: [Rect; 7],
    row: Rect,
}

impl Columns {
    fn new(row: Rect) -> Self {
        let start = row.left() + 38.0;
        let wave_width = (row.width() * 0.19).clamp(115., 238.);
        let fixed = [54., 52., wave_width, 91., 101., 69.];
        let name_width = (row.width() - 38. - 38. - fixed.iter().sum::<f32>()).max(85.);
        let mut x = start;
        let widths = [
            name_width, fixed[0], fixed[1], fixed[2], fixed[3], fixed[4], fixed[5],
        ];
        Self {
            row,
            names: widths.map(|width| {
                let cell = Rect::from_min_size(pos2(x, row.top()), vec2(width - 6., row.height()));
                x += width;
                cell
            }),
        }
    }

    fn favorite(&self) -> Rect {
        Rect::from_center_size(
            pos2(self.row.right() - 21., self.row.center().y),
            vec2(23., 23.),
        )
    }
}

pub struct Table<'a> {
    pub library: &'a Library,
    pub matches: &'a [usize],
    pub selected: Option<usize>,
    pub sort: (Column, bool),
    pub position: f64,
    pub playing: bool,
    pub ensure_selection_visible: bool,
    pub reset_scroll: bool,
}

impl Table<'_> {
    pub fn show(&self, ui: &mut Ui, region: Rect, media: &mut Media) -> Option<TableAction> {
        let header = Rect::from_min_size(region.min, vec2(region.width(), HEADER_HEIGHT));
        ui.painter().rect_filled(header, 0., SIDE);
        ui.painter().hline(
            header.x_range(),
            header.bottom() - 0.5,
            Stroke::new(1., DIVIDER),
        );
        let content_width = region.width() - 8.;
        let columns = Columns::new(Rect::from_min_size(
            header.min,
            vec2(content_width, HEADER_HEIGHT),
        ));
        let mut action = None;
        for (column, rect) in Column::ALL.into_iter().zip(columns.names) {
            let mut label = column.label().to_owned();
            if column == self.sort.0 {
                label.push_str(if self.sort.1 { " ↓" } else { " ↑" });
            }
            chrome::text(
                ui.painter(),
                rect.left_center(),
                Align2::LEFT_CENTER,
                &label,
                11.5,
                DIM,
            );
            if column != Column::Wave {
                let response = ui
                    .interact(
                        rect,
                        ui.scope_id().with(column.label()),
                        egui::Sense::click(),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, column.label())
                });
                if response.clicked() {
                    action = Some(TableAction::Sort(column));
                }
            }
        }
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
                DIM,
            );
            return action;
        }

        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(body)
                .id_salt("sample-scroll"),
            |ui| {
                ui.set_clip_rect(body);
                ui.set_min_width(region.width());
                let mut scroll = egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height(body.height());
                if self.reset_scroll {
                    scroll = scroll.vertical_scroll_offset(0.);
                } else if self.ensure_selection_visible
                    && let Some(row) = self
                        .matches
                        .iter()
                        .position(|row| Some(*row) == self.selected)
                {
                    let offset = egui::scroll_area::State::load(
                        ui.ctx(),
                        ui.make_persistent_id("sample rows"),
                    )
                    .unwrap_or_default()
                    .clamped_offset()
                    .y;
                    let top = row as f32 * ROW_HEIGHT;
                    let next = if top < offset {
                        top
                    } else {
                        offset.max(top + ROW_HEIGHT - body.height())
                    };
                    scroll = scroll.vertical_scroll_offset(next);
                }
                scroll.id_salt("sample rows").show_rows(
                    ui,
                    ROW_HEIGHT,
                    self.matches.len(),
                    |ui, range| {
                        ui.set_min_width(content_width);
                        for i in range {
                            let index = self.matches[i];
                            let (_, row) = ui.allocate_space(vec2(content_width, ROW_HEIGHT));
                            let columns = Columns::new(row);
                            let sample = &self.library.samples[index];
                            let selected = Some(index) == self.selected;
                            let favorite = sample.row.favorite != 0;
                            let hit = Rect::from_min_max(
                                row.min + vec2(34., 0.),
                                pos2(columns.favorite().left(), row.bottom()),
                            );
                            let response = ui.interact(
                                hit,
                                ui.scope_id().with(("sample", index)),
                                egui::Sense::click(),
                            );
                            response.widget_info(|| {
                                egui::WidgetInfo::selected(
                                    egui::Role::ListBoxOption,
                                    true,
                                    selected,
                                    &sample.row.filename,
                                )
                            });
                            let p = ui.painter();
                            let fill = if selected {
                                Some(SELECTED)
                            } else if response.hovered() {
                                Some(HOVER)
                            } else {
                                None
                            };
                            if let Some(fill) = fill {
                                p.rect_filled(row, 0., fill);
                            }
                            p.hline(
                                body.x_range(),
                                row.bottom() - 0.5,
                                Stroke::new(1., HAIRLINE),
                            );
                            if selected {
                                p.rect_filled(
                                    Rect::from_min_size(row.min, vec2(2., ROW_HEIGHT)),
                                    0.,
                                    DIM,
                                );
                            }

                            for (column, cell) in Column::ALL.into_iter().zip(columns.names) {
                                let row_data = &sample.row;
                                let value = match column {
                                    Column::Name => {
                                        chrome::fitted_text(
                                            p,
                                            cell,
                                            &row_data.filename,
                                            true,
                                            13.,
                                            TEXT,
                                        );
                                        continue;
                                    }
                                    Column::Wave => {
                                        let rect = Rect::from_center_size(
                                            cell.center(),
                                            vec2(cell.width(), 24.),
                                        );
                                        let wave =
                                            media.thumbnail(index, sample, &self.library.peaks_dir);
                                        let progress = selected
                                            .then_some(self.position)
                                            .filter(|progress| *progress > 0.);
                                        waveform::thumbnail(p, rect, wave.as_deref(), progress);
                                        continue;
                                    }
                                    Column::Bpm => row_data
                                        .bpm
                                        .map_or_else(|| "—".into(), |v| format!("{}", v.round())),
                                    Column::Key => {
                                        row_data.key_name.clone().unwrap_or_else(|| "—".into())
                                    }
                                    Column::Added => sample.added.clone(),
                                    Column::Created => sample.created.clone(),
                                    Column::Time => row_data.duration_ms.map_or_else(
                                        || "—".into(),
                                        |ms| chrome::time(ms / 1000., false),
                                    ),
                                };
                                chrome::fitted_text(p, cell, &value, false, 12.5, SECONDARY);
                            }
                            if response.double_clicked() {
                                action = Some(TableAction::Play(index));
                            } else if response.clicked() {
                                action = Some(TableAction::Select(index));
                            }
                            let (play_label, icon) = if selected && self.playing {
                                ("Pause", Icon::Pause)
                            } else {
                                ("Play", Icon::Play)
                            };
                            if ChromeButton::icon(play_label, icon)
                                .show(
                                    ui,
                                    Rect::from_center_size(
                                        pos2(row.left() + 17., row.center().y),
                                        vec2(25., 26.),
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
                            let star_rect = columns.favorite();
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
                                ACCENT
                            } else if star_response.hovered() {
                                SECONDARY
                            } else {
                                HAIRLINE
                            };
                            chrome::icon(
                                ui.painter(),
                                star_rect.center(),
                                Icon::Star,
                                ink,
                                favorite,
                            );
                            if star_response.clicked() {
                                action = Some(TableAction::Favorite(index));
                            }
                        }
                    },
                );
            },
        );
        action
    }
}
