use std::path::Path;

use eframe::egui::{self, Align2, Color32, Rect, Response, Ui, vec2};
use sift_engine::browser::{BrowserSample, SampleEdit};

use crate::chrome::PopupMotion as _;
use crate::chrome::{self, ChromeButton, Icon};
use crate::inspector::{BpmEditor, KeyEditor, bpm_menu, key_menu, type_menu};

pub enum Command {
    Open,
    Favorite,
    Tags,
    Edit(SampleEdit),
    Similar,
    Parent,
    Reveal,
    CopyPath,
    CopyFilename,
    Reanalyze,
    CustomAnalysis,
    RemoveMissing,
    SetBpm,
    SetKey,
    CycleType,
    ToggleHidden,
    ResetUses,
    Trash,
}

#[derive(Default)]
pub struct SampleMenu {
    bpm: Option<BpmEditor>,
    key: Option<KeyEditor>,
    quick: Option<QuickEdit>,
    quick_anchor: Option<Rect>,
}

enum QuickEdit {
    Bpm(BpmEditor),
    Key(KeyEditor),
}

impl SampleMenu {
    pub fn start_quick_edit(&mut self, sample: &BrowserSample, command: Command) {
        self.quick = Some(if matches!(command, Command::SetBpm) {
            QuickEdit::Bpm(BpmEditor::open(sample.bpm))
        } else {
            QuickEdit::Key(KeyEditor::default())
        });
        self.quick_anchor = None;
    }

    pub fn quick_is_open(&self) -> bool {
        self.quick.is_some()
    }

    pub fn anchor_quick_edit(&mut self, row: Rect) {
        if self.quick_is_open() {
            self.quick_anchor = Some(Rect::from_min_size(
                row.left_bottom() + vec2(48., -2.),
                vec2(1., 1.),
            ));
        }
    }

    pub fn show_quick_edit(
        &mut self,
        ui: &Ui,
        fallback: Rect,
        sample: &BrowserSample,
        round: &mut bool,
    ) -> Option<SampleEdit> {
        let quick = self.quick.as_mut()?;
        let anchor = self.quick_anchor.take().unwrap_or(fallback);
        let mut open = true;
        let edited = egui::Popup::new(
            ui.scope_id().with("quick metadata edit"),
            ui.ctx().clone(),
            anchor,
            ui.layer_id(),
        )
        .open_bool(&mut open)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_animated(|ui| match quick {
            QuickEdit::Bpm(draft) => bpm_menu(ui, sample.duration_ms, draft, round),
            QuickEdit::Key(draft) => key_menu(ui, draft, sample.key_name.as_deref()),
        })
        .and_then(|result| result.inner);
        if !open || edited.is_some() {
            self.quick = None;
        }
        edited
    }

    pub fn show(
        &mut self,
        response: &Response,
        sample: &BrowserSample,
        context: bool,
        round_bpm: &mut bool,
    ) -> Option<Command> {
        if response.secondary_clicked() || !context && response.clicked() {
            self.bpm = None;
            self.key = None;
        }
        let popup = if context {
            egui::Popup::context_menu(response)
        } else {
            egui::Popup::menu(response)
        };
        #[cfg(feature = "screenshot")]
        let popup = if context && crate::screenshot::sample_menu(&response.ctx, sample.id) {
            popup.open(true).at_position(response.rect.center())
        } else {
            popup
        };
        popup
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .width(248.)
            .show_animated(|ui| {
                ui.set_width(248.);
                let mut action = if self.bpm.is_none() && self.key.is_none() {
                    shortcut(ui)
                } else {
                    None
                };
                ui.add_enabled_ui(sample.missing == 0, |ui| {
                    if menu_item(ui, "Open", Icon::Open, mac_hint("⌘O", "Ctrl+O"), false).clicked()
                    {
                        action = Some(Command::Open);
                    }
                });
                ui.separator();
                let favorite = if sample.favorite != 0 {
                    "Remove favorite"
                } else {
                    "Favorite"
                };
                if menu_item(ui, favorite, Icon::Star, "F", false).clicked() {
                    action = Some(Command::Favorite);
                }
                if menu_item(ui, "Add or remove tags…", Icon::Tag, "T", false).clicked() {
                    action = Some(Command::Tags);
                }
                let kind = menu_item(ui, "Set type", Icon::Shape, mac_hint("⇧T", "Shift+T"), true);
                chrome::submenu(ui, &kind, |ui| {
                    if let Some(edit) = type_menu(ui, sample.sample_type.as_deref()) {
                        action = Some(Command::Edit(edit));
                    }
                });
                let bpm = menu_item(ui, "Set BPM", Icon::Tempo, "B", true);
                if chrome::submenu(ui, &bpm, |ui| {
                    let draft = self.bpm.get_or_insert_with(|| BpmEditor::open(sample.bpm));
                    if let Some(edit) = bpm_menu(ui, sample.duration_ms, draft, round_bpm) {
                        action = Some(Command::Edit(edit));
                    }
                })
                .is_none()
                {
                    self.bpm = None;
                }
                let key = menu_item(ui, "Set key", Icon::Music, "K", true);
                if chrome::submenu(ui, &key, |ui| {
                    if let Some(edit) = key_menu(
                        ui,
                        self.key.get_or_insert_with(KeyEditor::default),
                        sample.key_name.as_deref(),
                    ) {
                        action = Some(Command::Edit(edit));
                    }
                })
                .is_none()
                {
                    self.key = None;
                }
                ui.separator();
                if menu_item(ui, "Find similar", Icon::Search, "", false).clicked() {
                    action = Some(Command::Similar);
                }
                if menu_item(ui, "Show samples in this folder", Icon::Filters, "", false).clicked()
                {
                    action = Some(Command::Parent);
                }
                ui.separator();
                if menu_item(
                    ui,
                    mac_hint("Reveal in Finder", "Reveal in folder"),
                    Icon::FolderOpen,
                    mac_hint("⌘R", "Ctrl+R"),
                    false,
                )
                .clicked()
                {
                    action = Some(Command::Reveal);
                }
                for (label, icon, key, command) in [
                    (
                        "Copy path",
                        Icon::Link,
                        mac_hint("⇧⌘C", "Ctrl+Shift+C"),
                        Command::CopyPath,
                    ),
                    (
                        "Copy filename",
                        Icon::Text,
                        mac_hint("⌘C", "Ctrl+C"),
                        Command::CopyFilename,
                    ),
                ] {
                    if menu_item(ui, label, icon, key, false).clicked() {
                        action = Some(command);
                    }
                }
                if sample.use_count > 0
                    && menu_item(ui, "Reset use count", Icon::History, "", false).clicked()
                {
                    action = Some(Command::ResetUses);
                }
                if sample.missing == 0 {
                    ui.separator();
                    if menu_item(ui, "Analyze again", Icon::Repeat, "", false).clicked() {
                        action = Some(Command::Reanalyze);
                    }
                    if menu_item(ui, "Custom analysis…", Icon::Filters, "", false).clicked() {
                        action = Some(Command::CustomAnalysis);
                    }
                } else {
                    ui.separator();
                    if menu_item(ui, "Remove missing sample…", Icon::Close, "", false).clicked() {
                        action = Some(Command::RemoveMissing);
                    }
                }
                ui.separator();
                let (hide, icon) = if sample.hidden == 0 {
                    ("Hide", Icon::EyeOff)
                } else {
                    ("Unhide", Icon::Eye)
                };
                if menu_item(ui, hide, icon, "H", false).clicked() {
                    action = Some(Command::ToggleHidden);
                }
                if destructive_item(ui, "Move to Trash…", Icon::Trash, mac_hint("⌘⌫", "Delete"))
                    .clicked()
                {
                    action = Some(Command::Trash);
                }
                if action.is_some() {
                    ui.close();
                }
                action
            })
            .and_then(|menu| menu.inner)
    }
}

pub fn shortcut(ui: &Ui) -> Option<Command> {
    use egui::{Key, Modifiers};
    ui.input_mut(|input| {
        [
            (
                Modifiers::COMMAND.plus(Modifiers::SHIFT),
                Key::C,
                Command::CopyPath,
            ),
            (Modifiers::COMMAND, Key::C, Command::CopyFilename),
            (Modifiers::COMMAND, Key::O, Command::Open),
            (Modifiers::COMMAND, Key::R, Command::Reveal),
            (Modifiers::NONE, Key::F, Command::Favorite),
            (Modifiers::NONE, Key::T, Command::Tags),
            (Modifiers::SHIFT, Key::T, Command::CycleType),
            (Modifiers::NONE, Key::B, Command::SetBpm),
            (Modifiers::NONE, Key::K, Command::SetKey),
            (Modifiers::NONE, Key::H, Command::ToggleHidden),
            (Modifiers::COMMAND, Key::Backspace, Command::Trash),
            (Modifiers::COMMAND, Key::Delete, Command::Trash),
            (Modifiers::NONE, Key::Delete, Command::Trash),
        ]
        .into_iter()
        .find_map(|(modifiers, key, command)| {
            (input.modifiers.matches_exact(modifiers) && input.consume_key(modifiers, key))
                .then_some(command)
        })
    })
}
fn mac_hint(mac: &'static str, other: &'static str) -> &'static str {
    if cfg!(target_os = "macos") {
        mac
    } else {
        other
    }
}

pub fn menu_item(ui: &mut Ui, label: &str, icon: Icon, hint: &str, submenu: bool) -> Response {
    let hint_ink = chrome::palette(ui.ctx()).dim;
    let button = ChromeButton {
        trailing: submenu.then_some(Icon::Right),
        ..ChromeButton::labeled(label, Some(icon))
    };
    menu_row(ui, button, hint, hint_ink)
}

/// A menu item for an action that removes something, drawn in the danger color.
fn destructive_item(ui: &mut Ui, label: &str, icon: Icon, hint: &str) -> Response {
    let danger = chrome::palette(ui.ctx()).danger;
    let button = ChromeButton {
        glyph_ink: Some(danger),
        label_ink: Some(danger),
        ..ChromeButton::labeled(label, Some(icon))
    };
    menu_row(ui, button, hint, danger)
}

/// A full-width menu row with its shortcut `hint` at the right edge.
fn menu_row(ui: &mut Ui, button: ChromeButton<'_>, hint: &str, hint_ink: Color32) -> Response {
    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), 26.));
    let hint_inset = if button.trailing.is_some() { 26. } else { 9. };
    let id = button.label;
    let response = button.show(ui, rect, id);
    if !hint.is_empty() {
        chrome::text(
            ui.painter(),
            rect.right_center() - vec2(hint_inset, 0.),
            Align2::RIGHT_CENTER,
            hint,
            11.,
            hint_ink,
        );
    }
    response
}

pub fn open_path(path: &Path, reveal: bool) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        let mut command = std::process::Command::new("open");
        if reveal {
            command.arg("-R");
        }
        command.arg(path).spawn()?;
    }
    #[cfg(target_os = "windows")]
    {
        let mut command = std::process::Command::new("explorer.exe");
        if reveal {
            command.arg("/select,");
        }
        command.arg(path).spawn()?;
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        std::process::Command::new("xdg-open")
            .arg(if reveal {
                path.parent().unwrap_or(path)
            } else {
                path
            })
            .spawn()?;
    }
    Ok(())
}
