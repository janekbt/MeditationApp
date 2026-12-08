# Tasks: Failures say what to do (batch EE)

Base: 9a82974b; suites on it: core 1733 green, Android 373 green, GTK 235 of 237 (the two suspend-block tests fail while the desktop is locked: GNOME refuses the inhibit; green in P17's run, same code)

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint`
- [x] 1 Understand (said back; Janek's two rules and scope; decisions in proposal.md)
- [x] 2 Propose (wording: Janek "go"; plan: Janek "go" 2026-12-08; pre-build agent: ten questions, answered as my calls in proposal.md Decisions and below)
- [x] 3 Build (core 1735, Android 377, GTK 242 of 244: the two suspend-block tests fail only while the desktop is locked, as on the base; all three clippy runs clean, the Android target too; check-specs green)
- [x] 4 Review (our reviewer and `/code-review`): four rounds, the last minor-only; then `/simplify` (below); suites green again after it
- [x] 5 Specs, docs, list (check-specs green; AGENTS.md rules, DECISIONS.md 8, OPEN-ISSUES EE done and #560's list half, REFACTORING #528 out)
- [x] 6 Verify and hand over (device steps onto REFACTORING.md "Hardware tests after the refactoring", Janek 2026-12-08: "tests wie immer auf die hardwaretest liste packen")
- [x] 7 Ship (Janek "go" 2026-12-08)

## Review Focus
- A read that fails on the very first fill (nothing shown yet) -> the page stays empty, never an empty-state text that says "no data" (2.1, 2.2).
- A failure while a dialog is in view -> the message goes where `post_toast` puts it today (unchanged mechanism).
- A switch that springs back must not save again (its handler blocked while it moves back) -> 3.1.
- The label read at Save failing while the main save would work -> nothing lands, the crash backup keeps being written (4.1, 4.2).
- A close whose pending delete fails, then a second close -> it closes and the session stays (5.1).
- A pattern preview on the laptop (no haptic device) -> says it can't play (6.1).
- Long texts -> GTK toasts wrap (`plain_toast`); the Android snackbar wraps at 344 px; a long text stays 6 s instead of 4 on both (my call: one more sentence to read).
- Another language -> every changed msgid in nine catalogs per app; old msgids leave the catalogs (7.x).
- Sync reasons are also the Test connection result -> the texts read right in both places ("sync again" fits a test too: my call).
- An existing test that asserts an old text ("Save failed") -> updated with the new text, not deleted.

## 1. Core
- [x] 1.1 Test `bundled_patterns_seed_beside_a_users_pattern_of_the_same_name` (`db/seeds.rs`): insert a user pattern "pulse" (other uuid), seed: Ok, four bundled patterns plus the user's "pulse" unchanged, flag set; a second seed writes nothing. Expected FAIL (DuplicateVibrationPattern) then PASS. Code: `Ok(_) | Err(DbError::DuplicateVibrationPattern(_)) => {}` as the labels seed does.

## 2. Reads keep what is shown (#545, #365, #527)
- [x] 2.1 GTK test `a_failed_log_read_keeps_the_rows_and_says_so` (`log/imp.rs`): a Log with two sessions; under `gtk_test::without_db` the Log re-reads: both cards stay, the read message shows; a fresh Log host whose first read fails shows no card and not "No sessions yet". Code: `read_sessions` returns early on failure (rows untouched) and shows the read message; the empty state shows only after a read that worked. `reload_labels` says the read message too.
- [x] 2.2 GTK test `a_failed_list_read_keeps_the_rows` (`db/mod.rs`): presets, sounds, vibration patterns, labels and guided files lists each filled, then re-read under `without_db`: the rows stay, each list logs its failed read (counted in the diagnostics log per tag: the same toast text on one overlay shows once). Code: one helper `crate::db::read_or_say(anchor, tag, result) -> Option<T>` (logs, shows the read message) used at `presets.rs`, `sounds.rs`, `vibrations.rs`, `labels.rs`, `guided.rs` where `.and_then(Result::ok).unwrap_or_default()` sits today; on `None` the rebuild returns before clearing. The existing `setup_read`/`library_read` in `bells.rs` use the same helper and text.
- [x] 2.3 Android test `a_failed_read_keeps_what_is_shown` (`app.rs`, source test: `ui.rs` runs only on the phone): `load_log_page`, `reload` of labels, guided, starred and local files, `local_folder()`, `populate_bell_chooser`, `populate_pattern_chooser` return before touching their model on a failed read and call `db_read`/`read_saying` with the read text; the chooser opener doesn't open the page when its populate failed; no `unwrap_or_default()` on those reads. Code accordingly; `db_read` says the read message.
- [x] 2.4 Android test `the_pattern_chooser_ticks_the_stored_pattern` (`app.rs`, source): `bell_names_changed` refills the pattern chooser from a `PATTERN_CHOOSER_TARGET` thread-local (set where the chooser opens, like `BELL_CHOOSER_TARGET`) and the stored or staged pattern, not `ticked_uuid`. The local `pattern_chooser_target` and `open_pattern_chooser`'s target parameter go (one holder). Code accordingly.

## 3. Linux switches (#366, #525)
- [x] 3.1 GTK test `a_bells_switch_springs_back_when_its_save_fails` (`bells.rs`, Manage Bells; the spring-back runs on the next main-loop turn: inside GTK's own toggle it hung): flip a bell's switch under `without_db`: it shows its old state again, the save message shows, the stored value is unchanged, and only one "bell.enable" failure is in the diagnostics log (the handler is blocked while it springs back, so no second write). Code in `bells.rs` toggle handler.
- [x] 3.2 GTK test `a_failed_label_switch_save_shows_on_the_session_page` (`timer/imp.rs`): flip the label switch under `without_db`: the toast is on the Session page's overlay, not the main page's. Code: `setting_saved(&row, ..)` and `persist_label_uuid_for_mode` anchored on the label row.

## 4. Save with an unreadable label (#559)
- [x] 4.1 Core test `a_save_whose_label_cant_be_read_fails` (`session/started.rs`, a label name that isn't text): written with its code, then the code broken back to `.ok().flatten()`: FAIL, restored: PASS. `Started::save` reads the label with the insert; GTK `save_ended_session` and Android `finalize_session` use it; the crash backup keeps writing without the label (review 1, finding 4: skipping it lost the session's only copy when the label stayed unreadable). Was: GTK test `a_save_whose_label_cant_be_read_keeps_the_session` (`timer/imp.rs`): a running Timer with the label on; the label read made to fail (a label row whose name is a BLOB through a `#[cfg(test)]` core helper reachable from the GTK tests, or the cheapest way the build finds; if none runs on the host, a core test of the read inside the save plus this source check, said in tasks); Save: no session stored, the running page stays with its buttons, the session-save text shows, the backup stays. Code: the label is read inside the `with_db_blocking` closure that saves, its `Err` is the save's `Err`.
- [x] 4.2 Android test `a_save_whose_label_cant_be_read_fails` (`app.rs`, source): `session_label_id` gives a `Result`; Save on `Err` shows the session-save text and keeps the Done screen; the snapshot keeps the last label it had. Code accordingly.

## 5. Close after a failed delete (#347)
- [x] 5.1 GTK test `a_failed_delete_keeps_the_window_open` (`window/imp.rs`): delete a session (pending, Undo shown), close under `without_db`: the window stays, the delete message shows, the session's card is back and it is stored; a second close just closes and the session stays. Code: `commit_all_pending` returns whether all landed; `close_request` stops on false.

## 6. Pattern preview (#556)
- [x] 6.1 GTK test `a_preview_that_plays_nothing_says_so` (`vibrations.rs`): on the host (no haptic device) a row's Preview and the editor's Preview stay on Play and show "This device can't vibrate, so nothing plays". Code: `PatternPlayback::play` also returns the milliseconds it plays (0 when nothing); both previews ask `PatternPlayback::cant_play` first (no motor: the vibrate note; an empty or broken pattern: "This pattern has nothing to play. Edit it, or pick another pattern.", a new string, my call: the playback text would be untrue) and return `RevertWhen::Never(why)`. `deleting_a_previewing_pattern_stops_it` gets a motor (`has_haptic` set).

## 7. The texts (all, both apps)
- [x] 7.1 GTK: change every text in the proposal's tables at its `gettext` site (`db/mod.rs` save/delete/read, `application.rs`, `window/imp.rs` sync reasons and refusals, `preferences.rs`, `sound.rs`, `timer/imp.rs`, `local_folder.rs`, `guided.rs`, `sounds.rs`, `stats/imp.rs`, `bells.rs`). Raw `{error}` texts go to the log only. Existing tests that assert an old text get the new one.
- [x] 7.2 The existing `the_status_says_what_happened` (`window/imp.rs`, every `SyncFailureKey`) and `refused_uploads_show_by_name_and_retry_sends_them_again` (`sync_runner.rs`, every `SyncRefusal`) now hold the new texts written out by hand; no second test.
- [x] 7.3 GTK `application.rs`: the database-open window per the table; "Open Data Folder" goes; a "Diagnostics" button presents the About dialog on its Troubleshooting page (`about_dialog()` already carries the log). Test `the_database_open_window_says_what_to_do`: both keys' bodies, the buttons Diagnostics and Quit, no Open Data Folder.
- [x] 7.4 Android: the same texts in `main.slint` `Tr`; `db_read` uses the read text; `landed` the save/delete texts; the database-open screen's bodies. Test `the_failure_messages_say_what_to_do` (`app.rs`): each new English text is in `main.slint` and translated in all nine `.po` files (`assert_translated`); no `@tr("<old>"` with its closing quote is left in `main.slint` (old texts that start a new one are matched whole). Obsolete `#~` entries may stay in the catalogs, as after every update.
- [x] 7.5 Translations: `build-aux/update-translations.sh`, then all nine GTK `.po` and all nine Android `.po` files; `msgfmt --check` on each; `cargo test -p meditate i18n::`.
- [x] 7.6 6 s for the failure notices only: GTK `write_failure`/`show_in_view`'s failure callers and the read helper, Android `landed`, `read_saying` and the table's call sites; "Session saved" and other notices keep their time.

## 8. Docs
- [x] 8.1 AGENTS.md hard rule "Every failure tells the user what happened" gets "and what to do"; DECISIONS.md: the two rules (rare failures change nothing; every failure says what to do).
- [x] 8.2 OPEN-ISSUES.md: EE done (#489 and #251 out with a line), the batch row ticked.

## Found while building (my calls)
- No separate "Meditate lost its database" text: a write with no database shows the save text, a read the read text (both say to retry/restart); one string less per app.
- #528 (REFACTORING, deferred, "Related: #527, the natural moment"): done here, `chooser_cue` folds the three target matches; out of REFACTORING.md.
- #560 (FF): its list half is fixed by the same read change; the tick half stays on the list (noted there).
- An empty or broken pattern on a device that vibrates: a new text "This pattern has nothing to play. Edit it, or pick another pattern." (the playback text would be untrue).
- Android audio import failures say the audio text; a sessions import's failed write says the save text (both apps), its unreadable file the sessions-file text.
- The Local Folder banner keeps "Folder not reachable": its "Choose Again" button is the fix; the toast and the Android snackbar say the full text.
- Translations by three agents (3 languages each), German checked by me against the approved table; nl, pl, es, fr, it, pt_BR, ru, zh_CN unreviewed by a native speaker.

## Review round 1 (reviewer + /code-review): fixed
- Android: one read text let a queued notice swallow another read's failure (its `due` said no). A later caller marks the queued text wanted again (`WANTED_AGAIN`), and `read_saying` logs every failed read. Pinned in `an_unreadable_sound_library_says_so_once`.
- Android sync "Keyring" reason advised unlocking a keyring Android doesn't have: it now says the Keystore text ("Try again; if it keeps failing, restart the phone.").
- Two table texts were missing: Android "{0}: refused by the server ({1})" and GTK "This name is already in use" now say their step; nine translations each.
- The crash backup skipped its write on an unreadable label, so a session whose label stayed unreadable had no copy at all: the backup writes without the label again; only Save fails (#559).
- GTK lists: the "rows stay on a re-read" claim was untested. The five rebuilds now share `db::read_then_clear` (read, then clear only on success), tested by `a_failed_list_read_keeps_the_rows` (broken on purpose: FAIL, restored: PASS); `a_failed_list_read_says_so` stays for the first fill.
- GTK Log: a failed read left the Log unmarked, so "try again" never read again: it marks the Log (`take_log_dirty` in the test; broken on purpose: FAIL). The blank-instead-of-empty switch now happens only over "No sessions yet", not over "filtered-empty".
- GTK preview: a pattern that can't play reverted the playing row's button but left its vibration running: `RevertWhen::Never` stops the preview first.
- Android Edit Session's failed save said "Restart Meditate: the session comes back", untrue for edits: it shows the plain save text.
- Android failure notices at 4 s: every failure site is 6 s now (both apps).
- Tests: the editor's Preview and a click on Diagnostics (the About dialog opens) are covered; three new tests had taken an older test's doc comment: moved back.
- GTK `DataIoError` Display is log-only now: plain English, its three msgids leave the catalogs.

## Review round 2 (reviewer + /code-review on the round-1 fixes): fixed
- Android: `WANTED_AGAIN` was set by the four name reads of one bell refresh, so `names_still_unreadable` never ran (blank rows, false alarm). Only `read_saying` marks a queued text wanted again now, and `due` always runs first (`due(ui) || wanted_again`), so a read that works again still fills its page in.
- Android: six notices were still 4 s on failure (sound pick, export, Test connection twice, sync settings save, Delete All, scan): failure 6 s, success 4 s.
- Android: an empty or deleted pattern's preview said to check the sound output and file: motor previews say "This pattern has nothing to play. Edit it, or pick another pattern." (GTK's text and its nine translations).
- GTK Log: a failed label, colour or guided-name read now marks the Log too.
- GTK Local Folder: "couldn't be read" is a failure notice (6 s).
- GTK Manage Bells: the switch springs back to the value it had, not a flip of whatever it shows on the idle.

## Review round 3 (reviewer + /code-review on the round-2 fixes): fixed
- Android notice queue, third time at the same spot, so redesigned instead of patched: a waiting text keeps the check of every caller that asked for it (`QUEUED_NOTICES: (text, Vec<NoticeDue>)`, each check once); when the snackbar is free all checks run (no short-circuit), so every read that works again fills its page in, and the notice shows if any still wants it. `WANTED_AGAIN` is gone; `read_saying` passes `|_| true` like any caller.
- Android pattern preview: each cause its own true text: a failed read says the read text (through `db_read`, logged), a pattern gone or with no points "This pattern has nothing to play...", a device that didn't vibrate "This device can't vibrate, so nothing plays" (GTK's text and its nine translations). `PreviewKind::play` returns the reason.
- GTK: Test connection, sync settings save, sound size refusal and audio import failures use the 6 s failure toast (the success texts keep theirs); the "File not found" toast with Refresh is 6 s.
- GTK Manage Bells: the switch springs back to the stored value, kept per row and set on each save that landed, so two quick failed flips end right.

## Review round 4 (reviewer: spec PASS, quality PASS, minor only; /code-review: one important): fixed, no further round
- Android: a check was dropped while the same read text was on screen (`say_unreadable`'s "showing" guard), so names could stay blank and unlogged: the guard goes; the check joins a new wait and runs once that notice is gone, saying it again only if still due. `say_unreadable` lost its unused window parameter.
- Android queue: the entry leaves only after its checks ran, so a refill that fails again joins it instead of queuing the text twice.
- Android: `read_saying` folded into `db_read` (both callers passed the read text).
- Docs: `show_notice_when_free` and `toggle_preview` comments say what they do now.
- GTK `guided.rs` test asserted a line that existed only inside its own assertion (vacuous, from before this change): it reads the production source and checks the real `show_failure(&parent, crate::sound::audio_error_text(&e))`.

## /simplify (after round 4): done
- Android notice queue back to one waiting text each (no checks, no `fn_addr_eq`): a page whose read failed reads again when it is next shown, as on Linux (names: `SETUP_DIRTY`; Stats: entering Stats). `names_still_unreadable` and `stats_still_unreadable` go. Behaviour change at hand-over: a bell name that failed to read stays blank until Setup is shown again, instead of filling itself in when the snackbar frees.
- Android `FAILURE_SECS` + `show_failure(ui, text)`, as GTK's `db::show_failure`; the `(text, secs)` tuples and the sync-save string compare go: success arms show for 4 s, failure arms call `show_failure`.
- Core `Shape::plays_nothing` (no envelope built) for both apps' "nothing to play", also the early return of `build_master_envelope`; test `a_shape_without_points_or_length_plays_nothing`.
- GTK preview: the play closure returns `Result<RevertWhen, String>`; `RevertWhen::Never` and its dead arm go; the editor's Preview reads like the rows'.
- GTK `FAILURE_SECS` for `failure_toast` and the "File not found" toast; delete-all and the import write go through `write_ok`; sync settings save has one failure arm; `file_not_found_text` and `playback_failed_text` replace four and two copies; `library_read` inlined.
- GTK Manage Bells: the `stored` value is the guard (no `springing_back` flag); the Log refresh reads its three parts as one array.
- Android: `reason-keyring` (same text as `keystore-read-failed`) goes; the new tests use `ui_code`/`ui_fn`.
- Skipped: tests that would take their expected texts from the code (`read_failed_text()` instead of the sentence): against the TDD rule, expected values are written by hand. The Manage Bells spring-back by rebuilding the list: with the database still down the rebuild's read fails too and the switch would stay wrong (#366). `chooser_cue` building all three fields: an allocation on a tap, the shared read is the cost (the agent itself said leave it). Merging the `Cancelled`/`Other` arms of `audio_error_text`: only one of them logs.
- Non-test lines against the base: +86 (GTK `db/mod.rs` +48: the shared read/failure helpers; core +19; the five lists and the presets read shorter).

## Rejected findings
- Round 4 (minor): move the Android queue into `app.rs` for a behaviour test: the queue is three short functions around a Slint timer; their source tests pin each rule; a host struct would add code for a rare-failure path.
- Round 4 (minor/nit): a motor preview on a phone without a vibrator but with an empty pattern says "nothing to play" (Android checks the points first, GTK the motor first), and a JNI failure says "can't vibrate": both texts are true enough to act on; no new string.
- Round 4 (nit): a pattern deleted by a sync while its chooser is open says "Edit it, or pick another pattern": picking another is the fix; the row leaves at the chooser's next refill.
- Round 4 (minor): a source test that every GTK `show_toast`/`show_in_view` outside an allow-list is a success text: more machinery than the rule needs; reviews and AGENTS.md carry it.
- Round 4 (pre-existing): a preview failure shows at once and can replace an Undo offer; a bell preview whose sound row can't be read says the playback text: both were so before this change and are rare.
- Round 4 (nit): GTK sync settings save with no database says the save text: GTK with no database shows the database-open window, never Preferences.
- Round 4 (nit): `std::ptr::fn_addr_eq` may see one function at two addresses: the worst case is a check running twice, which only re-reads.
- Reviewer round 3, 5 (minor): no test fails only the label or guided-name read while sessions read: a GTK test can't fail one read alone without SQL access; the code path is one `&&`.
- /code-review round 2: the seed leaves the bundled Pulse out when the user has a "pulse", so default cues show "Missing": the decision in proposal.md (the user's pattern wins; the row says "Missing", a pick fixes it), shown before the go.
- /code-review round 2 (nit): a failed Starred Files refresh reads (and logs) twice, once for the list and once for the widget: rare failure, one extra log line.
- /code-review round 2 (nit): the Manage Bells test counts notifications, not save attempts (the diagnostics log isn't open in tests); the handler's guard is what it pins.
- Reviewer 6 (minor): a failed read right after a filter change keeps the old filter's rows under the new filter, and a Load more then reads the new filter from the old row count. Rare failure, rule: nothing changes and no recovery UI; the next successful read from the top (any show or change) puts it right.
- Reviewer 10: Diagnostics opens the About dialog on its first page, not Troubleshooting: libadwaita has no call to open that page; the button is for developers (Janek), who know the way.

## Hand-over
Artifacts: `meditate-gtk/builddir/src/meditate` (2026-12-08 12:31), `meditate-android/android/app/build/outputs/apk/debug/app-debug.apk` (2026-12-08 12:33). Suites: core 1736, Android 377, GTK 243 of 245 (the two suspend-block tests fail only while the desktop is locked, as on the base). All clippy runs clean, the Android target too; check-specs green.

Test steps (what only a person can see; the failures themselves are rare and mostly can't be provoked by hand):
1. Phone and laptop, Preferences > Nextcloud Sync: change the app password to a wrong one, Test connection: "The server refused the login. Check the username and app password in Preferences." (German on the phone), in full, about 6 s.
2. Same with a wrong WebDAV URL (a typo in the path): a reason that names the WebDAV URL.
3. Laptop, Manage Patterns: Play on a pattern: "This device can't vibrate, so nothing plays", the button stays on Play.
4. Phone, the pattern editor: delete every point and tap Preview: "This pattern has nothing to play. Edit it, or pick another pattern." (German), the button stays on Play.
5. Phone: any long failure text in the snackbar wraps and shows in full at phone width (step 1 is the easiest to see).

Proposed commit message:
```
messages: every failure says what to do; rare failures change nothing

Every failure text in both apps now ends with the step that most likely
fixes it (try again, free up storage, restart, check a setting, update),
in nine languages each. A failed read or write leaves the screen as it
was: lists, the Log and choosers keep their rows (#545, #365, #527), a
bell's switch springs back (#366), a close after a failed delete keeps
the window (#347), the label switch says it on its own page (#525), a
pattern preview that plays nothing says why (#556), Save fails instead
of dropping an unreadable label (#559, core Started::save). The
database-open window says what to do and offers Diagnostics (#344);
the bundled patterns seed beside a user's own "Pulse" (#247). One read
and one save text per app, shown 6 s. Also #528 (one chooser cue on
Android) and the list half of #560.

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
Claude-Session: https://claude.ai/code/session_012WGZUPYHL7TurMz6YSFVJs
```
