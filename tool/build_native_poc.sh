#!/usr/bin/env bash
set -euo pipefail

repo=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
cd "$repo"
if [[ $(uname -s) != Darwin ]]; then
  cargo build --release --locked --manifest-path native-poc/Cargo.toml
  exit
fi

cargo build --release --locked --manifest-path native-poc/Cargo.toml
app="$repo/tmp/sift-native-poc/release/Sift Native POC.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
install -m 755 native-poc/target/release/sift-native-poc "$app/Contents/MacOS/sift-native-poc"
cp src-tauri/icons/icon.icns "$app/Contents/Resources/Sift.icns"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Sift Native POC</string>
  <key>CFBundleDisplayName</key><string>Sift Native POC</string>
  <key>CFBundleIdentifier</key><string>dev.jfk.sift.native-poc</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>CFBundleExecutable</key><string>sift-native-poc</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleIconFile</key><string>Sift.icns</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
printf '%s\n' "$app"
