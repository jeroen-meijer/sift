set windows-shell := ["pwsh", "-NoProfile", "-Command"]

default:
    @just --list

# Install dependencies for the documentation tools.
setup:
    bun install --frozen-lockfile

# Run Sift.
run:
    cargo run --locked -p sift

# Regenerate the README screenshot on macOS with a disposable demo library.
[macos]
[positional-arguments]
screenshot output="assets/screenshot.png":
    bash tool/screenshot.sh "$1"

# Compile the macOS catalog, fallback icon and icon metadata.
[macos]
[positional-arguments]
render-app-icon target="":
    #!/usr/bin/env bash
    set -euo pipefail
    target="${1:-$(rustc -vV | sed -n 's/^host: //p')}"
    deployment=$(rustc --target "$target" --print deployment-target)
    output="target/$target/app-icon"
    mkdir -p "$output"
    rm -f "$output"/{Assets.car,AppIcon.icns,Info.plist}
    xcrun actool assets/brand/AppIcon.icon --app-icon AppIcon \
      --platform macosx --target-device mac --minimum-deployment-target "${deployment#*=}" \
      --standalone-icon-behavior all --output-format human-readable-text --warnings --notices \
      --compile "$output" --output-partial-info-plist "$output/Info.plist"
    test -s "$output/Assets.car"
    test -s "$output/AppIcon.icns"
    for key in CFBundleIconName CFBundleIconFile; do
      plutil -extract "$key" raw "$output/Info.plist" | grep -Eq '^AppIcon(\.icns)?$'
    done

# Capture one view or popup on macOS, for example `just screenshot-scene columns`.
[macos]
screenshot-scene scene output="target/screenshot-scene.png":
    bash tool/screenshot.sh --scene "{{scene}}" "{{output}}"

# Capture the app's views, settings, and popups on macOS.
[macos]
screenshot-gallery:
    bash tool/screenshot.sh --gallery screenshots

# Format the Rust workspace.
fmt:
    cargo fmt --all

# Run all contributor checks.
check: check-rust check-docs check-tools

# Check and test Rust code.
check-rust:
    cargo fmt --all -- --check
    cargo clippy --locked --workspace --all-targets -- -D warnings
    cargo nextest run --locked --workspace --no-fail-fast

# Run release tool tests.
check-tools:
    bun test tool

# Check documentation links, headings, and Markdown.
check-docs:
    bun tool/check-docs.ts
    bun x --no-install markdownlint-cli2

# Check external documentation links.
check-links:
    bun tool/check-links.ts

# Run the audio engine benchmarks.
bench:
    cargo bench --locked -p sift-engine --bench audio_hotpath

# Print the current app version.
version:
    @bun -e 'console.log((await Bun.file("Cargo.toml").text()).match(/^version = "([^"]+)"$/m)[1])'

[positional-arguments]
[private]
set-version version:
    bun -e 'const version = process.argv[1]; if (!/^\d+\.\d+\.\d+$/.test(version)) throw new Error("Expected x.y.z"); const cargo = Bun.file("Cargo.toml"); await Bun.write(cargo, (await cargo.text()).replace(/^version = ".*"$/m, `version = "${version}"`));' "$1"
    cargo update --workspace

# Prepare a public release. Pass --pr to prepare it in a PR.
[positional-arguments]
prepare-release version *args:
    ./tool/prepare_release.sh "$@"

# Build a signed app bundle. Pass an Apple target to cross-compile.
[macos]
[positional-arguments]
build-macos target="":
    #!/usr/bin/env bash
    set -euo pipefail

    target="${1:-$(rustc -vV | sed -n 's/^host: //p')}"
    case "$target" in
      aarch64-apple-darwin) arch=aarch64 ;;
      x86_64-apple-darwin) arch=x64 ;;
      *) echo "Unsupported macOS target: $target" >&2; exit 1 ;;
    esac
    version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)
    just render-app-icon "$target"
    cargo build --locked --release --target "$target" -p sift
    output="target/$target/release"
    app="$output/Sift.app"
    # macOS caches icons by bundle modification time, which ditto preserves.
    rm -rf "$app"
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    install -m 755 "$output/sift" "$app/Contents/MacOS/sift"
    icons="target/$target/app-icon"
    cp "$icons"/{AppIcon.icns,Assets.car} "$app/Contents/Resources/"
    cat > "$app/Contents/Info.plist" <<PLIST
    <?xml version="1.0" encoding="UTF-8"?>
    <!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
    <plist version="1.0">
    <dict>
      <key>CFBundleName</key><string>Sift</string>
      <key>CFBundleDisplayName</key><string>Sift</string>
      <key>CFBundleIdentifier</key><string>dev.jfk.sift</string>
      <key>CFBundleExecutable</key><string>sift</string>
      <key>CFBundlePackageType</key><string>APPL</string>
      <key>CFBundleShortVersionString</key><string>$version</string>
      <key>CFBundleVersion</key><string>$version</string>
      <key>LSApplicationCategoryType</key><string>public.app-category.music</string>
      <key>NSHighResolutionCapable</key><true/>
    </dict>
    </plist>
    PLIST
    /usr/libexec/PlistBuddy -c "Merge $icons/Info.plist" "$app/Contents/Info.plist"
    plutil -lint "$app/Contents/Info.plist"
    if [[ -n "${APPLE_SIGNING_IDENTITY:-}" ]]; then
      codesign --force --options runtime --timestamp --sign "$APPLE_SIGNING_IDENTITY" "$app"
    else
      codesign --force --sign - "$app"
    fi
    codesign --verify --strict "$app"
    if [[ "${SIFT_BUILD_DMG:-}" == 1 ]]; then
      stage=$(mktemp -d)
      trap 'rm -rf "$stage"' EXIT
      ditto "$app" "$stage/Sift.app"
      ln -s /Applications "$stage/Applications"
      mkdir -p release-assets
      image="release-assets/Sift_macOS_${arch}.dmg"
      hdiutil create -quiet -ov -format UDZO -volname Sift -srcfolder "$stage" "$image"
      if [[ -n "${APPLE_SIGNING_IDENTITY:-}" ]]; then
        codesign --force --timestamp --sign "$APPLE_SIGNING_IDENTITY" "$image"
      fi
      if [[ -n "${APPLE_SIGNING_IDENTITY:-}" && -n "${APPLE_API_KEY_PATH:-}" &&
            -n "${APPLE_API_KEY:-}" && -n "${APPLE_API_ISSUER:-}" ]]; then
        xcrun notarytool submit "$image" --key "$APPLE_API_KEY_PATH" --key-id "$APPLE_API_KEY" --issuer "$APPLE_API_ISSUER" --wait
        xcrun stapler staple "$image"
      fi
    fi
    printf '%s\n' "$PWD/$app"

# Build the app and macOS disk image.
[macos]
[positional-arguments]
package-macos target="":
    SIFT_BUILD_DMG=1 just build-macos "$1"

# Build and replace Sift.app in /Applications.
[macos]
install-macos: build-macos
    #!/usr/bin/env bash
    set -euo pipefail

    app=/Applications/Sift.app
    if pgrep -f '^/Applications/Sift[.]app/Contents/MacOS/sift( |$)' >/dev/null; then
      echo "Quit Sift before replacing the installed app." >&2
      exit 1
    fi
    target=$(rustc -vV | sed -n 's/^host: //p')
    stage=$(mktemp -d /Applications/.sift-install.XXXXXX)
    cleanup() {
      if [[ -d "$stage/previous/Sift.app" ]]; then
        if [[ -d "$app" ]]; then
          trash "$stage/previous/Sift.app"
        else
          mv "$stage/previous/Sift.app" "$app"
        fi
        rmdir "$stage/previous"
      fi
      if [[ -d "$stage/Sift.app" ]]; then
        trash "$stage/Sift.app"
      fi
      rmdir "$stage"
    }
    trap cleanup EXIT

    ditto "target/$target/release/Sift.app" "$stage/Sift.app"
    codesign --verify --strict "$stage/Sift.app"
    if [[ -d "$app" ]]; then
      mkdir "$stage/previous"
      mv "$app" "$stage/previous/Sift.app"
    fi
    mv "$stage/Sift.app" "$app"
    codesign --verify --strict "$app"
    printf 'Installed %s\n' "$app"

# Build the Windows release binary.
[windows]
build-windows:
    cargo build --locked --release -p sift

# Build the Windows installer with Inno Setup.
[extension(".ps1")]
[script("pwsh", "-NoProfile", "-File")]
[windows]
package-windows: build-windows
    $ErrorActionPreference = 'Stop'

    $version = (Select-String '^version = "([^"]+)"$' Cargo.toml).Matches.Groups[1].Value
    $compiler = Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'
    if (!(Test-Path $compiler)) {
        throw 'Install Inno Setup 6 before packaging Sift.'
    }
    & $compiler "/DSiftVersion=$version" 'tool/sift.iss'
    exit $LASTEXITCODE
