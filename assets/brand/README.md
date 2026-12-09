# Brand icons

The macOS bundle uses `Assets.car`, compiled from `AppIcon.icon/`, and `icon.icns` for macOS versions before 26. Windows uses `icon.ico`. On Windows and Linux the app uses `icon.png` as its window icon. On macOS it sets no window icon, so the Dock shows the bundle icon whether or not Sift is running. File drags use `32x32.png`.

`AppIcon.icon/` is the source for the macOS icon. Its background gradient and glow match `tile.svg`, the full-bleed artwork for `icon.ico`, `icon.png` and `32x32.png`. macOS applies its own icon shape, size and shadow to `AppIcon.icon/`. Do not draw corners or padding into its layers. The light and dark lockups are used in the root README.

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

After you compile `Assets.car` (below), run `just render-app-icon` to render `icon.icns` and `macos-1024.png` from it, so older macOS and the README lockups show the same icon. Export `icon.ico`, `icon.png`, and `32x32.png` from the full-bleed tile.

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
