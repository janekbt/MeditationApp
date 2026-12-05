# Tasks: android-bridges

Base: 061b8059; suites on it: meditate-core 1686, meditate-android 341, GTK 203, green (the run before 061b8059's commit, same tree, 2026-12-05).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint`
- [x] 1 Understand (said back; Janek "go" 2026-12-05; #534 message: both in one sentence)
- [x] 2 Propose (pre-build questions answered in Notes; strings.xml deletion approved; Janek "go" 2026-12-05)
- [x] 3 Build (core 1689, android 351, GTK 204; clippy CI form, GTK form and the Android target clean; emulator checked, see Notes)
- [x] 4 Review (two rounds: reviewer + `/code-review high`, then fix reviewer + `/code-review high`, minor only; /simplify applied)
- [x] 5 Specs, docs, list (check-specs green; REFACTORING: P13 row, eight hardware checks; OPEN-ISSUES: #445, #449, #450, #448, #534 out, FF/KK rows, two settled decisions out, #551 found; ARCHITECTURE: the JNI path)
- [x] 6 Verify and hand over (refactor package: hardware-only checks in REFACTORING.md; emulator checked twice, see Notes; non-test lines -533 vs base)
- [ ] 7 Ship (deltas merged into guided, bells, timer, presets; archived; waiting for Janek's go on the commit message)

## Review Focus
- Every bridge after #438: the same fallback value on failure as before (version "?", locale "en", time format "24", grouping "", first weekday 0, insets 0, keychain none); a Kotlin null string vs "" for each; a method whose class can't load; the class cache across an activity recreate (a global ref, not a local one).
- The native methods: called before Rust registered them (service started by a widget tap before `android_main`?), after an activity recreate (registered twice), from the sensor thread and the MediaPlayer callback thread.
- Bell volume: two bells on one stream, one ending first; a preview and a session bell; a bell as alarm and one as media at once; the app killed between saving and setting the step; prefs left by the previous release (no `keySet`) read by this one.
- Void-Controls: the sensor's timestamps (nanoseconds since boot) and a reset at each session start; the first reading.
- Picker: each target (guided, bell, folder, export, three CSV kinds) reaches its consumer after the rename; a pick left from the previous release's drop-file name.
- #534: a subfolder skipped in one scan and read in the next; a skipped folder inside a skipped folder; Linux permission-denied vs a vanished folder during the walk; the root unreadable stays "Folder not reachable".
- Notification: texts before the first payload, after an app language change, "Meditation complete" while the app's UI is gone.
- Another language: the #534 messages in German and Chinese at 360 px.

## Notes
- Built in the order T1-T4, T7, T5, T6 (my call: T5 and T6 need T7's native registration).
- T5: one wrong expected value fixed while building: a quieter bell left ringing after the loudest ended lowers the stream to its step (Kotlin's `live.maxOf` did that already); the hand-written test had said it stays.
- T5: Kotlin passes `raise`'s seven inputs as one IntArray: a JNI function with nine parameters trips clippy's `too_many_arguments`, and `#[allow]` is not allowed.
- T6: `a_short_turn_counts_nothing` passed against the stub (it asserts silence); mutation check (hold 500 to 300 ms) failed it, restored.
- T7: insets come as a FloatArray, Kotlin getters return null on failure (Rust holds the fallbacks), `voidControls` takes a Boolean, the system colours come from `MeditateScreen.systemColors` in one call; the source tests that pinned the old JNI text were moved onto the table (`kotlin.rs`) or dropped where the table test covers them.
- Pre-build questions (fresh agent, 2026-12-05), my calls:
  - #445: the copy thread finishes the instance that is current when it ends (a static reference set in `onCreate`), and a recreated instance whose pick already ended finishes at once; while the system picker is still open the recreated instance waits for its result as today. No pick is lost.
  - Bell volume: the commit before `setStreamVolume` stays (crash safety); only the first raise's two commits merge into one, and the refused-step fix-up stays.
  - #534: only access errors keep a subfolder's files (Linux: any `read_dir` error but NotFound; Android: any exception but `FileNotFoundException`); a vanished folder's files go missing as today.
  - #534: a quiet walk keeps the files without a message; a tapped refresh reports the folders. The refresh mark is left as today (the files are kept, so nothing is lost until the next tapped refresh).
  - #534 scope stays subfolders; single entries that fail inside a readable folder (Linux `file_type`/`metadata` errors and non-UTF-8 names, Android null id or name) go to OPEN-ISSUES as a bug found.
  - Picker rename: a pick landing across an app update is not carried over (the update kills the picker too).
  - Date formatter cache keyed by (locale, skeleton).
  - T8 (my call): the CSV targets keep their names ("import-meditate" ...); Kotlin reads the kind as the target after "import-", so nothing is mapped and the targets are listed once, and no drop file is renamed (nothing to carry across an update). No test: the drop files and their parsers are unchanged and covered.
  - T9: the channel description keeps its English wording; the six texts and their translations moved from `strings.xml` into the nine `.po` files; `values/strings.xml`'s comment updated.
  - Emulator (API 35, headless, 2026-12-05): startup with no JNI failure in the diagnostics log; the steps read at the first preview, not at startup; a preview raises media from 5 to 8 and Stop puts 5 back with the keys removed; a key press to 10 during a preview stays 10 after Stop; the running notification and its channel in the app's language (Russian) from Rust; pause and resume through the service; the service gone after Discard; a sound pick with the phone rotated while the system picker was open, and a 400 MB pick rotated while it copied: the picker closed both times and the import went on.
  - Not reachable on the emulator, so on the hardware list: #450 (a launcher with the widget), #448 (a provider failing the name query); #449's late pause can't be sent from outside (the service isn't exported), so its proof is the source rule; #534's message can't be triggered (no provider refusing a subfolder), so its proof is the translation test.
  - T11 (#442), done: the bell players in one slot map (`isIdleLocked` gone); the service's intents through one `send`, the launch intent once (`appLaunch`, also for the widget), `buildContentIntent` gone, one guard for every action reaching a stopped service; the import's dead `bytesPerFrame` check, the repeated SDK check and the `channels` alias gone, the resampler's frames kept across chunks; one `copyIn` and `MeditateDropFile.err` in the picker, `probeWith` moved to `MeditateGuidedImport`, the `probe` wrapper gone; `clearPassword` gone; the 48 roles listed once (`tonal_spot` and `SYSTEM_COLOR_NAMES` generated from `system_roles!`); a fixed accent's swatch computes only its light primary; the curves read at the first bell (`bell_levels`), read in place instead of cloned; the export result through core's `parse_import_result`; `sync_runner.rs` folded into `trigger_sync`; stale docs; `pauseAudio` and `startImport` lose their unused context.
  - T11, already done before this change: the walk's document ids (local-folder-job), application context in `MeditateGuided`'s listeners and no context held by the import thread, the `take_eos` doc, the string-array loop (now `Arg::Strs`).
  - T11, skipped: the media art stays 1024 px: it is drawn once per accent now, not each minute, and a smaller one may blur where the lock screen shows it large; `theme` stays `pub`: private, its Android-only functions warn as dead in host test builds; the theme test's own HSL conversion stays: an independent oracle (expected values never computed by the code under test); the passthrough chunk copy stays: the decoder buffer is released right after; the `alarm_volume` test helpers go with #432 (P16).
  - T11, open question for Janek: `@+id/widget_lotus` in `res/layout/widget_root.xml` is unused; that file is under `android/` (build environment), so not touched without his yes.
  - #450: id from the uuid's hash; a row without uuid falls back to its position (none exists today: files carry "guided:key").
  - Native methods registered in `android_main` before `audio::recover_alarm_volume`; registering again on recreate is harmless.

## Review round 1 (reviewer + `/code-review high`)
- Reviewer 1 (quiet walks say nothing about folders, the spec said every scan): spec reworded to the code, a tapped refresh reports (my call: a locked folder would otherwise be announced at every app start, while failed files are retried only on a tap); told at the hand-over.
- Reviewer 2 (cached date formatter keeps an old time zone): fixed, the formatter takes `cal`'s zone each call.
- Reviewer 3 (proposal and tasks claimed skipped work): reworded.
- Reviewer 4 (no Android test of the message choice): rejected, the Android UI has no host test runner and one would need a dependency (`Cargo.toml`); the choice is three branches over core's two counts, and GTK's test covers the same choice.
- Reviewer 5 (a gone subfolder reads as unreadable on Android): fixed, a missing child cursor is a gone folder (DocumentsProvider answers FileNotFoundException with no cursor).
- code-review 1 (an older copy closes a newer pick's screen): fixed, each fresh open numbers its pick and a copy closes only its own (`copied` starts at -1 so a restarted process closes nothing).
- code-review 2 (kept files still sent for a length read): fixed, test first (`an_unreadable_subfolder_keeps_its_files` now asserts the unread list; it failed).
- code-review 3 (a failed save still reports folders): fixed, test first (the failed-save case in `a_scan_with_unread_folders_counts_them`; it failed).
- code-review 4 (one failed registration leaves the rest unregistered, `voidFeed` would crash): natives registered one by one, Kotlin's `voidFeed`/`voidReset` in `runCatching`.
- code-review 5, 6 (docs: curves read at startup, "logged once"): fixed.

## Review round 2 (fix review + `/code-review high`)
- Fix reviewer: PASS. Its one finding rejected: a missing child cursor counts as a folder gone, though a provider process dying mid-walk gives one too; Android answers both with no cursor (a query of the folder itself too), the folder was listed by its parent a moment before, and a dying provider only hides the files until the next walk (stars and plays kept).
- Fix reviewer's note: Android's own storage provider likely lists an unreadable folder as empty instead of failing, so on internal storage or an SD card #534 may only show for cloud providers; behaviour there is as on the base. Goes to the hardware checks.
- code-review round 2, all nits, fixed, no further round (minor only): a failed call logs `Class.method`; an empty date from Kotlin falls back to English again; the Linux walk names a folder only while it still is one (gone, or replaced by a file: its files go missing); the chmod test returns early when run as root; the #450 note says the position fallback.

## /simplify (four angles), applied
- Reuse: `SessionTap::code` through `chip_index`; one `fixed_seed` for `swatch` and `accent_schemes`.
- Simplification: `system_schemes` can't fail any more (`Option`, its error test gone); `call_str` for the seven `String?` calls; the stale startup comment; `context_call` inlined; `Str | OptStr(Some)` one arm; duplicated Kotlin assertions kept once.
- Efficiency: `restoreSaved` returns before asking the audio system when nothing is saved; the activity borrowed instead of a new reference per call; the natives registered in one frame; the class's short name only on failure; each system colour name asked for once (79 of 94 are distinct).
- Altitude: the natives listed once (`methods!` with `=> fn`, `kotlin::natives()`); the notification texts on the start intent as named extras and three named Rust parameters, the channel made at START; the folder count set in `scan_done` next to the other reports (`Walk::skipped`); a `voidFeed` that can't be called stops the listener.
- Skipped: the bell-volume hold kept in Rust (would need two more natives, `lower` and `settled`, for the same split; the array order is named in the Kotlin comment and both sides sit in one change); the method-ID cache (microseconds per call, and the unchecked JNI call it needs); one loader for the curves inside `alarm_volume` (it has no app handle, and `bell_levels` is `levels`' only caller); a record tag in the scan drop (tested parser, minor); the empty-date filter (kept, code-review round 2 asked for it); `MeditateDropFile.err` in the import (it posts events only, a rule test keeps drop files out of it); the remaining Kotlin greps (#432, P16).
- After: core 1689, android 351, GTK 204 green; clippy CI form, GTK form and the Android target clean; APK built; emulator: no registration failure, Void-Controls pause face down and resume face up through Rust, the session channel in Russian from the start intent.

## Tasks
- [x] T1 `the_walk_names_a_subfolder_it_cannot_read` (core, a temp dir with a `chmod 000` subfolder): the walk returns the other files and the skipped prefix. FAIL first.
- [x] T2 `an_unreadable_subfolder_keeps_its_files` (core): a scan with a skipped prefix marks nothing under it missing. FAIL first.
- [x] T3 `a_scan_with_unread_folders_counts_them` (core): `ScanReport` carries files and folders. FAIL first.
- [x] T4 `the_scan_messages_count_folders_and_files` (GTK) and the Android message (Tr), new msgids in nine languages in both apps; Kotlin's walk reports a subfolder that threw (`a_scan_drop_names_the_folders_it_skipped`). GTK test written with its code: mutation check (folders branch dropped) failed, restored. The combined sentence reuses the existing "1 folder"/"1 file" count strings; Russian and Polish use "Не прочитано: ..." / "Nie odczytano: ..." so the counts keep their nominative. Emulator check in German: step 6.
- [x] T5 `the_users_step_comes_back_after_the_bell`, `a_step_the_user_moved_stays`, `a_crash_leftover_is_put_back_at_start`, `a_leftover_set_step_is_not_saved_as_the_users`, `an_output_change_takes_the_stream_over` (android, `alarm_volume.rs`): a pure decision function over (raised, taken over, last set, current, saved keys, route changed, wanted step); Kotlin asks it through a registered native method; the source tests of `alarm_volume.rs` that the function replaces go; `LEAD_RATE`/`LATE_MS` from core. FAIL first.
- [x] T6 `a_held_turn_counts_once`, `a_short_turn_counts_nothing`, `a_shake_needs_three_peaks_and_quiets_turns` (android, new `void_controls.rs`): the detector in Rust; Kotlin feeds readings through a registered native method and writes the returned tap. FAIL first.
- [x] T7 #438: `jni_call::Method` constants and `call`/`call_string`; every bridge one line over them; class cache; the JNI table test loops over the constants (each against its Kotlin `@JvmStatic fun`) and the source parser goes; system colours in one call; date formatter cached per skeleton. Behaviour pinned by the existing tests plus the table test, which must fail first for a deliberately wrong signature.
- [x] T8 Picker: CSV targets once, Kotlin no longer maps the kind (my call: no drop file renamed, so no new test; see Notes). Existing pick tests stay green; a test that each target's drop name is what Rust polls (source rule, Kotlin can't run on the host).
- [x] T9 `the_notification_texts_are_translated` (android): the notification texts travel from Rust with the start call; `strings.xml` (all `values*`) loses them. FAIL first.
- [x] T10 #445, #449, #450, #448 in Kotlin and `service.rs`; emulator checks for each (rotation during a pick, a late pause intent, widget reorder, a name query that fails).
- [x] T11 #442's list, item by item (see proposal and Notes: done, already done, skipped, `widget_lotus` open); `sync_runner.rs` folded.
