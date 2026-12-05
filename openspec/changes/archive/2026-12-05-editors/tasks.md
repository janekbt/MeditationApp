# Tasks: editors

Base: be7d836d; suites on it: meditate-core 1684, meditate-android 327, green (2026-12-05). GTK not run on the base; its first run (with T2's new test) had 200 green and the new one red.

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint`
- [x] 1 Understand (said back; Janek "go" 2026-12-05; #549: workaround + Slint PR)
- [x] 2 Propose (pre-build questions answered in Notes; Janek's go 2026-12-05, the Slint PR separate afterwards)
- [x] 3 Build (core 1685, android 338, GTK 201; three clippy forms clean; emulator checked)
- [x] 4 Review (five rounds: reviewer + `/code-review high`; round 5 minor only, fixed, no further round; /simplify next)
- [x] 5 Specs, docs, list (REFACTORING: P12 row ticked, #546's drop recorded, the `idle_hero_label_from_modes` notes, three hardware checks; OPEN-ISSUES: #477, #478, #517 out, #479 to "Checked and not kept", #549 narrowed to the text-entry rest, #550 parked, GG/LL rows; check-specs green)
- [x] 6 Verify and hand over (refactor package: hardware-only checks in REFACTORING.md; emulator re-checked after the reviews; Linux by a widget test)
- [x] 7 Ship (deltas merged into setup, log, vibration, text-input; archived; check-specs green; Janek "go" on the commit message 2026-12-05)

## Review Focus
- Start's gate in a start bar while a Guided file opens, after a mode switch, after a preset applies, after a widget start of a 0 min preset.
- Linux: Start's sensitivity after every input that changes it (mode, length spin, Stopwatch, file pick, file read ending, a preset), and while a session runs (Setup insensitive anyway).
- Custom Time opened from Setup and from Edit Session, Set and Cancel each; a 0:00 refused in both.
- Edit Session: a picker opened twice with Cancel between, OK after a cancelled pick, Back with each picker open, Back in the time picker's keyboard mode (known gap, see proposal), a picker closed by a tap beside it.
- Vibration editor: open on a bundled and on an own pattern, Line and Bar, a drag in each, a cancelled drag, Duration and Points typed and tapped, Save, Cancel; no double rebuild on open.
- Another language: the Date row in German and Chinese; "Hours"/"Minutes" in all nine.

## Notes
- Pre-build questions (fresh agent, 2026-12-05), my calls:
  - #549: no flag of our own: PopupWindow's `is-open` (Slint 1.18.1) says whether a picker is open, so a picker the library closed by itself (a tap beside it, the time picker's Cancel) leaves nothing stale; the proposal's second gap is gone.
  - The date picker's typed-date mode has the same gap as the time picker's keyboard mode (the focus sits in its field).
  - #479 is "plausible": checked on the emulator first. If the picker already opens on the session every time, #479 leaves the list as not reproduced and T7's re-seed part becomes a test of that only; otherwise the re-seed writes another date (time) into `date` (`time`) and then the session's before `show()`, as the library's private `current_*` only follow a change.
  - Linux Space, media key or widget at 0:00 stay silent, as today; the greyed Start says it.

- #546 dropped (Janek, 2026-12-05): the x-axis labels need the plot's width in pixels to thin out overlapping labels, so the size report stays anyway, and Bar mode fits a stretched plot only if its outer bars or dots move by up to 14 px. The curve stays built in pixels; T11 keeps the #471 cleanups (the dead height handler, one inset from Rust).
- #459's "mode as a Slint enum": three named properties (`timer-mode`, `guided-mode`, `breath-mode`) over the toggle's index instead; the Material toggle binds an int, and no comparison by number is left elsewhere (my call).
- #454's "one commit per tap": StepperRow's -/+ still commit before stepping and on focus loss, but `commit-text` calls `edited` only on a change, so Rust hears one change per tap; left as is (my call).
- #549's re-check: Slint 1.18.1 has PopupWindow `is-open`, so Back asks the pickers themselves.

## Tasks
- [x] T1 `start_needs_something_to_count` (new, core): `SessionShape::can_start(mode, stopwatch_on, target_secs, file_ready)`; Timer 0:00 off, Stopwatch on, Box Breath likewise, Guided without file or opening off, Guided with a 0 s file on. FAIL first.
- [x] T2 `an_empty_guided_file_says_playback_failed` (new, GTK) and GTK Start's sensitivity from `can_start` at every input; new msgid "Couldn't start playback", nine languages via `build-aux/update-translations.sh`. FAIL first.
- [x] T3 `start_is_gated_by_core` (new, source): Slint's `start-enabled` asks core through a `pure callback can-start(..)` over its inputs (so every start bar follows without Rust refreshing it); the mode by name (`timer-mode`, `guided-mode`, `breath-mode`), no other `setup-mode == <number>` left. FAIL first.
- [x] T4 `edit_save_follows_core` (new, source): Save's `action-enabled` asks core through `pure callback edit-can-save(..)`, answered with `log_edit_duration_secs(..).is_some()`. FAIL first.
- [x] T5 `edit_date_row_uses_the_apps_date` (new, source: the phone's date format comes over JNI, not on the host): the Date row binds a `pure callback render-date(Date)`, and Rust answers with `short_date(d, true)`, the Log's date with year. FAIL first; emulator screenshot in German.
- [x] T6 `edit_save_lets_go_of_the_note_first` (new, source): Save calls `let-go()` before `edit-save-tap()`. FAIL first.
- [x] T7 `back_closes_an_open_picker` (new, source): after `show()` the focus returns to the window; Back closes an open picker (`is-open`) before the page stack. FAIL first. #479 checked on the emulator first: not reproduced (the picker opens on the session after a cancelled pick), so no re-seed; its scenario is MANUAL.
- [x] T8 `custom_time_is_routed_by_rust` (new, source): Custom Time's Set through one `duration-set(h, m)` that Rust routes (Setup or Edit Session), the dialog's hour limit from Rust; existing Custom Time tests stay green.
- [x] T9 `a_cancelled_touch_ends_the_drag` (new, source): the plot's `cancel` ends the drag like `up`. FAIL first.
- [x] T10 `the_vibration_editor_hears_only_the_user` (new, source) #454: the two steppers use `edited`, the two `changed` bridges, the `row_count() != n` guard and Save's manual calls go; `save_keeps_typed_duration_and_points`-style tests stay green. Emulator: one rebuild on open (log line count).
- [x] T11 `the_vibration_plot_takes_its_inset_from_rust` (new, source; #471 plot, #546 dropped): `ve-pad` seeded from `VE_PLOT_PAD`, used by the gridlines, dots and y labels; the dead `changed height` goes. Emulator: Line, Bar, drag.
- [x] T12 `editor_limits_come_from_core` (new, source) #471 limits: Prep, lead-in and Points minimum seeded from core like `bb-phase-max`. Existing limit tests stay green.
- [x] T13 `custom_time_fields_are_named` (new, source + po): `name: @tr("Hours")`/`@tr("Minutes")` on Custom Time's VerticalSpinBoxes (their `accessible-label`), nine translations from GTK's po. FAIL first.
- [x] T14 Emulator (MCP build): every scenario above that runs there; screenshots of the Date row in German.
- [x] T15 Docs: REFACTORING (P12 row and items), OPEN-ISSUES (#478, #479, #549, #477, #517 out, #550 parked, GG and LL rows), check-specs.

## Build notes
- T1 failed against a stub (`false`), then passed. Core 1685.
- T2 failed (no message, no core gate), then passed; Start's sensitivity is refreshed where the Duration row and the hero refresh (every length, Stopwatch, mode and file change). GTK msgid "Couldn't start playback" in nine languages from "Couldn't start playback: {error}". GTK 201.
- T3-T9, T12, T13 failed for the right reason first, then passed. Older tests moved to the new shape, none weakened: `setup_rows_are_shared_by_every_mode`, `an_auto_finished_session_is_saved_with_undo` (named modes), `log_edit_duration_comes_from_core` (Save's gate), `every_page_close_lets_go_of_focus` (pickers let go after showing), `log_edits_keep_long_sessions_and_follow_label_changes` (hours limit from Rust), `vibration_save_applies_typed_duration_and_points_first` (commit calls `edited` at once), `the_bluetooth_group_holds_the_lead_in`, `the_time_dialogs_are_number_fields` (seeded limits), the `write_breathing` check (`on_duration_set`).
- Android 338; clippy clean for the Android target, the host (`--lib --tests -D warnings`) and GTK (`--all-targets -D warnings`).
- T14 emulator (MCP build, Russian): Start on at 10 min and with a Guided file; Custom Time from Setup (00:10 -> 00:11) and from Edit Session (0 h 3 min there, Setup kept 00:11), its fields named "Часы" and "Минуты"; Edit Session's Date row "4 дек. 2026 г."; Back with the date picker and with the time picker open closed only the picker, the app stayed in front; #479 not reproduced; a note typed with the keyboard up ("ruhig") saved by Save; vibration editor: Duration 20 -> 5 clamped Points 7 -> 5 and resampled the curve, Points stops at 3, a drag puts the dot on the 100% line, Bar mode as before. Not reached: a half-typed word with the suggestion bar (adb types committed text), the cancelled drag's visible effect (adb's CANCEL left nothing to see), Linux (GTK build not run; source tests only).

## Review round 1 (reviewer + `/code-review high`)
- Reviewer: spec PASS, quality PASS with three minor comment findings, all fixed: the stale `changed ve-points` comment on the Duration handler, the Edit Session time-row comment moved back above `on_render_time`, `ui_code()`'s doc comment back above it.
- `/code-review high`, six findings, none important:
  - C1 (pre_existing): Back in a picker's text-entry mode still sends the app away: the known gap in the proposal; #549 stays open on the list for that remainder until the Slint fix.
  - C2 (nit, fixed): a tap on - or + with a typed number pending fired `edited` twice, so the vibration curve resampled twice (old->typed->typed+1, a different shape than old->final). StepperRow's -/+ now take the typed number and the step as one change, one `edited`, and write the stepped number into the field at once, so the later focus-out commit finds nothing. Test `a_stepper_tap_is_one_change`; `interval_editor_numbers_are_typeable_and_jitter_is_explained` counts the new form.
  - C3 (nit, fixed): opening a pattern no longer clamped Points to its length's cap (the removed echo did). `ve_clamp_points` runs on open and on a Duration change. Test `an_opened_pattern_keeps_the_points_cap`.
  - C4, C5 (nits): the same comment findings as the reviewer's; fixed.
  - C6 (nit, fixed): T3, T4, T13 and the proposal's Impact described the planned form, not the built one.
- Android 340; Android-target clippy clean. C2 and C3 change behaviour: round 2 reviews them.

## Review round 2 (fix review + `/code-review high`)
- Reviewer: PASS, no findings (C2's deferred focus-out commit, every StepperRow and RevealStepper caller, taps at a limit, C3's order on open and on Duration).
- D1 (code-review, important, fixed): C3's clamp on open rounded a graded curve to 0/100% on a phone without amplitude control, against #139 (stored points load unrounded); a Save would then sync the rounded curve. `ve_clamp_points(.., round)`: unrounded on open, rounded only for the user's Duration change. Test `an_opened_pattern_keeps_the_points_cap`, scenario reworded.
- D2 (code-review, pre_existing): the picker text-entry gap; known, #549 stays open on it.
- D3 (code-review, pre_existing, fixed): Android said "Couldn't start playback" for Space, a media key or the widget in Guided without a file; Linux says nothing. Now only a chosen 0 s file says it, in both apps. Test `a_guided_start_without_a_file_says_nothing`, scenario added to the setup delta.
- D4 (code-review, nit, fixed): the s/min unit switch also fired `edited` twice for a typed number; it takes the text and reports once. In `a_stepper_tap_is_one_change`.
- D5 (code-review, nit, rejected): a 0 s Guided file whose Local Folder file is gone says "Couldn't start playback" on Linux, not the missing-file message. Android says the same for it (its missing-file check runs only for a playable file); both apps agree, and a file of 0 s can't play anyway.
- Android 341; Android-target clippy clean. D1, D3 and D4 change behaviour: round 3 reviews them.

## Review round 3 (fix review + `/code-review high`)
- Reviewer: PASS, no behaviour findings; two tests too loose, tightened: `an_opened_pattern_keeps_the_points_cap` now checks the clamp's unrounded branch, GTK's `an_empty_guided_file_says_playback_failed` the `if pick.is_some()` guard (no file says nothing).
- E1 (code-review, important, fixed): with the note focused, a date or time pick gave the focus back to the note on close (a popup restores the focus it was shown from), so the keyboard came back; T7 had moved the let-go after `show()`. Now `let-go()` before and after `show()`. In `back_closes_an_open_picker`; emulator check in step 6.
- E2 (code-review, pre_existing): the picker text-entry gap again; known, #549 stays open on it.
- E3 (code-review, pre_existing, fixed): a pattern of 1290 ms opened with the cap of 1.29 s while showing and saving 1.2 s; the cap now comes from the tenths shown, as a Duration change computes it. In `an_opened_pattern_keeps_the_points_cap`.
- E4 (code-review, nit, fixed): an unseeded date rendered as 1 Jan 1970; it renders empty. In `edit_date_row_uses_the_apps_date`.
- Android 341, GTK 201; Android-target clippy clean. E1, E3 and E4 change behaviour: round 4 reviews them.

## Review round 4 (fix review + `/code-review high`)
- Reviewer: PASS, no findings (traced show_popup/close_popup_impl: both let-go calls are needed).
- G1 (code-review, pre_existing): the picker text-entry gap; known, #549 stays open on it.
- G2 (code-review, pre_existing, fixed) and G3 (nit, fixed): the phone's Custom Time capped an edited session's hours at the hours being edited, so a 30 h session lowered to 25 h couldn't go back to 30 (Linux caps at the stored length), and the 23/#5 rule was written in each app. Core `format::duration_hours_max(original)`, used by both dialogs of both apps. Tests `custom_time_keeps_an_edited_sessions_hours` (core, failed first), the updated `log_edits_keep_long_sessions_and_follow_label_changes`, and GTK `custom_time_takes_its_hours_limit_from_core` (written with its code, not seen failing first). Scenario in the log delta.
- G4 (code-review, nit, accepted for Janek): with a picker open, a hardware keyboard or switch access no longer reaches the picker's controls, since the focus goes back to the window so Back works. Part of the #549 workaround; goes with the known gap until the Slint fix.
- Core 1686, Android 341, GTK 202; clippy clean in all three forms. G2 changes behaviour in both apps: round 5 (the last allowed) reviews it.

## Review round 5 (fix review + `/code-review high`)
- Reviewer: PASS, no findings (every caller of `duration_hours_max`, new, crash-recovered and over-long sessions, both apps).
- `/code-review`, minor only, all fixed, so no further round:
  - H1 (nit): GTK's edit dialog gave a corrupt (negative or over-u32) length a limit of u32::MAX hours while its Save rule treated it as new; it now passes the same `original_secs` its Save uses. `custom_time_takes_its_hours_limit_from_core` moved to that form first and failed, then passed (the fail-first G2's test lacked).
  - H2 (nit): `ve_clamp_points` repeated `ve_resample`'s body; `ve_resample(.., round)` now holds both, the clamp calls it.
  - H3 (nit): `dialog-hours-max` had a literal 23 in Slint; no default now, Rust sets it from core on every open.
  - H4 (nit): the proposal's Impact listed neither `duration_hours_max` nor GTK `log/imp.rs`; updated.
  - H5 (pre_existing): the "Back with a picker open" scenario now names the text-entry gap.
- Core 1686, Android 341, GTK 202; clippy clean in all three forms.

## /simplify (four angles, after round 5)
- Done:
  - GTK's hero takes its length from `setup_target_secs` with core's `idle_hero_label`; `format::idle_hero_label_from_modes` (its only caller) is deleted: one per-mode length pick.
  - `can_start` for Timer and Box Breath is `SessionShape::new(..).is_some()`, one "nothing to count" rule.
  - Custom Time: `DURATION_FOR_EDIT` and `edit-duration-tap` are gone; one `duration-tap`, and Rust asks `edit-session-page` (Edit Session covers the app while open, so it is the opener then).
  - `edit_original(secs)` turns "0 is a new session" into `Option` once (Save's gate, the hours limit); `naive_date(&Date)` once (the Date row, Save).
  - StepperRow's - and + call one `step(delta)`.
  - `ve-pad` and `dialog-hours-max` have no Slint default (Rust always sets them).
  - The double `let-go()` around a picker's `show()` has a comment on why both are needed.
  - The core test sits after the module's `use` lines.
- Skipped:
  - "No shape but a file was chosen" as a core reason enum (altitude): the apps pass whether a file was chosen, which is input, not a rule; core already says a 0 s file keeps Start on; an enum would add core API for one message.
  - A Slint `SetupMode` enum (altitude): Material's ModeToggle binds an int index; the int stays the wire form, the names are read once (my call in Notes).
  - The JNI date format at startup and GTK's repeated `refresh_start_sensitive` (efficiency): a call or a few borrows once per input, nothing on a tick; the source test pins both GTK refresh points on purpose.
- Core 1686, Android 341, GTK 202; clippy clean in all three forms.

## Verify (step 6)
- Suites: core 1686, Android 341, GTK 202, all green; clippy clean for the Android target, the host (`--lib --tests -D warnings`) and GTK (`--all-targets -D warnings`); check-specs green.
- Non-test lines against the base: +35 (core -6, GTK +2, Android ui.rs +43, main.slint -4): core's start, save and hours rules that Android now asks for, the limits seeded from core, the vibration resample and clamp.
- Emulator after the reviews (MCP build 12:31, Russian): a note typed with the keyboard up, then the date picker's OK, and Back in the time picker: the keyboard stays down, Edit Session stays, the app in front; Custom Time from Edit Session (one `duration-tap`) wrote Edit Session's pair and left Setup alone; the interval editor's Time: "12" typed, then +: 13, and it stays 13 after the field lets go.
- Linux: the app can't be driven off screen here (GTK 4 under Broadway has no AT-SPI, and Janek's screen stays untouched), so the Start gate got a real widget test instead: `start_greys_when_there_is_nothing_to_start` builds the Timer page and checks Start at 0:00, with Stopwatch, at 1 min and in Guided without a file; it failed with Start forced on, then passed. GTK 203.
- APK: meditate-android/android/app/build/outputs/apk/debug/app-debug.apk is the MCP emulator build (not for a phone).

## Proposed commit message
android, gtk: editors (P12 part 3)

Start's gate, Edit Session's Save and Custom Time's hours limit are
core's, in both apps: Linux greys Start when there is nothing to start
and says "Couldn't start playback" for a Guided file of 0 s. Edit
Session shows the phone's date, saves the word being typed, keeps the
keyboard down after a pick, and Back closes an open date or time picker
(left: a picker's text entry, #549). The vibration editor hears only
the user's changes, opens a pattern within its length's cap and ends a
cancelled drag; its limits come from core. Custom Time's fields are
named.

REFACTORING #454, #459, #469, #471 (editor half); #546 dropped.
OPEN-ISSUES #477, #478, #517, #549 (touch half); #479 not reproduced.
