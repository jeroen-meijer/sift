//! Moving sample files to the system Trash (Recycle Bin) and back.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

/// A file the system Trash now holds, with what is needed to put it back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrashedFile {
    pub original: PathBuf,
    /// The file's path inside the Trash (macOS) or its Trash item id (other platforms).
    pub held: String,
}

pub trait TrashBin: Send + Sync {
    fn trash(&self, path: &Path) -> AppResult<TrashedFile>;
    fn restore(&self, file: &TrashedFile) -> AppResult<()>;
}

pub struct SystemTrash;

#[cfg(target_os = "macos")]
impl TrashBin for SystemTrash {
    fn trash(&self, path: &Path) -> AppResult<TrashedFile> {
        use objc2_foundation::{NSFileManager, NSString, NSURL};
        let text = path
            .to_str()
            .ok_or_else(|| AppError::msg("The file path is not valid UTF-8."))?;
        let url = NSURL::fileURLWithPath(&NSString::from_str(text));
        let mut held = None;
        NSFileManager::defaultManager()
            .trashItemAtURL_resultingItemURL_error(&url, Some(&mut held))
            .map_err(|error| AppError::msg(error.localizedDescription().to_string()))?;
        let held = held
            .and_then(|url| url.path())
            .map(|path| path.to_string())
            .ok_or_else(|| AppError::msg("The Trash did not report where the file went."))?;
        Ok(TrashedFile {
            original: path.to_owned(),
            held,
        })
    }

    fn restore(&self, file: &TrashedFile) -> AppResult<()> {
        put_back(Path::new(&file.held), &file.original)
    }
}

#[cfg(not(target_os = "macos"))]
impl TrashBin for SystemTrash {
    fn trash(&self, path: &Path) -> AppResult<TrashedFile> {
        trash::delete(path).map_err(|error| AppError::msg(error.to_string()))?;
        let item = trash::os_limited::list()
            .map_err(|error| AppError::msg(error.to_string()))?
            .into_iter()
            .filter(|item| item.original_path() == path)
            .max_by_key(|item| item.time_deleted)
            .ok_or_else(|| AppError::msg("The Trash did not list the file."))?;
        Ok(TrashedFile {
            original: path.to_owned(),
            held: item.id.to_string_lossy().into_owned(),
        })
    }

    fn restore(&self, file: &TrashedFile) -> AppResult<()> {
        let item = trash::os_limited::list()
            .map_err(|error| AppError::msg(error.to_string()))?
            .into_iter()
            .find(|item| item.id.to_string_lossy() == file.held)
            .ok_or_else(not_in_trash)?;
        trash::os_limited::restore_all([item]).map_err(|error| AppError::msg(error.to_string()))
    }
}

fn not_in_trash() -> AppError {
    AppError::msg("it is no longer in the Trash")
}

#[cfg(any(target_os = "macos", test))]
fn put_back(held: &Path, original: &Path) -> AppResult<()> {
    if !held.exists() {
        return Err(not_in_trash());
    }
    if original.exists() {
        return Err(AppError::msg("a file with that name already exists"));
    }
    if let Some(parent) = original.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::rename(held, original)?;
    Ok(())
}

/// A stand-in Trash that moves files into a folder, for tests.
#[cfg(test)]
pub struct FolderTrash(pub PathBuf);

#[cfg(test)]
impl TrashBin for FolderTrash {
    fn trash(&self, path: &Path) -> AppResult<TrashedFile> {
        std::fs::create_dir_all(&self.0)?;
        let held = self.0.join(path.file_name().unwrap_or_default());
        std::fs::rename(path, &held)?;
        Ok(TrashedFile {
            original: path.to_owned(),
            held: held.to_string_lossy().into_owned(),
        })
    }

    fn restore(&self, file: &TrashedFile) -> AppResult<()> {
        put_back(Path::new(&file.held), &file.original)
    }
}
