# Sift sample manager brief

Sift is a desktop sample manager for music producers and audio engineers on macOS and Windows. It brings audio from folders people already own into one searchable library. A producer can find and hear a candidate sound, compare it with others, and drag the whole file or a short excerpt into a digital audio workstation (DAW) such as Ableton Live or Bitwig Studio. Sift is the place to choose source audio. The DAW is where people arrange, process, and mix it.

## What people come to do

- **Find a known sound.** Look up a filename, a few words from it, or a favorite folder. A remembered sample should be easy to get back to even if the user has several drives or sample packs.
- **Look for a sound that fits.** Narrow down a large library by folder, tag, tempo (BPM), musical key, or loop versus one-shot. Someone looking for a single kick hit may care mostly about the sound and its shape. Someone looking for a melodic loop may need tempo and key before listening. An engineer may instead be looking for a particular take, room tone, or effect.
- **Listen and compare.** Hear candidates quickly while moving through results with the mouse or keyboard. Restart, pause, or jump to a point. Repeat loops when useful. Preview volume and output routing affect what the user hears in Sift. The exported audio keeps its original level.
- **Take the sound into a project.** Drag one or more complete files from the results into the DAW. Select a region in the focused waveform and drag that region to create a separate WAV clip. The two gestures should yield predictable audio without altering source files. Selection boundaries can follow the beat or snap to zero crossings when useful.
- **Make the library easier to use next time.** Favorite samples and folders, tag sounds, and correct estimated BPM, key, or type. Tags can have a hierarchy, such as Drums / Kick / 808. The corrections and tags belong to Sift's library. They leave the source audio files intact.

## How the library behaves

- People choose one or more folders to index. They can browse nested folders or search across libraries. Choosing a folder narrows the same results to that folder and its descendants. Removing a library removes it from Sift's index and leaves the files on disk.
- Search combines fuzzy text with structured filters. A user can discover, change, and remove filters without knowing syntax. Experienced users can type `tag:` to pick included or excluded tags and use Tab to return to search. They can type `bpm:` to enter a range or find values within ±2 BPM of a single tempo. Tempo can include half- and double-time matches. Key can include relative major and minor matches.
- Audio analysis estimates BPM, key, type, and tags in the background. It also reads technical information such as duration, channels, sample rate, and bit depth. A sample can be playable while analysis is pending. Unknown values are normal. User corrections take priority over estimates.
- Sift watches the chosen folders for changes. A previously indexed file can be missing or on a disconnected drive. Sift keeps the entry and its library metadata so a temporary disconnect does not erase the user's work. New folders or files can be indexed automatically or after approval, depending on the user's preference.
- The library supports WAV, AIFF, FLAC, MP3, AAC/M4A, Ogg Vorbis, and Opus. A library may contain a handful of files or tens of thousands of entries with long, very similar filenames and uneven metadata.

## What the experience needs to protect

- **First use reaches the first sound.** Someone with no library needs a clear way to choose a folder and understand when they can start listening.
- **Returning users can get straight to their sounds.** Browsing, listening, and dragging are the daily loop. The app should hold up when someone is searching by eye, stepping through sounds by ear, or working beside a DAW in a smaller window.
- **State is legible while the user works.** The current search scope, the focused sample, the playing sample, and the region that will become a clip can differ. The user should be able to tell which is which and what a drag will deliver.
- **File ownership and failures are predictable.** Missing files and incomplete analysis should be understandable and recoverable. Routine indexing should leave browsing and playback available.
- **Power stays available as the job changes.** Technical metadata, tag maintenance, and custom analysis matter at specific moments. Treat which information earns space on launch, during browse, during preview, or inside a secondary control as a research question.

## Scope for the redesign

Design a desktop tool for privately managed audio libraries and handoff into a DAW. Shopping, accounts, cloud locker features, full audio editing, and music production inside Sift are outside this scope. The brief intentionally leaves the landing view, information hierarchy, placements, density, and visual direction open.
