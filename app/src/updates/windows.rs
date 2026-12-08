use std::error::Error;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use tempfile::TempDir;

use super::{ERROR, Package};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const INSTALL_AND_RESTART: &str = r#"
$ErrorActionPreference = 'Stop'
try {
    $app = Get-Process -Id $env:SIFT_UPDATE_PID -ErrorAction SilentlyContinue
    if ($app) { Wait-Process -InputObject $app -Timeout 45 }
    try {
        $arguments = '/SP- /VERYSILENT /NORESTART /NOCLOSEAPPLICATIONS /DIR="{0}"' -f $env:SIFT_UPDATE_DESTINATION
        $setup = Start-Process -FilePath $env:SIFT_UPDATE_INSTALLER -ArgumentList $arguments -Wait -PassThru
        if ($setup.ExitCode -ne 0) { throw "Setup exited with code $($setup.ExitCode)" }
    } finally {
        Start-Process -FilePath $env:SIFT_UPDATE_APP -WorkingDirectory $env:SIFT_UPDATE_DESTINATION
    }
} catch {
    Add-Type -AssemblyName System.Windows.Forms
    [void][System.Windows.Forms.MessageBox]::Show("Sift could not finish installing the update. Download the installer and try again.`n`n$_", 'Sift')
} finally {
    Remove-Item -LiteralPath $env:SIFT_UPDATE_STAGING -Recurse -Force -ErrorAction SilentlyContinue
}
"#;

pub(in crate::updates) struct Prepared {
    staging: TempDir,
    installer: PathBuf,
    current: PathBuf,
    powershell: PathBuf,
}

pub(super) fn prepare(package: &Package) -> Result<Prepared, Box<dyn Error>> {
    let current = std::env::current_exe()?;
    let parent = current.parent().ok_or("Missing application directory")?;
    let default = std::env::var_os("LOCALAPPDATA").map(|path| PathBuf::from(path).join("Sift"));
    if current
        .file_name()
        .is_none_or(|name| !name.eq_ignore_ascii_case("sift.exe"))
        || !(default.as_deref() == Some(parent) || parent.join("unins000.exe").is_file())
    {
        return Err("Sift was not launched from an installed application directory".into());
    }
    let powershell =
        PathBuf::from(std::env::var_os("SystemRoot").ok_or("Missing Windows directory")?)
            .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let staging = tempfile::Builder::new().prefix("sift-update-").tempdir()?;
    let installer = staging.path().join("Sift_Setup.exe");
    package.download(&installer)?;
    Ok(Prepared {
        staging,
        installer,
        current,
        powershell,
    })
}

impl Prepared {
    pub fn restart(self) -> Result<(), String> {
        let script = STANDARD.encode(
            INSTALL_AND_RESTART
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>(),
        );
        Command::new(&self.powershell)
            .args(["-NoProfile", "-NonInteractive", "-EncodedCommand", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .env("SIFT_UPDATE_PID", std::process::id().to_string())
            .env(
                "SIFT_UPDATE_DESTINATION",
                self.current.parent().expect("checked while preparing"),
            )
            .env("SIFT_UPDATE_APP", &self.current)
            .env("SIFT_UPDATE_INSTALLER", &self.installer)
            .env("SIFT_UPDATE_STAGING", self.staging.path())
            .spawn()
            .map_err(|error| {
                eprintln!("Could not start the Sift installer: {error}");
                ERROR.to_owned()
            })?;
        let _ = self.staging.keep();
        Ok(())
    }
}
