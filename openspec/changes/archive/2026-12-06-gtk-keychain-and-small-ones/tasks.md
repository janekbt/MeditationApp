# Tasks: gtk-keychain-and-small-ones

Base: 5d0b6afcc80fbf64cd5dca3abe7a8d8fcab93d1e; suites on it: meditate-core 1707, meditate (GTK) 240, green (2026-12-06). Android untouched (370 at the last commit).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (loaded; no Android UI touched)
- [x] 1 Understand (said back; Janek "Go" 2026-12-06 with the rule: no password kept, nothing new on disk)
- [x] 2 Propose (approved: Janek "go" 2026-12-06; pre-build agent: four questions, answered as my calls below)
- [x] 3 Build (core 1708, gtk 242; clippy GTK+core clean)
- [x] 4 Review (five rounds, a redesign after round 3 approved by Janek; round 5 minor and older only; /simplify done)
- [x] 5 Specs, docs, list (check-specs green; REFACTORING P14 done, #302 #376 #379 out, #380 keychain grep and #61 PKGDATADIR and #58 delete_password lines out, three hardware lines; OPEN-ISSUES #307 #382 #393 #529 out, MM row)
- [x] 6 Verify and hand over (core 1711, gtk 243, android 370; clippy GTK+core and the CI line clean; check-specs green; non-test code lines -34 against the base, -79 with the two lists)
- [x] 7 Ship (deltas merged, archived 2026-12-06)

## Review Focus
- The keyring cache: holds only the opened `Backend`, never a password or secret string; no new file, no new file mode; dropped after any error (a restarted keyring daemon, a locked collection) -> 1.2; reviewers check by reading.
- Two keyring calls at once (Save while a sync reads): the `Keychain` mutex is held for the whole call (one connection, one in-memory copy of a file keyring), so they take turns; no caller is on the main thread -> 1.2.
- A launch after an earlier one moved to the own key file: still reads the own key file (the master file signal) -> 1.1 test covers the read path with the file present.
- Preferences or the window closed while Save waits on the keyring: Save is a writing data job, the window takes no clicks and refuses to close until it ends -> 1.3.
- An empty or one-line log, a log of exactly 2000 lines, a last line without a newline -> 2.1.
- A bell file "bowl.WAV" (upper case) and "bowl" -> 3.1 (upper case stays WAV through core's mapping, existing test in core).
- Strings: none new or changed.

## Answered before building (my calls)
- A keyring that opens but hands back an unusable key (`WeakKey`, Phosh) still moves to the own key file on a read too, as today: that is the designed fallback (#387, paused); only a keyring that won't open at all is store-only.
- The cache is a `std::sync::Mutex<Keychain>` (the kept backend and the choice) locked outside `rt().block_on` for the whole call (every caller is on a blocking thread); no `Cargo.toml` change.
- Save keeps `app` strong: once started, the password, the account and the sync all finish even if Preferences closes meanwhile; only the toast, the button and the password row are weak.
- Save and Test run the whole `prepare_save`/`prepare_test` (with its keyring read) on `spawn_blocking`, so the form is still checked before the keyring is asked, as today.

## 1. Keychain (#376)
- [x] 1.1 One `with_backend(fallback, op)` for store and read; `open_chosen_backend` takes the data folder and the portal opener so a test can drive it; `BackendChoice` enum for the three `u8`s; `KeychainError` a one-field struct; `delete_password` (no caller) and its test go; stale docs (`with_keyring`, `bin/keychain_smoke`) fixed; the duplicate master-key test goes. Files: `meditate-gtk/src/keychain.rs`. Proof: `keychain.rs::only_a_store_may_fall_back_to_the_own_key_file` rewritten from a source grep to a behaviour test (temp folder, a portal opener that fails: a read returns Err and no master file exists; a store creates it). Expected: FAIL against a read that may fall back, then PASS.
- [x] 1.2 Keep the opened backend in a `Mutex<Keychain>` static, locked for the whole call; take it out for each call, put it back only after success; never store the password. Files: `keychain.rs`. Proof: suite green; reviewers (no host keyring to count opens on).
- [x] 1.3 Save and Test are data jobs (`while_busy`): Save's keyring and account writes are one step off the main thread (`save_sync_settings`), then the notice and the sync; Test's keyring read greys the window, its network check only the Test button. Files: `meditate-gtk/src/preferences.rs`. Proof: MANUAL (spec scenario), suite green; goes into REFACTORING "Hardware tests after the refactoring".

## 2. Diagnostics log (#302, #307)
- [x] 2.1 `trim_to_tail` reads bytes, finds the start of the last `max_lines` lines from the end, writes that slice with one `write_all`; `log` formats the line (and the suspend marker) and writes once. Files: `meditate-core/src/diag.rs`. Proof: `diag.rs::a_damaged_line_neither_stops_the_trim_nor_drops_newer_lines` (a bad byte in line 3 of 2005 lines, max 2000: the last 2000 lines remain, bytes equal). Expected: FAIL (today the trim keeps lines before the bad byte only), then PASS; existing trim tests stay green.

## 3. #529
- [x] 3.1 `do_import_io(source, dest_dir)` takes `meditate_core::sound::import_target(source)`; the caller passes `local_sounds_dir()`. Files: `meditate-gtk/src/sounds.rs`. Proof: `sounds.rs::a_bell_file_without_an_extension_is_converted` (fixture `audio_only.m4a` copied to a temp file "bowl", imported into a temp folder: a `<uuid>.ogg` with `audio/ogg`). Expected: FAIL (`.wav`), then PASS.

## 4. Smaller ones (#379, #393, #382), no visible change
- [x] 4.1 `PKGDATADIR` out of `config.rs`, `meditate-gtk/build.rs`, `meditate-gtk/src/meson.build`, `build-aux/io.github.janekbt.Meditate.json`, `build-aux/dev-xbuild.sh`. Proof: build and clippy clean, `grep -r PKGDATADIR` finds only docs.
- [x] 4.2 One `crate::data_dir()` for the five `user_data_dir().join("meditate")`. Proof: suite green.
- [x] 4.3 `recovery_dialog.rs`: one `run_recovery(app, tag, prepare, refresh)` returning whether it ran. Proof: `recovery_dialog.rs::a_recovery_that_cant_prepare_starts_no_sync` (no database and a failing prepare: false). Expected: compiles only with the new function; probe by breaking the failure arm.
- [x] 4.4 `mpris.rs`: `crate::i18n::gettext`; one helper for the five `{time}` replaces; `update` compares by the `Shown` fields rather than building each property twice. Proof: suite green (existing mpris tests).
- [x] 4.5 `i18n.rs` tests: one reader for POTFILES.in and LINGUAS; one `get(fields, key)`. Proof: `cargo test -p meditate i18n::` green.
- [x] 4.6 `main.rs::setup_gettext`: one failure branch helper. Proof: suite green.
- [x] 4.7 `shortcuts.ui`: `action-name` for Preferences, Keyboard Shortcuts, Close Window and Quit. Proof: gtk_test that the shortcuts window shows `<Control>comma` for Preferences, or suite green if the window can't be inspected (note which).
- [x] 4.8 `guided.rs`: the playbin used as the pipeline directly (no wrapping Pipeline); `insert_err` mutation and stale docs (`_watch`, the "Phase" history) re-checked and fixed. Proof: suite green (guided playback tests).
- [x] 4.9 `vibrations.rs`: `rebuilder` cloned once; the rename's second row read re-checked and dropped if still there. Proof: suite green.
- [x] 4.10 `local_folder::save` logs the error before the toast. Proof: suite green.

## Notes
- Already done before this change: `time.rs` hand-written date parser (gone), `sounds.rs:704` data dir (gone), `guided.rs` `DuplicateGuidedFile` rebuild (gone), #382's toast (both runners show "Save failed").
- Built: 1.1 behaviour existed (old source-grep test); the new test was probed by letting a read fall back (`a read fails` fired), then restored. Its last step now also round-trips a stored password through the own key file.
- Built: `Cargo.toml` says `rust-version = "1.75"`: no `LazyLock`, no async closures; the keyring call is an `Op` enum (Store, Read) instead.
- Built: 2.1 and 3.1 failed first for the right reason (2.1: the tail assert; 3.1: `.wav`/`audio/wav`).
- Built: 4.3 failed on a stub first (`no database`). 4.7: `every_shortcut_row_shows_a_bound_key` (application.rs) passed at once (the old rows had keys); probed with `app.prefs`, which fails, then restored. `setup_accels` is `pub(super)` for it.
- Built: 4.4 the double property build in `mpris::update` stays: comparing `Shown` fields would be a second mapping of which field feeds which property, next to `property()`; the double build is one small variant per second. (Skip reason, shown at hand-over.)
- Built: 4.8 `insert_err` was already gone; 4.9 the rename's second read is no longer there (the Undo toast reads the new name once).
- Built: two source-grep tests follow the new Save/Test shape: `application.rs::test_toast_and_wording_are_translated`, `sync_runner.rs::save_and_test_check_the_password_and_https_alike`.

## Review round 1 (reviewer + /code-review)
Fixed:
- CRITICAL (reviewer): Save's failure notice was lost when Preferences closed meanwhile; it now goes to the window (`show_in_view`) when the dialog is gone.
- (code-review) A kept keyring connection a restarted daemon dropped failed the next sync or Save: a kept handle whose call fails with a broken D-Bus connection (`ZBus`, `Deleted`) is opened once more, fresh; a dismissed prompt is not (no second prompt). Proof: `keychain.rs::only_a_broken_connection_is_opened_again` (probed: counting `Dismissed` as broken fails it).
- (code-review) A password retyped while Save waited was wiped: the row is cleared only if it still holds what was stored.
- (both) `do_import_io` calls core's `import_target`; the copy decision compares the source extension case-insensitively.
- (reviewer) `run_recovery` takes what runs after the write (`then`) instead of returning a bool; the test counts the syncs (none without a database, none after a failed write, one after a landed write). Push no longer calls `data_changed(NONE)` (code-review nit).
- (code-review) A trimmed log whose last line a kill cut short gets its newline; (reviewer) tests for a log of exactly the kept count and one without a final newline, in `a_damaged_line_neither_stops_the_trim_nor_drops_newer_lines`.
- (code-review) `local_folder::save` logs "no database" or the error, not `Some(Some(..))`.
Set aside:
- (code-review nit) A sync waits on the keyring lock while a Save or Test prompt is open. Before, a sync with a locked keyring brought up its own prompt and waited on it the same way; waiting for the one open prompt is better than a second one. No change.

## Review round 2 (fix reviewer + /code-review)
Fixed:
- IMPORTANT (both): the retry after a keyring daemon restart matched errors a restart doesn't give (the old session answers `Service(NoSession)`). Turned round: a failed call on a kept connection is tried once on a fresh one unless the user answered the unlock prompt (`Dismissed`, `Service(IsLocked)`); WeakKey keeps its own arm before it. Proof: `keychain.rs::a_kept_connection_is_retried_unless_the_user_answered` (FAIL on a stub, then PASS). Real restart: MANUAL, `systemctl --user restart gnome-keyring-daemon` then Sync Now (goes to the hardware list).
- IMPORTANT (code-review): closing the main window while Save waited on the keyring quit the app before the account was saved. Save holds the app (`app.hold()`) until it ends. With every window closed, a failure notice has nowhere to show; the keyring and database failures are logged.
- (code-review, older) A damaged log line blanked the whole Troubleshooting page in both apps (`read_all` was `read_to_string`): read lossy. Proof: `diag.rs::a_damaged_line_still_shows_the_rest_of_the_log` (FAIL, then PASS).
- (both, older) A short log whose last line a kill cut short got the next start's line glued on: the trim adds the newline also when it keeps the whole log; `max_lines` 0 can't underflow. Proof: `diag.rs::a_short_log_cut_mid_line_gets_its_newline` (FAIL, then PASS).
- (code-review) The copy-or-convert decision for an import moved to core: `sound::import_passes_through`. Proof: `sound.rs::only_a_wav_or_ogg_passes_through_an_import` (FAIL on a stub, then PASS). Android decides in Kotlin from the destination's extension, which comes from the same `import_target`.
Set aside:
- (reviewer MINOR) No test for Save's notice going to the window when Preferences closed, or for keeping a retyped password: both are one-line checks inside a flow that needs a real keyring; a test would restate them.

## Review round 3 (fix reviewer + /code-review), then a redesign
The reviewer found minors only; /code-review found two more states of a Save waiting in the background with the UI live (a Test holding the closed dialog, so Save's notice went to it; Ctrl+Q, which ignores `hold()`). Three rounds in a row had found such states: redesigned instead of patching (Janek "go" 2026-12-06, after asking for an architecture-level answer):
- Save and Test are data jobs on part 4's `while_busy` (Save writes: the window refuses to close; Test reads). Save's keyring write and account write are one step, `save_sync_settings` (keyring on `spawn_blocking`, account on `with_db_blocking`); then the notice and `trigger_sync`. Gone again: `app.hold()`, the `show_in_view` fallback, the retyped-password compare, the button's own sensitivity.
- The keyring lock is held only to take and put back the kept connection; a call waiting on a prompt holds up no other. The choice only moves towards the own key file (`BackendChoice` is ordered).
- The retry on a fresh connection never falls back to the own key file (code-review: a daemon still starting must not move a store there).
- `trim_to_tail` doc: `max_lines` at least 1, 0 keeps all (both reviewers).
- `examples/keychain_smoke.rs` run line fixed; the keychain test doc points at it (code-review).
- Spec deltas: scenarios for the restart retry (TEST + MANUAL), the short cut log, the lossy log read; the Save scenario says what the data job does.
Set aside:
- (reviewer MINOR) Android chooses copy or convert in Kotlin from the source and destination extensions; the destination comes from core's `import_target`, and both apps answer the same today. Moving it would touch the Kotlin import, outside this change; older than it.
- (reviewer MINOR) The retry arm in `Keychain::run` has only its classifier tested: a kept connection that fails can't be made on the host (a self-keyed file keyring kept in memory doesn't fail when its file changes). The restart is a MANUAL scenario.
- (code-review nit) A first sync started by a Save that finished with no window open: can't happen now, Save refuses the close.

## Review round 4 (fix reviewer + /code-review)
Fixed:
- IMPORTANT (both): with the lock released during a call, two copies of a file keyring (every Flatpak install) could exist, and a read's stale copy could be put back over a Save's, so every later sync read the old password. The lock is held for the whole call again, as in rounds 1 and 2: one connection, one copy. This also closes the first-launch race (a read seeing the own key file a falling-back store just created; code-review, older) and the drop of a D-Bus backend outside the runtime (code-review nit), and a sync waits for an open unlock prompt instead of raising a second one (reviewer MINOR). No caller blocks the main thread: Save and Test run on the blocking pool.
- IMPORTANT (code-review): Test greyed the whole window for its network check (up to the connect timeout). Only its keyring read is a data job now; the network check makes only the Test button insensitive, as on the base.
- (code-review nit) `retry_on_fresh` retries only D-Bus failures (still not `Dismissed` or `IsLocked`); a file keyring's error comes back the same from a fresh copy. Test extended (`IncorrectSecret` not retried).
- (both) `trim_to_tail` doc reflowed; tasks.md lines that still described rounds 1 and 2 rewritten.

## Review round 5 (fix reviewer + /code-review): minor and older findings only, so no further round
Fixed:
- (reviewer) A kept file keyring whose file changed on disk (a backup restored while the app runs) failed the next Save with `TargetFileChanged`: retried on a fresh copy. Test extended.
- (code-review, older) A Save could still move the password to the own key file for good when the keyring, which had worked in this run, failed to open for a moment (a restarting daemon): a store falls back only while the choice is undecided. `only_a_store_may_fall_back_to_the_own_key_file` extended (probed: without the rule, it fails).
- (code-review nit) A panic in Test's keyring read was logged as the network check's: logged as `keychain: read worker panicked`.
- (reviewer) The proposal's decision line said the lock covered only take and put back; rewritten to the whole call (round 4).
Set aside:
- (code-review nit) Save and Test wait behind a sync's keyring call, which may wait on an unlock prompt the user left behind another window; the grey window then shows no reason. This is the trade-off of one connection (round 4): a second connection is what let a stale copy win, and a second prompt is what the base did. The prompt is a system window the user can raise. Named at hand-over.
- (code-review, older) A Save whose keyring write landed but whose account write failed says "Save failed" without saying the password landed. The base did the same; the stored password is harmless (an empty field keeps it), and a second Save completes. A new message would be a new string in nine languages; outside this change.
- (reviewer) oo7 leaves its `.tmpkeyring<n>` file behind when its write meets `TargetFileChanged`: oo7's own, on a rare path.

## /simplify (after round 5)
Done:
- (reuse) `local_folder::save` and `run_recovery` used their own copies of `write_ok`'s failure path: `db::write_ok_in_view` (the notice in the window's view), sharing `write_failure` with `write_ok`; the name-clash text now reaches them too.
- (altitude, simplification) Save and Test share `off_main` (the blocking pool; a panic is logged and reads as "Save failed"/"Test failed"); Test is one match with no nested results. The two source tests follow (`.map_err(settings_error_text)` twice; `.map_err(crate::window::failure_reason_text)`).
- (simplification) `Keychain::run`: one run-and-keep tail for the weak-key fallback and the retry.
- (simplification) `sound::target_extension_and_mime` private (no caller outside); the `IMPORTABLE` doc points at `import_target`; the new test sits below `use super::*`. `open_chosen` doc reflowed.
- (efficiency) `read_log` copies the log only when it is damaged.
Skipped:
- (efficiency) Check the form on the main thread before going off it, to spare a short grey flicker: it would repeat core's rule of when the keyring is read; the agent itself advised leaving it.
- (altitude) `import_target` returning the copy decision too: three of its four callers don't need it, and `import_passes_through` is one line defined by `import_target`, so they can't drift.

## Hand-over
A refactor package: it commits after the simulated tests and Janek's go on the message; its device checks are the three gtk-keychain-and-small-ones lines in REFACTORING.md "Hardware tests after the refactoring".
Named for Janek: the keyring lock covers the whole call again (round 4 turned back round 3's shorter lock); Save and Test wait behind a sync that waits on an unlock prompt; the mpris double build stays (reason in Notes); a Save whose keyring write landed but whose account write failed still says only "Save failed" (older).

Proposed commit message:
```
gtk: keychain in one path, Sync settings as data jobs, log trim on bytes

P14 part 5 (#376, #379, #302; bugs #307, #382, #393, #529):
- One keyring path keeps its connection (never the password), tries
  once more on a fresh one after a daemon restart but never after a
  dismissed prompt; only a store before the keyring worked may move
  to the own key file.
- Save and Test in Sync settings wait for the keyring as data jobs,
  off the main thread.
- The diagnostics log trims on bytes: a damaged line no longer stops
  the trim or blanks the Troubleshooting log.
- A bell file without an extension is converted on Linux too.
- PKGDATADIR gone; one data_dir(), run_recovery and write_ok_in_view.
```
