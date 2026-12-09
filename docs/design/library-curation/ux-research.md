# Library curation: UX research

On open, the user sees one new control: a dice button next to Filters. Hiding, deleting and resetting counts live in the right-click menu. The usage column is off until the user adds it from the header menu. Hidden samples are controlled with a chip in the search field, the same way BPM and Tags are. That keeps the default view as it is today.

## Where the problem comes from

A tester who produces music described the problem directly. When searching for a sound, 100 samples come up but only 3 or 4 are good and the rest is garbage. They are often old downloads where "the mix is not right". The tester "always has samples they skip by default" (original Dutch: "Je hebt gewoon altijd samples die je standaard skipt"), wants to see which samples they use often and which never, and wants to delete files for real. They also liked a random sort "purely to get you out of your pattern". Hiding is the answer to repeated skipping. Usage counts are the answer to "which ones do I never use". Delete is for the junk. Shuffle is for variety.

## Comparable products

| Product and source | Observed workflow | Evidence | Implication for this design |
| --- | --- | --- | --- |
| [Spotify, hide and unhide songs](https://support.spotify.com/us/article/hide-unhide-songs/) | Hide a song from a playlist with an icon next to the song. The song stays in the list, grayed out, and is skipped in playback. Unhide the same way. | seen | Hidden items that stay visible are dimmed, not removed. Matches the "slightly transparent" idea. Spotify has no show/hide toggle, so the user can never see only the hidden ones. Sift should offer that. |
| [Apple Photos, hide photos](https://support.apple.com/guide/photos/hide-photos-and-videos-from-view-phtf86b69c24/mac) | Image > Hide, then a confirmation. Hidden photos leave the library view and live in a separate Hidden album. Photos are not deleted. A View menu item shows or hides that album. Unhide from the album. | seen | Hiding is non-destructive and reversible. A separate review place for hidden items is normal. The show/hide control sits in the View menu, not in the toolbar. |
| [Apple Music, sort songs](https://support.apple.com/guide/music/sort-songs-mus53d258611/mac) | Click a column heading to sort. More columns come from Show View Options. Community answers describe an optional Plays column. | seen (sort page), read (Plays column, from community threads only) | A play-count column that is off by default and sortable by header click is a known pattern. Sift already has this column model. |
| [Splice, sorting results](https://splice.com/blog/get-most-out-of-splice-sounds) | A dropdown near the top left offers Relevant, Popular, Recent and Random. Random is described as good "if you're just looking for something new". | seen | Random sort is an accepted way to browse a large library. Splice makes it one choice in a sort list. Sift has no sort list, only column headers, so the dice is the entry point. |
| [Sononym, user interface](https://www.sononym.net/docs/manual/user-interface/) | Supports dragging audio files out of the window. The manual page says nothing about hiding or deleting samples. | seen | Drag-out is a core, expected gesture, so counting it is reasonable. No evidence that a direct competitor has hide or delete, so there is no convention to copy. |
| [Ableton Live, working with the browser](https://www.ableton.com/en/live-manual/12/working-with-the-browser/) | Custom tags and filter groups can be renamed or deleted from right-click menus. Deleting is described for installed Packs, not single samples. | seen (searched the page for "delete") | Destructive file actions in sample browsers are rare and usually in a context menu. Sift's context menu is the right home. |

## Visual references

| Source | What it shows | What we take | What it cannot tell us |
| --- | --- | --- | --- |
| [Dribbble collection: Desktop Applications, Music Player](https://dribbble.com/lokeshdevraj/collections/818686-Desktop-Applications-Music-Player) | Dark desktop music apps with a track table and side navigation. | Dense table rows with a single accent color. Secondary columns in a muted tone. | No selection, hidden or destructive states. |
| [Mobbin, web music UI](https://mobbin.com/explore/web/app-categories/music-audio) | A dark desktop music app with a full-width track table, small row icons and a bottom player. | Row icons are small and sit at the row ends. The table stays calm because status icons are small and muted. | Screens only. No behavior. The page needs an account for more. |
| [Appshot Gallery](https://www.appshot.gallery/) | App Store marketing screenshots. | Nothing usable. The page showed placeholders only and the content is marketing imagery, not tool UI. | Everything about dense desktop tools. |

A Dribbble search for "audio sample browser" returned a blank page without scripts. Galleries hold very little for destructive dialogs, hidden states or counters, so the real products and the guidelines carried this design.

## Guidelines checked

- [Apple HIG, Alerts](https://developer.apple.com/design/human-interface-guidelines/alerts) (seen). Avoid alerts for common, undoable actions. Show an alert for uncommon destructive actions that cannot be undone. Use a specific verb on the button, never "OK". Always include Cancel. Trailing side holds the default button. This is why hiding gets a toast with Undo and no dialog, while deleting files and resetting all counts get a dialog.
- [WCAG 2.2, Use of Color](https://www.w3.org/WAI/WCAG22/Understanding/use-of-color.html) (seen). Do not rely on color alone. A hidden row is dimmed and also carries an eye-with-line icon, so the state is not only a brightness difference.
- [NN/G usability heuristics](https://www.nngroup.com/articles/ten-usability-heuristics/) (opened the page and confirmed the Error Prevention heading, did not read the section text). The countdown on the delete button is an error-prevention step, which fits a batch delete.

## AI-tell exposure

| Tell | Risk here | Response |
| --- | --- | --- |
| Everything visible at all times | Four features could mean four new toolbar controls and a usage column. | One new toolbar control (dice). Hidden is a chip that only exists when used. The Uses column is off by default. |
| Same fact twice | Shuffle state shown on the dice and again in a status chip. | The dice shows the state by itself. No second indicator. |
| Controls far from their object | A "Reset counts" button in the toolbar. | Reset sits in the row menu, where the sample is, and one global reset sits in Settings. |
| Layout jumps | A stop button that appears next to the dice would push the star button. A toast that appears could push rows. | The stop button overlays the corner of the dice. The toast floats above the list. |
| Missing states | Empty "only hidden", delete with one item, delete while the timer runs. | All three are drawn. |
| Confirmation for everything | A dialog for every hide would be noise. | Hide is instant with Undo. |

## Layout options

| Option | Strengths | Tradeoff |
| --- | --- | --- |
| Hidden as a segmented row (Hide, Show, Only) with a chip | One click, state visible in the menu and as a chip in the search field. Gives the review-then-delete path. | Breaks the chevron-per-row pattern of the Filters menu. |
| Hidden as a submenu like Type was | Same shape as the existing rows. | Two clicks and the current choice is hidden until opened. |
| A permanent "Show hidden" checkbox in the toolbar | Matches the first idea literally. | Permanent chrome for a rare action. A checked box is easy to forget, then counts look wrong. |
| Dice stop button beside the dice on hover | Easy to see. | Pushes the star button when it appears. |
| Dice stop button as a corner badge on hover and focus | Nothing moves. Works from the keyboard. | A small target. |
| Shuffle state in the count row as a "Shuffled" chip | Always visible, large target. | Repeats what the dice already shows. Extra element. |

Recommendation: hidden as a chip, and the dice with the corner badge. The decisions and reasons are in [design.md](design.md).

## Gaps in this research

- No account on Mobbin, no access to behind-login galleries.
- No hands-on test of Splice, Sononym or Spotify. Everything about them comes from their own docs and support pages.
- The Plays column in Apple Music comes from community answers, not an Apple page.
- No users tested the prototype. The countdown length (3 seconds) and the dice interaction are judgment calls.
- No check of how Windows labels the Recycle Bin action in a Sift build.
