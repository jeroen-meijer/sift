use std::ffi::c_void;

use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSWindow};

use crate::error::{AppError, AppResult};

#[derive(Clone, Copy)]
pub enum WindowIdentity {
    #[cfg(feature = "desktop")]
    Window(*mut c_void),
    #[cfg(feature = "native-browser")]
    ContentView(*mut c_void),
}

impl WindowIdentity {
    fn matches(self, window: &NSWindow) -> bool {
        match self {
            #[cfg(feature = "desktop")]
            Self::Window(handle) => std::ptr::from_ref(window).cast_mut().cast() == handle,
            #[cfg(feature = "native-browser")]
            Self::ContentView(handle) => window
                .contentView()
                .is_some_and(|view| std::ptr::from_ref(&*view).cast_mut().cast() == handle),
        }
    }
}

pub fn animate_resize(identity: WindowIdentity, width: f64, height: f64) -> AppResult<()> {
    let mtm = MainThreadMarker::new()
        .ok_or_else(|| AppError::msg("window resize requires the main thread"))?;
    let window = NSApplication::sharedApplication(mtm)
        .windows()
        .iter()
        .find(|window| identity.matches(window))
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
