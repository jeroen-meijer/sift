## Upcoming

- fix(library): Sift now picks up sample packs moved into a watched folder, even if you rename them right away
- fix(macos): the Dock could keep showing Sift's old, lighter icon after an update
- ci(macos): compile the app icon from its source for every Mac build and check it in CI
- ci: reuse Rust dependencies from main across pull requests and refresh the caches twice a week

## 1.3.0

- style(ui): use light text on a dark tint for primary buttons in dark themes
- feat(clip): show how to drag a waveform selection and ask where to save clips before the first drag out

## 1.2.0

- feat(library): hide samples from the right-click menu or with H. Hidden samples stay out of results until Hidden in Filters is set to Show or Only, where they show dimmed with an eye icon
- feat(library): move samples to the Trash or Recycle Bin from the right-click menu or ⌘⌫. One sample goes at once, with an Undo button. For several samples Sift asks first and unlocks the button after 3 seconds
- feat(library): undo hide, unhide, use count reset and Trash with Cmd+Z or Ctrl+Z until you quit Sift
- feat(table): count each drag into another program as a use, show it in the optional Uses column, sort by it, and reset it per sample or in Settings → Library
- feat(search): shuffle results with the dice button. Click again for a new order, or stop with the X on hover. Searching keeps the shuffled order
- feat(search): type `hidden:` or use the new Type and Hidden rows at the bottom of Filters
- feat(search): filter chips show the filter's icon in the accent color, show their full label and wrap onto more rows when the search field is full. The Filters button keeps its width and shows the number of filters on a badge
- fix(app): the macOS app icon keeps the darker look of the running app, at the size and shape of other Mac apps, and no longer changes when Sift opens
- feat(analysis): tag samples as Drums when their name or folder says drum, drums, beat or beats and names no drum part. Drum and Bass in a name tags the genre only
- fix(app): the tag list in Add or remove tags fills the dialog's width. Click anywhere on a tag's row to check it, and press Enter to apply
- fix(search): pressing Enter on a filter suggestion such as Frequency content opens its editor and keeps the search text
- feat(app): when Sift cannot open your library, it says why and offers Try again, Show in Finder or Explorer, and Start a new library, which keeps the old file
- feat(table): the Columns menu describes each column under its name and shows Name as always on
- chore: capture Sift's views, settings and popups into a local gallery with `just screenshot-gallery`, or one of them with `just screenshot-scene`
- ci: run macOS and Windows checks when the system Trash integration changes
- docs: use previous Sift releases as examples when drafting public release notes
- docs: open prototype presets only when the link names a preset

## 1.1.0

- fix(app): resize Full and Compact views beyond their old width and height limits
- feat(audio): snap preview volume to 0 dB or double-click the slider to reset it
- feat(settings): hide sample subtitles in Compact view
- fix(table): click a sample’s row waveform to play from that exact point
- style(table): dim the dashes for missing sample values
- feat(library): go up one folder from the sample browser toolbar
- feat(audio): show smoother waveforms by default and switch to Raw in Settings
- feat(search): find samples by frequency range with `f:` or `freq:`, and open tags with `t:` or `tag:`

## 1.0.2

- feat(updates): see what’s new and install with one click on macOS and Windows. Choose Later to hide the startup prompt until a newer version is available, or reopen it from the update icon.
- style(app): use consistent buttons across the app and add a Theme heading in Appearance
- ci: retire the temporary 0.5.x upgrade packaging and Windows bridge test

## 1.0.1

- feat(settings): show release highlights in About and when an update is available
- fix(updates): let people on Sift 0.5.x upgrade to the native app from the update prompt
- ci: select PR test platforms by changed files and test all platforms before publishing a release

## 1.0.0

- feat(app): run Sift with a native interface for faster browsing and window resizing
- feat(appearance): add Cobalt and Cobalt OLED, and choose Standard, Compact, or Tiny sample rows
- feat(search): update results as you change filters and reveal a sample folder in the sidebar
- feat(workspace): resize the folder sidebar and waveform and restore the workspace after quitting
- feat(tags): create tags in the tree, drag to move them, and edit tags for multiple samples
- feat(settings): browse preferences by category, check for updates, and read release notes. To upgrade from 0.5.x, download and run the installer for your platform from this release page. You may need to set your theme and preview preferences again.
- feat(library): choose sample columns from the header and open sample details next to the results
- feat(audio): save a waveform selection as a WAV file
- ci: give the debug audio analysis timing test more headroom on hosted runners

## 0.5.3

- fix(macos): keep the window contents in place when you scroll past either edge of the sample list with a trackpad
- fix(audio): show the playhead and transport when you play the first sample after launch
- fix(search): stop autocorrect from changing what you type in search
- fix(library): Show parent folder selects that folder in the sidebar and scrolls it into view
- feat(library): show nested folders at any depth in the sidebar

## 0.5.2

- fix(search): BPM, key, and tag filter popups close when you click the search bar or the chip again, and keep focus in their fields
- docs: require every PR to update Upcoming; prefer end-user wording when the change is visible; write what the UI does instead of soft wrappers; keep changelog bullets consecutive (no blank lines between them)
- fix(search): improve filter appearances and make it easier to open and close them
- fix(search): remove the redundant cut-off key label beside the key filter text field
- perf(search): BPM, key, and tag filter popups reuse the sample distribution, including when you switch between those filters, and refresh it when the library changes

## 0.5.1

- feat(ui): change default theme to Graphite
- fix(library): if the library database cannot open, Sift saves a backup and shows a recovery dialog
- fix(library): clear clip cache only empties Sift's default cache folder, never a custom clips folder you chose
- fix(library): warn when you add a folder that overlaps an existing library
- fix(library): renaming or moving files and folders outside Sift keeps tags, BPM, key, and favorites on those samples
- perf(library): indexing and Splice metadata refresh no longer freeze search and the rest of the UI on large libraries
- fix(audio): converting for playback no longer freezes the transport, and playback recovers after the audio device disappears
- fix(wave): broken or incomplete waveforms regenerate on the next analyze
- fix(ui): changing filters or selection no longer briefly shows the wrong samples or waveform
- fix(ui): library shortcuts stay off while a dialog is open, and menus keep keyboard focus correctly
- fix(library): undoing a BPM, key, or type change puts the old value back, including values that came from analysis
- fix(ui): failed actions show a short error toast with a copyable code
- fix(ui): refer to user-added collections as "libraries"
- fix(ui): keep snap grids and tag colors readable on Snow and other themes

## 0.5.0

- feat(search): allow searching for samples by BPM, key, type and tags in the search bar
- feat(ui): move waveform column toggle to column picker
- fix(ui): improved Snow theme visibility and contrast
- feat(detail): play/pause and position / duration on the transport under the waveform

## 0.4.3

- feat(app): Intel Mac builds alongside Apple Silicon (separate DMG + in-app updates)

## 0.4.1

- fix(macos): ship a precompiled Liquid Glass `Assets.car` so macOS builds no longer die in `actool`

## 0.4.0

- feat(app): new app icon on macOS and Windows (Liquid Glass on macOS 26)
- feat(ui): on Windows, window controls sit in the dark title bar with Settings and Tags (no separate system chrome)

## 0.3.2

- feat(app): Check for updates in Settings → About, and offer install on launch when a newer release is out
- fix(ui): wait for theme and library roots before showing the window, so launch no longer flashes white or a fake first-run screen
- perf(boot): improve startup time by starting folder watch in the background and loading the sidebar after stats (locally ~70% faster, now ~0.7s)

## 0.3.1

- fix(library): fill Date added and Date created on launch for samples indexed before those columns existed
- fix(ui): bring back the X of Y count on the bottom-right Processing bar

## 0.3.0

- feat(library): match Splice Desktop's local catalog for BPM, key, and loop/one-shot; Source column with a fixed Splice badge; Date added (macOS) and Date created
- feat(analyze): peaks-only repairs and catalog enrich without a full decode, so fixing waveforms does not wipe BPM/key/type
- feat(settings): Refresh metadata and a full-library re-analyze that wipes analysis data first; indexing, availability checks, and Refresh share the bottom-right Processing bar
- fix(library): BPM 0 means no BPM; Clear BPM sticks so Splice and analyze do not refill it
- feat(wave): four-band spectral colors (bass, low-mid, high-mid, treble) so brighter pads can shift hue
- fix(wave): rebuild peakfiles when the on-disk format is older
- ci: run PR checks on Ubuntu with Bun and Rust caches; pin Bun 1.4.2
- ci: leave Apple signing identity unset when the secret is empty so unsigned macOS publish works

## 0.2.0

- feat(library): metadata-first browse for cloud libraries (Online only badges, analyze when files hydrate to local)
- feat(library): show the whole library when no folder is selected; arrow keys keep selection in view; Show parent folder clears filters and reveals the sample
- feat(sidebar): nested folder tree with caret expand/collapse (animated), folder context menu, and Expand All / Collapse All
- feat(analyze): BPM and key from filenames when present (`140BPM`, `_174_`, `F#min`, `(D)`); prefer over audio
- feat(analyze): row peakfiles and a shared analyze queue with status-bar progress; resume pending work on launch
- feat(detail): truncated title and library-relative path with hover; right-click the filename for the sample context menu
- feat(table): drag-reorder columns (persisted), widths that scale with the pane, spectral bass/mid/treble waveform coloring
- feat(search): multi-word query matches in any order; highlight every matched word
- fix(ui): 32px overlay titlebar so macOS traffic lights sit with the chrome; text selection off by default (detail path/name stay selectable)
- fix(detail): keep the detail pane on the sample you picked when a filter drops it from the list; clear if the sample is deleted
- perf(library): smoother large libraries (coalesced refresh, in-place row patches, virtualized folder sidebar, list when browsing)
- perf(table): scroll without blank strips or delayed tags; reuse row DOM and keep cached waveforms
- perf(audio): decode cache with a byte budget; prefetch neighbors of the focused sample
- perf(analyze): memory and CPU caps (PCM budget, QoS, fewer workers while the app is focused)
- chore(ci): GitHub Actions publish for macOS and Windows installers

## 0.1.0

- feat: initial Sift desktop app (Tauri 2 + React). Browse, audition, tag, and drag local samples into a DAW.
