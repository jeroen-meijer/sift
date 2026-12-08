#!/usr/bin/env sh
# Read changed paths and print the CI runner matrix as JSON.
set -eu

macos=false
windows=false
while IFS= read -r path; do
  case "$path" in
    .github/workflows/ci.yml | .github/workflows/publish.yml | .github/actions/setup-rust/* | \
    tool/ci_platforms.sh | justfile | .cargo/* | .config/nextest.toml | rust-toolchain.toml | \
    Cargo.toml | Cargo.lock | app/Cargo.toml | engine/Cargo.toml | \
    app/src/chrome.rs | app/src/main.rs | app/src/settings.rs | app/src/workspace.rs | app/src/updates.rs | app/src/updates/install.rs | \
    app/src/file_drag.rs | app/src/folder_menu.rs | app/src/sample_menu.rs | app/src/media.rs | app/src/waveform.rs | \
    engine/src/audio/* | engine/src/browser.rs | engine/src/fs_dates.rs | engine/src/fs_ready.rs | \
    engine/src/library.rs | engine/src/paths.rs | engine/src/splice/detect.rs | engine/src/watch.rs)
      macos=true
      windows=true
      ;;
    .github/actions/setup-apple-signing/* | app/src/updates/macos.rs | engine/src/macos_window.rs | assets/brand/*.icns | assets/brand/Assets.car)
      macos=true
      ;;
    .github/workflows/upgrade-bridge.yml | app/build.rs | app/src/updates/windows.rs | assets/brand/*.ico | tool/*.iss | tool/legacyUpdate.ts)
      windows=true
      ;;
  esac
done

printf '["ubuntu-latest"'
if [ "$macos" = true ]; then printf ',"macos-latest"'; fi
if [ "$windows" = true ]; then printf ',"windows-latest"'; fi
printf ']\n'
