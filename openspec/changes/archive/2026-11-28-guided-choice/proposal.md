# Guided choice and Linux audio

## Why
The Guided file shown on Setup is kept twice: GTK `GuidedFilePick` and Android `GuidedSel` hold the same fields and the same "length still being read" rule, and following a rename or delete, remembering the file for the next start, restoring it and picking from the Local Folder are each written in both apps. The guided delete with Undo is written twice too. On Linux, GStreamer work blocks the window (picking a sound or a guided file), a slow file is called "no audio track", guided audio that fails mid-session plays nothing and says nothing, and three previews outlive their page or their notice. REFACTORING P7 part 3: #480, the rest of #372; OPEN-ISSUES batch II: #367, #383, #384, #385, #386, #364, #388, #389, #493.

## What Changes
- Core `GuidedPick` (built from a library row, a Local Folder file with the found rule, or an Open File pick; `reading_length`, `key`) and the selection steps (`select`, `open_file` and its result, `follow`, `restore`, `remember`, which each app calls when it shows the choice); `Follow::Refresh` and `Reselect` merge. Both apps keep only their rows. No visible change.
- Core guided delete for Undo: delete the row and hand back the row to restore; restore it, or drop the kept audio when the offer ends or a name clash stops the restore (any other failure offers Undo again and keeps the audio, as today). Both apps call it; each shows the failure text it shows today.
- Linux, Open File: the picked file shows on Setup at once with its length being read (Start and Import File wait, as for a Local Folder file); the probe runs off the main thread; a probe that fails clears that pick and shows today's error text.
- Linux, bell import: no probe before the name dialog (the conversion reports "This file has no audio track" itself); a file whose size can't be read is refused with "Import failed" instead of counting as 0 bytes.
- Linux: a file that takes more than 5 s to open says "This file took too long to open" (new text, nine languages); the probe's pipeline is shut on every exit.
- Linux: guided audio that fails mid-session pauses the session and says "Guided audio stopped playing" (new text, nine languages); the broken player is dropped, so Resume goes on without sound, or End saves as usual.
- Linux: leaving the pattern chooser or the vibration editor stops its preview; closing Preferences stops the Bluetooth test sound; the "Couldn't play bell sound" notice counts as used only once it was posted.
- Linux, lead-in on: the "is the output Bluetooth" answer is kept and refreshed off the main thread at start and after each bell; a bell uses the last answer.
- #493 closes: neither app normalises imported bells, by decision.

## Decisions
- #385: pause the session and say so (Janek, 2026-11-28).
- #389: keep the last answer, refresh in the background; one bell right after switching to headphones may miss its lead-in (Janek, 2026-11-28).
- #493: leave imports as they are, close the entry (Janek, 2026-11-28).
- #372's name clash on Undo: no new texts; one person uses the app, a clash during the Undo offer doesn't happen in practice, so each app keeps its current message (Janek, 2026-11-28).
- Two parts: this is P7 part 3; #371, #481, #439 and batch JJ are part 4 (Janek, 2026-11-28).
- #386 is Linux only: on the phone every way out of the pattern chooser and the editor already stops the preview (checked 2026-11-28).
- #388: the reported scenario can't happen (while bells ring a main window exists, focus doesn't matter); only the latch is moved (my call).
- #367: the bell pre-check goes rather than moving off-thread; the conversion already refuses a file without audio (my call).
- #383: an Open File pick shows at once with "reading length", reusing the Local Folder state, rather than a spinner (my call).
- #389: with no answer yet (the very first bell or preview), it is asked once on the spot, as today (my call).
- #384's text and #385's text are my wording (my call).
- `GuidedPick` holds its length as `Option<u32>` (`None`: being read), so a file under a second is never mistaken for one being read, and the folder root, so Android keeps its guard against a folder change (my call).
- A tap on a Local Folder file whose length isn't read yet picks it and reads it, as today; only missing or other-folder files are refused. The read-length condition stays on restore only (my call).
- GTK's restore already checks a remembered local file through core (`remembered_guided_from_db`); the REFACTORING note was out of date, so nothing changes there (checked 2026-11-28).

## Capabilities
### Modified Capabilities
- `guided`: Open File reads its length off the main thread; a slow file says so; a failing guided track pauses the session; the choice and the delete with Undo through core.
- `bells`: no freeze on picking a sound; an unreadable size is refused; the bell error notice; the lead-in check; the Preferences test sound stops.
- `vibration`: previews stop when their page goes.

## Impact
- Core: new `guided.rs` items (`GuidedPick`, selection steps, delete and restore for Undo); `Follow` loses a variant.
- GTK: `guided.rs` (pick, probe, playback error), `timer/imp.rs` (selection, pause on error), `local_folder.rs` (pick), `sounds.rs` (import check), `sound.rs` (latch, lead-in cache), `preferences.rs`, `vibrations.rs`, `vibration_editor.rs`, `db/mod.rs` (post reports whether it posted).
- Android: `ui.rs` (`GuidedSel` goes, the selection, Local Folder pick, guided delete and Undo through core).
- Translations: GTK two new strings in nine languages through `update-translations.sh`. Android: none.
- Data: none (no schema or event change; the remembered key keeps its format).
- Android build environment: untouched.
- Docs: REFACTORING (#480 and #372 out, P7 row), OPEN-ISSUES (II out, #493 closed by decision), ARCHITECTURE if it names `Follow`.
