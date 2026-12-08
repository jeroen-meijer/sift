# Testing

| Layer | Command | Coverage |
| --- | --- | --- |
| Engine and UI unit tests | `cargo nextest run --locked --workspace` | Indexing, migrations, audio, metadata, native layout, input and rendering logic |
| Engine microbenchmarks | `cargo bench -p sift-engine --bench audio_hotpath` | Decode, peak building, analysis, and clip export |
| Release tool tests | `bun test tool` | Versioned notes and GitHub release formatting |
| Docs | `just check-docs` | Markdown links, filenames and lint |
| Local preflight | `just check` | Format, Clippy, nextest, release tool tests and docs |

Put engine tests next to their modules. UI tests can run an egui frame with pointer and keyboard events without opening a native window. Use both release and debug profiles when diagnosing responsiveness. Set `SIFT_PROFILE=1` to log startup, library, analysis and playback timings. Set `SIFT_PROFILE_LOG` to choose the log path.

Regular CI runs the Rust suite on Ubuntu. It adds macOS or Windows when the diff touches platform code, playback, file drag, installers, or shared build settings. Keep the path list in [the CI platform selector](../../tool/ci_platforms.sh) up to date when adding platform-specific code. For a release, the publish workflow tests on Ubuntu, Apple Silicon macOS, and Windows and builds every installer before publishing. The macOS and Windows tests use the same release profile as their installer builds. The Windows bridge test restores the release-build cache when available.

## Desktop smoke test

Run the packaged app against a disposable index and a small set of audio files. On macOS you can launch the bundle binary directly with `HOME` set to a temporary directory. Pass a sample folder as the first argument to index it on launch.

1. Open a library and wait for the file list and waveforms.
2. Select a row by mouse and keyboard. Start, pause, and resume playback.
3. Search by name and add a BPM or tag filter. Use Show samples in this folder and check the sidebar highlight.
4. Switch between Full and Compact, resize the sidebar and preview, and check that width and layout restore after quitting.
5. Check Settings → About and, when available, drag a sample and a selected waveform clip into a DAW.

Use the actual operating system to verify the app bundle, title bar, audio devices and external drag. Record the platform and any steps you could not verify.
