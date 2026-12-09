# Tasks: Choose the app's language (#25)

Base: a92e790f532b15697f7de58436a34145681ab054; suites on it: green (core 1739, android --lib 378)

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint`
- [x] 1 Understand
- [x] 2 Propose (approved: 2026-12-09, with Android keeping region and regional preferences)
- [x] 3 Build (3.5 emulator check waits for step 6)
- [x] 4 Review (our reviewer and `/code-review`), then `/simplify`
      after the last review
- [x] 5 Specs, docs, list
- [x] 6 Verify and hand over (tests done by Claude at Janek's request; go 2026-12-09)
- [x] 7 Ship

## Review Focus
- A second device: the choice is never synced -> "The choice stays on this device".
- An old database, or a first start without one -> "The choice is known before the app opens".
- A stored code no longer bundled -> reads as System, in "The choice stays on this device".
- Linux system locale C/POSIX: gettext ignores LANGUAGE there -> no
  scenario; desktops and Flatpak set a real locale.
- A restart from inside the app inherits the override -> "System
  restores the system's".
- English on Android must override Slint's sys-locale auto-pick ->
  "Android picks the chosen translation" includes English.
- Text width at 360 px in another language (chooser, restart row) -> emulator
  check in German and Russian (3.5).

## 1. Core
- [x] 1.1 `LANGUAGES` (code, own name), `language_from_db` /
      `set_language` on `sync_state` key `language`; unknown code reads
      as System. Files: `meditate-core/src/settings_keys.rs`. Proof:
      `a_language_choice_stays_on_this_device`, FAIL then PASS
- [x] 1.2 `startup::language(path)`: reads the key read-only, no
      migration, `None` without a file or table. Files:
      `meditate-core/src/startup.rs`. Proof:
      `the_language_is_read_before_the_app_opens`, FAIL then PASS

## 2. Linux
- [x] 2.1 `every_linux_translation_can_be_picked`: every LINGUAS code
      is in `LANGUAGES`. Files: `meditate-gtk/src/i18n.rs`
- [x] 2.2 `language_env(choice, original)` used in `main` before
      `setup_gettext`; the system's own LANGUAGE is kept in a second
      env var so a restart can restore it. Files:
      `meditate-gtk/src/main.rs`. Proof:
      `a_restart_hands_back_the_system_language` (renamed in /simplify)
- [x] 2.3 Language ComboRow, banner with Restart; Restart quits and
      `main` execs itself after `run` returns. Files:
      `meditate-gtk/src/preferences.rs`, `main.rs`. Proof:
      `picking_a_language_offers_a_restart`
- [x] 2.4 Strings into the nine po files via
      `build-aux/update-translations.sh`; the i18n tests pass

## 3. Android
- [x] 3.1 `every_android_translation_can_be_picked`: every lang/ dir is
      in `LANGUAGES`. Files: `meditate-android/src/app.rs`
- [x] 3.2 `chosen_tag(choice, system_tag)`: swaps the language in the
      system tag (choice's region if it has one, else the system's;
      `-u-` extensions kept), fed
      into `translation_candidates`; Kotlin `setLocale(tag)` before the
      clock and grouping caches. Files: `app.rs`, `ui.rs`,
      `kotlin/MeditateAbout.kt`. Proof:
      `a_chosen_language_picks_its_translation`
- [x] 3.3 Language dropdown at the top of Preferences, a row
      with Restart under it; Kotlin `restart(context)` (launch intent with
      NEW_TASK|CLEAR_TASK, then exit). Files: `ui/main.slint`, `ui.rs`,
      `MeditateAbout.kt`
- [x] 3.4 Strings in the nine `meditate-android.po`, `msgfmt --check`
- [x] 3.5 Emulator: German and Russian at 360 px, restart works, Log
      dates German

## Notes
Pre-build questions (fresh agent), my calls:
- Stored value: the catalog names as LINGUAS and lang/ spell them
  (`de`, `pt_BR`, `zh_CN`, ...) plus `en`; System is "" or no row. One
  list in core for both apps.
- The Restart message is part of Preferences while needed (Linux
  banner, Android row; replaced the toast/snackbar in /simplify), so it
  can't slip by unnoticed and never clashes with other messages.
- Android sets only `Locale.setDefault` for the process, no
  LocaleManager (needs a manifest change). The stale comment in
  `build_ui` about the per-app system setting gets fixed.
- Android reads the choice from its already open database in
  `build_ui` (failed open: System); `startup::language` serves Linux,
  whose gettext must be set up before the database opens.
- Restart during a background sync or import: no worse than closing
  the app (writes are transactional), so no guard.
- Linux restart: exec self after `run()` returns (D-Bus name released);
  checked on the Flatpak in the manual scenario.
- Restart is offered after every change, also when the new pick shows
  the same language as before.

Build:
- 1.1, 1.2, 2.2, 2.3, 3.2 failed first for the right reason, then passed.
- 2.1 and 3.1 passed at once (the list came with 1.1); dropping Dutch
  from `LANGUAGES` made both fail, restored.
- Core helpers `language_row` / `language_at` (row <-> code) serve both
  apps' rows; covered by the Linux row test.
- (Superseded in /simplify: the Android offer is a row, not a snackbar.)
- Restart that can't start the new process: Linux logs it and the app
  stays closed; Android logs it and stays open. The pick is stored
  either way and applies at the next start.
- Suites: core 1741, android --lib 380 green; GTK 240 of 242, the two
  suspend-inhibit tests fail under Broadway also on the base (no
  inhibitor there), unrelated. Clippy GTK + core and Android target clean.

## Review round 1 (our reviewer + /code-review)
Fixed:
- F1 Linux Restart used `app.quit()` and skipped the window's close
  handler (pending Log deletes, a running session's time, data jobs).
  Now `restart` runs the `quit` action and keeps the flag only when no
  window is left; `main` drops the app before exec.
- F2 Linux Restart of a D-Bus activated app passed
  `--gapplication-service` on and brought back no window; dropped.
- F3 Restart offer lost after an Android pause (or a closed Linux
  dialog), with no way back. Both apps remember the language they
  started in; opening Preferences offers Restart again while the stored
  pick differs; picking the running language takes the offer away.
- F4 Android: the picked Locale is kept in Kotlin and used by every
  formatter there, so a configuration change (dark mode) that resets
  the default locale can't switch dates back.
- F5 Android: a failed save springs back to the row shown before the
  pick (`LANGUAGE_SHOWN`), not to a re-read that may fail too.
- F6 `startup::language` logs a real read failure; only a missing file
  or row is silent.
- F7 Kotlin logs a missing launch intent.
- F8 `unreadable_row`'s doc comment back on it.
- F9 Spec: MODIFIED "Dates follow each language's own order" (Android
  dates follow the pick); the Purpose line is rewritten at archive.
- F10 Tests: Linux checks the Restart button, timeout 0, the offer on
  reopen and its end on picking the running language (re-offer broken
  on purpose: the test failed, restored); Android checks the bare "en"
  candidate.
Rejected (shown to Janek):
- Toast/notice when the restart itself can't start the process (exec
  fails, no launch intent): only possible with a binary replaced while
  running or a disabled launcher; logged; the app is closed (Linux) or
  stays (Android) and the pick applies at the next start anyway. A new
  translated message for it isn't worth it.
- Android `setup_read` -> `db_read` for the language read: the daily
  goal beside it in `load_prefs` reads the same way.
Notes:
- (Withdrawn after the step-6 test: a language is not changed during
  a session, Janek 2026-12-09; see "Step-6 test" below.)
- Suites after fixes: core 1741, android --lib 380, GTK 240/242 (the
  two Broadway suspend tests, as on the base); clippy GTK + core and
  Android target clean.

## Review round 2 (fix reviewer + /code-review)
Fixed:
- G1 Linux Restart while a session Save is in flight dropped the
  restart (both). `restart` no longer clears the flag itself; the close
  paths that keep the window for good (data job, failed delete, failed
  save) call `cancel_restart`.
- G2 Found by the new test: libadwaita's first close of a window with
  an open dialog only closes the dialog, so Restart from Preferences
  just closed Preferences. `restart` force-closes each window's dialog
  first. Test `a_restart_refused_by_a_data_job_is_dropped` (data job:
  window stays, flag dropped, Preferences closed; then without the job
  it quits with the restart pending).
- G3 Android: going back to System had no effect when the screen is
  rebuilt in the same process (Kotlin kept the old pick). `setLocale`
  takes null for the phone's own locale; `build_ui` resets first.
- G4 Android: a pause no longer hides the Restart offer (it commits
  nothing); `finish_notice` clears `RESTART_OFFERED`.
- G5 Android: opening Preferences doesn't replace a pending Undo with
  the offer (`Notice::holds_undo`); the next open offers.
- G6 The restart rule is one core function, `restart_needed`, used by
  both apps.
- G7 `--gapplication-service` filter is `restart_args`, tested by
  `a_restart_starts_plainly`.
- G8 Docs: `startup::language`, `about::locale_tag`.
Rejected:
- LANGUAGE inherited by processes Meditate starts (a browser from
  About, native install only): Flatpak opens links through the portal,
  outside the app's environment; the native Librem build would open the
  browser in the picked language. Restoring it per launch would need
  a launch context at every link; not worth it.
- A hot rollback journal making the read-only start read fail: the
  database runs in WAL mode, and a failed read is logged and offers
  Restart in Preferences.
- Android exit right after startActivity: checked on the emulator in
  step 6 (3.5).
Suites: core 1741, android --lib 380, GTK 242/244 (the two Broadway
suspend tests, as on the base); clippy GTK + core and Android target clean.

## Review round 3 (fix reviewer + /code-review)
Fixed:
- H1 Linux: a close libadwaita spends on a dialog (Preferences opened
  again while a Restart waits for a Save) left the restart armed. One
  rule now: `close_request` drops the restart whenever it keeps the
  window, except while it waits for a Save; `restart` closes every
  open dialog first. The failed-save path drops it too.
- H2 Tests for the Save paths: `save_then_close_at_once` checks the
  restart waits for the Save and stays armed once closed;
  `a_failed_save_drops_a_waiting_restart` (removing its cancel made it
  fail, restored). Setup shared as `two_minutes_in`.
- H3 Android: the Restart offer never replaces another notice (an Undo
  or a failure): it waits until the snackbar is free, while Preferences
  is open; picking the running language takes it away. The decision is
  `app::restart_offer`, tested by `the_restart_offer_waits_for_another_notice`;
  `Notice::holds_undo` is gone again.
- H4 Kotlin `picked` is @Volatile.
- H5 Proposal: Android has a Language dropdown with no heading, as the
  Linux group has none (what was built; my call).
Suites: core 1741, android --lib 381, GTK 243/245 (the two Broadway
suspend tests, as on the base); clippy GTK + core and Android target clean.

## Review round 4 (fix reviewer + /code-review)
Fixed:
- I1 Linux: the staying Restart toast held back every later toast on
  Preferences (libadwaita queues behind the toast shown). A toast that
  stays is posted with `db::post_staying`; any toast posted while it
  shows takes High priority, so it shows at once and the offer comes
  back after. Test: `picking_a_language_offers_a_restart` (failed on
  Normal priority first).
- I2 Android: a notice that pushed the offer aside left it gone while
  Preferences stayed open; the notice timer offers again when it ends.
- I3 Android: going back to System restores the app's own locale from
  its configuration (`setLocale(context, null)`), not the phone's, so
  a language Android set for the app stays.
Rejected:
- Android Restart tapped while a session runs: every way a session
  starts (Start sits under Preferences; widget taps go through
  `show_timer_tab`, which closes all pages and with Preferences' Back
  the offer) takes the offer away first.
- A restart that can't start (exec fails, no launch intent) only logs:
  the app is gone or the launcher intent always exists; nothing the
  user could act on beyond starting Meditate, which they will.
- A dropped restart says nothing: it is dropped only where the window
  stays with its own message up (data job, failed delete, failed save)
  or a dialog the user just opened; Preferences offers it again.
- A failed startup read offers Restart on every open: rare (logged),
  and "Failures: change nothing" (AGENTS.md).
- LANGUAGE ignored under LANG=C: gettext ignores it only for the
  plain C locale, which desktops don't run; C.UTF-8 works.
Suites: core 1741, android --lib 381, GTK 243/245 (the two Broadway
suspend tests, as on the base); clippy GTK + core and Android target
clean. Kotlin compiles with the APK build (step 6).

## Review round 5 (fix reviewer + /code-review), the last
Fixed:
- J1 Android: a queued notice waited behind the staying offer (as on
  Linux before I1): `wait_until_free` treats the offer as free, so a
  queued failure shows at once.
- J2 Android: the offer came back only when the newer notice timed
  out, not after its Undo/Refresh tap or a pause. One rule instead:
  `show_notice` that pushes the offer aside waits for the snackbar to
  be free and offers again (`restart_offer` Wait), however the notice
  goes. Replaces I2's timer hook.
- J3 Tests: `the_restart_offer_gives_way_and_comes_back` (source test,
  as for other glue: queued notices go first, the offer comes back,
  System restores the app's own locale); it failed on the old
  `wait_until_free` first.
Rejected:
- GTK `STAYING` is app-wide, so a main-window toast posted while the
  offer exists pre-empts that overlay's toast: nothing is lost, the
  pre-empted toast shows right after; the toast dies with Preferences.
- A restart that fails only logs (third time raised, see round 4).
- A database without `sync_state` logs one line at start: the startup
  read runs before migrations, which create it on that same start.

## /simplify (4 agents) after round 5
Done:
- S1 Redesign (Janek, 2026-12-09): the Restart offer was a toast or
  snackbar that stays, which every round found clashing with the app's
  other messages. Now a libadwaita banner on the Preferences page
  (`set_banner`) and an Android row under the chooser, shown while
  `restart_needed(stored, started)`. Deleted: `db::post_staying` and the
  toast priority bump (db/mod.rs back to base), `RESTART_OFFERED` and
  its six hooks, `app::RestartOffer`/`restart_offer` and their test,
  the second polling loop, the offer bookkeeping in `language_group`.
  Test `picking_a_language_offers_a_restart` checks the banner (failed
  first without it).
- S2 Linux restart hands back the system's LANGUAGE through the exec'd
  command (`restart_command`) instead of a private env variable;
  `language_env` is gone. Test `a_restart_hands_back_the_system_language`
  (breaking the remove for "none" made it fail, restored); the spec
  scenario says so now.
- S3 `restart_args` folded into `restart_command`; `arm_restart` /
  `restart_pending` dropped, tests use `RESTART` directly.
- S4 Kotlin `restart` uses `MeditateSessionService.appLaunch`;
  `known_language` uses `language_row`/`language_at`.
- S5 The misplaced test doc in timer/imp.rs moved back.
- The Kotlin locale source test kept as `system_restores_the_apps_own_locale`.
Skipped:
- Inline `restart_needed` (`!=`): it is the decision, and decisions live
  in core; three callers.
- Consume the restart flag at the close instead of disarming at each
  refusal: about equal size, low confidence (the agent said so).
- Android reads the language twice at start (build_ui and load_prefs):
  a few microseconds, merging would duplicate `setup_read`'s failure path.
Suites: core 1741, android --lib 381, GTK 243/245 (the two Broadway
suspend tests, as on the base); clippy GTK + core and Android target
clean; check-specs green.

## Review round 6 (fix reviewer + /code-review), approved by Janek (6-8)
Fixed:
- K1 Android: Restart ended the process with an Undo still pending, so
  a delete just made came back. `on_restart_tap` commits it first
  (`finish_notice`), as Pause does. Test `a_restart_commits_a_pending_undo`
  (failed first).
- K2 Linux `restart` closed dialogs in a loop that waited for
  `visible_dialog` to change; now it closes each open dialog once from
  a snapshot of `dialogs()`, so an animated close can't spin it.
- K3 Core test `a_restart_is_needed_only_for_another_language`.
- K4 `language_group` doc says banner.
Rejected (again): a restart that can't start only logs; a failed
startup read only logs (see round 4). A folder scan running at Restart:
it is read again on the next start, nothing is lost.
Suites: core 1742, android --lib 382, GTK 243/245 (Broadway suspend
tests, as on the base); clippy GTK + core and Android target clean.

## Emulator (3.5), meditate-api33 at 360 dp
- English: the row "Restart Meditate to use the new language" with
  Restart under the chooser after picking Deutsch, wrapped, nothing cut.
- Restart: new process, back in German, no row; the German row
  ("Starte Meditate neu ...", "Neu starten") and, after a restart into
  Russian, the Russian row ("Перезапустить", three lines) fit at 360 dp.
- Log headers German ("4. Dez.", "29. Nov."), 12-hour times as the
  emulator's US region; dark mode recreates the screen in the same
  process and stays German.

## Review round 7 (fix reviewer + /code-review)
Fixed:
- L1 Android: a Restart right after a delete whose commit fails would
  end the process before "Delete failed" shows. Restart now waits while
  a message is queued; the next tap restarts. Scenario "An Android
  restart keeps a delete just made", test `a_restart_commits_a_pending_undo`
  (extended, failed first).
- L2 GTK test: `a_restart_refused_by_a_data_job_is_dropped` now restarts
  with Preferences open too (removing the dialog close made it fail).
- L3 Android: on a phone whose language has no bundle (Swedish), a
  screen rebuilt in the same process kept a language picked earlier.
  `translation_candidates` ends in "en" (the source text); tests updated
  first, then the code.
- L4 Flatpak: the manifest split the catalogs into a .Locale extension,
  which a GitHub bundle doesn't carry, so bundles had no translations at
  all (also before this change) and a picked language couldn't load.
  `"separate-locales": false`, as the FlatPark manifest has. Checked:
  the installed dev Flatpak's share/locale dirs are links into an empty
  runtime/locale. Takes effect with the next CI bundle (no local
  flatpak build on this laptop).
- L5 (removed again in the step-6 test: after `run` the app is no longer registered, GLib has freed the name, and the call only logged a CRITICAL) Linux restart releases the app's D-Bus name before exec, so the
  new process can't hand its start to the dying one and quit. Checked
  by the restart in the device test (no bus in the unit tests).
- L6 Tests that set `RESTART` clear it first, so one failed test can't
  leak it into the next.
Rejected:
- LANG=C / C.UTF-8 (rounds 4 and 7): desktops run a real locale.
- A restart that can't start only logs (rounds 4, 6, 7).
- Android applies a pick on a rebuild in the same process (dark mode)
  without Restart: the user gets the language picked, the row goes;
  that is no worse than waiting for Restart.
Suites: core 1742, android --lib 382, GTK 243/245 (Broadway suspend
tests, as on the base); clippy GTK + core and Android target clean;
check-specs green.

## Review round 8 (fix reviewer + /code-review), the last approved
Fixed:
- M1 Linux: with animations on, a dialog may still count as open while
  it closes, so the window's close would close only it and the restart
  would drop. `restart` now quits once every open dialog has sent
  `closed` (right away when none is open). Tests unchanged and green;
  the animated case is in the device test.
- M2 Android: the log "no bundled translation" fires again when English
  is only the last resort for a phone language without a bundle.
- M3 Android: Restart waits only for a message its own Undo commit
  queued, not for an unrelated one already waiting.
Not fixed (known limit): in the Flatpak, GTK's and libadwaita's own few
strings (file chooser, About headings) come from the runtime, whose
.Locale extension carries the system's languages; with another pick
those stay in the system language.
Suites: core 1742, android --lib 382, GTK 243/245 (Broadway suspend
tests, as on the base); clippy GTK + core and Android target clean.

## /simplify after round 8
Done:
- S6 Linux: Quit (Ctrl+Q too) now closes open dialogs first and the
  windows once every dialog has closed (`close_all` in application.rs);
  `restart` is only "set the flag, quit". Before, Ctrl+Q with
  Preferences open only closed Preferences (UX gets better).
- S7 Linux: one restart block in `main` (release name, drop, exec);
  the started and the system language share one OnceLock; `Ordering`
  imported.
- S8 Core: `startup::language` and `integrity_ok` share `read_only`,
  so the language read now also waits for a writer (busy timeout).
- S9 Android: Restart learns from `finish_notice` whether the Undo
  commit failed (bool through `commit_undo` and
  `commit_pending_deletes`), no queue counting.
Skipped:
- Set RESTART only once the close succeeded: "succeeded" is the
  process ending, so the flag must exist before; the refusals stay.
- Android Restart via `Activity.recreate()`: the agent itself only
  offered it as a lead; a new process is what the approved design
  and the spec scenarios test.
- Android: two `set_locale` calls and two reads of the pick at start:
  needed (the phone's tag is read after the reset; `load_prefs`
  re-runs on reload).
- Inline `restart_needed`: a decision, stays in core with its test.
- `known_language` rewrite: same length, no gain.
- Drop `system_restores_the_apps_own_locale`: Kotlin can't run on the
  host, the source check is the only guard.
Suites: core 1742, android --lib 382, GTK 243/245 (Broadway suspend
tests, as on the base); clippy GTK + core and Android target clean.

## Step 6: hand-over
Artifacts (debug builds, 2026-12-09 21:39/21:40):
- Phone: `meditate-android/android/app/build/outputs/apk/debug/app-debug.apk`
  (`adb install -r ...`)
- Linux: `meditate-gtk/builddir/src/meditate`, run with
  `LOCALEDIR=meditate-gtk/builddir/po XDG_DATA_HOME=<scratch dir>`
  (the installed Flatpak has no catalogs until the next CI bundle).

Test steps (phone, FP5):
1. Preferences > Language: list shows System first, then the languages
   in their own names. Pick Deutsch: a row "Restart Meditate to use the
   new language" with Restart appears under the chooser.
2. Tap Restart: Meditate closes and opens again in German, Log dates
   and first weekday as before (phone region kept).
3. Pick System again: the row shows; Restart brings the phone's language.
4. Delete a Log session, then go to Preferences and Restart before the
   Undo snackbar goes: after the restart the session stays deleted.
Test steps (Linux):
5. Preferences > Language > Deutsch: a banner "Restart Meditate ..."
   with Restart appears at the top of Preferences. Click Restart: the
   window closes and opens again in German.
6. Pick System, Restart: back in the system language.

Commit message:
i18n: pick the app's language in Preferences

Both apps follow the system language or the one picked under
Preferences > Language (kept on this device, not synced). A new pick
offers a restart: a banner on Linux, a row on Android. Android keeps
the phone's region and regional formats.

The Flatpak manifest keeps the catalogs in the app: GitHub bundles
carry no Locale extension, so they shipped without translations.

Fixes #25

## Step-6 test (Claude, Linux off screen: Broadway + headless Firefox)
- Steps 5 and 6 passed: banner on picking Deutsch (and English), stored
  `de`; Restart with animations on re-execs the same process, which
  comes up in German; System stored as '', Restart back to English.
- Found: `dbus_connection()` after `run` logs a GLib CRITICAL (the app
  is unregistered; GLib already freed the name). L5 removed.
- Found outside the change: the German mode switch cuts "Box-Atmu..."
  at 360 px; added to #159 in OPEN-ISSUES.
- Janek (2026-12-09): restarting during a session is no scenario. And a
  data job greys the window with Preferences, so Restart can't be
  clicked then either: nothing refuses the quit. Removed
  `cancel_restart`, the close_request split in window/imp.rs, the
  failed-save hook in timer/imp.rs and their tests
  (`a_restart_refused_by_a_data_job_is_dropped`,
  `a_failed_save_drops_a_waiting_restart`, the Restart lines in
  `save_then_close_at_once`); new test
  `a_restart_with_preferences_open_quits` with its scenario.
- Step 7 (Ctrl+Q with Preferences open) dropped: inside the dialog
  Ctrl+Q fires no quit at all (Broadway test; the accel is untouched by
  this change), so `close_all` matters only to Restart. Its comment and
  S6 above overstated it.
- Steps 5 and 6 repeated on the rebuilt binary (21:49): restart into
  German, no CRITICAL in the log.
- Android steps 1 to 4 on the emulator (meditate-api33, 360 dp, MCP
  build): row "Starte Meditate neu ..." under the chooser after picking
  English; a Log delete with Undo still showing, then Neu starten: new
  process in English, Dec 4 shows 2 sessions instead of 3 (delete kept).
  Steps 1 to 3 had passed there before (3.5).
- Phone APK rebuilt after the emulator build (same path): 21:55, arm64.
  GTK binary 21:49.
