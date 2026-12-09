mod install;

use std::time::Duration;

use eframe::egui::{self, Rect, RichText, Ui, vec2};
use reqwest::blocking::Client;
use semver::Version;
use serde::Deserialize;

use crate::chrome::{self, ButtonStyle, ChromeButton, Icon};
use crate::worker::Worker;

const LATEST_RELEASE_API: &str = "https://api.github.com/repos/jeroen-meijer/sift/releases/latest";
const RELEASES: &str = "https://github.com/jeroen-meijer/sift/releases";
const NOTES_ASSET: &str = "release-notes.md";
const BUNDLED_NOTES: &str = include_str!("../../RELEASE_NOTES.md");
const VERSION: &str = env!("CARGO_PKG_VERSION");
const CHECK_ERROR: &str = "Could not check for updates. Try again later.";

struct Release {
    version: Version,
    url: String,
    notes: Option<String>,
    package: Option<install::Package>,
}

enum UpdateStatus {
    Idle,
    Startup,
    Manual,
    UpToDate,
    Failed(String),
    Available { release: Release, show_prompt: bool },
}

impl UpdateStatus {
    fn completed(
        &self,
        result: Result<Option<Release>, String>,
        dismissed: Option<&Version>,
    ) -> Self {
        match result {
            Ok(Some(release)) => {
                let show_prompt = matches!(self, Self::Startup)
                    && dismissed
                        .is_none_or(|version| release.version.cmp_precedence(version).is_gt());
                Self::Available {
                    release,
                    show_prompt,
                }
            }
            _ if matches!(self, Self::Startup) => Self::Idle,
            Ok(None) => Self::UpToDate,
            Err(error) => Self::Failed(error),
        }
    }
}

pub struct UpdateCheck {
    job: Worker<(), Option<Release>>,
    installer: Worker<install::Package, install::Prepared>,
    install_error: Option<String>,
    status: UpdateStatus,
}

impl UpdateCheck {
    #[cfg(feature = "screenshot")]
    pub(crate) fn screenshot_available(&mut self, show_prompt: bool) {
        self.job.cancel();
        let version = Version::parse(sift_engine::browser::APPLICATION_VERSION)
            .unwrap_or_else(|_| Version::new(1, 0, 0));
        self.status = UpdateStatus::Available {
            release: Release {
                version: Version::new(version.major, version.minor + 1, 0),
                url: "https://example.invalid/sift".into(),
                notes: Some("This update makes it easier to browse large sample libraries.\n\n## Changes\n- Search results update faster as you type.".into()),
                package: Some(install::Package::screenshot_fixture()),
            },
            show_prompt,
        };
    }

    pub fn new(ctx: &egui::Context) -> Self {
        let mut job = Worker::new(ctx, CHECK_ERROR, |()| check());
        let status = if job.send(()).is_ok() {
            UpdateStatus::Startup
        } else {
            UpdateStatus::Idle
        };
        Self {
            job,
            installer: Worker::new(ctx, install::ERROR, install::Package::prepare),
            install_error: None,
            status,
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context, dismissed: Option<&Version>) {
        if self.installer.is_pending() && ctx.input(|input| input.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        if let Some(result) = self.job.poll() {
            self.status = self.status.completed(result, dismissed);
        }
        if let Some(result) = self.installer.poll() {
            match result.and_then(install::Prepared::restart) {
                Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                Err(error) => self.install_error = Some(error),
            }
        }
    }

    pub fn prompt_open(&self) -> bool {
        matches!(
            self.status,
            UpdateStatus::Available {
                show_prompt: true,
                ..
            }
        )
    }

    pub fn show_toolbar_button(&mut self, ui: &mut Ui, rect: Rect) -> bool {
        let UpdateStatus::Available {
            release,
            show_prompt,
        } = &mut self.status
        else {
            return false;
        };
        let label = format!("Update available ({})", release.version);
        if (ChromeButton {
            glyph_ink: Some(chrome::palette(ui.ctx()).accent_button),
            ..ChromeButton::icon(&label, Icon::Download)
        })
        .show(ui, rect, "software update")
        .on_hover_text(&label)
        .clicked()
        {
            *show_prompt = true;
        }
        true
    }

    pub fn status_text(&self) -> String {
        match &self.status {
            UpdateStatus::Startup | UpdateStatus::Manual => "Checking for updates…".into(),
            UpdateStatus::UpToDate => "Sift is up to date.".into(),
            UpdateStatus::Failed(error) => error.clone(),
            UpdateStatus::Available { release, .. } => {
                format!("Sift {} is available.", release.version)
            }
            UpdateStatus::Idle => String::new(),
        }
    }

    pub fn show_action(&mut self, ui: &mut Ui) {
        if let UpdateStatus::Available { release, .. } = &self.status {
            if !self.installer.is_pending()
                && update_action(release.package.is_some() && self.install_error.is_none())
                    .add(ui)
                    .clicked()
            {
                self.run_update(ui.ctx());
            }
        } else if ChromeButton::action("Check for updates", ButtonStyle::Secondary)
            .add_enabled(ui, !self.job.is_pending())
            .clicked()
        {
            self.status = match self.job.send(()) {
                Ok(()) => UpdateStatus::Manual,
                Err(error) => UpdateStatus::Failed(error),
            };
        }
    }

    pub fn show_update_details(&self, ui: &mut Ui) {
        let available = match &self.status {
            UpdateStatus::Available { release, .. } => Some(release),
            _ => None,
        };
        if let Some(release) = available
            && let Some(notes) = &release.notes
        {
            ui.add_space(8.);
            notes_panel(
                ui,
                &format!("What’s new in Sift {}", release.version),
                notes,
                None,
            );
        }
        if self.installer.is_pending() && !self.prompt_open() {
            ui.add_space(12.);
            install_progress(ui);
        } else if let Some(error) = &self.install_error {
            ui.label(RichText::new(error).color(chrome::palette(ui.ctx()).muted));
        }
        if let Some(notes) = notes_for_version(BUNDLED_NOTES, VERSION) {
            ui.add_space(12.);
            let installed = |ui: &mut Ui| {
                notes_panel(
                    ui,
                    &format!("Release notes for Sift {VERSION}"),
                    notes,
                    None,
                );
            };
            if available.is_some() {
                chrome::disclosure(ui, "Installed release notes", installed);
            } else {
                installed(ui);
            }
        }
    }

    fn run_update(&mut self, ctx: &egui::Context) {
        if let UpdateStatus::Available {
            release,
            show_prompt,
        } = &mut self.status
        {
            if let Some(package) = &release.package
                && self.install_error.is_none()
            {
                self.install_error = self.installer.send(package.clone()).err();
            } else {
                ctx.open_url(egui::OpenUrl::new_tab(&release.url));
                *show_prompt = false;
            }
        }
    }

    pub fn show_prompt(&mut self, ctx: &egui::Context) -> Option<Version> {
        if let UpdateStatus::Available {
            release,
            show_prompt,
        } = &mut self.status
            && *show_prompt
        {
            match update_dialog(
                ctx,
                release,
                self.installer.is_pending(),
                self.install_error.as_deref(),
            ) {
                DialogAction::KeepOpen => {}
                DialogAction::Close => {
                    *show_prompt = false;
                    return Some(release.version.clone());
                }
                DialogAction::Primary => self.run_update(ctx),
            }
        }
        None
    }
}

enum DialogAction {
    KeepOpen,
    Close,
    Primary,
}

fn update_action(can_install: bool) -> ChromeButton<'static> {
    let label = if can_install {
        "Install and restart"
    } else {
        "Download update"
    };
    ChromeButton::action(label, ButtonStyle::Primary)
}

fn install_progress(ui: &mut Ui) {
    let muted = chrome::palette(ui.ctx()).muted;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.;
        ui.add(egui::Spinner::new().size(14.).color(muted));
        ui.label(RichText::new("Downloading and verifying the update…").color(muted));
    });
}

fn update_dialog(
    ctx: &egui::Context,
    release: &Release,
    installing: bool,
    error: Option<&str>,
) -> DialogAction {
    let colors = chrome::palette(ctx);
    let width = (ctx.content_rect().width() - 34.).min(452.);
    let can_install = release.package.is_some() && error.is_none();
    let description = if can_install {
        format!(
            "Sift {} is ready. Sift will restart after installing.",
            release.version
        )
    } else {
        format!("Sift {} is ready to download.", release.version)
    };
    let response = chrome::dialog(ctx, "update available").show(ctx, |ui| {
        egui::Frame::NONE
            .inner_margin(18)
            .show(ui, |ui| {
                ui.set_width(width - 36.);
                ui.set_max_width(width - 36.);
                ui.horizontal_top(|ui| {
                    let (_, icon) = ui.allocate_space(vec2(16., 18.));
                    chrome::icon(
                        ui.painter(),
                        icon.center(),
                        Icon::Download,
                        colors.text,
                        false,
                    );
                    ui.add_space(6.);
                    ui.vertical(|ui| {
                        chrome::heading_label(ui, "Update available", 16.);
                        ui.label(RichText::new(&description).color(colors.muted));
                    });
                });
                if let Some(notes) = &release.notes {
                    ui.add_space(12.);
                    notes_panel(
                        ui,
                        "Release notes",
                        notes,
                        Some((ctx.content_rect().height() - 200.).clamp(72., 200.)),
                    );
                }
                ui.add_space(8.);
                if installing {
                    install_progress(ui);
                    return DialogAction::KeepOpen;
                }
                if let Some(error) = error {
                    ui.label(RichText::new(error).color(colors.muted));
                    ui.add_space(4.);
                }
                let (later, primary) =
                    chrome::dialog_actions(ui, update_action(can_install), "Later");
                if primary {
                    DialogAction::Primary
                } else if later {
                    DialogAction::Close
                } else {
                    DialogAction::KeepOpen
                }
            })
            .inner
    });
    if !installing && response.should_close() {
        DialogAction::Close
    } else {
        response.inner
    }
}

fn notes_panel(ui: &mut Ui, title: &str, notes: &str, max_height: Option<f32>) {
    let colors = chrome::palette(ui.ctx());
    egui::Frame::NONE
        .fill(colors.well)
        .stroke(egui::Stroke::new(1., colors.divider))
        .corner_radius(6.)
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            chrome::heading_label(ui, title, 13.);
            ui.add_space(4.);
            if let Some(height) = max_height {
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .auto_shrink([false, true])
                    .show(ui, |ui| show_release_notes(ui, notes));
            } else {
                show_release_notes(ui, notes);
            }
        });
}

fn show_release_notes(ui: &mut Ui, notes: &str) {
    for line in notes.lines().filter(|line| !line.trim().is_empty()) {
        if let Some(heading) = line.strip_prefix("## ") {
            ui.add_space(6.);
            chrome::heading_label(ui, heading, 13.);
        } else {
            let ink = chrome::palette(ui.ctx()).text;
            let font = egui::TextStyle::Body.resolve(ui.style());
            let strong = chrome::heading_format(font.size, ink);
            let body = egui::TextFormat::simple(font, ink);
            let mut job = egui::text::LayoutJob::default();
            let mut text = if let Some(bullet) = line.strip_prefix("- ") {
                job.append("• ", 0., body.clone());
                bullet
            } else {
                line
            };
            while let Some((before, (bold, after))) = text
                .split_once("**")
                .and_then(|(before, rest)| rest.split_once("**").map(|pair| (before, pair)))
            {
                job.append(before, 0., body.clone());
                job.append(bold, 0., strong.clone());
                text = after;
            }
            job.append(text, 0., body);
            ui.label(job);
        }
    }
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
    #[serde(default)]
    size: u64,
}

fn notes_for_version<'a>(markdown: &'a str, version: &str) -> Option<&'a str> {
    let heading = format!("## {version}");
    let section = markdown.match_indices("## ").find_map(|(index, _)| {
        if index != 0 && !markdown[..index].ends_with('\n') {
            return None;
        }
        let (line, section) = markdown[index..].split_once('\n')?;
        (line.trim_end_matches('\r') == heading).then_some(section)
    })?;
    let end = section.match_indices("\n## ").find_map(|(index, marker)| {
        let version = section[index + marker.len()..].lines().next()?;
        Version::parse(version).is_ok().then_some(index)
    });
    let notes = section[..end.unwrap_or(section.len())].trim();
    (!notes.is_empty()).then_some(notes)
}

fn check() -> Result<Option<Release>, String> {
    let fetch = || -> Result<_, Box<dyn std::error::Error>> {
        let client = Client::builder()
            .user_agent(concat!("Sift/", env!("CARGO_PKG_VERSION")))
            .https_only(true)
            .timeout(Duration::from_secs(8))
            .build()?;
        fetch_update(&client, LATEST_RELEASE_API, VERSION)
    };
    fetch().map_err(|_| CHECK_ERROR.into())
}

fn fetch_update(
    client: &Client,
    url: &str,
    current: &str,
) -> Result<Option<Release>, Box<dyn std::error::Error>> {
    let response = client.get(url).send()?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let release: GitHubRelease = response.error_for_status()?.json()?;
    let version = Version::parse(release.tag_name.trim_start_matches('v'))?;
    if !version.cmp_precedence(&Version::parse(current)?).is_gt() {
        return Ok(None);
    }
    let notes = release
        .assets
        .iter()
        .find(|asset| asset.name == NOTES_ASSET)
        .and_then(|asset| client.get(&asset.browser_download_url).send().ok())
        .and_then(|response| response.error_for_status().ok())
        .and_then(|response| response.text().ok())
        .filter(|text| !text.trim().is_empty());
    Ok(Some(Release {
        version,
        url: release.html_url,
        notes,
        package: install::Package::from_assets(&release.assets, &release.tag_name),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    use serde_json::json;

    fn release(version: Version) -> Release {
        Release {
            version,
            url: "https://example.test/releases/tag/1.1.0".into(),
            notes: None,
            package: None,
        }
    }

    #[test]
    fn startup_only_surfaces_available_updates() {
        assert!(matches!(
            UpdateStatus::Startup.completed(Ok(None), None),
            UpdateStatus::Idle
        ));
        assert!(matches!(
            UpdateStatus::Startup.completed(Err(CHECK_ERROR.into()), None),
            UpdateStatus::Idle
        ));
        assert!(matches!(
            UpdateStatus::Startup.completed(Ok(Some(release(Version::new(1, 1, 0)))), None),
            UpdateStatus::Available {
                show_prompt: true,
                ..
            }
        ));
    }

    #[test]
    fn startup_only_prompts_again_for_a_newer_release_than_the_one_dismissed() {
        let dismissed = Version::new(1, 10, 0);
        for (latest, expected) in [
            ("1.9.9", false),
            ("1.10.0", false),
            ("1.10.0+build", false),
            ("1.10.1", true),
        ] {
            let latest = Version::parse(latest).unwrap();
            let result =
                UpdateStatus::Startup.completed(Ok(Some(release(latest))), Some(&dismissed));
            let UpdateStatus::Available { show_prompt, .. } = result else {
                panic!("the title bar must still offer dismissed updates");
            };
            assert_eq!(show_prompt, expected);
        }
    }

    #[test]
    fn manual_check_reports_results_in_about() {
        assert!(matches!(
            UpdateStatus::Manual.completed(Ok(Some(release(Version::new(1, 1, 0)))), None),
            UpdateStatus::Available {
                show_prompt: false,
                ..
            }
        ));
        assert!(matches!(
            UpdateStatus::Manual.completed(Ok(None), None),
            UpdateStatus::UpToDate
        ));
        assert!(matches!(
            UpdateStatus::Manual.completed(Err(CHECK_ERROR.into()), None),
            UpdateStatus::Failed(error) if error == CHECK_ERROR
        ));
    }

    fn serve(status: &str, body: String) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len(),
        );
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            for line in BufReader::new(&stream).lines() {
                if line.unwrap().is_empty() {
                    break;
                }
            }
            stream.write_all(response.as_bytes()).unwrap();
        });
        url
    }

    fn check_fixture(current: &str, assets: serde_json::Value) -> Option<Release> {
        let source = serve(
            "200 OK",
            json!({
                "tag_name": "v1.1.0",
                "html_url": "https://example.test/releases/tag/v1.1.0",
                "body": "<details>Full changelog</details>",
                "assets": assets,
            })
            .to_string(),
        );
        let client = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(3))
            .build()
            .unwrap();
        fetch_update(&client, &source, current).unwrap()
    }

    #[test]
    fn bundled_notes_match_only_the_installed_version() {
        let notes = "## 1.1.9\r\n- Other version\r\n\r\n## 1.1.0\r\nBrowse in the native app.\r\n\r\n## Features\r\n\r\n- Resize the sidebar\r\n\r\n## 1.0.0\r\n- Older version";
        assert_eq!(
            notes_for_version(notes, "1.1.0"),
            Some("Browse in the native app.\r\n\r\n## Features\r\n\r\n- Resize the sidebar")
        );
        assert_eq!(notes_for_version(notes, "1.2.0"), None);
    }

    #[test]
    fn update_uses_the_notes_asset_and_links_to_its_release() {
        let notes = "- Resize the sidebar\n";
        let asset = serve("200 OK", notes.into());
        let release = check_fixture(
            "1.0.0",
            json!([{ "name": NOTES_ASSET, "browser_download_url": asset }]),
        )
        .unwrap();
        assert_eq!(release.version, Version::new(1, 1, 0));
        assert_eq!(release.url, "https://example.test/releases/tag/v1.1.0");
        assert_eq!(release.notes.as_deref(), Some(notes));
    }

    #[test]
    fn unavailable_notes_do_not_hide_the_update() {
        let asset = serve("404 Not Found", "File missing".into());
        let release = check_fixture(
            "1.0.0",
            json!([{ "name": NOTES_ASSET, "browser_download_url": asset }]),
        )
        .unwrap();
        assert!(release.notes.is_none());
        assert!(check_fixture("1.0.0", json!([])).unwrap().notes.is_none());
    }

    #[test]
    fn only_offers_a_newer_release() {
        assert!(check_fixture("1.1.0", json!([])).is_none());
        assert!(check_fixture("1.2.0", json!([])).is_none());
    }
}
