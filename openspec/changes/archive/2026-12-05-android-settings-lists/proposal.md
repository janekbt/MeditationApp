# android-settings-lists

## Why
Part 2a of P13 (Android Rust and Kotlin structure): the phone's `ui.rs` still reads and writes settings by hand next to core's readers, scans the whole label list for one id, builds the preset rows three times, carries about 50 dead lines and stale docs, and guards every settings writer against the Material Switch reporting the app's own changes (#399, #401, #405, #421, #468). Five silent failures sit in the same code: a failed read when a Local Folder file is tapped says "Save failed" and marks a running refresh failed (#411), a failed "Keep both" on a label conflict brings the same dialog straight back (#426), a failed daily goal write says nothing (#427), a damaged database writes the same log line for every bell row (#547), and the name dialog's import drops the picked file without a word when the app's folder is missing (found in one-name-dialog's review). #425 is already covered by the database failure page and only leaves the list.

## What Changes
- Settings (#399): the per-mode readers use core's (`signal_mode_override_from_db`, `display_mode_from_db`, `read_bool`, `read_str`); the Box Breath cue flag through `read_bool`; the writers keep one shape over `setting_saved`.
- Switch echo (#421, #468): the app's `SwitchRow` reports `toggled` only for the user's tap, never for a value the app sets. The `RELOADING` guard in the ten writers, the end bell's guard against its own echo and the next-turn reset go. The Interval Bells list is filled in place (`put_rows`) like the other lists, so a tapped switch stays and keeps its animation.
- Labels and presets (#401): core gets `find_label_by_id_from_db` (one row by local id), used by the phone's three single-label lookups; the label chooser, Log names and filter keep their list read. Setup's, the chooser's and the widget's preset rows come from one function.
- Smaller ones (#405, #421): the dead `let _` lines and the `weak` captures kept only for them, empty scope blocks, stale and misplaced comments; the copied session length, label name, `hm` and interval-editor fills go through their one helper (`show_interval_editor`); `Slot<T>` and `LogRows` used where spelled out; the pass-throughs `now_since_epoch` and `presets_supported` go; three `if v {"true"} else {"false"}` become `format_bool`; the accent ring at startup uses `theme::accent_ring`; the keychain read and its error text once; Preferences filled by one `load_prefs` (on open and after a failed save); the Log's handlers read the Log's thread-locals instead of carrying clones; one `open_edit_session`; the edit save logs through `session_save_failure_log_message`.
- #411: tapping a Local Folder file reads it on a read path: a failed read says "Database unavailable" and leaves a running refresh alone.
- #426 (both apps; found on Linux in review): a "Keep both" that can't be saved says "Save failed" and closes the dialog; the duplicate is asked about again at the next check (next start or sync), not at once.
- #427: a daily goal that can't be saved says "Save failed" and the shown goal springs back to the stored one.
- #547: a failed sound or pattern name read is logged once per notice, when it starts, not once per row.
- Reads that failed in silence on the phone (found in review): a tapped label, Local Folder file, interval bell or pattern, and the interval bell list, say "Database unavailable" and change nothing; a Local Folder row gone since the list was drawn says "File not found in the local folder".
- Name dialog import: a missing source, app handle or app folder says "Import failed, see Diagnostics" and keeps the picked file for another try, as the conversion failure does.
- Left out: a core constant for `preparation_time_*` and `android_accent` (the keys are read in core already; adding constants is P15's #299 territory and changes GTK); #416 and #420 (part 2b); a core `find_interval_bell` (opening the editor reads the few bells once per tap; a new query would add more code than it saves).

## Decisions
- Part 2 in two changes: 2a this, 2b previews and the vibration editor (Janek, 2026-12-05); scope said back, "go".
- #411 message: the existing "Database unavailable" (Janek, 2026-12-05).
- #426: close the dialog with "Save failed"; no retry in the same session (my call: the same failure would repeat at once).
- #427: through `setting_saved`, which reloads the shown value (my call: the same way every other setting fails).
- Switch echo: fixed in the app's own `SwitchRow`, not in Material (the Slint library stays untouched) (my call).
- #425: no code; the failure page has the reason, Diagnostics and Quit (my call: Preferences and About need the database).

## Capabilities
### Modified Capabilities
- `setup`: a settings switch reports only the user's taps.
- `bells`: a tapped interval bell switch stays; a failed name read is logged once.
- `labels`: a "Keep both" that fails says so, in both apps.
- `guided`: a tapped Local Folder file whose read fails says why; the name dialog's import says why it can't start.
- `stats`: the daily goal's failed save says so on the phone too.

## Impact
- Core: `db/labels.rs` (`find_label_by_id_from_db`).
- GTK: `labels.rs` (#426's Keep Both, found in review).
- Android: `src/ui.rs`, `ui/main.slint` (`SwitchRow`, the interval bell row), `src/app.rs` (source tests that pin the changed code).
- Translations: none (every message exists in nine languages).
- Data: none. Android build environment: none.
- Docs: REFACTORING.md (#399, #401, #405, #421, #468 out; P13 row keeps #396, #416, #420, #433), OPEN-ISSUES.md (#411, #425, #426, #427, #547 and the name-dialog paragraph out; FF row).
