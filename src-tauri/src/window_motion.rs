use crate::error::{AppError, AppResult};

#[tauri::command]
pub async fn animate_workspace_resize(
    window: tauri::Window,
    width: f64,
    height: f64,
) -> AppResult<()> {
    if !(1.0..=10_000.0).contains(&width) || !(1.0..=10_000.0).contains(&height) {
        return Err(AppError::msg("invalid window size"));
    }

    #[cfg(target_os = "macos")]
    {
        let (send, receive) = tokio::sync::oneshot::channel();
        let target = window.clone();
        window
            .run_on_main_thread(move || {
                let _ = send.send(resize_on_main(&target, width, height));
            })
            .map_err(|error| AppError::msg(error.to_string()))?;
        receive
            .await
            .map_err(|error| AppError::msg(error.to_string()))?
    }
    #[cfg(not(target_os = "macos"))]
    {
        resize_in_steps(&window, width, height).await
    }
}

#[cfg(not(target_os = "macos"))]
async fn resize_in_steps(window: &tauri::Window, width: f64, height: f64) -> AppResult<()> {
    use std::time::Duration;

    let start = window
        .inner_size()
        .and_then(|size| {
            window
                .scale_factor()
                .map(|scale| size.to_logical::<f64>(scale))
        })
        .map_err(|error| AppError::msg(error.to_string()))?;
    let started = tokio::time::Instant::now();
    loop {
        let progress = (started.elapsed().as_secs_f64() / 0.22).min(1.0);
        let eased = 1.0 - (1.0 - progress).powi(3);
        let size = tauri::LogicalSize::new(
            (width - start.width).mul_add(eased, start.width),
            (height - start.height).mul_add(eased, start.height),
        );
        window
            .set_size(size)
            .map_err(|error| AppError::msg(error.to_string()))?;
        if progress >= 1.0 {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(16)).await;
    }
}

#[cfg(target_os = "macos")]
fn resize_on_main(window: &tauri::Window, width: f64, height: f64) -> AppResult<()> {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;

    let mtm = MainThreadMarker::new()
        .ok_or_else(|| AppError::msg("window resize requires the main thread"))?;
    let handle = window
        .ns_window()
        .map_err(|error| AppError::msg(error.to_string()))?;
    let native = NSApplication::sharedApplication(mtm)
        .windows()
        .iter()
        .find(|window| {
            std::ptr::from_ref(&**window)
                .cast::<std::ffi::c_void>()
                .cast_mut()
                == handle
        })
        .ok_or_else(|| AppError::msg("native window not found"))?;
    let mut frame = native.frame();
    let content = native
        .contentView()
        .ok_or_else(|| AppError::msg("native window content not found"))?
        .frame();
    let height_delta = height - content.size.height;
    frame.size.width += width - content.size.width;
    frame.size.height += height_delta;
    frame.origin.y -= height_delta;
    native.setFrame_display_animate(frame, true, true);
    Ok(())
}
