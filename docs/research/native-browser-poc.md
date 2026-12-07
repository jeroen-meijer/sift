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

On macOS this creates an ad-hoc-signed app under `tmp/sift-native-poc/release/`. It reads the normal Sift library in SQLite read-only mode. There are no migrations or background indexing jobs. The plus button opens a folder for the current session, and favorite changes are also session-only. The binary accepts an optional folder path as its first argument. Set `SIFT_POC_PROFILE=1` to print the library-load and first-frame timings.

The prototype covers the main browser and preview. It skips settings, tag management, the advanced search syntax, the inspector, Compact view, and drag into a DAW. Native release verification is on macOS. A migration decision still needs a controlled comparison of memory, startup, scroll and selection latency using the same library, plus Windows and accessibility testing.

## What this build showed

The Apple Silicon prototype bundle is 16.4 MiB. The current Tauri bundle is 14.1 MiB on the same machine. The prototype read the SQLite index and assembled the folder tree for a 20,057-row fixture in 44 ms on one run. That timing covers library load only. The validation run also switched samples, rendered the waveform, and observed the audio player advance. These checks establish feasibility and do not establish a performance advantage over Tauri.

## Checks

```bash
cargo test --locked --manifest-path native-poc/Cargo.toml
cd src-tauri
cargo test --locked --no-default-features --features native-browser --lib native_browser
```
