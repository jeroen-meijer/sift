# Tech stack

Sift is a Rust workspace. [app/](../../app/) contains the desktop UI, window layout and workspace settings. [engine/](../../engine/) handles indexing, SQLite, sample metadata, audio analysis, playback, waveform caches, exports, and file watching.

| Area | Tools |
| --- | --- |
| Desktop | egui, eframe, winit and wgpu. Metal on macOS, DX12 or Vulkan on Windows, and Vulkan or OpenGL on Linux. |
| Audio | Symphonia for decode, CPAL for playback, Hound for WAV export, Stratum DSP for tempo and key, and Moodbar Analysis for colored waveforms. |
| Index | Diesel and bundled SQLite, with notify for recursive filesystem watching. |
| Theme | Six palettes in [palettes.rs](../../app/src/palettes.rs). UI code uses semantic roles such as `field`, `divider`, and `text`. |
| Tooling | Cargo, rustfmt, Clippy, nextest, and Criterion. Bun runs docs and release scripts. |

The app and engine share the workspace version in [Cargo.toml](../../Cargo.toml). The desktop app retains its bundle ID and the existing SQLite library. Files and folders remain at their original paths.

## Packaging and release

- macOS. Run `just build-macos` for `Sift.app`. Pass `aarch64-apple-darwin` or `x86_64-apple-darwin` to choose the target. Run `just package-macos` to also create the disk image. Run `just install-macos` to replace `/Applications/Sift.app`. Local builds use an ad hoc signature. The release workflow can sign and notarize with the configured Apple credentials.
- Windows. Run `just package-windows` with the Rust MSVC toolchain and Inno Setup 6 installed. The installer lands in `release-assets/`.
- GitHub. `just prepare-release X.Y.Z` moves Upcoming into the new changelog section and updates the Cargo version. The Publish Release workflow packages both Mac architectures and Windows, then publishes those installers with the release notes.
- In the app. Settings → About checks GitHub for a newer version and opens its download page. The installer is run manually.

Bundled icons are in [assets/brand/](../../assets/brand/README.md). macOS uses the icon catalog and ICNS. Windows embeds the ICO in the application and installer.
