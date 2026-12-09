use std::path::PathBuf;

pub fn supported() -> bool {
    cfg!(any(target_os = "macos", target_os = "windows"))
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
pub fn start(
    window: &eframe::Frame,
    files: Vec<PathBuf>,
    on_drop: impl Fn() + Send + 'static,
) -> Result<(), String> {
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
        drag::Image::Raw(include_bytes!("../../assets/brand/32x32.png").to_vec()),
        move |result, _| {
            if matches!(result, drag::DragResult::Dropped) {
                on_drop();
            }
        },
        drag::Options::default(),
    )
    .map_err(|error| error.to_string())
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn start(
    _window: &eframe::Frame,
    _files: Vec<PathBuf>,
    _on_drop: impl Fn() + Send + 'static,
) -> Result<(), String> {
    Err("Dragging files is unavailable on this platform.".into())
}
