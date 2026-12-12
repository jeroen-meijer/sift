use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use eframe::egui::{self, Vec2, ViewportCommand, vec2};
use serde::{Deserialize, Serialize};

use crate::chrome::Theme;
use crate::detail::Transport;
use crate::library::Column;
use crate::search::Filters;
use crate::table::{ColumnLayout, RowDensity};

pub const SIDEBAR_DEFAULT_WIDTH: f32 = 212.;
pub const SIDEBAR_MIN_WIDTH: f32 = 176.;
pub const SIDEBAR_MAX_WIDTH: f32 = 460.;

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum View {
    #[default]
    Full,
    Compact,
}

impl View {
    pub fn default_size(self) -> Vec2 {
        match self {
            Self::Full => vec2(1320., 800.),
            Self::Compact => vec2(480., 680.),
        }
    }

    pub fn min_size(self) -> Vec2 {
        match self {
            Self::Full => vec2(900., 620.),
            Self::Compact => vec2(440., 420.),
        }
    }

    pub fn other(self) -> Self {
        match self {
            Self::Full => Self::Compact,
            Self::Compact => Self::Full,
        }
    }

    fn clamp_size(self, size: [f32; 2]) -> Vec2 {
        if size.iter().all(|side| side.is_finite() && *side > 0.) {
            vec2(size[0], size[1]).max(self.min_size())
        } else {
            self.default_size()
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Workspace {
    pub view: View,
    pub theme: Theme,
    pub search: String,
    pub recent_searches: crate::search::RecentSearches,
    pub folder: Option<PathBuf>,
    pub favorites: bool,
    #[serde(flatten)]
    pub filters: Filters,
    pub sort: (Column, bool),
    pub columns: ColumnLayout,
    pub row_density: RowDensity,
    pub compact_subtitles: bool,
    pub waveform_height: f32,
    pub sidebar_width: f32,
    pub inspector_open: bool,
    pub round_bpm: bool,
    pub hover_preview: Option<HoverKey>,
    pub dismissed_update: Option<semver::Version>,
    pub clip_drag_tip_seen: bool,
    pub transport: Transport,
    full_size: [f32; 2],
    compact_size: [f32; 2],
}

#[derive(Clone, Serialize, Deserialize)]
pub struct HoverKey {
    key: String,
    alt: bool,
    ctrl: bool,
    shift: bool,
    mac_cmd: bool,
}

impl HoverKey {
    pub fn from_press(key: egui::Key, modifiers: egui::Modifiers) -> Self {
        Self {
            key: key.name().into(),
            alt: modifiers.alt,
            ctrl: modifiers.ctrl,
            shift: modifiers.shift,
            mac_cmd: modifiers.mac_cmd,
        }
    }

    pub fn shortcut(&self) -> Option<egui::KeyboardShortcut> {
        let modifiers = egui::Modifiers {
            alt: self.alt,
            ctrl: self.ctrl,
            shift: self.shift,
            mac_cmd: self.mac_cmd,
            command: if cfg!(target_os = "macos") {
                self.mac_cmd
            } else {
                self.ctrl
            },
        };
        Some(egui::KeyboardShortcut::new(
            modifiers,
            egui::Key::from_name(&self.key)?,
        ))
    }

    pub fn held(&self, input: &egui::InputState) -> bool {
        self.shortcut().is_some_and(|shortcut| {
            input.focused
                && input.key_down(shortcut.logical_key)
                && input.modifiers.matches_exact(shortcut.modifiers)
        })
    }
}

impl Workspace {
    pub fn load() -> Self {
        Self::path()
            .filter(|path| path.exists())
            .or_else(|| {
                directories::ProjectDirs::from("dev", "jfk", "Sift Native POC")
                    .map(|dirs| dirs.config_dir().join("workspace.json"))
            })
            .map_or_else(Self::default, |path| Self::read(&path))
    }

    fn path() -> Option<PathBuf> {
        directories::ProjectDirs::from("dev", "jfk", "Sift")
            .map(|dirs| dirs.config_dir().join("workspace.json"))
    }

    fn read(path: &Path) -> Self {
        let mut state: Self = fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        state.waveform_height = if state.waveform_height.is_finite() {
            state.waveform_height.max(142.)
        } else {
            Self::default().waveform_height
        };
        state.sidebar_width = state
            .sidebar_width
            .clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH);
        state
    }

    pub fn save(&self) -> io::Result<()> {
        if let Some(path) = Self::path() {
            self.write(&path)
        } else {
            Ok(())
        }
    }

    fn write(&self, path: &Path) -> io::Result<()> {
        let directory = path
            .parent()
            .ok_or_else(|| io::Error::other("missing workspace directory"))?;
        fs::create_dir_all(directory)?;
        let mut file = tempfile::NamedTempFile::new_in(directory)?;
        serde_json::to_writer(&mut file, self)?;
        file.flush()?;
        file.persist(path)?;
        Ok(())
    }

    pub fn record_size(&mut self, current: Vec2) {
        let min = self.view.min_size();
        if current.x.is_finite()
            && current.y.is_finite()
            && current.x >= min.x
            && current.y >= min.y
        {
            match self.view {
                View::Full => self.full_size = [current.x, current.y],
                View::Compact => self.compact_size = [current.x, current.y],
            }
        }
    }

    pub fn restore_window(&self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
        self.apply_min_size(ctx);
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(self.window_size()));
    }

    pub fn window_size(&self) -> Vec2 {
        self.view.clamp_size(match self.view {
            View::Full => self.full_size,
            View::Compact => self.compact_size,
        })
    }

    pub fn apply_min_size(&self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(self.view.min_size()));
    }
}

pub fn wants_motion() -> bool {
    #[cfg(target_os = "macos")]
    {
        !sift_engine::browser::prefers_reduced_motion()
    }
    #[cfg(not(target_os = "macos"))]
    {
        true
    }
}

pub fn animate_resize(frame: &eframe::Frame, ctx: &egui::Context, size: Vec2) -> bool {
    #[cfg(target_os = "macos")]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Ok(handle) = frame.window_handle() else {
            return false;
        };
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
            return false;
        };
        let scale = ctx.zoom_factor();
        sift_engine::browser::animate_window_resize(
            handle.ns_view.as_ptr(),
            f64::from(size.x * scale),
            f64::from(size.y * scale),
        )
        .is_ok()
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (frame, ctx, size);
        false
    }
}

impl Default for Workspace {
    fn default() -> Self {
        let full = View::Full.default_size();
        let compact = View::Compact.default_size();
        Self {
            view: View::Full,
            theme: Theme::default(),
            search: String::new(),
            recent_searches: crate::search::RecentSearches::default(),
            folder: None,
            favorites: false,
            sort: (Column::Name, false),
            columns: ColumnLayout::default(),
            row_density: RowDensity::default(),
            compact_subtitles: true,
            filters: Filters::default(),
            waveform_height: 184.,
            sidebar_width: SIDEBAR_DEFAULT_WIDTH,
            inspector_open: false,
            round_bpm: true,
            hover_preview: None,
            dismissed_update: None,
            clip_drag_tip_seen: false,
            transport: Transport::default(),
            full_size: [full.x, full.y],
            compact_size: [compact.x, compact.y],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_shortcut_requires_the_bound_modifiers_and_a_focused_window() {
        let binding = HoverKey::from_press(egui::Key::H, egui::Modifiers::ALT);
        let ctx = egui::Context::default();
        let frame = |modifiers, focused| {
            let mut held = false;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    focused,
                    events: vec![
                        egui::Event::ModifiersChanged(modifiers),
                        egui::Event::Key {
                            key: egui::Key::H,
                            physical_key: Some(egui::Key::H),
                            pressed: true,
                            repeat: false,
                            modifiers,
                        },
                    ],
                    ..Default::default()
                },
                |ui| held = ui.input(|input| binding.held(input)),
            );
            output.textures_delta.clear();
            held
        };
        assert!(frame(egui::Modifiers::ALT, true));
        assert!(!frame(egui::Modifiers::ALT | egui::Modifiers::SHIFT, true));
        assert!(!frame(egui::Modifiers::ALT, false));
    }

    #[test]
    fn both_modes_keep_sizes_above_the_old_caps() {
        for (view, size) in [
            (View::Compact, vec2(700., 1200.)),
            (View::Full, vec2(3000., 1800.)),
        ] {
            let mut state = Workspace {
                view,
                ..Default::default()
            };
            state.record_size(size);
            state.record_size(view.min_size() - vec2(1., 1.));
            assert_eq!(state.window_size(), size);
        }
    }

    #[test]
    fn invalid_or_out_of_range_window_size_is_repaired() {
        assert_eq!(
            View::Compact.clamp_size([f32::NAN, 690.]),
            View::Compact.default_size()
        );
        assert_eq!(View::Compact.clamp_size([410., 690.]), vec2(440., 690.));
    }

    #[test]
    fn restores_search_scope_and_panel_sizes_on_restart() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("workspace.json");
        let mut state = Workspace {
            view: View::Compact,
            search: "kick".into(),
            folder: Some("Drums".into()),
            waveform_height: 210.,
            sidebar_width: 336.,
            row_density: RowDensity::Tiny,
            compact_subtitles: false,
            dismissed_update: Some(semver::Version::new(1, 0, 2)),
            ..Default::default()
        };
        state.filters.bpm = (Some(172.), Some(176.));
        state.record_size(vec2(490., 680.));
        state.write(&path).unwrap();
        let restored = Workspace::read(&path);
        assert!(restored.view == View::Compact);
        assert_eq!(restored.search, state.search);
        assert_eq!(restored.folder, state.folder);
        assert_eq!(restored.filters, state.filters);
        assert_eq!(restored.waveform_height, 210.);
        assert_eq!(restored.sidebar_width, 336.);
        assert_eq!(restored.row_density, RowDensity::Tiny);
        assert!(!restored.compact_subtitles);
        assert_eq!(restored.dismissed_update, state.dismissed_update);
        assert_eq!(restored.compact_size, [490., 680.]);
    }

    #[test]
    fn existing_workspaces_keep_standard_row_height() {
        let restored: Workspace = serde_json::from_str(r#"{"search":"kick"}"#).unwrap();
        assert_eq!(restored.row_density, RowDensity::Standard);
        assert!(restored.compact_subtitles);
        assert_eq!(restored.sidebar_width, SIDEBAR_DEFAULT_WIDTH);
        assert_eq!(restored.search, "kick");
        assert!(restored.dismissed_update.is_none());
    }
}
