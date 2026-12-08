# Sift release notes

## 1.1.0

This release introduces the frequency filter. Pick a range of frequencies to only show samples that include that band or that only contain content in that band. Sift analyzes existing local samples in the background so they show up in frequency searches as they’re ready.

This release also adds back the ability to click a row’s waveform to hear the sample from that point, and adds an option (enabled by default) to smooth out the waveforms for a cleaner look.

## Features

- Open Frequency content in Filters or type `f:`. Drag across the graph to choose a range. Use Has content to find sounds that contribute to that range, or Only in band to skip sounds with noticeable content outside it.
- Go up one folder using the arrow beside the folder picker.
- Hide the folder, BPM, and key beneath sample names in Compact view from Settings → Appearance.

## Changes

- Waveforms are smoother by default. Choose Raw under Settings → Playback to switch back.
- The preview volume slider marks 0 dB and snaps to it as you drag. Double-click the slider to reset it to 0 dB.
- Type `t:` to open the tag filter.
- Missing values, like an unknown BPM or key, appear as muted dashes in the sample list.

## Fixes

- Hover over a waveform in the sample list to see where playback will start. Click to play from that exact point.
- Resize Full and Compact views beyond their old width and height limits.

## 1.0.2

Starting with this release, Sift checks for updates when it opens. You can read what’s new and install future updates from the app.

## Features

- When an update is available, choose Install and restart to apply it and reopen Sift. Choose Later to hide the startup prompt until a newer version is available. You can still update from the icon next to Compact view or from Settings → About.

## Changes

- Settings → About shows what’s new in the available update. Expand Installed release notes to read about the version you’re using.
- The Appearance page separates the theme choices from sample row height.

## 1.0.1

This release builds on 1.0.0 with a few bug fixes and improvements. See the 1.0.0 changes for the full list of features.

## Changes

- Add temporary support for upgrading automatically from older versions to 1.0.1.

## 1.0.0

**Sift is now a native desktop app for macOS and Windows.** The UI has been rebuilt completely. It’s faster, more stable, and has a new look.

## Features

- Improved performance when browsing samples, searching, and filtering.
- A new details panel can be expanded with sample metadata, waveform, and preview controls.
- A new compact view is added which shows a minimal version of Sift, which you can use alongside your DAW or other apps.
- Resize the folder sidebar and waveform. Sift restores your layout when you reopen it.
- Two new themes added: Cobalt (dark) and Cobalt OLED (dark).
