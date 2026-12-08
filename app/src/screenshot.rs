use super::{Browser, egui};

pub(super) fn prepare_frame(browser: &mut Browser, ctx: &egui::Context) {
    if browser.screenshot_ready.is_none()
        || browser.analysis.status().is_some()
        || browser.loading.is_some()
        || browser.wave.is_none()
        || browser.visible.is_empty()
    {
        return;
    }

    let mut have_thumbnails = true;
    for &index in &browser.visible {
        let sample = &browser.library.samples[index];
        have_thumbnails &= browser
            .media
            .thumbnail(index, sample, &browser.library.peaks_dir)
            .is_some();
    }
    if !have_thumbnails {
        return;
    }

    browser.expanded.extend(
        browser
            .library
            .children
            .keys()
            .filter(|path| {
                path.file_name()
                    .is_some_and(|name| name == "Drums" || name == "Vocals")
            })
            .cloned(),
    );
    if let Some(duration) = browser.wave.as_ref().map(|wave| wave.duration) {
        browser.set_region(Some((duration * 0.25, duration * 0.625)));
    }
    if let Some(ready) = browser.screenshot_ready.take() {
        ctx.request_screenshot(move |_| {
            if let Err(error) = std::fs::write(ready, []) {
                eprintln!("Could not report screenshot readiness: {error}");
            }
        });
    }
}
