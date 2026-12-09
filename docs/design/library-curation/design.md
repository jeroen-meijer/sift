# Library curation: design handoff

[Open the prototype](prototype/index.html) · [Research](ux-research.md) · [Brief](brief.md)

This design adds four things to the library view: hide samples, delete files to the Trash, a usage count from dragging samples out, and a shuffle button. The default view only gains a dice button. Everything else sits in the right-click menu, the Filters menu and the column menu. State: first draft, researched, reviewed once with the product owner on the shuffle behavior.

Preview locally: `python3 -m http.server --directory docs/design/library-curation/prototype 8766` and open `http://127.0.0.1:8766/`. The prototype has no network needs. The state buttons on the right are not part of the app.

## Placement table

| Element | Where | Visible when | Why here | Source or principle |
| --- | --- | --- | --- | --- |
| Hide / Unhide | Row menu, last group, directly above Move to Trash…. Key `H`. | Always in the menu. Shows "Unhide" when every selected sample is hidden. | Hide and Move to Trash both get a sample out of the results, so they sit together. Hide is undoable and Trash asks first, so a slip between them costs little. `H` follows the single-letter keys the menu already uses (`F`, `T`, `B`, `K`). | Group by proximity. Match sibling patterns. |
| Hidden and Type rows | Bottom of the Filters menu, below a clearly visible divider: the label on its own line, with the three-way segmented control full width beneath it. Hidden: Hide (default), Show, Only. Type: All (default), Loops, One-shots. | When the Filters menu is open. The menu stays open after a choice so the list updates live. | The label above the control gives each segment a third of the menu width, so the labels never wrap. Both are a few exclusive choices, so one click beats opening a submenu, and the current choice is visible without opening anything. BPM, Key, Frequency content and Tags keep submenus because they need richer editors. | Segmented over dropdown. Frequency decides visibility. |
| Hidden and Type chips | Inside the search field, same as the BPM and Tags chips. | Only when the choice is not the default. | The chip keeps the reason for a changed list visible where the search is edited. Removing the chip resets the choice. | State shows where it is edited. Sibling controls get the same treatment. |
| Hidden row look | In the list, 50% opacity on all cells and an eye-with-line icon in a reserved slot left of the star. | Only when hidden samples are included. | The slot exists in every row, so rows do not shift. The icon means the dimming is not the only signal. | WCAG 1.4.1. Nothing moves. |
| Undo toast | Floats over the bottom of the list, centered. | 6 seconds after hide, unhide, reset use count and Move to Trash. `⌘Z` / `Ctrl+Z` undoes the same action until Sift quits, also after the toast and any dialog are gone. Each press undoes the most recent action first. | Hide, reset and a single trash are reversible, so no dialog. The toast is the safety net and shows where undo lives. | Apple HIG: no alerts for undoable actions. |
| Move to Trash… | Last item of the row menu, below Hide, in the danger color (the same red-pink as the existing Remove dialogs). Key `⌘⌫` (Delete on Windows). | Always in the menu. | The last group is away from the frequent items, and the color marks it as destructive before the click. | Frequency decides visibility. Apple HIG: mark destructive actions. |
| Delete dialog | Centered over the window, 440 pt wide. | Only when 2 or more samples are selected. One sample goes straight to the Trash with the undo toast. | A batch is where a messy selection hurts, and the names list lets the user check it. One file is easy to undo. | Apple HIG: alert for uncommon destructive actions, none for undoable ones. |
| Typed `type:` and `hidden:` | Typing either in the search field turns it into a draft chip and opens a list of the choices under the field, as `type:` does today. | On typing. | Keyboard users keep the fast path. Menu row, chip and typed list all write the same setting, so they never disagree. | Existing Sift behavior stays. |
| Uses column | Header right-click menu, after Tags. Off by default. | Only when the user turns it on. | Columns are already chosen in that menu. Zero is shown as "-" like the empty BPM and key cells. | Match platform and sibling patterns. |
| Reset use count | Row menu, after Custom analysis…. | Only when a selected sample has a count above zero. | Applies to the selection. Hidden when there is nothing to reset. | Show only controls that fit the state. |
| Reset all… | Settings > Library, a row after Missing samples. | Always in Settings. | A rare, global action. Settings is where Missing samples and the ignore list live. | Rare actions go to settings. |
| Dice button | Toolbar, between Filters and the favorites star. | Always. | It acts on the whole result list, like Filters and the star. One click does the job, so it is one button. | Control next to the thing it changes. |
| Dice stop badge | Corner of the dice, overlapping the top right. | Only while shuffled, on hover or keyboard focus. | An X beside the dice would push the star button. The badge overlays. | Nothing may shift. |

## Decisions

| Idea or question | Decision | Reason | Source |
| --- | --- | --- | --- |
| "Show hidden" as a button in the filters | A Hidden row with three choices (Hide, Show, Only) as a segmented control in the Filters menu, shown as a chip when changed. | A plain checkbox cannot say "only hidden". Reviewing hidden samples to unhide or delete them needs that. The chip also stops people forgetting that hidden samples are on. | Photos Hidden album. Spotify has no review view. |
| Hidden and Type as segmented rows, not submenus | Both are inline segmented controls with the menu kept open. The labels are short (Hide, Show, Only) because the chip carries the full wording ("Show hidden", "Only hidden"). | One click instead of two, current state visible, and the product owner asked for it. Type changes from a submenu to a segmented row, which also changes where it sits in the menu. | House rule: few exclusive options are segmented. |
| Hidden samples dimmed with an icon | Kept. 50% opacity plus the eye-with-line icon. | Same cue as Spotify (grayed out plus an icon). Text stays readable on the dark background. The icon covers users who do not see the dimming. | Spotify, WCAG 1.4.1. |
| Hide icon in the context menu | Eye with a line for Hide, plain eye for Unhide. Hide sits right above Move to Trash…. | The icon matches the row marker, so the same symbol means "hidden" everywhere. | User idea. |
| Delete "files" | Label is "Move to Trash…" (Recycle Bin on Windows). Files go to the system bin. | Chosen by the product owner. Restoring from the bin is possible, but the library entry is lost, so the dialog says what Sift forgets. | Apple HIG. |
| Single-sample delete | No dialog. The file moves to the Trash, the row disappears, selection moves to the next row, and the toast offers Undo. | Product owner request. Undo restores the file from the Trash and its tags, favorite and count, so a dialog adds friction without protection. | Apple HIG: no alerts for undoable actions. |
| Timer before the confirm button works | 3 seconds, only in the dialog, so only for 2 or more samples. | The user asked for a timer on multiple files. | Apple HIG, error prevention. |
| Undo for Move to Trash | The toast Undo and `⌘Z` bring back the files, the library entries (tags, favorites, use counts) and the selection. | Product owner request. Sift keeps the removed library rows (tags, favorites, use counts, analysis) in memory until the app quits, one undo entry per action. | Apple HIG: undo for destructive actions. |
| Timer shown how | The button shows a darkening fill that drains and a digit at the right that disappears at zero. The button keeps its width. | The user sees how long is left without anything moving. | Nothing may shift. |
| Cancel versus Enter | Escape cancels. Enter confirms once the timer ends. The names of the first three samples and a count of the rest sit in the dialog. | The product owner wants Enter to work after the wait. The names let the user verify a messy selection. | Product owner request. |
| Count drags | Increments when a drag leaves the window, for every selected sample. A clip drag counts for its sample. Drops back inside the window do not count. | Chosen by the product owner. Sift cannot know whether the DAW accepted the drop, so a missed drop still counts. Settings says "Counted each time you drag a sample out of Sift". | Product owner, tester. |
| Name of the column | "Uses". | The tester talks about use counters. The Settings text explains what a use is. | Tester. |
| Count visible when it changes | If the column is on, the new number tints blue for under a second. | The drag ended in another app. The tint tells the user what happened when they return. | Motion for changes made elsewhere. |
| Randomize on every keystroke | No. Order comes from a seed. Each sample gets a fixed rank for that seed, so search and filters keep the relative order. | Chosen by the product owner. A sample that appears later (new file, unhidden) keeps a stable position and nothing reshuffles. | Product owner. |
| Shuffle controls | Click the dice: shuffle. Click again: shuffle again with a new seed, and the dice face changes. Hover or Tab to the dice while shuffled: an X badge appears. Click it to stop. | Product owner's design, with one change: the X overlays the corner and appears on focus as well as hover. Clicking any column header also ends shuffling, because sorting by a column is a clear request for that order. | Product owner. |
| Shuffle shown as active | The dice button takes the active blue tint of the Filters button states. No separate "Shuffled" label. | One signal, not two. | Show each fact once. |
| Column sort arrow while shuffled | No column shows an arrow. | The list is not sorted by any column. | Honest state. |
| Hide and arrow keys | After `H`, the selection moves to the next row. | Someone skipping junk presses `H` and the down arrow in one motion. If the selection stayed, the next sample would not play. | Daily flow. |

## Options for you to choose between

| Fork | Option A | Option B | Recommendation |
| --- | --- | --- | --- |
| Timer on delete | 3 seconds, only in the dialog for 2 or more samples. | 3 seconds for every delete. | A. With undo, one file needs no wait. This fork is settled. |
| Stop control for shuffle | Corner badge on hover and focus (in the prototype). | A small second segment that is always present next to the dice and disabled until shuffling. | The badge. A permanent second segment costs toolbar width every day for a feature used now and then. |

## Considered and left out

| Idea | Why it is not in the design |
| --- | --- |
| A permanent "Show hidden" checkbox | See the decisions. A chip does the same and also gives "Only hidden". |
| A confirmation dialog on hide | Hide is undoable and frequent. A dialog would slow the exact flow it exists for. |
| A "pick one random sample" button | Left out on request. Order shuffling covers the need to get out of a pattern. |
| A filter for "never used" | Sorting the Uses column ascending already puts unused samples first. Add a filter if that proves too slow with large libraries. |
| Per-clip usage counts | Chosen against. One number per sample is easier to read and sort. |
| A "Shuffled" status label in the count row | Repeats what the dice shows. |
| A status line like "Hid 3 samples" that stays | The toast covers it. |
| A usage counter in the compact view's second line | See Open questions. |

## Behavior that stays

- Click, Shift-click and Command-click selection. Arrow keys step the selection. `⌘A` selects all.
- Right-click menu keeps its items and order. Hide and the two new items are the only additions.
- Header right-click for columns. Header click for sorting. Clicking the active column again reverses it.
- Filters menu and chips in the search field.
- Dragging samples and selections out of the window.

## Behavior that changes

- A hidden sample is not in results, counts or the "samples" total until the Hidden chip says otherwise.
- The row menu gains Hide, Reset use count (only when it applies) and Move to Trash….
- Sorting by a column ends shuffling.
- Type moves from a submenu to a segmented row (All, Loops, One-shots) at the bottom of the Filters menu, with the menu staying open after a choice. It also gets a chip when it is not All. This changes an existing control, so check it against the current Type filter's keyboard behavior.
- Sift now deletes files from disk (to the bin) on the user's request. Until now it never touched the files.
- Every drag out of the window changes a count in the library database.

## States covered

All are in the prototype's state buttons.

- Library (default).
- Hide menu: row menu on a sample with a count, Hide and Move to Trash… in the last group.
- Filters menu with Type and Hidden segmented rows, default and set (Loops, Show hidden).
- Show hidden, Only hidden, and Nothing hidden (empty).
- Uses column (sorted high to low) and Columns menu.
- Shuffled, and Shuffle with the stop badge shown.
- Single delete (toast with Undo), Delete 8 while the timer runs, Delete 8 when the button is ready.
- Typed `type:` list under the search field.
- Settings > Library and Reset all uses dialog.
- Toast with Undo.
- Narrow window (880 wide): the Waveform and Tags columns drop out in the prototype, as the layout needs the width for the name.
- Keyboard: arrows, `H`, `⌘⌫`, `⌘Z`, Escape, Enter in the dialog, Tab to the stop badge, typing `type:` or `hidden:`.

## Prototype gaps

| Behavior | In prototype | In real app |
| --- | --- | --- |
| Deleting | Removes rows from the page. | Moves files to the system Trash or Recycle Bin and removes the library entry. |
| Seeded order | A hash of seed and sample id. | The same idea with the sample's database id, so order stays stable across searches. The seed is not saved between launches. |
| Drag counting | Counts when a drag ends outside the frame. "Simulate drag out" does the same for the selection. | Counts when the drag leaves the app window. Sift cannot confirm the drop worked. |
| Use counts | Fake numbers. | Start at zero for every sample after the update. |
| Row menu submenus (Set type, BPM, key) and other items | Drawn, not working. | Already exist in the real menu. |
| Compact view | Not drawn. | Needs the same features. See Open questions. |
| Audio, folders, tags, favorites | Fake. | Real. |
| Waveforms | Generated shapes. | Real analysis. |
| Row heights and fonts | Close to the real app: 33 pt rows, SF text, Cobalt palette. | Egui rendering will differ in detail. |
| Windows labels | macOS only. | "Move to Recycle Bin…" and Delete key on Windows. |

## AI-tell audit

Checked against the screenshots in [screenshots/](screenshots/).

- Information overload: one permanent control added. Hidden chip, Uses column and the stop badge appear only when used. Nothing is repeated: the count row says the number of samples once, shuffle state shows on the dice only.
- Layout jumps: opened every popover, the toast and both dialogs. Rows, toolbar and headers stay put. The stop badge overlays the dice. The countdown digit hides with `visibility`, so the button width does not change.
- Missing states: empty Only hidden, a single-item delete, the timer, a disabled confirm button and keyboard focus are all drawn.
- Messy data: a very long filename, empty BPM and key, near duplicates (Kick 07 and Kick 07 old mix), junk names with no tags.
- Icon on every menu item: kept on purpose. The real menu already does this.
- Dice icon: the pips are small at 16 px. At the real size they read as a die and not as a plain square. A check at actual size in the egui build is needed.
- Gradients, glow, emoji, new accent color: none. All color comes from the existing palette roles. The danger color is the one used for the existing Remove dialogs.
- Typography: the system face only, same sizes as the app. No monospace.

## Theme and tokens

Prototype uses the Cobalt palette values from `app/src/palettes.rs`, named by role (`--selected`, `--danger`, `--active`). No new palette role is needed. The hidden row opacity (0.5) and the 3 second countdown are new constants. Other themes were not rendered. The hidden look relies on opacity, so it adapts to light themes, but the Snow theme was not checked.

## Open questions

- Undoing a trash after the user emptied the system Trash, or restored the file by hand, cannot bring the file back. The design shows a short toast ("Can't restore Kick 07.wav, it is no longer in the Trash") and drops that entry. The wording needs a check with the real Trash on both platforms.
- Undo history lives in memory only and is lost on quit. A very long session that trashes thousands of samples keeps their rows in memory. Probably fine, but cap it if analysis data is large.

- Should hidden samples count in the sidebar total and be excluded from Find similar, the favorites view and auto-preview of the next sample? The design assumes yes, they are excluded everywhere unless the chip says otherwise.
- Deleting a file inside a Dropbox or other synced folder deletes it on the other machines too. Should the dialog say so when it can tell? The design does not include it.
- The compact view shows a second line under the name (type, BPM, key). The Uses count would append to it when the column is on. The hidden marker would use the trailing icon slot. Both need their own pass.
- A hidden sample that is also a favorite: the design lets both be true. Confirm.
- The countdown length of 3 seconds is a guess. It needs a try with a real selection of 30 files.
- No user has tried the dice with the hover badge. A user who never hovers will not find the stop. The column header click and the active tint are the fallbacks.
