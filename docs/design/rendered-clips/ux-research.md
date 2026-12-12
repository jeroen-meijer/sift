# Teaching clip drag and choosing a folder

Teach the gesture as soon as the producer releases their first draggable waveform selection. A short tip can point into the actual selection. Ask where clips should go on the first attempt to drag one out. Use an action card that keeps the workspace available while the producer decides.

## Current Sift

I ran a macOS Apple Silicon release build of Sift 1.2.0 with a disposable sample library. I captured the waveform before selection in [Full](screenshots/current-full-no-range.png) and [Compact](screenshots/current-compact-no-range.png) and compared both with native captures after [a Full selection](screenshots/current-full.png) and [a Compact selection](screenshots/current-compact.png). The waveform shows resize handles on its edges and a grab cursor inside when the clip is ready. Save clip… is in the [Selection menu](screenshots/current-selection-menu.png). Change folder… and Clear default cache are in the [Clip cache row in Settings → Analysis](screenshots/current-settings.png).

The renderer resolves the default through the platform app cache directory. It uses `~/Library/Caches/dev.jfk.Sift/clips` on macOS and a subdirectory of Local AppData on Windows. The source does not use either platform’s general temp directory. The selection can be rendered before the user drags it, and changing the folder in Settings invalidates the prepared drag path. Save clip… opens a separate save dialog. [Sift paths](../../../engine/src/paths.rs) · [Clip rendering and folder preference](../../../engine/src/browser.rs) · [Drag preparation](../../../app/src/main.rs)

Apple documents cache storage as reclaimable. Microsoft documents cleanup of some temporary files. Its guidance does not establish that Storage Sense targets Sift’s particular Local AppData path. The prompt says the cache can be cleared, which includes Sift’s own Clear default cache action. [Apple file-system guide](https://developer.apple.com/library/archive/documentation/FileManagement/Conceptual/FileSystemProgrammingGuide/FileSystemOverview/FileSystemOverview.html) · [Microsoft Storage Sense](https://support.microsoft.com/en-gb/windows/experience/storage-filemanagement/manage-drive-space-with-storage-sense)

## Comparable products

| Product | What ships | Implication |
| --- | --- | --- |
| Ableton Live | Save can leave external media referenced by path. Collect All and Save copies audio into the project. [Ableton help](https://help.ableton.com/hc/en-us/articles/209775645-Collect-All-and-Save) | Explain what can happen to projects that link to cached clips. A Sift folder choice and a DAW project copy solve different parts of the problem. |
| Bitwig Studio | The Files tab distinguishes external, project-local, and missing audio. Collect and Save can collect external material into the project folder. [Bitwig user guide](https://www.bitwig.com/userguide/latest/the_project_panel/) | The distinction that matters is whether the project still relies on an external path. Sift can explain that dependency without guessing what the DAW did with a drop. |
| Audacity | Cloud-enabled builds can ask about destination at first save or export. Preferences let users skip the prompt. [Audacity manual](https://www.audacityteam.org/manual/preferences/export/) | A destination question makes sense when the user asks for an output. A remembered answer keeps repeated exports quick. |

## Drag discoverability

| Product | What ships | Implication |
| --- | --- | --- |
| Ableton Live | Info View explains the UI element under the pointer. [Live manual](https://www.ableton.com/en/manual/first-steps/#the-info-view) | Put the instruction in the context of a real action. Sift can explain a completed waveform range in one line. |
| Audacity | Dragging across a waveform selects time. Clip handles and trim edges have their own drag behavior. [Audacity editing manual](https://www.audacityteam.org/manual/getting-started/basic-audio-editing/) | Tell producers where to start the second drag. The pointer should target the inside of the selection and leave the resize edges easy to find. |
| Final Cut Pro | A browser range has a distinct border and draggable ends. A selected browser range can be edited into the timeline. [Final Cut Pro user guide, pages 130 to 132 and 153](https://help.apple.com/pdf/final-cut-pro/en_US/final-cut-pro-user-guide.pdf#page=132) | Teach the export gesture when the selection already has a visible shape. The existing waveform should carry that context. |

## Visual references

| Reference | What carries over |
| --- | --- |
| [Plain reporting tooltip, Mobbin](https://mobbin.com/explore/screens/45cce71c-0e09-479d-89a9-498ed2d77be7) | Let a compact card sit next to a precise visual target while the rest of the surface stays visible. |
| [Polco onboarding exploration, Dribbble](https://dribbble.com/shots/5902795-Onboarding-Exploration-With-Tooltip) | A short tail makes the target clear even when the body sits to one side. This informed clamping the body at the window edge while leaving the arrow aligned to the selection. |
| [Discord tutorial tooltip, Dribbble](https://dribbble.com/shots/7614641-Tutorial-Tooltip-Onboarding) | The illustration and buttons make sense for a multi-step introduction. Sift’s one gesture needs a line of type and the waveform itself. |
| [Midday file error, Mobbin](https://mobbin.com/explore/screens/e1f15a76-6853-4196-bb4e-a3dfc4fafeef) | Show a folder write error where the producer can choose another folder. |

## Guidelines

- Apple recommends brief tips near the relevant control and a tutorial that helps the user get on with the task. [Apple HIG, Offering help](https://developer.apple.com/design/human-interface-guidelines/offering-help.md)
- Microsoft’s targeted teaching tips align the tail to the target, even when the body shifts to fit. [Windows teaching tips](https://learn.microsoft.com/en-us/windows/apps/develop/ui/controls/dialogs-and-flyouts/teaching-tip)
- The native picker is the modal step. Restore focus to Choose folder… when it closes without a choice. The teaching tip itself has no focusable control. [WAI dialog pattern](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/)

## Layout options

| When | What the producer gets | Tradeoff |
| --- | --- | --- |
| Tip over the waveform’s ruler | The tail sits close to the range and points at its center. | May cover a few ruler marks while visible. Both channels and the range handles stay visible. |
| Tip above the preview divider | The preview header and ruler stay clear. | The tail can look like it points to the divider’s resize handle in Compact. |
| Folder card on first completed selection | The choice is available before the first drag attempt. | The storage warning competes with the teaching tip and also appears when the producer only wants to audition a range. |
| Folder card on first clip drag | The storage decision appears when it matters. The waveform stays usable. | The producer repeats the first clip drag after making the choice. This was the selected design. |

## Gaps

The comparable behaviors come from published manuals and screenshots. I did not run those applications live or reproduce an OS cleanup. Native drag timing, screen-reader announcements and the extra gesture in a DAW session still need desktop testing.

The main visual risks are a tip that looks like a button, an arrow aimed at the divider, and two overlays competing in Compact. Use one line of type, keep the tail on the waveform range, and show the folder card only when the producer starts the clip drag.
