use std::path::PathBuf;

pub fn supported() -> bool {
    cfg!(any(target_os = "macos", target_os = "windows"))
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
pub fn start(window: &eframe::Frame, files: Vec<PathBuf>) -> Result<(), String> {
    if files.is_empty()
        || files
            .iter()
            .any(|path| !path.is_absolute() || !path.is_file())
    {
        return Err("The audio file is unavailable.".into());
    }
    drag::start_drag(
        window,
        drag::DragItem::Files(files),
        drag::Image::Raw(include_bytes!("../../src-tauri/icons/32x32.png").to_vec()),
        |_, _| {},
        drag::Options::default(),
    )
    .map_err(|error| error.to_string())
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn start(_window: &eframe::Frame, _files: Vec<PathBuf>) -> Result<(), String> {
    Err("Dragging files is unavailable on this platform.".into())
}
