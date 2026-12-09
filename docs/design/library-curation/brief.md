# Library curation: design brief

## What the product is

Sift is a local sample manager for macOS and Windows. It indexes folders of audio samples (drum hits, loops, vocals), analyzes BPM, key, type and tags, and lets a producer search, preview and drag samples into a DAW. Everything runs on the user's machine.

## Who uses it and when

- A music producer with thousands of samples, many collected over years from packs, downloads and sample services.
- Daily use: type a search, step through results with the arrow keys, listen, and drag the one that fits into the DAW.
- The recurring pain: a search returns 100 results and only 3 or 4 are good. The rest are old downloads with bad mixes, near-duplicates or junk, and the producer skips the same ones every time.

## What this design covers

Four changes to the library view:

1. Hide samples the user never wants to see in results, with a way to bring them back.
2. Delete samples from disk (to the system Trash or Recycle Bin), several at once, with a confirmation that has a short wait.
3. A usage count per sample: how often it was dragged out of Sift. Optional column, sortable, resettable.
4. A shuffle button that puts results in a random order the user can re-roll or stop. The shuffled order survives searching and filtering.

Out of scope: a "pick one random sample" button, usage counts for presets, tracking drops inside the DAW, compact view layout (noted in the design doc).

## What must stay the same

- Right-click menu, header right-click for columns, click a header to sort.
- Filters menu to the right of the search field, filters shown as chips in the search field.
- Arrow keys to step through results, Space or click to preview, shortcuts shown in the menu.
- Dragging a sample or a waveform selection out of the window.
- Nothing in the list jumps when something is selected or a control appears.

## Constraints

- Dark theme palette Cobalt, other themes use the same roles. SF on macOS, Segoe UI on Windows.
- Window from about 880 to 1400 points wide. Compact view exists and needs the same features.
- A DAW runs next to Sift, so Sift stays small and quiet.
- Library data and file paths from earlier versions must keep working. Use counts start at zero for existing samples.

## What the user worries about

- Not a designer, wants the best UX and not just a literal reading of the ideas. Everything is up for discussion.
- No jarring changes: shuffling on every keystroke, or controls that jump around.
- Accidental deletion of many files.
- Too much permanent UI for features used now and then.
