# Rust sample browser prototype

The prototype tests whether a Rust renderer can reproduce Sift’s main browser with a large local library, spectral thumbnails, and a responsive stereo preview. The current app already uses Rust for audio and indexing. This experiment replaces the renderer and removes the WebView and IPC boundary for the browser.

## Framework choice

| Framework | Fit for this experiment |
| --- | --- |
| [egui and eframe](https://docs.rs/eframe/0.38.0/eframe/) | Virtualized rows and custom meshes are available in the same API. Native windowing, text entry, clipboard, and an AccessKit backend come with eframe. Immediate-mode drawing allows precise placement and styling with little framework-specific code. |
| [GPUI](https://github.com/zed-industries/zed/blob/main/crates/gpui/examples/README.md) | Zed’s virtual list and painting examples are close to the problem. A full app evaluation would also have to exercise editor-style text input, focus, menus, and the platform versions we ship. |
| [Iced](https://docs.rs/crate/iced/0.14.0/source/examples/README.md) | The canvas and scroll examples suit the waveform and controls. The examples did not provide the virtualized, fixed-height table path needed for this pass. |
| [Slint](https://docs.slint.dev/latest/docs/slint/reference/std-widgets/views/listview/) | Its list creates only visible delegates. The declarative UI language and a separate custom waveform rendering path make this a larger experiment. |

The prototype uses eframe 0.38 with wgpu’s Metal backend on macOS. By reusing Sift’s SQLite schema, decoder, peak format, spectral analysis, and preview player, the experiment exercises an alternative UI on the same media pipeline. The renderer uses the same dimensions and Cobalt color roles as the production browser where possible.

## Run locally

```bash
./tool/build_native_poc.sh
```

On macOS this creates an ad-hoc-signed app under `tmp/sift-native-poc/release/`. The parity build reads the normal Sift library. Adding a folder or editing favorites writes to the shared index. The binary also accepts a folder to add as its first argument. Use a disposable profile for comparison and write tests. Set `SIFT_POC_PROFILE=1` to print the library-load and first-frame timings.

The benchmarked build covered the main browser and preview. It skipped settings, tag management, advanced search syntax, the inspector, Compact view, and drag into a DAW. See the [parity checklist](../design/native-sift-parity.md) for what has changed since the benchmark. Native release verification is on macOS.

## Release benchmark

Tested December 7, 2026 on an Apple M2 Max with 32 GB RAM and macOS 26.6.2. The release binaries were Tauri at `e8e5f20` and the egui prototype at `d05978a`. Each ran against a separate copy of the same SQLite index and pregenerated row waveform cache. The fixture had 20,057 local library entries made from 57 distinct audio files in 81 folders. Both apps used the Cobalt theme, the same sort order, and auto-preview off. The test did not require a disk scan or cloud download.

| What the user sees | Tauri | Rust prototype |
| --- | --- | --- |
| Startup to first captured frame with rows | 1.86 s median (1.59 to 2.01 s) | 0.71 s median (0.67 to 1.35 s) |
| Memory with the library open | 357 MiB median (331 to 369 MiB) | 130 MiB median (129 to 141 MiB) |
| Fast scroll bursts with all names missing from the measured strip | 8 of 8, lasting 48 to 81 ms | 0 of 8 |
| Thumbnail catch-up after the final scroll position | Immediate in one pass, 132 ms in the other | Already present in both passes |
| Main waveform after changing selection | Usually within a few captured frames | Usually within a few captured frames |
| Apple Silicon app bundle | 14.1 MiB | 16.4 MiB |

Startup and memory use five alternating warm-cache relaunches per build. Startup includes the time for the recorder to attach, so the first captured populated frame is an upper bound. Memory uses macOS physical footprint after the populated list had settled and includes the Tauri app and its WebKit content, GPU, and networking processes. The narrower prototype has less startup work and fewer features, so the same savings cannot be assumed for a full port.

Two scroll passes per app used the same four progressively larger wheel bursts. The apps can translate the bursts into different scroll distances. ScreenCaptureKit recorded a 270-point list strip, and the analysis tracked sample names separately from the colored thumbnails. Both apps showed some incomplete thumbnails during motion. Tauri lost the entire strip of names during each burst, including with profiling off. That is a visible list gap, independent of how fast the thumbnails paint. There is no comparable scrolling frame-rate result.

The Tauri virtual list already mounts up to 40 extra rows on each side. A diagnostic pass recorded a scroll jump of about 10,800 px, several times the runway those rows provide. The JavaScript probe reported zero blanks even as the screen recording showed them, so use presented frames to verify a fix. Measure whether the list can prepare cheap rows sooner and defer offscreen thumbnail work during fast scrolling. A larger permanent buffer also costs more rendering work. [TanStack Virtual overscan](https://tanstack.com/virtual/latest/docs/api/virtualizer) and [egui visible row rendering](https://docs.rs/egui/latest/egui/containers/scroll_area/struct.ScrollArea.html#method.show_rows) describe the two rendering paths.

The waveform check timed the interval between the changed sample title and the matching waveform. Ten distinguishable transitions per app put both in the same practical range of a few frames. Tauri could briefly retain the previous waveform. The prototype could briefly show “Loading waveform…”. The persistent loading state from user testing did not recur. Source inspection found that the prototype serially decodes complete files for the detail view. A decode already underway can delay the next selection, and a stopped worker can leave the UI waiting because a failed request send is ignored. Those are code paths to fix and test. The benchmark does not identify which path caused the reported stall.

The resize drags gave one reported window-size change each, so they could not measure how closely either app redraws as the window follows the pointer. The pointer-motion substitute also failed to produce dependable hover events. The user observed faster resize and hover feedback in the prototype. Both need a physical pointer pass with a trace that records input and presented frames. [Apple’s responsiveness profiling guide](https://developer.apple.com/documentation/xcode/improving-app-responsiveness?changes=_7____3&language=objc).

Keep Tauri for now. The prototype made a convincing case for lower memory and a list that stays populated during fast scrolling. First see how much of the scrolling and resize delay can be removed in the existing browser. Before choosing a port, test native waveform recovery, drag into a DAW, keyboard and accessibility behavior, and Windows. The benchmark supports investing in those checks before committing to a full migration.

## Checks

```bash
cargo test --locked --manifest-path native-poc/Cargo.toml
cd src-tauri
cargo test --locked --no-default-features --features native-browser --lib native_browser
```
