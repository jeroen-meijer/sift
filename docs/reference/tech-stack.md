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
- GitHub. The Publish Release workflow packages both Mac architectures and Windows. The release page shows the edited notes first and the PR-level changes under a collapsed **Full changelog**. It also includes `release-notes.md`, a download containing the edited notes for that version. See [release preparation](commits-and-pull-requests.md#workflow).
- In the app. Sift checks GitHub for updates on launch. Choose Later to dismiss the startup prompt until a newer version is available. The update icon next to Compact view reopens the prompt. Settings → About shows the installed version and its release notes, and has a button to check again. About and the update dialog show the new version’s `release-notes.md` when available. Install and restart verifies the macOS or Windows installer before applying it. If Sift cannot install the update, it links to the release page for a manual download.

Sift 1.0.1 is the one-time upgrade from 0.5.x. Its release includes `latest.json` and packages signed with the original updater key. On Windows, the old updater uses a separate NSIS installer. The regular Windows download remains an Inno Setup installer. Remove the bridge packaging and its Windows test workflow in 1.0.2. Once a later release becomes the latest, anyone still on 0.5.x can download a current installer manually.

Bundled icons are in [assets/brand/](../../assets/brand/README.md). macOS uses the icon catalog and ICNS. Windows embeds the ICO in the application and installer.
