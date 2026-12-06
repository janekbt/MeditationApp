# GTK keychain, diagnostics log and the small ones (P14 part 5)

## Why
The last package of P14. The Linux app talks to the keyring in three copied blocks, opens a new keyring connection on every sync, and waits for the keyring on the main thread when Sync settings are saved or tested, so an unlock prompt freezes the window (#376). One damaged line in the diagnostics log stops its trimming for good or drops the newest lines (#307, #302). A bell file without an extension is stored as WAV on Linux, whatever it holds (#529). The rest is cleanup with no visible change (#379, #393, and #382, which is already fixed).

## What Changes
- Saving or testing Sync settings no longer blocks the main thread while the keyring answers: they are data jobs like export and import (the window drawn but taking no clicks; a Save refuses to close).
- A kept keyring connection a restarted daemon dropped is tried once more on a fresh one, never after a dismissed prompt.
- The Troubleshooting log shows in both apps when a line in it is damaged (it showed empty).
- The diagnostics log keeps its last 2000 lines at start even when a line in it is not valid text.
- A bell file without an extension is converted to OGG on Linux, as on the phone.
- No visible change: one keyring path (`with_backend`) with the store-only fallback; the opened keyring is kept for the next call and dropped after any error; `delete_password` (no caller) goes; `PKGDATADIR` goes everywhere; one `data_dir()`; one `run_recovery`; the small merges in `mpris.rs`, `i18n.rs` tests, `main.rs`, `guided.rs`, `vibrations.rs`; the shortcuts window reads its accelerators from the actions; a failed Local Folder save is logged too; each log line is one write.
- Left out: #387 (the fallback itself; DD is paused), #350 (waits for libadwaita 1.8), #380 (the test slice, not part of P14).

## Decisions
- Janek, 2026-12-06: the keyring cache must never keep the password or write anything new to disk. Only the opened keyring handle is kept (the D-Bus connection, or the loaded file keyring as each call loads it today); every read still asks the keyring for the password. Any error drops the handle, so the next call opens a fresh one.
- Janek, 2026-12-06 (after three review rounds kept finding states of a Save waiting in the background with the UI live): Save and Test are data jobs on part 4's `while_busy`; the keyring write and the account write are one Save step off the main thread. Test's network check makes only its button insensitive. The keyring lock is held for the whole call (one connection, one copy of a file keyring): a call waits for an open unlock prompt rather than raising a second one (round 4 turned back round 3's shorter lock, which let a stale copy win; shown to Janek at hand-over).
- #382: `run_recovery` keeps the existing "Save failed" notice; the GTK half gets a test that a recovery that can't prepare starts no sync (my call; the toast needs the main window, which host tests can't reach, so the spec's MANUAL line stays).
- Shortcuts window: `action-name` instead of a second list of accelerators; Space has no action, so its row keeps its accelerator (my call).
- #529: `do_import_io` takes the destination folder, so its test writes to a temporary folder, never the user's data (my call).

## Capabilities
### Modified Capabilities
- `sync`: only saving may switch to the app's own key file; a restarted keyring is reached again; Sync settings wait as a data job; a damaged log line doesn't stop the trim or blank the log.
- `bells`: a bell file without an extension is converted on Linux too.

## Impact
- Core: `diag.rs` (trim, one write per line, lossy read), `sound.rs` (`import_passes_through`).
- GTK: `keychain.rs`, `preferences.rs`, `sync_runner.rs`, `recovery_dialog.rs`, `config.rs`, `build.rs`, `src/meson.build`, `main.rs`, `application.rs`, `sounds.rs`, `mpris.rs`, `i18n.rs` (tests), `guided.rs`, `vibrations.rs`, `local_folder.rs`, `data/ui/shortcuts.ui`.
- Android: none.
- Translations: none new or changed.
- Data: none. The keyring items, the key file and the keyring file keep their names and places.
- Android build environment: untouched. Linux build files: the `PKGDATADIR` lines in `meditate-gtk/build.rs`, `meditate-gtk/src/meson.build`, the Flatpak manifest and `build-aux/dev-xbuild.sh`.
- Docs: REFACTORING.md (#376, #379, #302 and the `PKGDATADIR` line of #61 out, P14 row done), OPEN-ISSUES.md (#307, #382, #393, #529 out, MM row).
