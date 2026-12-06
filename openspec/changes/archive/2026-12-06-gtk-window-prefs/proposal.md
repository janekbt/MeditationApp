# GTK window, Preferences and sync status (P14 part 4)

## Why
The Linux window, Stats and Preferences find the app, the window and the accent colour a dozen ways, build the note editor twice and redraw what didn't change (REFACTORING #337, #338, #359, #333). Bugs that hang on this code: a paused Box Breath redraws at full frame rate (#348), "Meditation Complete" is never withdrawn (#492), two `#[allow(deprecated)]` (#350), and holding + on a number in Preferences or on the bell page writes one synced event per step, up to about 490 per hold (#363). CSV export, import and Delete All freeze the window while they run (#359).

## What Changes
- #363, Linux: Daily goal, the lead-in Length and the bell page's Time, Jitter and Step rows save once the value rests (400 ms, as the volume slider), and at once when the page closes with a value still waiting. One synced event per hold instead of one per step.
- #359, Linux: CSV export, CSV import (all three kinds) and Delete All read their file and do their database work off the main thread; meanwhile the window keeps drawing but takes no clicks, and won't close while the database is written; the toasts are as today.
- #348, Linux: a paused Box Breath stops its frame tick and starts it again on Resume.
- #492, Linux: "Meditation Complete" is withdrawn when the window becomes active again (every Start needs it), as on the phone.
- #350: the stale `#[allow(deprecated)]` in `application.rs` goes; the shortcuts window's stays until Debian has libadwaita 1.8 (#350 stays open with that note).
- #333, no visible change: the sync status keeps its 2 s poll but touches its widgets only when what it would show changed (state and title).
- #337, #338, #359 no visible change: one `MeditateApplication::of(widget)` for the app (Log, Stats, Timer, window), one `accent_rgb()`, the window looked up once in `build_card`, one note editor builder; the running page's stack prune by a mark set where the pages are built; Box Breath computes each frame once and sets its labels only when they change, one pattern cell, one stopwatch target; the bell ring's 250 ms timer stops while unmapped; Stats without `cells_built`, `remove_all()`, the heatmap's classes set once per cell; the Stats icon only in `window.blp`, no `switcher_bar`, one toast path, the inner `ObjectSubclassIsExt` imports at the top, one `Display::default()`; pass-throughs to core called directly; docs on the right items; Preferences: one `SyncSettingsError` toast mapping, the keychain read without the MSRV match, a core writer for the lead-in (both apps), one CSV filter, `wire_data_actions` without its seven parameters, stale tombstones gone; import and Delete All refresh once.
- Left out: "Sync Now through one core `retry_now()`" (#338): both apps already call core's `sync_now`; starting the sync and showing the error are each app's own, so a core wrapper removes nothing. It leaves the list as done.
- Left out: #333's event-driven refresh. The status also changes from Preferences (account, password), Sync Now and the clock ("synced 5 min ago"), so hooks at the sync worker alone would leave it stale; the poll stays, one cheap read, and the new-day check stays on it.

## Decisions
- #350: leave the shortcuts window until Debian ships libadwaita 1.8; only the stale allow goes (Janek, 2026-12-06).
- #363: all Linux number rows that write while held: Preferences and the bell page (Janek, 2026-12-06).
- Settle delay 400 ms, the volume slider's (my call).
- #492: withdraw when the window becomes active and at the next Start, as Android does on resume and at Start (my call: mirror the phone).
- While a file is read or the database written, the whole window is insensitive and refuses to close while it writes (Janek, 2026-12-06, after three review rounds found the app racing the job when only the buttons or Preferences were locked; a sixth round approved after round 5).
- #333: poll kept, widgets only on change (my call, see Left out).

## Capabilities
### Modified Capabilities
- `preferences`: number rows save once they rest (Linux).
- `bells`: the bell page's time rows save once they rest (Linux).
- `box-breath`: a paused session draws nothing (Linux).
- `timer`: "Meditation Complete" is withdrawn (Linux).
- `backup-import`: export, import and Delete All keep the window drawing (Linux).

## Impact
- Core: `settings_keys.rs` (`write_bluetooth_wake_lead_in`, `write_bluetooth_wake_lead_in_secs`).
- GTK: `application.rs`, `window/imp.rs`, `window/mod.rs`, `data/ui/window.blp`, `log/imp.rs`, `log/mod.rs`, `stats/imp.rs`, `timer/imp.rs`, `timer/mod.rs`, `preferences.rs`, `bells.rs`, `vibration_editor.rs` (accent), `data_io.rs` if the CSV calls move.
- Android: `ui.rs` (lead-in writes through core).
- Translations: none.
- Data: none (same keys; fewer events).
- Android build environment: untouched.
- Docs: REFACTORING.md (#337, #338, #359, #333 out, P14 row), OPEN-ISSUES.md (#348, #492, #363 out; #350 note), the living specs (deltas).
