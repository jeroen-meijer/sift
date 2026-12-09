#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod platform;
#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod platform;

#[cfg(any(target_os = "macos", target_os = "windows"))]
pub(super) use platform::Prepared;

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub(super) enum Prepared {}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
impl Prepared {
    pub fn restart(self) -> Result<(), String> {
        match self {}
    }
}

use super::{Asset, RELEASES};

pub(super) const ERROR: &str = "Could not install the update. You can download it instead.";

#[derive(Clone)]
pub(super) struct Package {
    tag: String,
    url: String,
    digest: String,
    size: u64,
}

impl Package {
    #[cfg(feature = "screenshot")]
    pub(super) fn screenshot_fixture() -> Self {
        Self {
            tag: "sample".into(),
            url: "http://127.0.0.1:9".into(),
            digest: String::new(),
            size: 0,
        }
    }

    pub fn from_assets(assets: &[Asset], tag: &str) -> Option<Self> {
        let name = match (std::env::consts::OS, std::env::consts::ARCH) {
            ("macos", "aarch64") => "Sift_macOS_aarch64.dmg",
            ("macos", "x86_64") => "Sift_macOS_x64.dmg",
            ("windows", "x86_64") => "Sift_Windows_x64-setup.exe",
            _ => return None,
        };
        let url = format!("{RELEASES}/download/{tag}/{name}");
        let asset = assets
            .iter()
            .find(|asset| asset.name == name && asset.browser_download_url == url)?;
        let digest = asset.digest.as_deref()?.strip_prefix("sha256:")?;
        (asset.size > 0 && digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| Self {
                tag: tag.trim_start_matches('v').into(),
                url,
                digest: digest.to_ascii_lowercase(),
                size: asset.size,
            })
    }

    #[cfg(any(target_os = "macos", target_os = "windows"))]
    pub fn prepare(self) -> Result<Prepared, String> {
        platform::prepare(&self).map_err(|error| {
            eprintln!("Could not prepare Sift update {}: {error}", self.tag);
            ERROR.into()
        })
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    pub fn prepare(self) -> Result<Prepared, String> {
        // Keep the worker API shared with builds that use manually installed updates.
        let _ = (self.tag, self.url, self.digest, self.size);
        Err(ERROR.into())
    }

    #[cfg(any(target_os = "macos", target_os = "windows"))]
    fn download(&self, destination: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
        use std::{fs::File, time::Duration};

        let response = reqwest::blocking::Client::builder()
            .user_agent(concat!("Sift/", env!("CARGO_PKG_VERSION")))
            .https_only(true)
            .timeout(Duration::from_secs(300))
            .build()?
            .get(&self.url)
            .send()?
            .error_for_status()?;
        let mut file = File::create_new(destination)?;
        verify_copy(response, &mut file, self.size, &self.digest)?;
        Ok(())
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn verify_copy(
    mut reader: impl std::io::Read,
    mut writer: impl std::io::Write,
    size: u64,
    digest: &str,
) -> std::io::Result<()> {
    use sha2::{Digest, Sha256};
    use std::io::{Error, ErrorKind};

    let mut hasher = Sha256::new();
    let mut total = 0;
    let mut buffer = [0; 32 * 1024];
    loop {
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        total += count as u64;
        if total > size {
            break;
        }
        let chunk = &buffer[..count];
        hasher.update(chunk);
        writer.write_all(chunk)?;
    }
    if total != size || hex::encode(hasher.finalize()) != digest {
        return Err(Error::new(
            ErrorKind::InvalidData,
            "The installer did not match the release",
        ));
    }
    writer.flush()
}

#[cfg(all(test, any(target_os = "macos", target_os = "windows")))]
mod tests {
    use super::*;

    #[test]
    fn installer_must_match_size_and_sha256() {
        let installer = b"abc";
        let digest = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let mut copied = Vec::new();
        verify_copy(&installer[..], &mut copied, 3, digest).unwrap();
        assert_eq!(copied, installer);
        for (contents, size) in [(b"abd".as_slice(), 3), (installer, 2), (installer, 4)] {
            assert!(verify_copy(contents, std::io::sink(), size, digest).is_err());
        }
    }
}
