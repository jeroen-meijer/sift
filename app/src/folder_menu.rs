use eframe::egui::{self, Response, Ui};
use sift_engine::browser::{FolderEdit, FolderNode};

use crate::chrome::PopupMotion as _;
use crate::chrome::{self, Icon};
use crate::sample_menu::menu_item;

pub enum Action {
    Reveal,
    CopyPath,
    CopyName,
    Expand { open: bool, nested: bool },
    Edit(FolderEdit),
    RemoveRoot,
}

pub fn show(anchor: &Response, folder: &FolderNode, expanded: Option<bool>) -> Option<Action> {
    let popup = egui::Popup::context_menu(anchor);
    #[cfg(feature = "screenshot")]
    let popup = if folder.is_root && crate::screenshot::is(&anchor.ctx, "folder-menu") {
        popup.open(true).at_position(anchor.rect.center())
    } else {
        popup
    };
    popup
        .show_animated(|ui| {
            let action = menu_actions(ui, folder, expanded);
            if action.is_some() {
                ui.close();
            }
            action
        })
        .and_then(|popup| popup.inner)
}

fn menu_actions(ui: &mut Ui, folder: &FolderNode, expanded: Option<bool>) -> Option<Action> {
    ui.set_width(232.);
    let reveal = if cfg!(target_os = "macos") {
        "Reveal in Finder"
    } else {
        "Reveal in folder"
    };
    for (title, icon, action) in [
        (reveal, Icon::FolderOpen, Action::Reveal),
        ("Copy path", Icon::Link, Action::CopyPath),
        ("Copy folder name", Icon::Text, Action::CopyName),
    ] {
        if menu_item(ui, title, icon, "", false).clicked() {
            return Some(action);
        }
    }
    ui.separator();
    let favorite = if folder.favorite {
        "Remove folder favorite"
    } else {
        "Favorite folder"
    };
    if menu_item(ui, favorite, Icon::Star, "", false).clicked() {
        return Some(Action::Edit(FolderEdit::Favorite {
            path: folder.path.clone(),
            favorite: !folder.favorite,
        }));
    }
    if let Some(open) = expanded {
        ui.separator();
        for (title, expand, nested) in [
            ("Expand folder", true, false),
            ("Collapse folder", false, false),
            ("Expand all folders", true, true),
            ("Collapse all folders", false, true),
        ] {
            if (nested && expand || open != expand)
                && menu_item(
                    ui,
                    title,
                    if expand { Icon::Right } else { Icon::Down },
                    "",
                    false,
                )
                .clicked()
            {
                return Some(Action::Expand {
                    open: expand,
                    nested,
                });
            }
        }
    }
    if folder.is_root {
        ui.separator();
        if menu_item(ui, "Rescan folder", Icon::Repeat, "", false).clicked() {
            return Some(Action::Edit(FolderEdit::Reindex(folder.root_id)));
        }
        if menu_item(ui, "Remove library folder…", Icon::Close, "", false).clicked() {
            return Some(Action::RemoveRoot);
        }
    }
    None
}

pub fn confirm_removal(ctx: &egui::Context, folder: &FolderNode) -> (bool, bool) {
    chrome::confirm(
        ctx,
        "Remove library folder?",
        &format!(
            "Remove {} and its samples from the Sift library? The files stay on disk.",
            folder.name
        ),
        "Remove folder",
    )
}
