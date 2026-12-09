#!/usr/bin/env bash
set -euo pipefail

# Usage: screenshot.sh OUTPUT.png
#        screenshot.sh --scene SCENE OUTPUT.png
#        screenshot.sh --gallery OUTPUT_DIR
gallery=false
scene=library
case $1 in
    --gallery)
        gallery=true
        shift
        ;;
    --scene)
        scene=$2
        shift 2
        ;;
esac
output=$1
scratch=$(mktemp -d)
pid=
stop_app() {
    if [[ -n "$pid" ]]; then
        kill "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
        pid=
    fi
}
cleanup() {
    stop_app
    rm -rf "$scratch"
}
trap cleanup EXIT

target=$(rustc -vV | sed -n 's/^host: //p')
cargo build --locked --release --target "$target" -p sift --features screenshot
app="target/$target/release/sift"

bun tool/screenshot-demo.ts "$scratch"
xcrun swiftc tool/screenshot-window.swift -o "$scratch/window"

capture() {
    local scene=$1 destination=$2 profile=$3
    shift 3
    local ready="$scratch/$scene.ready" image="$scratch/window.png"

    HOME="$profile" \
        HTTPS_PROXY=http://127.0.0.1:9 https_proxy=http://127.0.0.1:9 \
        NO_PROXY= no_proxy= \
        SIFT_SCREENSHOT_SCENE="$scene" SIFT_SCREENSHOT_READY="$ready" \
        "$app" "$@" >"$scratch/sift.log" 2>&1 &
    pid=$!

    local deadline=$((SECONDS + 90))
    until [[ -s "$ready" ]]; do
        if ! kill -0 "$pid" 2>/dev/null || (( SECONDS >= deadline )); then
            cat "$scratch/sift.log" >&2
            printf 'Sift did not finish drawing %s before the screenshot timeout.\n' "$scene" >&2
            return 1
        fi
        sleep 0.1
    done

    local window
    window=$("$scratch/window" "$pid")
    if ! /usr/sbin/screencapture -x -o -l"$window" -t png "$image" || [[ ! -s "$image" ]]; then
        echo "Could not capture Sift. Check Screen Recording permission for your terminal." >&2
        return 1
    fi
    stop_app

    local viewport_width viewport_height left top width height
    read -r viewport_width viewport_height left top width height < "$ready"
    if [[ $width == "$viewport_width" && $height == "$viewport_height" ]]; then
        cp "$image" "$destination"
        return
    fi

    local pixel_width pixel_height x y w h
    read -r pixel_width pixel_height < <(
        sips -g pixelWidth -g pixelHeight "$image" |
            awk '/pixelWidth/{w=$2} /pixelHeight/{h=$2} END{print w, h}'
    )
    read -r x y w h < <(
        awk -v vw="$viewport_width" -v vh="$viewport_height" -v pw="$pixel_width" -v ph="$pixel_height" \
            -v left="$left" -v top="$top" -v width="$width" -v height="$height" '
            BEGIN {
                x = int(left * pw / vw)
                y = int(top * ph / vh)
                right = int((left + width) * pw / vw + 0.999)
                bottom = int((top + height) * ph / vh + 0.999)
                print x, y, (right > pw ? pw : right) - x, (bottom > ph ? ph : bottom) - y
            }'
    )
    sips -c "$h" "$w" --cropOffset "$y" "$x" "$image" --out "$destination" >/dev/null
}

"$app" --screenshot-list > "$scratch/scenes.tsv"
mkdir -p "$scratch/empty-home"

capture_scene() {
    local scene=$1 destination=$2
    case "$scene" in
        empty-library | library-error) capture "$scene" "$destination" "$scratch/empty-home" ;;
        *) capture "$scene" "$destination" "$scratch/home" "$scratch/Sample Library" ;;
    esac
}

if ! $gallery; then
    if ! cut -f1 "$scratch/scenes.tsv" | grep -qx "$scene"; then
        printf 'Unknown scene %s. Scenes:\n' "$scene" >&2
        cut -f1 "$scratch/scenes.tsv" >&2
        exit 1
    fi
    capture_scene "$scene" "$output"
    printf 'Wrote %s\n' "$output"
    exit 0
fi

mkdir -p "$scratch/gallery"
index="$scratch/gallery/README.md"
printf '# Sift screenshots\n\nCaptured from the current checkout using a synthetic sample library.\n\n' > "$index"
while IFS=$'\t' read -r scene title; do
    printf 'Capturing %s\n' "$title"
    capture_scene "$scene" "$scratch/gallery/$scene.png"
    printf -- '- [%s](%s.png)\n' "$title" "$scene" >> "$index"
done < "$scratch/scenes.tsv"

mkdir -p "$output"
cp "$scratch/gallery/"*.png "$index" "$output/"
printf 'Wrote %s/README.md\n' "$output"
