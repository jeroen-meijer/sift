use std::time::Duration;

use semver::Version;
use serde::Deserialize;

const LATEST_RELEASE_API: &str = "https://api.github.com/repos/jeroen-meijer/sift/releases/latest";
pub const RELEASES: &str = "https://github.com/jeroen-meijer/sift/releases";

#[derive(Deserialize)]
pub struct Release {
    tag_name: String,
    body: Option<String>,
}

impl Release {
    fn version(&self) -> Result<Version, semver::Error> {
        Version::parse(self.tag_name.trim_start_matches('v'))
    }

    pub fn tag(&self) -> &str {
        &self.tag_name
    }

    pub fn notes(&self) -> &str {
        self.body.as_deref().unwrap_or_default()
    }

    fn is_newer_than(&self, current: &str) -> Result<bool, semver::Error> {
        Ok(self.version()? > Version::parse(current)?)
    }
}

pub fn check() -> Result<Option<Release>, String> {
    let fetch = || -> Result<_, Box<dyn std::error::Error>> {
        let response = reqwest::blocking::Client::builder()
            .user_agent(concat!("Sift/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(8))
            .build()?
            .get(LATEST_RELEASE_API)
            .send()?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let release: Release = response.error_for_status()?.json()?;
        Ok(release
            .is_newer_than(env!("CARGO_PKG_VERSION"))?
            .then_some(release))
    };
    fetch().map_err(|_| "Could not check for updates. Try again later.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_offers_a_newer_release() {
        let release = Release {
            tag_name: "v0.6.1".into(),
            body: None,
        };
        assert!(release.is_newer_than("0.6.0").unwrap());
        assert!(!release.is_newer_than("0.6.1").unwrap());
        assert!(!release.is_newer_than("0.7.0").unwrap());
    }
}
