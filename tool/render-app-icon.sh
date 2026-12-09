#!/usr/bin/env bash
# Renders assets/brand/icon.icns and macos-1024.png from assets/brand/Assets.car,
# so macOS before 26 and the README show the same icon as the Dock.
set -euo pipefail

brand=assets/brand
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT

app="$scratch/SiftIcon$RANDOM.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$scratch/icon.iconset"
cp "$brand/Assets.car" "$app/Contents/Resources/"
cp /usr/bin/true "$app/Contents/MacOS/icon"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>dev.jfk.sift.icon$RANDOM</string>
  <key>CFBundleExecutable</key><string>icon</string>
  <key>CFBundleIconName</key><string>Icon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
</dict></plist>
PLIST

xcrun swiftc tool/render-app-icon.swift -o "$scratch/render"
for entry in 16:16 16@2x:32 32:32 32@2x:64 128:128 128@2x:256 256:256 256@2x:512 512:512 512@2x:1024; do
    name=${entry%%:*} pixels=${entry##*:}
    base=${name%@2x} suffix=${name#"$base"}
    "$scratch/render" "$app" "$scratch/icon.iconset/icon_${base}x${base}${suffix}.png" "$pixels"
done
iconutil -c icns "$scratch/icon.iconset" -o "$brand/icon.icns"
cp "$scratch/icon.iconset/icon_512x512@2x.png" "$brand/macos-1024.png"
bun x oxipng -o 3 --strip safe "$brand/macos-1024.png"
printf 'Wrote %s/icon.icns and %s/macos-1024.png\n' "$brand" "$brand"
