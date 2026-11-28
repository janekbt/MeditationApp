# Local Folder run

## Why
The Local Folder job (core `local_folder.rs`) keeps its state in loose flags (`retry`, `rewalk`, `unreadable`) next to a separate `RefreshProgress` with its own `tapped`, `failed`, `queued` and `done`. Nine review rounds of change local-folder-job patched how they line up. Both apps repeat the same four steps at a walk's end. Android resolves every file Folder by Folder for each length read and each play (network calls on a cloud provider). REFACTORING #535 and #537. One thing the user sees changes: a Local Folder file gone since the scan says so at the start, with a Refresh button (Janek, 2026-11-28).

## What Changes
- The walk carries its own request: `walk: Option<Walk { root, tapped }>`, and a tap during it is one `next_tapped` flag, merged into the next walk.
- One `run: Run { tapped, save_failed, done, unreadable }` replaces `RefreshProgress`, `retry`'s report half and the `unreadable` field; `settle` takes it. Percent = done / (done + wanted).
- `failed` keeps the version it failed at (`HashMap<i64, Unread>`); versions are compared by size and date (`same_version`, kept: a document id may change between walks without the file changing).
- `busy()` = walking or anything wanted (#537: no walk over the reads).
- `next_read` takes the first queued file not being read; `take_all` is one pass (#537: no rescans from the front).
- `walk_finished(db, &FolderScan) -> Result<bool>` in core: applies the scan to the walked root, reads the chosen folder, ends the walk. Both apps call only it; `scan_done` becomes private, so its `Result<Option<Vec<Unread>>, ()>` parameter leaves the API.
- `apply_local_scan` selects with `COLUMNS`/`from_row` and maps to `Unread` (#537).
- Android: the walk sends each file's document id, and the scan stores it in a new device-local column `local_guided_files.doc_id` (#537). A length read and a play open that document directly; `MeditateLocalFolder.resolve` and its Folder-by-Folder lookup go. No name check and no second lookup: a document that can't be opened, or a row without an id, is a missing file. Linux stores no id (NULL): a path is its file's place there. See design.md.
- A Local Folder file that can't be found at a session start says "File not found in the local folder" with a Refresh button that refreshes the folder as the page's refresh button does, in both apps. Today Android says "Playback failed" and Linux "Couldn't start playback: ...". Android: a missing document is its own kind of failed open (`open_failed` with a reason instead of the slow flag). Linux: a local pick whose file isn't there before playbin starts.
- Left out (Janek, 2026-11-28, "Streichen"): one transaction per tick for lengths (WAL with `synchronous=NORMAL` makes a single save cheap; a shared transaction would add "all lengths of a tick lost"), caching the Kotlin class as a `GlobalRef` (5 lookups a second), reading the GTK page's rows once in `notify` (one page, at most once a second). Also #536 (Janek: failure messages do not belong in the database). All four leave REFACTORING.md.

## Decisions
- Only #535 and #537; #536 dropped (Janek: "Fehlermeldungen gehoeren nicht in die Datenbank").
- The three small #537 parts above are struck (Janek: "Streichen").
- (my call, said back, Janek: "passt") A tap during a walk whose scan then fails to save no longer walks again at once; "Save failed" shows, and the tap carries to the next walk. This makes the walk's end one call.
- (my call) The database never closes while the app runs, so a walk always ends through `walk_finished`; the apps keep no fallback for a missing database.
- (Janek) A file not where the scan saw it is not searched for: "Wenn die Datei nicht mehr da ist, wo sie sein soll, dann sollte nichts gesucht werden." The message gets a Refresh button ("Melden in einem toast snackbar mit einem Sync knopf, falls der user das machen moechte"). Its label is the existing "Refresh" (the page's refresh button), so no new strings.
- (Janek) What a scan found stays found across a restart: "Entweder es wurde mal alles eingescannt und ist verfuegbar, oder eben nichts. Da sollte ein Neustart nichts dran aendern". So the document id is stored, not kept in memory.
- (Janek, "Option 1") The folder is walked only on request: when a folder is chosen and on a tapped Refresh. Entering the Guided mode and opening the Local Folder page walk nothing any more, in both apps (today both walk quietly, a leftover from GitHub #4 that no spec asked for).
- (Janek, 2026-11-28, "Still weiterlesen", after review round 1; superseded in round 3, see below) A refresh the app was closed in goes on at the next start: the lengths still missing are read without a walk, in both apps; only files that can't be read are reported. Then (Janek, "Nur wenn abgebrochen", round 2): only a refresh the app was closed in goes on, so a broken file speaks up only on a refresh.
- (Janek, "Ja, still neu durchsuchen", round 3) This became one rule in both apps: the refresh is marked open (`local_guided_refresh_open`) when it begins and cleared when it really ended; at start a refresh that didn't end, or a database the last release left without the mark, is walked once quietly. It replaces the read-on path and the phone's id check.
- (Janek, "Einmal still durchsuchen"; since round 3 covered by the mark rule above, in both apps) Rows the last release scanned have no document id: when the phone app starts and the chosen folder has present rows without one, it walks the folder once, quietly. Linux never needs it (no ids).
- (my call) A length read whose remembered document is gone counts as unreadable, as a failed read does today; a tapped refresh walks again and marks it missing.
- (my call) Only the session start gets the button; a starred row already marked not found keeps its plain message (the scan has already said it is gone).

## Capabilities
### Modified Capabilities
- `guided`: a Local Folder file gone at a session start says so, with Refresh; the folder is walked only on request, plus once quietly at start when a refresh didn't end or the last release scanned it; a tapped refresh that can't reach the folder says so; two refresh requirements reworded for that. The tests named in the living guided spec keep their names.

## Impact
- Core: `local_folder.rs` (job, tests), `db/local_guided_files.rs` (`Unread` derive and mapping, `doc_id` stored by the scan), `db/schema.rs` (the column)
- GTK: `src/local_folder.rs` (`walk_finished`), `src/guided.rs` (missing check), `src/timer/imp.rs` (the start's message with Refresh, no walk on entering Guided), `src/local_folder.rs` (no walk on opening the page)
- Android: `src/app.rs` (the open failure's reason), `src/ui.rs` (`walk_finished`, the snackbar's Refresh action, no walk on entering Guided or opening the page, the one walk after the update), `ui/main.slint` (the snackbar button's text), `src/guided.rs` (ids to Kotlin), `kotlin/MeditateLocalFolder.kt` (the id in the walk, `resolve` gone), `kotlin/MeditateGuided.kt` (opens by id, missing as its own failure)
- Translations: none new ("File not found in the local folder" and "Refresh" exist in all nine languages of both apps; the German "Aktualisieren" button checked at 360 px)
- Data: one additive nullable column on the device-local `local_guided_files` (ADDED_COLUMNS, no `SCHEMA_VERSION` bump, the last release can still open the database); no sync event. design.md.
- Android build environment: untouched
- Docs: REFACTORING.md (#535 and #537 out, #536 out with Janek's reason), ARCHITECTURE.md only if it names the job's fields
