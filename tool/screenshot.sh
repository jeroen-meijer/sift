#!/usr/bin/env bash
set -euo pipefail

output=$1
scratch=$(mktemp -d)
pid=
cleanup() {
    if [[ -n "$pid" ]]; then
        kill "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
    fi
    rm -rf "$scratch"
}
trap cleanup EXIT

target=$(rustc -vV | sed -n 's/^host: //p')
cargo build --locked --release --target "$target" -p sift --features screenshot
app="target/$target/release/sift"

bun tool/screenshot-demo.ts "$scratch"

HOME="$scratch/home" \
    HTTPS_PROXY=http://127.0.0.1:9 https_proxy=http://127.0.0.1:9 \
    NO_PROXY= no_proxy= \
    SIFT_SCREENSHOT_READY="$scratch/ready" \
    "$app" "$scratch/Sample Library" >"$scratch/sift.log" 2>&1 &
pid=$!

deadline=$((SECONDS + 90))
until [[ -f "$scratch/ready" ]]; do
    if ! kill -0 "$pid" 2>/dev/null || (( SECONDS >= deadline )); then
        cat "$scratch/sift.log" >&2
        echo "Sift did not finish drawing the demo library before the screenshot timeout." >&2
        exit 1
    fi
    sleep 0.1
done

window=$(xcrun swift tool/screenshot-window.swift "$pid")
if ! /usr/sbin/screencapture -x -o -l"$window" -t png "$scratch/sift.png" ||
    [[ ! -s "$scratch/sift.png" ]]; then
    echo "Could not capture Sift. Check Screen Recording permission for your terminal." >&2
    exit 1
fi

cp "$scratch/sift.png" "$output"
printf 'Wrote %s\n' "$output"
