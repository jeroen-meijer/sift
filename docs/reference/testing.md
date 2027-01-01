# Testing

| Layer | Command | Coverage |
| --- | --- | --- |
| Engine and UI unit tests | `cargo nextest run --locked --workspace` | Indexing, migrations, audio, metadata, native layout, input and rendering logic |
| Engine microbenchmarks | `cargo bench -p sift-engine --bench audio_hotpath` | Decode, peak building, analysis, and clip export |
| Release tool tests | `bun test tool` | Versioned notes and GitHub release formatting |
| Docs | `just check-docs` | Markdown links, filenames and lint |
| Local preflight | `just check` | Format, Clippy, nextest, release tool tests and docs |

Put engine tests next to their modules. UI tests can run an egui frame with pointer and keyboard events without opening a native window. Use both release and debug profiles when diagnosing responsiveness. Set `SIFT_PROFILE=1` to log startup, library, analysis and playback timings. Set `SIFT_PROFILE_LOG` to choose the log path.

Regular CI runs the Rust suite on Ubuntu. It adds macOS or Windows when the diff touches platform code, playback, file drag, installers, or shared build settings. Keep the path list in [the CI platform selector](../../tool/ci_platforms.sh) up to date when adding platform-specific code. For a release, the publish workflow tests on Ubuntu, Apple Silicon macOS, and Windows and builds every installer before publishing. The macOS and Windows tests use the same release profile as their installer builds.

CI caches compiled Rust dependencies on `main` for each platform. Pull requests read those caches. On Mondays and Thursdays, a scheduled run restores all three caches and runs the Rust checks only for missing or outdated entries. Pushes and pull requests always run the checks selected for the diff. The CI debug builds omit debug symbols and keep debug assertions enabled.

## Desktop smoke test

Run the packaged app against a disposable index and a small set of audio files. On macOS you can launch the bundle binary directly with `HOME` set to a temporary directory. Pass a sample folder as the first argument to index it on launch.

1. Open a library and wait for the file list and waveforms.
2. Select a row by mouse and keyboard. Start, pause, and resume playback.
3. Search by name and add a BPM or tag filter. Use Show samples in this folder and check the sidebar highlight.
4. Switch between Full and Compact, resize the sidebar and preview, and check that width and layout restore after quitting.
5. Check Settings → About and, when available, drag a sample and a selected waveform clip into a DAW.

Use the actual operating system to verify the app bundle, title bar, audio devices and external drag. Record the platform and any steps you could not verify.

## README screenshot

Run `just screenshot` from a logged-in macOS desktop with the Xcode Command Line Tools and Bun installed. The recipe builds Sift with a capture-only feature, generates synthetic WAVs in a temporary library, waits for analysis and waveforms to finish, and captures only the Sift window. Give your terminal Screen Recording permission if macOS asks, then rerun the recipe.

Review `assets/screenshot.png` before committing a refresh. Use `just screenshot /tmp/sift-preview.png` to preview a capture without replacing the README image.

## Screenshot gallery

Run `just screenshot-gallery` on macOS to capture the current checkout into the git-ignored `screenshots/` directory. Open `screenshots/README.md` for the index, or share individual PNGs. Main views show the full window. Settings, dialogs, and filter cards are cropped to their UI. The gallery uses a disposable library and example data for the available-update screen. It leaves the README screenshot and your own sample library alone.

To check one view or popup, run `just screenshot-scene <scene>`, for example `just screenshot-scene columns`. It writes `target/screenshot-scene.png`, or the path you pass as a second argument. An unknown scene name prints the list of scenes.
