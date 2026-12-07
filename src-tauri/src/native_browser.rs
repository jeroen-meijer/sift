use std::path::{Path, PathBuf};

use diesel::prelude::*;
use diesel::sqlite::SqliteConnection;
use directories::ProjectDirs;

use crate::audio::player::{convert_for_device, source_mtime_ms};
use crate::db::schema::{roots, samples};

pub use crate::audio::decode::DecodedAudio;
pub use crate::audio::peaks::{PeakData, generate_peaks, inspect_cached_peaks};
pub use crate::audio::player::{PlayerEngine, SamplePlayType};
pub use crate::error::{AppError, AppResult};
use crate::fs_ready::{Availability, classify_path};

#[derive(Debug, Queryable, Selectable)]
#[diesel(table_name = samples)]
pub struct BrowserSample {
    pub id: i32,
    pub path: String,
    pub filename: String,
    pub parent_path: String,
    pub bpm: Option<f64>,
    pub key_name: Option<String>,
    pub duration_ms: Option<f64>,
    pub date_added_ms: Option<i64>,
    pub date_created_ms: Option<i64>,
    pub favorite: i32,
    pub sample_type: Option<String>,
    pub availability: String,
    pub missing: i32,
}

pub struct BrowserLibrary {
    pub roots: Vec<String>,
    pub rows: Vec<BrowserSample>,
    pub peaks_dir: PathBuf,
}

/// Open the library with SQLite read-only access. The POC never runs migrations.
pub fn read_library() -> AppResult<BrowserLibrary> {
    let dirs = ProjectDirs::from("dev", "jfk", "Sift")
        .ok_or_else(|| AppError::msg("could not resolve Sift’s library directory"))?;
    let path = dirs.data_dir().join("library.sqlite3");
    let mut conn = open_read_only(&path)?;
    Ok(BrowserLibrary {
        roots: roots::table
            .select(roots::path)
            .order(roots::id)
            .load(&mut conn)?,
        rows: samples::table
            .select(BrowserSample::as_select())
            .load(&mut conn)?,
        peaks_dir: dirs.cache_dir().join("peaks"),
    })
}

fn open_read_only(path: &Path) -> AppResult<SqliteConnection> {
    use std::fmt::Write as _;

    let mut uri = String::from("file:");
    for byte in path.as_os_str().as_encoded_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b':' | b'-' | b'.' | b'_') {
            uri.push(char::from(*byte));
        } else {
            write!(uri, "%{byte:02X}").map_err(|error| AppError::msg(error.to_string()))?;
        }
    }
    uri.push_str("?mode=ro");
    Ok(SqliteConnection::establish(&uri)?)
}

pub fn decode_local_file(path: &Path) -> AppResult<DecodedAudio> {
    match classify_path(path) {
        Availability::Local => crate::audio::decode::decode_file(path),
        Availability::Cloud => Err(AppError::msg("Sample is online-only")),
        Availability::Missing => Err(AppError::msg("Sample file is missing")),
    }
}

pub fn preview_audio(
    player: &mut PlayerEngine,
    path: &Path,
    pcm: &DecodedAudio,
    start: f64,
    sample_type: SamplePlayType,
    selection: Option<(f64, f64)>,
) -> AppResult<()> {
    let mtime = source_mtime_ms(path);
    let output = player.snapshot_for_play(path, mtime)?;
    let converted = (!output.cache_hit)
        .then(|| convert_for_device(pcm, output.out_channels, output.out_rate).into());
    player.install_play(
        path,
        mtime,
        converted,
        output,
        start,
        sample_type,
        selection,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use diesel::connection::SimpleConnection;

    #[test]
    fn library_connection_refuses_writes_and_does_not_create_files() {
        let temp = tempfile::tempdir().expect("temporary directory");
        let path = temp.path().join("library #1.sqlite3");
        assert!(open_read_only(&path).is_err());
        assert!(!path.exists());
        {
            let mut connection = SqliteConnection::establish(path.to_str().expect("valid path"))
                .expect("create fixture");
            connection
                .batch_execute("CREATE TABLE fixture (id INTEGER)")
                .expect("create fixture table");
        }
        let mut connection = open_read_only(&path).expect("open fixture");
        assert!(
            connection
                .batch_execute("INSERT INTO fixture VALUES (1)")
                .is_err()
        );
    }
}
