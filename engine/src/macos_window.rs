use std::ffi::c_void;

use objc2::MainThreadMarker;
use objc2_app_kit::NSApplication;

use crate::error::{AppError, AppResult};

pub fn animate_resize(content_view: *mut c_void, width: f64, height: f64) -> AppResult<()> {
    let mtm = MainThreadMarker::new()
        .ok_or_else(|| AppError::msg("window resize requires the main thread"))?;
    let window = NSApplication::sharedApplication(mtm)
        .windows()
        .iter()
        .find(|window| {
            window
                .contentView()
                .is_some_and(|view| std::ptr::from_ref(&*view).cast_mut().cast() == content_view)
        })
        .ok_or_else(|| AppError::msg("native window not found"))?;
    let mut frame = window.frame();
    let content = window
        .contentView()
        .ok_or_else(|| AppError::msg("native window content not found"))?
        .frame();
    let height_delta = height - content.size.height;
    frame.size.width += width - content.size.width;
    frame.size.height += height_delta;
    frame.origin.y -= height_delta;
    window.setFrame_display_animate(frame, true, true);
    Ok(())
}
