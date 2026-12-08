use std::time::Duration;

use reqwest::blocking::Client;
use semver::Version;
use serde::Deserialize;

const LATEST_RELEASE_API: &str = "https://api.github.com/repos/jeroen-meijer/sift/releases/latest";
const NOTES_ASSET: &str = "release-notes.md";
const BUNDLED_NOTES: &str = include_str!("../../RELEASE_NOTES.md");

pub struct Release {
    pub tag: String,
    pub url: String,
    pub notes: Option<String>,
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
}

pub fn installed_notes() -> Option<&'static str> {
    notes_for_version(BUNDLED_NOTES, env!("CARGO_PKG_VERSION"))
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

pub fn check() -> Result<Option<Release>, String> {
    let fetch = || -> Result<_, Box<dyn std::error::Error>> {
        let client = Client::builder()
            .user_agent(concat!("Sift/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(8))
            .build()?;
        fetch_update(&client, LATEST_RELEASE_API, env!("CARGO_PKG_VERSION"))
    };
    fetch().map_err(|_| "Could not check for updates. Try again later.".into())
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
    if version <= Version::parse(current)? {
        return Ok(None);
    }
    let notes = release
        .assets
        .into_iter()
        .find(|asset| asset.name == NOTES_ASSET)
        .and_then(|asset| client.get(asset.browser_download_url).send().ok())
        .and_then(|response| response.error_for_status().ok())
        .and_then(|response| response.text().ok())
        .filter(|text| !text.trim().is_empty());
    Ok(Some(Release {
        tag: version.to_string(),
        url: release.html_url,
        notes,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    use serde_json::json;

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
        assert_eq!(release.tag, "1.1.0");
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
