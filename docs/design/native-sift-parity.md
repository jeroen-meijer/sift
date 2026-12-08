# Native Sift parity checklist

The Tauri release is the reference for appearance, interactions, and behavior. Compare equivalent states with the same theme, window size, and sample library. Mark a surface done after testing its normal, empty, loading, and error states where applicable.

| Surface | State | What to verify against Tauri |
| --- | --- | --- |
| Browser chrome | Review | Selected folder and caret share a highlight. Scope labels reserve room before the caret. Search, filters and favorites share height and gaps. Native San Francisco uses the small-text optical size and semibold headings. Icon shapes and user-configurable column widths remain. |
| Folder navigation | In progress | The scope menu uses the shared indexed tree. The sidebar has anchored folder actions, a favorite mark, rescanning, and confirmation before removing a root. Show samples in this folder expands collapsed parents and reveals the selected folder without scroll drift. The sidebar divider can be dragged and the width is saved. Check missing roots, keyboard traversal, and expansion motion. |
| Theme and motion | In progress | All six native palettes are generated from the Tauri theme tokens. Cobalt OLED shares Cobalt’s accents and uses black and near-black surfaces. Menus open with a short fade and translation. The macOS window resize and menu opening respect Reduce Motion. Reviewed Cobalt, Nocturne, and Monospace Snow visually and exercised Ink and Graphite selection. |
| Library lifecycle | In progress | Initial import, live file watching, indexing, waveform generation, and analysis use the existing Rust services. Opening a watcher update preserves the selected sample. Ask first was verified against a disposable library. Verify folder removal and recovery, online-only states, and indexing on Windows. |
| Search | In progress | Keyboard entry, live chips, inline half/double and relative switches, and the Compact Filters menu use shared SQLite rules. The BPM editor has a histogram and range controls. The search stores four recent queries and restores them on demand. Compare the tag, key, and type editors with Tauri. |
| Sample table | In progress | The header menu toggles optional columns. Width and order persist, and Name absorbs window-width changes. Source uses the same Splice mark as Tauri. Multi-selection, bulk metadata edits, bulk tags, and undo use the same index and history code. Check the missing-sample flow and narrow horizontal overflow. |
| Preview | In progress | Independent waveform and playback jobs support rapid sample switches. Range selection, edge handles, precision editing, zero crossings, and WAV export are verified. Native source and clip drag use the drag crate. The Finder test received neither file, so external drops remain unverified. |
| Sample details | Review | The inspector shows technical metadata, favorites, type, BPM, key, and tags in both window modes. BPM, key, and type use the same editors as the sample action menu. Verify spacing at the minimum window sizes and all availability states. |
| Workspace | Review | Compact and full layouts have separate size limits. Search, scope, window size, and preview height save on clean quit. Reviewed reopening Compact and returning to Full on macOS. Check the Windows transition and both modes at their size limits. |
| Tag manager | In progress | The tag tree and inspector use Sift’s tag store and share the tag pill. The manager supports an animated insertion gap, filter by tag, sibling ordering buttons, a searchable parent picker, and a delete confirmation. The gap geometry has a regression test. Created a tag inline in Full and confirmed it appears in the Compact manager. |
| Settings | In progress | Appearance, Playback, Library, Analysis, Shortcuts, and About have native pages. The packaged build restored the light theme, solid color, and single-lane waveform after restart. Library and Analysis include missing-sample cleanup, metadata refresh, Splice catalog status, reanalysis, and clip cache controls. Verify the maintenance actions against a disposable library and finish the shortcut list. |
| Updates | To do | About shows the installed version and bundled release notes. The existing updater feed ships Tauri installers. Native update checks, signed native packages, install and restart, and failure handling remain open. |
| Release verification | In progress | Packaged macOS builds, Rust and frontend checks, and Tauri desktop smoke tests have run. Compare remaining views and motion on macOS and verify Windows and accessibility. |

Use the existing Rust services for persistent behavior. Compare the POC and Tauri entry points before moving logic so both builds continue to use the same library rules. Use a disposable library for write and recovery tests.

## Current review

- [x] Check the packaged Full Settings layout. Playback rows fit together, the switches align with their labels, and Library offers Auto-index and Ask first in the segmented control.
- [x] Check Playback and Library in the packaged Compact build. Both waveform segment labels fit at the default Compact width.
- [x] Check the rebuilt Playback page at 440 × 520 points. Both segment labels fit and Settings clears the title bar.
- [x] Open Type via the keyboard from the anchored sample menu. The flyout fits its content and aligns with Set type.
- [x] Open Set BPM with B, then open the BPM filter with `bpm:`. Check field focus, presets, placeholder, and Apply.
- [x] Open the Key search editor, choose Major before picking E, and confirm the draft chip and relative-key switch. Apply the filter and toggle repeat in the release with motion.
- [x] Open Set Key from the focused sample, click the input again, and type E. The editor stays open and narrows to the two E modes.
- [x] Verify playback looping over a whole sample and a selected range. In the packaged app, the playhead wrapped near the end of a loop file and continued to cycle within a 1.700-second selection.
- [x] Check Key pitch counts with a BPM filter active. In the three-sample fixture, the range 173 to 177 BPM gives E and A-sharp one match each. The sample without a BPM value is excluded.
- [ ] Check that moving to a nearby indexed row can display its cached waveform on the selection frame. The native cache warms up to two rows in each direction and caps stored waveform data at 2 MiB.
- [x] Hand off a macOS release build with the control fixes before starting menu animation changes.
- [x] Shorten opening motion for the context menu. Share the fade duration across popups and add translation to root menus and submenus. A renderer test verifies translation, stable hit targets, and Reduce Motion.
- [x] Right-click a sample in the packaged build with motion and open Set type using the arrow keys. The flyout fits its content and keyboard focus reaches Loop.

## Follow-up bugs

- [x] Keyboard selection at the viewport edge. The table now reads the same scroll state it writes and moves keyboard focus to the selected row. Verified Down and Up at the edge of a 32-sample list in both Full and Compact. A regression test checks that moving back to a visible row retains the offset.
- [x] Select a sample with Down, then pause and resume with Space. Return and clicking the selected row restart playback. Verified in the packaged app and added a regression test for keyboard activation of the focused row.
- [x] Show the same expanded-match badges as Tauri for half-time, double-time, and relative keys. Verified the full BPM and key values fit beside the badges in the packaged app. A regression test checks that direct matches have no badge.
- [x] Replace cached waveforms when a sample finishes analysis. A regression test verifies that an older thumbnail reply cannot replace the latest request and that unrelated rows retain their cache entries.
- [ ] Check the packaged hold-to-preview shortcut with a physical pointer. Recorded Option-H and cleared it under Settings > Shortcuts in the packaged release. A regression test covers focus and exact modifier matching. Compare the remaining shortcut labels and actions against Tauri.

## Verified

- [x] Compared both released renderers in full and compact layouts on macOS. The prototype still differs in typography weight, motion, and table density.
- [x] Exercised the native folder dropdown and selected a nested pack in a disposable copy of the large library.
- [x] Covered caret geometry, fixed and compact column geometry, workspace serialization, and stale and disconnected waveform workers with native Rust tests.
- [x] Tested folder import, overlap rejection, and persistent favorites against a temporary SQLite index.
- [x] Used the packaged app to choose a folder from first launch, favorite a sample, enable play on select, and reopen with the saved search and Compact layout.
- [x] Created a child tag and moved a tag into another group using the packaged macOS build against a disposable index. Added tests for valid drop destinations and persistent tag edits.
- [x] Opened the native BPM editor with `bpm:`, verified the 172 to 176 BPM chip for a tempo of 174, and applied a tag with Enter and Tab in the packaged macOS build.
- [x] Switched preview rows by mouse and keyboard in the packaged build. The waveform changed and the transport time advanced. Tested stale waveform requests and worker recovery in Rust.
- [x] Changed a sample's BPM, assigned a tag, and opened its details in Compact in a disposable library. Verified that metadata edits are available to library filters in a separate SQLite connection.
- [x] Opened the sample actions from the preview and by right-clicking a row. Saved a BPM change from the anchored submenu and verified that Enter leaves playback stopped.
- [x] Reproduced a dropped waveform drag when mouse movement and release reach the same frame. Added a regression test and verified the packaged build selects the range. Edited the start time, snapped to a zero crossing, and checked that a saved WAV matched the 2.549 second range.
- [x] Copied a WAV into a watched folder in the packaged macOS build. The table gained a row, the selected sample stayed selected, and the database and peak file showed completed analysis for the new sample.
- [x] Enabled Ask first and added a test WAV to a watched folder. The database stayed at 32 samples while the prompt was open. Clicking Add to Sift indexed the file and recorded its duration and BPM.
- [x] Used the header menu to add Source and Tags, dragged the Waveform edge 40 points, restarted with the saved width, and reordered BPM after Waveform in the packaged macOS build.
- [x] Reopened with Monospace Snow and the saved solid single-lane waveform. Verified that the Tags column stays readable in that theme after correcting pill contrast.
- [x] Selected a region in the packaged macOS build and confirmed the clip file appeared in the cache. Dragging from inside the region preserved its boundaries. Verify the receiving app separately.
- [x] Used Select All and the tag picker to apply a tag to three rows in the packaged build. Redo restored the tag on all three. One undo restored the original assignment on one file, which was checked in SQLite. An integration test covers bulk rollback, undo, and redo.
- [x] Reopened the release and recalled a saved search with Command-F. Shift-click selected a range, and T opened its tag editor with an empty, focused search field.
- [x] Favorited a folder using the anchored context menu and reopened the menu after the library refreshed. Verified the root menu also offers rescanning and confirmed it returns to the indexed list.
- [x] Opened the packaged Analysis settings and checked the reset confirmation and clip cache path and size. The confirmation states that reanalysis replaces manual BPM, key, and type values. The trial stopped at the confirmation.
- [x] Opened the BPM and Key editors from the focused row using B and K in the packaged app. Escape dismissed the editor.
- [x] Opened the Tauri release on a copy of the same three-sample index. Matched the native defaults for sort order, standard column widths, waveform pane height, preview gain, and beat snap to Tauri.
- [x] Checked that switching Snap from 1/4 to 1/16 adds subdivisions and keeps bar lines in place in the packaged macOS build. Rust tests cover all three beat snap values and verify that changing playback digits leaves the time separator and total in place.
- [x] Opened the selection duration menu from its chevron button in the packaged macOS build and checked the Start, End, and Save clip controls. Rust tests cover the stable duration button width and the horizontal resize cursor at both selection edges.
- [x] Added the waveform hover guide and click-to-play from the nearest beat subdivision. Rust render tests check that the guide and seek agree with Snap on or off, that Shift gives free-time positioning, and that the guide disappears over the ruler, outside the waveform, and during a drag.
- [x] Checked the play-from-start chevron, loop arrows, and recent-search clock in the packaged macOS build. Changed preview gain across a digit boundary and entered a BPM filter. Rust tests check fixed digit widths in the transport, gain readout, and selection button.
- [x] Opened BPM, Key, Type, and Tags by clicking search suggestions in the packaged macOS build. Rust tests cover clicking after the search field loses focus and verify the smaller text-field color changes across all five themes.
- [x] Checked that the tag filter shows the parent color on child tags and that a reversed two-word search highlights both matching filename fragments in the packaged macOS build. Rust tests cover inherited and custom tag colors, overlapping matches, and the muted file extension.
- [x] Changed sample row height from Standard to Compact and Tiny in the packaged macOS build. Checked Tiny in both window layouts and played a sample with the arrow keys. The workspace file saved Tiny, and Rust tests cover restoring that preference and scrolling to selected rows at every height.
- [x] Selected Cobalt OLED next to Cobalt in the packaged macOS build and checked the black sample list and waveform well against the near-black controls. The workspace saved the selected theme.
- [x] Checked that BPM and tag filters change the sample list while their editors are open in the packaged macOS build. Done closes the BPM editor and Tab closes the tag editor. Both keep the active filter. Reviewed in-app wording in the native and Tauri interfaces.
- [x] Rebuilt the Tauri desktop test target with the test-only global API that WebdriverIO requires. Both macOS smoke checks passed.
