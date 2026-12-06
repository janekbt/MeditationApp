# GTK timer page (P14 part 1)

## Why
The Linux Timer page (`timer/imp.rs`, 3872 lines) has dead parts, state kept twice, seven copies of one switch handler and a Setup reload done three ways (REFACTORING #312, #315, #318, #319, #321). Decisions both apps make are written twice: what a Start fixes for the save and the crash-recovery snapshot, and what Save does. A crash-recovery snapshot that can't be written is not tried again until the next minute, the session's end is never tried again, and a failed clear brings a discarded session back: the next Start even saves it into the Log (bug #323, both apps).

## What Changes
- Core keeps what a Start fixes (start time, guided file, title, Local Folder play) and builds both the saved session and the crash-recovery snapshot from it; Linux now fixes them at Start as the phone does. Only a Guided start carries a file.
- Core says what Save does for the session's state (overtime: the planned length; ended: nothing more; otherwise stop with the time so far); both apps ask it.
- Core reads a mode's Stopwatch Mode (`stopwatch_from_db`) for both apps.
- #323, both apps: the crash backup mends itself, with no message. Core keeps a failed write (Start, heartbeat, end) and a failed clear (Discard) and tries them again every 5 s until they land; a pending clear goes first, so the next Start never saves a discarded session into the Log; a saved or discarded session's pending write is dropped. Storage that stays broken is told by Save's existing "Couldn't save session" message.
- Linux only, no visible change: one `load_setup()` for Setup reloads, mode switches and saves; dead parts of #318 go (`timer-paused`, the paused Setup UI, the one-page view stack, `countdown_inputs`, unread template children, unused parameters); `stopwatch_toggle_on`, `tick_mode` and `TimerMode` go for the switch, the session's mode and `SessionMode`; one `save_switch` for the seven copied switch handlers; the smaller ones of #321; `refresh_shown` re-reads Setup only when marked (#312 "Also").
- Left out: a core helper for "which length counts for a mode" (#312): its inputs are three GTK widget values, so a core function would be a three-arm match moved, not a decision; the GTK `setup_target_secs` stays the one place. The `*_loading` guards are not dropped (#319): without them, loading a never-saved default writes a sync event that can beat a newer value from the other device; the three become one.

## Decisions
- Split P14 into five parts; this is part 1, the Timer page (Janek, 2026-12-06).
- #323: no message for the backup; the app retries until it works (Janek, 2026-12-06, after four review rounds found timing gaps in a "said once" notice; that design is dropped).
- Discard's clear still failing when the app closes: the next launch recovers the session with its usual notice and Undo, the one rest the app can't settle alone (Janek, 2026-12-06).
- One loading guard instead of three, set by `load_setup()` (my call: the guard has a data job, see Left out).
- Only Discard clears separately; a real Save clears in its own transaction and a failure there is Save's failure (my call, from the code).
- Retry every 5 s (my call: a sync's lock waits 8 s already; 5 s keeps a lost minute rare without busy writes).
- Linux: a close while Save writes waits for it, and Discard does nothing then (Janek's go for the pre-existing Discard bug, 2026-12-06).
- Linux holds an ended session's backup with core's `hold_ended_session`, as the phone does (a 0-second end clears instead of writing 0) (my call: one shared path; nothing visible changes).
- The shell passes the start text into `Started`, made once at Start as today (my call: core tests use fixed times).

## Capabilities
### Modified Capabilities
- `timer`: a session keeps what it started with on both apps; a crash backup that fails is tried again.

## Impact
- Core: `session/` (`Started` from Android's `app.rs`, `Session::save_end`, `BackupRetry`), `settings_keys.rs` (`stopwatch_from_db`), `db/sessions.rs` (`SessionMode::guided_file` goes into `Started`).
- GTK: `timer/imp.rs`, `timer/mod.rs`, `data/ui/timer_view.blp`, `window/imp.rs` (`refresh_shown`, the `timer-paused` listener comment).
- Android: `app.rs` (`Started` and `save_end` move to core), `ui.rs` (snapshot writes and the clear go through `BackupRetry`, retried from the tick).
- Translations: none (the two strings of the dropped notice go again; GTK loses the dead "Paused").
- Data: none (the snapshot row and its writes are unchanged).
- Android build environment: untouched.
- Docs: `openspec/specs/timer/spec.md` (deltas), REFACTORING.md (P14 row, #312, #315, #318, #319, #321 out), OPEN-ISSUES.md (#323 out), ARCHITECTURE.md if it names `TimerMode` or the snapshot writers.
