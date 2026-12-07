# core-settings-readers (P15 part 3a)

## Why
When a settings read fails (a damaged database, a disk error, no database open; WAL reads never wait for a sync's lock, so it is rare), both apps quietly use defaults: a session starts without its interval bells, the Timer page shows 10 minutes and "Save current setup" or a preset tap's Undo then stores them, and no preset shows as active (OPEN-ISSUES #308). In core every setting has two readers, one that passes the error on and one that swallows it (REFACTORING #502); a few readers bypass both (#299). The daily goal is never capped at 1440 (OPEN-ISSUES, with #299). #522 (a preset's timing read by core) closes the Timer-length half of #308 and is listed "with #502".

## What Changes
- A session whose settings can't be read doesn't start; both apps say "Settings can't be read, the session didn't start".
- A Timer page load (mode switch, after a sync, after a preset apply or Undo, the spring-back after a failed save) that can't read the settings says "Settings can't be read" and keeps every value and switch it showed; nothing it shows comes from a default.
- The preset list keeps its "active" marks when the setup can't be read, and says the same message; both failing together give one message.
- "Save current setup", a preset tap's Undo snapshot and Start read the length from the database, not the page's copy (#522).
- The daily goal is kept within 1 to 1440 minutes on write and read.
- Code only: one reader per setting in core, each returning `Result` (#502); callers that want a default say so with `.unwrap_or(..)`, keeping their behaviour today; the readers that bypassed `read_*` use them, a `prep_secs_from_db`, one per-mode key table, `set_sync_state` writes only a changed value (#299).
- Left out: a session saved while its label can't be read loses the label (OPEN-ISSUES #559, as before this change); a tap on a preset row deleted since the list was drawn does nothing in both apps (as before; the list redraws after the sync that deleted it); Android's label chooser list and its tick after a refresh still empty silently on a failed read (OPEN-ISSUES #560, as before). Also left out: the other places that turn a failed read into a default (bell playback's lead-in and alarm switch, Preferences, Local Folder view, keep-awake at start, the last mode at startup, the accent): their default stays, written out at the call site. They are not in #308's list; the apps' failure messages there are a separate decision.

## Decisions
- The rule (Janek, 2026-12-07, after four review rounds; see `lessons.md`): the database is the only truth. Start, "Save current setup", a preset's Undo snapshot, every step and edit, and the remembered mode and Guided file read what is stored themselves; a failed read writes nothing and says so. The page is display only: a failed load says "Settings can't be read", keeps what it shows, the layout still follows the mode, and it loads again at its next occasion (GTK: the next show of the page through the setup-dirty mark; Android: the next time the Timer tab shows, and every mode switch, sync, preset and spring-back). No spring-back of the mode, no per-list mode bookkeeping. A preset row of another mode left after a failed read is harmless: both apps refuse a tap on it.
- A remembered mode or Guided file that can't be read at startup: Timer with nothing chosen, said, and no remember write this run, so the stored choice stays for the next start (from review round 4).
- Start on a failed read: no start, a message (Janek).
- Page load on a failed read: a short message, the page keeps what it showed (Janek).
- Active marks on a failed read: kept, the same message, once (Janek).
- Wording: "Settings can't be read" for the page and the marks, "Settings can't be read, the session didn't start" for Start (Janek).
- Split of P15's rest: 3a this, 3b presets (#504, #498, #499), 3c the small ones (#303, #487, #289) (Janek).
- #522 joins this change (my call: REFACTORING lists it "with #502", and it closes the Timer half of #308's loaded values).
- One core `preset_config::current_setup(db, mode) -> Result<PresetConfig>` (timing from the database, stopwatch included, then `snapshot`) is what `active_presets` and both apps' snapshots use; the shells' `snapshot_current_setup`/`snapshot_setup_json` keep only their error handling (my call).
- A switch or length is written the moment it changes (a failed write springs back), so the database is the page's truth and the snapshot needs nothing from the page (my call).
- A failed read and no database (`with_db`/`lock_db` giving none) are treated the same: message, keep (my call; Android wrote `false` into the switches with no database).
- One message for both: GTK's `show_in_view` toast already replaces a shown toast of the same text; Android goes through `say_unreadable`, which says it once until a read works (my call).
- Start reads the settings before anything else: GTK before the guided playback starts; Android, where Kotlin opened the track first, stops the track on a failed read as its no-file branch does (my call).
- The streak on the Timer page is not a setting and no message: a failed read keeps the streak it shows (my call).
- Start builds its shape (length, Stopwatch, breath pattern; Guided: the file's length) from what is stored through core's `SessionShape::from_db`, never from the page, like the snapshot (#522); a stale page after a failed load can't start the wrong session (my call, from review round 3; no change while the settings read). A failed first switch stays on Timer in both apps.
- The readers the page and Start use that still swallow errors go too: `slot_bell_or_default` (callers use `slot_bell`), `interval_bells_on`, `interval_bells_count`, `RingLimits::from_db` return `Result` (my call, #502).
- `current_setup` for Guided does what `active_presets` does today (Timer timing); no app calls it for Guided, which has no presets (my call).
- The daily goal is clamped to 1..=1440 on write; a stored value of 0 or less still reads as the default 20, over 1440 as 1440 (my call).
- Key table (#299): each per-mode key function stays (no caller changes) and picks from a `[timer, guided, boxbreath]` triple through one helper; the seven distinctness tests become one over every per-mode key and the fixed keys (my call).

## Capabilities
### Modified Capabilities
- `setup`: an unreadable setup keeps the page and the active marks and says so.
- `timer`: a session with unreadable settings doesn't start.
- `stats`: the daily goal stays within a day.

## Impact
- Core: `settings_keys.rs`, `bells.rs`, `labels.rs`, `format.rs`, `goal.rs`, `guided.rs`, `local_folder.rs`, `preset_config.rs`, `session/settings.rs`, `db/sync_state.rs`, `db/labels.rs`.
- GTK: `timer/imp.rs` (`load_setup`, `on_start`, `rebuild_starred_presets_list`, `snapshot_current_setup`, the summaries), `preferences.rs`, `sound.rs`, `local_folder.rs`.
- Android: `src/ui.rs` (`load_setup_for_mode`, `refresh_bell_rows`, `refresh_boxbreath_cues`, `begin_session`, `preset_items`/`refresh_preset_list`, `snapshot_setup_json`, `reload_setup`, the call sites with defaults), `src/app.rs` tests, `ui/main.slint` (two `Tr` strings).
- Translations: two new strings, nine languages, both apps.
- Data: none (no schema, no event, no key changes).
- Android build environment: untouched.
- Docs: REFACTORING.md (#299, #502, #522 out, the P15 row), OPEN-ISSUES.md (#308 and the goal cap out), `meditate-core/README.md` if it names the readers.
