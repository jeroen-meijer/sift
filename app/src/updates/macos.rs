use std::error::Error;
use std::ffi::CString;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use tempfile::TempDir;

use super::{ERROR, Package};

const EXECUTABLE: &str = "Contents/MacOS/sift";
const BUNDLE_ID: &str = "dev.jfk.sift";
const SIGNING_REQUIREMENT: &str = r#"-R=identifier "dev.jfk.sift" and anchor apple generic and certificate leaf[subject.OU] = "8Y9VHETSCL""#;

pub(in crate::updates) struct Prepared {
    staging: TempDir,
    current: PathBuf,
    replacement: PathBuf,
}

pub(super) fn prepare(package: &Package) -> Result<Prepared, Box<dyn Error>> {
    let exe = std::env::current_exe()?.canonicalize()?;
    let current = exe.ancestors().nth(3).ok_or("Missing application bundle")?;
    if current.extension().is_none_or(|ext| ext != "app")
        || current.join(EXECUTABLE) != exe
        || plist_value(current, "CFBundleIdentifier")? != BUNDLE_ID
    {
        return Err("Sift was not launched from an installed application bundle".into());
    }
    let parent = current.parent().ok_or("Missing application directory")?;
    let staging = tempfile::Builder::new()
        .prefix(".sift-update-")
        .tempdir_in(parent)?;
    let image = staging.path().join("update.dmg");
    package.download(&image)?;

    let mount = staging.path().join("mount");
    fs::create_dir(&mount)?;
    run(Command::new("/usr/bin/hdiutil")
        .args(["attach", "-quiet", "-readonly", "-nobrowse", "-mountpoint"])
        .arg(&mount)
        .arg(&image))?;
    let replacement = staging.path().join("Sift.app");
    let copied = run(Command::new("/usr/bin/ditto")
        .arg(mount.join("Sift.app"))
        .arg(&replacement));
    if let Err(error) = run(Command::new("/usr/bin/hdiutil")
        .args(["detach", "-quiet"])
        .arg(&mount))
    {
        // A mounted path must never be handed to TempDir's recursive removal.
        let mount_root = staging.keep();
        eprintln!(
            "Could not detach the Sift update disk image in {}",
            mount_root.display()
        );
        return Err(error);
    }
    copied?;
    run(Command::new("/usr/bin/codesign")
        .args(["--verify", "--deep", "--strict", SIGNING_REQUIREMENT])
        .arg(&replacement))?;
    if plist_value(&replacement, "CFBundleShortVersionString")? != package.tag
        || !replacement.join(EXECUTABLE).is_file()
    {
        return Err("The application did not match the release version".into());
    }
    Ok(Prepared {
        staging,
        current: current.to_owned(),
        replacement,
    })
}

impl Prepared {
    pub fn restart(self) -> Result<(), String> {
        swap(&self.current, &self.replacement).map_err(|error| {
            eprintln!("Could not replace the Sift bundle: {error}");
            ERROR.to_owned()
        })?;
        let relaunch = Command::new("/bin/sh")
            .arg("-c")
            .arg(
                r#"while kill -0 "$1" 2>/dev/null; do sleep 0.1; done
                    /bin/rm -rf -- "$2"
                    exec "$3""#,
            )
            .arg("sift-restart")
            .arg(std::process::id().to_string())
            .arg(self.staging.path())
            .arg(self.current.join(EXECUTABLE))
            .spawn();
        if let Err(error) = relaunch {
            eprintln!("Could not start the Sift restart helper: {error}");
            if let Err(rollback) = swap(&self.current, &self.replacement) {
                let backup = self.staging.keep();
                eprintln!(
                    "Could not restore the Sift bundle: {rollback}. Backup: {}",
                    backup.display()
                );
            }
            return Err(ERROR.into());
        }
        let _ = self.staging.keep();
        Ok(())
    }
}

fn swap(current: &Path, replacement: &Path) -> io::Result<()> {
    let current = CString::new(current.as_os_str().as_bytes())?;
    let replacement = CString::new(replacement.as_os_str().as_bytes())?;
    // Both paths name bundles on the same volume; the swap leaves the old bundle intact.
    let result =
        unsafe { libc::renamex_np(current.as_ptr(), replacement.as_ptr(), libc::RENAME_SWAP) };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn plist_value(bundle: &Path, key: &str) -> Result<String, Box<dyn Error>> {
    let value = run(Command::new("/usr/bin/plutil")
        .args(["-extract", key, "raw", "-o", "-"])
        .arg(bundle.join("Contents/Info.plist")))?;
    Ok(String::from_utf8(value)?.trim().to_owned())
}

fn run(command: &mut Command) -> Result<Vec<u8>, Box<dyn Error>> {
    let output = command.output()?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(format!(
            "{:?}: {}",
            command.get_program(),
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into())
    }
}
