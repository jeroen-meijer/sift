# Brand icons

`AppIcon.icon/` is the only source for the macOS app icon. Edit its layers in Icon Composer. macOS supplies the shape, size and shadow. Keep the layers free of rounded corners and padding.

Each macOS build runs `just render-app-icon` with Xcode 26 or newer. It compiles `Assets.car`, the `AppIcon.icns` fallback and the icon entries for `Info.plist` under `target/<target>/app-icon/`. Sift leaves the bundle icon in place when it launches. Keep generated Mac icons out of Git.

Windows uses `icon.ico` for the executable and installer. Windows and Linux use `icon.png` for the window. File drags use `32x32.png`. Export those three files from `tile.svg`.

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

Every layer in `icon.json` needs `"glass"` and `"hidden"` or `actool` crashes with a nil-array error.

Rebuild the README lockups after the macOS icon or wordmark changes (SF Compact Display Bold, same icon both themes):

```bash
FONT="/Library/Fonts/SF-Compact-Display-Bold.otf"
just render-app-icon
OUT="target/$(rustc -vV | sed -n 's/^host: //p')/app-icon"
iconutil -c iconset "$OUT/AppIcon.icns" -o "$OUT/AppIcon.iconset"
ICON="$OUT/AppIcon.iconset/icon_512x512@2x.png"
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
