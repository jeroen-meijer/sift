# Brand icons

The platform bundles use `Assets.car`, `icon.icns`, and `icon.ico`. The app uses `icon.png` for window icons and `32x32.png` for file drags.

Original artwork lives in `tile.svg`, `macos-1024.svg`, `AppIcon.icon/`, and `layers/`. The light and dark lockups are used in the root README.

## Regenerate icons

After you change source art, scrub and minify before you commit:

```bash
# SVGs: drop metadata / minify
find assets/brand -name '*.svg' -print0 | xargs -0 bunx svgo --multipass --precision=2

# PNGs: strip provenance chunks, then crush
find assets/brand -name '*.png' -print0 | while IFS= read -r -d '' f; do
  tmp=$(mktemp -t sift-png).png
  magick "$f" -strip PNG32:"$tmp" && mv "$tmp" "$f"
done
find assets/brand -name '*.png' -print0 | xargs -0 bunx oxipng -o 3 --strip safe
```

Export `icon.icns` from the Mac artwork. Export `icon.ico`, `icon.png`, and `32x32.png` from the full-bleed tile.

After editing `AppIcon.icon/`, recompile and commit `assets/brand/Assets.car`:

```bash
killall ibtoold 2>/dev/null || true
OUT=$(mktemp -d)
cp -R assets/brand/AppIcon.icon "$OUT/Icon.icon"
mkdir -p "$OUT/out"
xcrun actool "$OUT/Icon.icon" \
  --compile "$OUT/out" \
  --output-format human-readable-text \
  --notices --warnings \
  --output-partial-info-plist "$OUT/out/assetcatalog_generated_info.plist" \
  --app-icon Icon \
  --include-all-app-icons \
  --enable-on-demand-resources NO \
  --development-region en \
  --target-device mac \
  --minimum-deployment-target 26.0 \
  --platform macosx
cp "$OUT/out/Assets.car" assets/brand/Assets.car
```

Every layer in `icon.json` needs `"glass"` and `"hidden"` or `actool` crashes with a nil-array error.

Rebuild the README lockups after the macOS icon or wordmark changes (SF Compact Display Bold, same icon both themes):

```bash
FONT="/Library/Fonts/SF-Compact-Display-Bold.otf"
ICON=assets/brand/macos-1024.png
for pair in "dark:#e9e9ed" "light:#1f2328"; do
  theme="${pair%%:*}"
  fill="${pair#*:}"
  magick -background none \
    \( "$ICON" -resize 112x112 \) \
    \( -background none -fill "$fill" -font "$FONT" -pointsize 72 label:'Sift' \) \
    -gravity center +smush 14 \
    -strip PNG32:"assets/brand/readme-lockup-$theme.png"
done
bunx oxipng -o 3 --strip safe assets/brand/readme-lockup-*.png
```
