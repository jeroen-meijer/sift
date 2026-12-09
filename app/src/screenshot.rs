use std::path::PathBuf;

use super::{Browser, egui};
use crate::{sample_menu::Command, settings::Settings, tag_manager::TagManager, workspace::View};

struct Scene {
    name: &'static str,
    title: &'static str,
    surface: Surface,
}

impl Scene {
    const fn new(name: &'static str, title: &'static str, surface: Surface) -> Self {
        Self {
            name,
            title,
            surface,
        }
    }
}

enum Surface {
    Window,
    Area(&'static str),
    Popup,
}

use Surface::{Area, Popup, Window};

const SCENES: &[Scene] = &[
    Scene::new("library", "Full view and waveform selection", Window),
    Scene::new("compact", "Compact view", Window),
    Scene::new("inspector", "Sample details and metadata", Window),
    Scene::new("filter-chips", "Every filter on, chips wrapped", Window),
    Scene::new("empty-library", "First launch", Window),
    Scene::new("library-error", "Library could not be opened", Window),
    Scene::new(
        "settings-appearance",
        "Settings · Appearance",
        Area("settings"),
    ),
    Scene::new("settings-playback", "Settings · Playback", Area("settings")),
    Scene::new("settings-library", "Settings · Library", Area("settings")),
    Scene::new("settings-analysis", "Settings · Analysis", Area("settings")),
    Scene::new(
        "settings-shortcuts",
        "Settings · Shortcuts",
        Area("settings"),
    ),
    Scene::new(
        "settings-about",
        "Settings · About and installed release notes",
        Area("settings"),
    ),
    Scene::new(
        "settings-update",
        "Settings · Available update",
        Area("settings"),
    ),
    Scene::new("filter-menu", "Filters menu", Popup),
    Scene::new("filter-bpm", "BPM filter", Popup),
    Scene::new("filter-key", "Key filter", Popup),
    Scene::new("filter-frequency", "Frequency content filter", Popup),
    Scene::new("filter-type", "Sample type filter", Popup),
    Scene::new("filter-tags", "Tag filter", Popup),
    Scene::new("search-suggestions", "Search filter suggestions", Popup),
    Scene::new("folder-picker", "Folder picker", Popup),
    Scene::new("folder-menu", "Folder context menu", Popup),
    Scene::new("sample-menu", "Sample context menu", Popup),
    Scene::new("columns", "Sample list columns", Popup),
    Scene::new("edit-bpm", "Edit sample BPM", Popup),
    Scene::new("edit-key", "Edit sample key", Popup),
    Scene::new(
        "waveform-selection",
        "Waveform selection and clip export",
        Popup,
    ),
    Scene::new("waveform-snap", "Waveform snap menu", Popup),
    Scene::new("tag-manager", "Tag management", Area("manage tags")),
    Scene::new(
        "sample-tags",
        "Add or remove sample tags",
        Area("sample tags"),
    ),
    Scene::new(
        "custom-analysis",
        "Custom analysis",
        Area("custom analysis"),
    ),
    Scene::new(
        "remove-folder",
        "Remove library folder confirmation",
        Area("Remove library folder?"),
    ),
    Scene::new(
        "update-dialog",
        "Software update dialog",
        Area("update available"),
    ),
    Scene::new("library-actions", "Compact view library actions", Popup),
    Scene::new("audio-output", "Preview output device picker", Popup),
    Scene::new("inspector-type", "Edit sample type in the inspector", Popup),
    Scene::new("inspector-tags", "Tag picker in the inspector", Popup),
    Scene::new("tag-parent", "Choose a parent tag", Popup),
    Scene::new("delete-tag", "Delete tag confirmation", Area("Delete tag?")),
    Scene::new(
        "new-files",
        "New samples notification",
        Area("new library files"),
    ),
    Scene::new(
        "remove-sample",
        "Remove missing sample confirmation",
        Area("Remove missing sample?"),
    ),
    Scene::new(
        "reanalyze-library",
        "Reanalyze library confirmation",
        Area("Reanalyze library?"),
    ),
    Scene::new(
        "purge-missing",
        "Remove missing samples confirmation",
        Area("Remove missing samples?"),
    ),
];

pub(super) fn list() {
    for scene in SCENES {
        println!("{}\t{}", scene.name, scene.title);
    }
}

pub(super) struct Capture {
    ready: PathBuf,
    scene: &'static Scene,
    started_at: Option<f64>,
}

impl Capture {
    pub(super) fn from_env() -> Option<Self> {
        let ready = std::env::var_os("SIFT_SCREENSHOT_READY")?;
        let name = std::env::var("SIFT_SCREENSHOT_SCENE").unwrap_or_else(|_| "library".into());
        let Some(scene) = SCENES.iter().find(|scene| scene.name == name) else {
            eprintln!("Unknown Sift screenshot scene: {name}");
            return None;
        };
        Some(Self {
            ready: ready.into(),
            scene,
            started_at: None,
        })
    }
}

fn scene_id() -> egui::Id {
    egui::Id::unique("sift screenshot scene")
}
fn popup_id() -> egui::Id {
    egui::Id::unique("sift screenshot popup bounds")
}
fn sample_id() -> egui::Id {
    egui::Id::unique("sift screenshot sample")
}

pub(crate) fn scene(ctx: &egui::Context) -> Option<&'static str> {
    ctx.data(|data| data.get_temp(scene_id()))
}

pub(crate) fn is(ctx: &egui::Context, name: &str) -> bool {
    scene(ctx) == Some(name)
}

pub(crate) fn open_popup<'a>(
    popup: egui::Popup<'a>,
    ctx: &egui::Context,
    name: &str,
) -> egui::Popup<'a> {
    if is(ctx, name) {
        popup.open(true)
    } else {
        popup
    }
}

pub(crate) fn sample_menu(ctx: &egui::Context, id: i32) -> bool {
    is(ctx, "sample-menu") && ctx.data(|data| data.get_temp(sample_id())) == Some(id)
}

pub(crate) fn track_popup(response: &egui::Response) {
    if scene(&response.ctx).is_some() {
        response
            .ctx
            .data_mut(|data| data.insert_temp(popup_id(), response.rect));
    }
}

pub(super) fn prepare_frame(browser: &mut Browser, ctx: &egui::Context) {
    let Some(capture) = browser.screenshot.as_ref() else {
        return;
    };
    let now = ctx.input(|input| input.time);
    if let Some(started_at) = capture.started_at {
        let bounds = match capture.scene.surface {
            Window => Some(ctx.viewport_rect()),
            Area(title) => {
                egui::AreaState::load(ctx, egui::Id::unique(title)).map(|area| area.rect())
            }
            Popup => ctx.data(|data| data.get_temp(popup_id())),
        };
        if now - started_at >= 0.45
            && let Some(bounds) = bounds.filter(|rect| rect.is_positive())
        {
            let viewport = ctx.viewport_rect();
            let crop = bounds.intersect(viewport);
            let capture = browser.screenshot.take().expect("capture is active");
            ctx.request_screenshot(move |_| {
                let dimensions = [
                    viewport.width(),
                    viewport.height(),
                    crop.left() - viewport.left(),
                    crop.top() - viewport.top(),
                    crop.width(),
                    crop.height(),
                ];
                let ready = dimensions.map(|value| value.to_string()).join(" ");
                if let Err(error) = std::fs::write(capture.ready, format!("{ready}\n")) {
                    eprintln!("Could not report screenshot readiness: {error}");
                }
            });
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(32));
        }
        return;
    }
    if browser.loading.is_some() || browser.analysis.status().is_some() {
        return;
    }
    let scene = capture.scene.name;
    if !matches!(scene, "empty-library" | "library-error") {
        if browser.wave.is_none() || browser.visible.is_empty() {
            return;
        }
        let mut have_thumbnails = true;
        for &index in &browser.visible {
            let sample = &browser.library.samples[index];
            have_thumbnails &= browser
                .media
                .thumbnail(index, sample, &browser.library.peaks_dir)
                .is_some();
        }
        if !have_thumbnails {
            return;
        }
        browser.expanded.extend(
            browser
                .library
                .children
                .keys()
                .filter(|path| {
                    path.file_name()
                        .is_some_and(|name| name == "Drums" || name == "Vocals")
                })
                .cloned(),
        );
        if let Some(duration) = browser.wave.as_ref().map(|wave| wave.duration) {
            browser.set_region(Some((duration * 0.25, duration * 0.625)));
        }
    }

    ctx.data_mut(|data| {
        data.insert_temp(scene_id(), scene);
        if let Some(index) = browser.chosen {
            data.insert_temp(sample_id(), browser.library.samples[index].row.id);
        }
    });
    match scene {
        "library-error" => {
            browser.library_error = Some(crate::library_error::LibraryError::new(
                "no such column: samples.hidden".into(),
            ));
        }
        "compact" | "library-actions" => {
            browser.workspace.view = View::Compact;
            browser.workspace.restore_window(ctx);
        }
        "inspector" | "inspector-type" | "inspector-tags" => {
            browser.workspace.inspector_open = true;
        }
        "tag-manager" | "tag-parent" | "delete-tag" => {
            browser.tag_manager = Some(TagManager::open(ctx));
        }
        "sample-tags" | "custom-analysis" | "edit-bpm" | "edit-key" => {
            if let Some(index) = browser.chosen {
                let command = match scene {
                    "sample-tags" => Command::Tags,
                    "custom-analysis" => Command::CustomAnalysis,
                    "edit-bpm" => Command::SetBpm,
                    _ => Command::SetKey,
                };
                browser.sample_command(ctx, index, command, true);
            }
        }
        "remove-folder" => {
            browser.remove_folder = browser
                .library
                .roots
                .first()
                .and_then(|path| browser.library.folder(path))
                .cloned();
        }
        "remove-sample" => {
            if let Some(index) = browser.chosen {
                let sample = &mut browser.library.samples[index].row;
                sample.missing = 1;
                browser.remove_sample = Some(i64::from(sample.id));
            }
        }
        "new-files" => browser.analysis.screenshot_new_files(),
        "update-dialog" => browser.updates.screenshot_available(true),
        _ if scene.starts_with("settings-")
            || matches!(
                scene,
                "audio-output" | "reanalyze-library" | "purge-missing"
            ) =>
        {
            let mut settings = Settings::open(ctx, &browser.player);
            settings.screenshot_page(scene);
            if scene == "settings-update" {
                browser.updates.screenshot_available(false);
            }
            browser.settings = Some(settings);
        }
        _ => {}
    }
    if let Some(capture) = &mut browser.screenshot {
        capture.started_at = Some(now);
    }
    ctx.request_repaint();
}
