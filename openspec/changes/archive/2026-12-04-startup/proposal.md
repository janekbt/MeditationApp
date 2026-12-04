# Startup

## Why
Both apps put their start together themselves (open, check, seed, rescue a crashed session, sweep leftover files), and the copies drift: a failed seed locks Linux out of its data and goes unsaid on Android (#490). Three startup failures only reach the log: a damaged database file (#246), a failed seed, a crashed session that couldn't be saved (#351); on Android also a database that won't open at all. And the start does work it needn't: a whole-file check before the first frame (#228), a haptic probe of up to 500 ms (#336), Stats and Log reloaded on every map (#336), the whole open again on every Android screen rebuild and Setup loaded twice for a remembered mode (#419). REFACTORING P11: #228, #336, #419, #483; bugs #246, #490, #351, and #548 (added after review round 4, see below).

## What Changes
- Core opens the database for both apps in one call: open, seed everything, rescue the crashed session, sweep leftover files. It returns the database, the rescued session and what went wrong.
- A failed seed opens anyway and tells the user; it is tried again at the next start.
- A crashed session that can't be saved is kept, tried again at the next start (or when the next session starts), and the user is told.
- The file check runs on every start beside the app, not before it; damage opens a dialog that offers the backup export.
- Android shows a page like the Linux error window when the database won't open.
- Faster start: fewer setup queries (#228); Linux probes haptics beside the start, warms Stats, Log and the shortcuts window once (#336); Android opens once per process, loads Setup once and builds Log and Stats on their first visit (#419).
- Each app fixes a session's start text once, at Start, and uses it for every snapshot, Save and Discard (#548). The database then tells a kept session from the running one by that text alone; the remembered "own" start text (`own_snapshot`) goes.
- Left out: moving the leftover-file sweep after the first frame (#336, #483 "can wait"): it is one folder listing; it stays in core's open, before the first sync, where the order is already right.

## Decisions
- A failed seed: open and tell (Janek, 2026-12-04).
- The file check: every start, in the background (Janek).
- Damage: a dialog with "Export" and "Close", again at every start while the damage lasts (Janek).
- Android, database won't open: a full page like Linux, with "Quit"; no "Open Data Folder" (Janek).
- Redesign after review round 4 (Janek, 2026-12-04): rounds 2 to 4 each found an important gap in the `own_snapshot` bookkeeping, which only existed because a time zone change gave the same session a new start text. The start text is fixed at Start instead, which also fixes #548 (a session saved twice after a time zone change).
- Each seed step is tried on its own, so one failure doesn't skip the others (my call).
- A file check that can't run (file busy, gone) is logged, not shown: it says nothing about damage (my call).
- The seed and recovery failures show as a toast (Linux) and snackbar (Android) with no button, 8 s like the recovery toast (my call).
- Wording (my call): "Some defaults couldn't be created. Meditate tries again at the next start." / "The session from before the crash couldn't be saved. Meditate tries again at the next start." / dialog "Database damaged": "Meditate found damage in its database file. Export your sessions now as a backup." Android's open-failure page takes Linux's two titles; its "Other" body points at the diagnostics log in About without the arrow.

## Capabilities
### Modified Capabilities
- `messages`: the four startup messages.
- `log`: a session the crash rescue couldn't save is kept and saved later.

## Impact
- Core: new `startup.rs` (`open_for_app`, `StartupNotice`, `integrity_ok`), `db/mod.rs` (`check_integrity` goes; one pragma batch), `db/schema.rs` (columns read per table), `db/session_in_progress.rs` (a new session saves a leftover first), `db/seeds.rs`.
- GTK: `application.rs` (startup via core, haptic probe thread, notices, damage dialog), `db/mod.rs` (`open` goes), `window/imp.rs` (warm-up and help overlay once).
- Android: `ui.rs` (`open_database` via core, once per process, `DATABASE` without `Arc`/`Option`, `RECOVERED_SESSION` returned, open-failure page, damage dialog, notices, Setup loaded once), `main.slint` (the page and the dialog), `sounds.rs` (extraction only).
- Translations: four new texts in both apps (two notices, dialog title and body; "Export" and "Close" exist), Android also the open-failure page's texts; nine languages each.
- Data: none (no schema or sync change).
- Android build environment: untouched.
- Docs: ARCHITECTURE.md (startup sequence), REFACTORING.md (P11 ticked, items out), OPEN-ISSUES.md (#246, #490, #351 and the #490 question out).
