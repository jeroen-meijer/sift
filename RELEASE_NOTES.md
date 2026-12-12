# Sift release notes

## 1.3.0

Sift now shows how to drag a waveform selection into your DAW or a folder and lets you choose where the resulting WAVs are saved.

## Features

- Draw a range in the waveform. The first time, Sift shows where to grab it. Drag from inside the highlighted range to export just that part.
- On your first clip drag, choose a folder or keep using Sift's cache. Projects that link to cached clips can lose that audio if the cache is cleared. Change the folder later in Settings → Analysis.

## Changes

- Primary buttons in dark themes use lighter text on a darker background.

## 1.2.0

You can now hide samples from your results, move unwanted files to the Trash, and sort by how often you’ve used a sample. Use the dice button to shuffle your results when you want to hear something different.

## Features

- Hide samples from the right-click menu or press H. To see them again, open Filters and set Hidden to Show or Only. Right-click a hidden sample to unhide it.
- Move samples to the Trash (Recycle Bin on Windows) from the right-click menu or with Cmd+Backspace on Mac and Delete on Windows. Sift moves a single file right away. For several files, you can confirm after three seconds.
- Press Cmd+Z (Ctrl+Z on Windows) to undo hiding, unhiding, moving samples to the Trash, or resetting use counts. Undo is available until you quit Sift.
- Turn on the Uses column to see how many times you’ve dropped a sample into another app. Click the column header to sort by use count. Reset one sample from its right-click menu or reset all counts in Settings → Library.
- Click the dice again for a new shuffle. Sift keeps the shuffled order as you search. Hover over the dice and click the X to return to your previous sort.

## Changes

- Select Loop or One-shot from the Type row in Filters. You can also type `type:` or `hidden:` to open either filter from search.
- Active filter chips show icons and wrap onto extra rows as needed. The Filters badge shows how many filters are active.
- Right-click a column header to read what each column shows and choose which ones are visible.
- Sift can now suggest Drums from file or folder names like “drum loop” or “beats,” and DnB from “Drum and Bass.” To update suggestions for an existing sample, choose Analyze again from its right-click menu.
- If Sift can’t open your library, you can retry, locate the library file in Finder or File Explorer, or start a new library. Sift keeps the old library file alongside the new one.

## Fixes

- Sift keeps the same icon in the Dock and in Finder when you open the app on macOS.
- The tag list fills the Add or remove tags dialog. Click anywhere on a tag’s row to toggle it, and press Enter to apply your changes.
- Press Enter on a filter suggestion like Frequency content to open the filter editor. Sift keeps your search text.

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
