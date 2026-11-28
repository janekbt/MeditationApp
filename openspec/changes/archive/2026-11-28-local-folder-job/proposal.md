# Local Folder job

## Why
P7 part 4: REFACTORING #481, #371, #439 and #532, with batch JJ (#446, #447, #413, #443, #250) and #391 from MM, which #371's listener code holds.

Both apps keep the Local Folder job in their own code, and the copies already differ: after a failed save, Linux still reads lengths and Android doesn't. A file shows in the list before its length is read, so a pick can wait for its length, and a failed read clears the pick. That pick needs its own waiting rules in both apps (Janek: "wenn ich eine Datei auswähle, dann ist ihre Dauer schon gelesen").

Linux rebuilds the whole page for every length read.

On Android, short-lived signals go through files:
- A stale end-of-track can push a new session into Overtime.
- Old length results come back.
- Starting a file from a cloud folder freezes the app.

A track that fails mid-session rings the end bell as if it had ended.

## What Changes
- **Only read files show:** a Local Folder file shows once its length is read, everywhere: Folders and List view, the folder line, Starred Files and the widget.
  - Files appear one by one while a scan reads.
  - An unreadable file doesn't show.
  - A changed file is read again and is gone until then.
  - The pick that waits for its length goes, with "read this one first" and the "Reading length" state for local files (Open File keeps it).
- **Unreadable files are reported:** a scan whose reads failed for some files says "2 files couldn't be read" at its end, in place of "Folder refreshed".
  - A file that failed is read again only on a tapped refresh, not on the page's own scans. Opening the page doesn't say it again.
- **Core holds the job:** walking, the queue, the reads running, failed reads, an unreachable folder, and a folder chosen during the walk. `apply_local_scan` returns the files still to read. Both apps only walk and probe.
  - A save that fails during a scan reads no lengths (Linux reads them today).
- **Lengths stay with their file (#250):** a length is stored only if the file still has the size and date it was read with.
- **Linux page (#371, #391):**
  - While lengths are read, the open pages rebuild at most once a second, plus once at the end, instead of after every file. The focus and scroll repair stays.
  - Toggle and sort no longer rebuild twice.
  - The queue's duplicate check is a set.
  - A closed Local Folder page is freed.
- **Shared row texts:** core gives the row texts (folder, length, plays, counts) as typed parts and the sort order as `ListSort::ORDER`, for both apps.
- **One waiting state (#532):** only an Open File pick waits for its length, in `GuidedChoice::reading`.
  - A chosen pick always has a length (`u32`), and the six `unwrap_or(0)` go.
  - The Local Folder fields of a pick become one `local` part.
- **Android in-memory queue (#439, #413, #443):** one event queue, drained once per tick, replaces the files for these signals:
  - end of track and track error
  - focus loss
  - session notification tap
  - import progress, cancel and result
  - Local Folder scan and lengths

  Files stay for what comes from another activity or receiver: the widget launch, the pickers, export and CSV results.
- **Android playback events (#413, #447):**
  - Every playback has a number, and events of an older one are ignored.
  - Kotlin releases only the player that finished.
  - An error mid-session pauses it with "Guided audio stopped playing", as on Linux.
- **Android waiting Start (#446):** Start opens the file on a worker thread.
  - Start shows "Opening file" and the session begins when the track plays.
  - A failure says "Couldn't start playback". After 30 s it says "This file took too long to open". No session starts in either case.
  - A Manage Files preview opens the same way and keeps its message.
- **Left out:**
  - Linux waiting for its track: GStreamer opens a local path in milliseconds.
  - In-place row inserts on Linux: rows now appear rather than change, and a once-a-second rebuild bounds the cost of #371 at a fraction of the code.

## Decisions
- One part (Janek, 2026-11-28).
- #446: Start waits with "Opening file". A failure starts no session, and a timeout says so after 30 s (Janek).
- A file shows only once its length is read. An unreadable one doesn't show, and a changed one is read again (Janek: "ist eine Datei dort, dann ist auch ihre Zeit schon gelesen").
- The end-of-scan message counts the unreadable files, once per scan (Janek: "ja, passt so").
- On Linux the page rebuilds at most once a second and keeps the focus repair (Janek: "ja, passt so").
- #447: an error mid-session pauses with the Linux notice (decided in guided-choice).
- (my call) Changing the mode or the file while "Opening file" shows cancels the open: no session, no message. A preview tap cancels it too, since there is one player.
- (my call) The app going to the background while "Opening file" shows cancels the open: Android refuses a session's foreground service from the background.
- (my call) A waiting Start sets up its session when the track plays: the settings and the start time are taken then. Previews stop at the tap.
- (my call) The open's timeout is 30 s, against 5 s for a length probe: a cloud download needs longer than a header read.
- (my call) The import result moves to the queue too: it is meaningless after the process dies.
- (my call) A length that the size and date guard drops is read again, because the rescan queued the file anew. Dropping it says nothing.
- (my call) "Opening file" shows on every Start button (main screen and the start bars), and the Start handler has its own guard for the widget and media starts.

## Capabilities
### Modified Capabilities
- `guided`: only read files show, the end-of-scan count of unreadable files, the job's rules in both apps, the Linux rebuild rate and freed page, Android playback events and the waiting Start.

## Impact
- Core: `local_folder.rs` (the job, the views filtered to read files, row parts, `ListSort::ORDER`), `db/local_guided_files.rs` (`apply_local_scan` returns the unread files, a guarded `set_local_file_duration`), `guided.rs` (#532, the local waiting goes).
- GTK: `local_folder.rs`, `timer/imp.rs` (the starred local row, the local waiting goes), `window`'s Local Folder page call.
- Android: `ui.rs`, `app.rs` (event parsing, the playback state), `guided.rs`, `service.rs`, `drop_file.rs`, `widget.rs`, `ui/main.slint` (Start while opening). Kotlin: a new `MeditateEvents.kt`, plus `MeditateGuided.kt`, `MeditateLocalFolder.kt`, `MeditateGuidedImport.kt`, `MeditateSessionService.kt`, `MeditateDropFile.kt`.
- Translations:
  - GTK: "{n} file couldn't be read" / "{n} files couldn't be read" (plural) in nine languages.
  - Android: the same plural, plus "Opening file", "Guided audio stopped playing" and "This file took too long to open", in nine languages.
  - "length not read yet" stays only where Open File needs it, or goes when nothing uses it.
- Data: none. No schema or sync change; the length write only gains a WHERE guard.
- Android build environment: untouched. Gradle compiles the whole `kotlin/` folder (`kotlin.srcDirs += '../../kotlin'`).
- Docs: REFACTORING.md (the P7 row ticked; #371, #481, #439 and #532 out; the hardware list), OPEN-ISSUES.md (batch JJ ticked, #391 out of MM), and the guided spec.
