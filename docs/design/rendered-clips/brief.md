# Rendered clips

Sift is a macOS and Windows sample browser for producers who audition audio and drag it into a DAW. Dragging a range out of the preview waveform gives the DAW a new WAV. Some DAW projects link to that WAV on disk.

Teach the drag gesture with a small pointer card after the producer finishes their first draggable selection. The pointer should identify the inside of the range, where the drag begins.

Sift puts these clips in its default cache unless the user chooses a folder. A producer reported reopening a project with missing audio after cache cleanup. Ask for the folder decision in a separate non-modal card when someone first tries to drag a clip out. The producer explicitly chooses a folder or keeps the cache. The rest of the app stays available while they decide. [GitHub issue #13](https://github.com/jeroen-meijer/sift/issues/13)

## What stays available

- Drag one or more full samples from the list. Drag a clip from inside the selected waveform range.
- Audition and edit the range with the existing mouse, keyboard, and snap behavior. The Selection menu still has Save clip… for saving a single WAV to a path of your choice.
- Change the folder later in Settings → Analysis → Clip cache. Existing clip paths and DAW references stay where they are.

## Constraints

- The first launch is for opening a sample folder. A producer might never drag a waveform selection.
- Full and Compact views need room for the visible waveform and its selection. Compact can be as small as 440 × 420 points.
- Use Sift’s dialog, button and focus styles. Leave room for longer translations and use the platform folder picker.
- A folder change applies app-wide to future dragged clips. Project backups, moving old clips and recovering missing files are outside this review.
