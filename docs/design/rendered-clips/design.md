# Dragging waveform clips from Sift

[Open the prototype](prototype/index.html) · [Research](ux-research.md) · [Brief](brief.md)

When a producer finishes their first draggable selection, show “Drag to your DAW or a folder” with an arrow aimed at the center of the range. On the first attempt to drag a clip, show the approved folder card if the producer still uses the default cache and has never chosen where to save clips. The folder card is non-modal and stays pending until the producer chooses a folder or keeps the cache.

## What to try

1. Start in **Draw your first selection** and drag across the lower waveform. Release to see the tip.
2. Drag from inside the highlighted range. The tip gives way to the folder card. Try adjusting the selection while the card is up.
3. Use **Choose folder…** to open the simulated picker, then try **Music / Sift Clips**. The selection is ready for another drag. Cancel the picker if you want to go back and choose **Keep using cache**.
4. Switch to **Compact · 440 × 420** and try **Selection near the edge** to see how the arrow stays aligned.

## Placement

| What | Where and when | Why |
| --- | --- | --- |
| Drag tip | One line and an accent-colored info icon over the waveform’s ruler after the first draggable range is released | The icon marks the card as a tip. The waveform and both handles stay visible. The ruler may briefly lose a few marks behind the tip. Putting it above the preview would point toward the resize divider in Compact. |
| Tip arrow | On the bottom edge of the tip, at the range’s horizontal midpoint | The arrow points into the grab area. If the range is near a window edge, shift the card inward and keep the arrow on its target. The card and arrow let pointer events reach the waveform. |
| Folder decision | Non-modal action card above Selection, aligned to the right of the preview on the first clip drag | The folder decision belongs with clip export. The preview and app controls can still be used. The card floats over the bottom of the results without changing the layout. |
| Title and warning | At the top of the folder card | The title scopes the choice to drag-out clips. The text explains the consequence for projects that link to a cached file. |
| Choose folder… | Primary button at the right of the footer | One click opens the native folder picker. It uses the same verb as other folder controls in Sift. |
| Keep using cache | Secondary button beside Choose folder… | Explicitly keeps the cache and ends the prompt. The text names the decision a producer makes. |
| Progress and folder error | In the warning’s space, above the actions | An error stays next to the control that can fix it. The actions keep their positions. |
| Resume message | Existing notice treatment just above the preview, after either committed choice | Tells the producer to drag the same selection again. It disappears after a short interval or on the next drag attempt. |

## Decisions

| Question | Decision | Reason |
| --- | --- | --- |
| When should Sift teach the gesture? | On release of the first range with a usable grab area between the resize handles. Remember that the tip was shown across restarts. | A click, an unfinished drag, a range narrower than the edge zones, and a loading waveform can all leave the user without a place to grab. |
| When does the tip go away? | At the start of the next waveform gesture, or when the selection is cleared, the sample changes or the export menu opens. While the user pauses, let them read the line at their own pace. | The next action should get the focus. A timer can erase the instruction before they notice it. |
| When should Sift ask about storage? | First deliberate drag from inside a waveform selection, before handing a WAV to the OS. Ask existing cache users on their next qualifying drag after the upgrade. | The first outgoing file can already become a reference in the DAW. Selection creation also serves auditioning and editing. |
| How should Sift ask? | Use the non-modal card with Choose folder… and Keep using cache. Leave out a close button and keep the choice pending across navigation and restarts. Show it again when the user has a selection in context. | Jeroen chose the card after reviewing the modal. The first clip drag waits for a decision, and the rest of Sift stays usable. |
| What counts as an answer? | A successfully saved folder or an explicit Keep using cache. Selecting a folder through Settings also resolves the choice. Store the answer independently of the teaching tip. | Canceling the picker brings back the same decision. An existing custom folder already expresses a choice and still allows the one-time teaching tip. |
| What happens after a choice? | Keep the sample, selection, and playhead. If the folder changed, prepare the selection for the new path. Require a fresh drag. | The original press belongs to a completed pointer gesture. A fresh drag gives the producer control over the destination. |
| What if a folder fails? | Keep the previous preference, report the error in the dialog and leave both actions available. Treat selecting the default cache itself as keeping the cache. | A failed attempt should leave the decision open. Dragging uses the destination the producer chose. |
| Why say “Drag to your DAW or a folder”? | Name the gesture and its two destinations. | Sift handles the WAV render. The producer only needs to know where to drag. |
| Change the default to a durable folder? | Keep the current default for issue #13. A durable default is a separate product choice. | It would prevent this cache risk without a prompt, at the cost of accumulating WAVs Sift cannot tell are safe to delete. |

Changing the folder applies to future clips. Older cache files stay at their existing paths. A DAW can copy existing external files into its project while those files still exist. The design adds neither a migration nor a recovery action. [Ableton help](https://help.ableton.com/hc/en-us/articles/209775645-Collect-All-and-Save) · [Bitwig user guide](https://www.bitwig.com/userguide/latest/the_project_panel/)

## Behavior to preserve

- Full-file drag from the sample list, including multi-selection and successful drop counts.
- Waveform audition, range editing and snapping. Preserve the edge-resize zone and Shift and Z behavior. Escape still clears the range when the picker is closed. Save clip… in the Selection menu still writes to the path chosen for that single file.
- Clip cache stays under Settings → Analysis. Change folder… uses the same preference. Clear default cache continues to target the default cache only.

For implementation, classify an inside drag before starting the OS drag and keep eligibility separate from render readiness. The current waveform uses the rendered path to decide when the grab zone is available. The first-use flow needs to recognize the intended gesture before it can hand out a path. If render begins after the folder choice, retain the range while it prepares. Wait for any pending snap adjustment before aiming the tip at the finished range. Discard stale render completions after a folder change, and write-check the chosen destination before recording success. A later write failure for a configured folder should report the failed render without falling back to the cache. [Current waveform gesture](../../../app/src/waveform.rs) · [Current clip preparation](../../../app/src/main.rs)

## States and screenshots

| Prototype scenario | Screenshot |
| --- | --- |
| Draw your first selection | [Full waveform before selection](screenshots/before-first-selection.png) |
| First selection tip | [Full](screenshots/first-selection-tip.png) · [Compact](screenshots/first-selection-tip-compact.png) · [Minimum Compact](screenshots/first-selection-tip-minimum.png) |
| Selection near the edge | [Clamped tip, arrow stays aligned](screenshots/first-selection-tip-edge.png) |
| Later selection | [Selection without the one-time tip](screenshots/later-selection.png) |
| First clip drag | [Full](screenshots/first-clip-drag.png) · [Compact](screenshots/first-clip-drag-compact.png) · [Minimum Compact](screenshots/first-clip-drag-minimum.png) |
| Choose folder | [Picker, Choose disabled](screenshots/choose-folder.png) |
| Folder unavailable | [Retry](screenshots/folder-unavailable.png) |
| Checking folder | [Pending and disabled](screenshots/checking-folder.png) |
| Folder set | [Back at the selection](screenshots/folder-set.png) |
| Cache kept | [Back at the selection](screenshots/cache-kept.png) |
| Custom folder already set | [First-selection tip still appears](screenshots/custom-folder.png) |
| First launch | [Current empty library](screenshots/current-empty.png) |
| Current settings | [Current Clip cache row](screenshots/current-settings.png) |

## Preview gaps

| Browser preview | Desktop behavior |
| --- | --- |
| The library, transport and Settings come from native captures. The waveform allows selecting, editing and starting a simulated clip drag. Enter is a shortcut for trying the browser preview. | The tip and card fit into the current waveform gestures. Library, playback, snapping, the Selection menu and Settings keep their controls and shortcuts. |
| The picker uses example folders. Studio Archive / Shared samples simulates a write failure. Choices live until the scenario resets. | The macOS or Windows folder picker supplies the real path. The app validates it on disk and persists the answer. Canceling the picker returns to the decision. |
| The next drag after a choice closes out the preview flow. | That drag supplies the native WAV payload to the DAW or file manager that accepts it. |
| Cobalt chrome is shown around the prototype. | All six themes use shared button styles. The primary-button change also appears on [Apply in the native Selection menu](screenshots/primary-buttons.png). |

## Visual audit

The tip uses the Cobalt tooltip surface, border and 13-point system type. The folder card uses Sift’s raised surface, 10-point radius and 30-point actions. The [native button comparison](screenshots/primary-buttons.png) shows Cobalt, Cobalt OLED, Nocturne, Monospace Ink, Graphite and Monospace Snow in that order.

I checked the captures in Full and both Compact sizes. The tip’s body clears the waveform and the selection controls. Its arrow stays centered on the range when the window resizes or the card has to shift at an edge. In Chrome, I also checked release timing, range edits with the card open, Tab order, picker cancellation and retry. The failure and loading states share the warning’s space so the buttons stay in place.

## What still needs a desktop check

Check the one-time announcement with VoiceOver and Narrator, and try the native drag, folder picker and retry in a DAW session on macOS and Windows. The browser preview verifies how the controls fit and how the two prompts follow each other.
