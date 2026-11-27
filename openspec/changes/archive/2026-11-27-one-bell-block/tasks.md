# Tasks: one-bell-block

Base: 0d02243 (core, gtk, android: one breath rule); suites on it 2026-11-27: core 1571 + integration green, GTK 185 green, Android 298 green

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (main.slint bell blocks)
- [x] 1 Understand (said back, Janek 2026-11-27: "go"; decisions in proposal.md)
- [x] 2 Propose (approved 2026-11-27, Janek: "ok")
- [x] 3 Build (GTK 187, Android 298, core unchanged; clippy GTK+core all-targets and CI clippy clean)
- [x] 4 Review (our reviewer and `/code-review`), then `/simplify` after the last review (6 rounds, the sixth with Janek's go; /simplify done)
- [x] 5 Specs, docs, list (check-specs green; REFACTORING: #314 #466 out, P6 row, #197 #414 #521 #524 updated, #526 deferred; OPEN-ISSUES: #525 found; .po references via update-translations.sh, no new or fuzzy entries, msgfmt clean)
- [x] 6 Verify and hand over (2026-11-27: core 1571 + integration, GTK 189, Android 298 green; clippy GTK+core all-targets and CI clippy clean; Android-target clippy not rerun, only a Rust comment changed in meditate-android since the last one, the APK build compiled the target; simulated runs above; no hardware behaviour in this change)
- [x] 7 Ship (specs merged, archived 2026-11-27, check-specs green)

## Review Focus
- The end bell follows the Setup mode: its block's slot is read at click time, its Type, sound and volume are those of the mode on screen, and a pick re-warms the end-bell preload as today.
- A missing Box Breath phase row: the chooser opens with the defaults, and the pick seeds the row (core's `edit_box_breath_phase`, existing tests).
- A failed read at refresh: the block shows the slot's defaults (`slot_bell_or_default`), as the start and end bell did; the phases kept their rows as they were (#502 note). Both are the same now: defaults.
- A failed save: `setting_saved` still says so and reloads Setup.
- Another language: no new strings; the msgids in `bell_rows.blp` are the ones `timer_view.blp` had.
- A device without vibration: the note under Type still shows in every block, the editor's too.
- Rotation and a Setup reload on Android: the bindings are the same properties as before, only moved into one component.

## 1. GTK
- [x] 1.1 `bell_rows.blp` (Type row with a declared `Adw.ToggleGroup`, Sound, Volume, Pattern revealers), registered in the gresource and POTFILES. `BellRows::new(sound_title)` loads it; `show(mode)` sets the choice and revealers without calling the save callback; `connect_signal(f)` gets the user's choice; the toggle shows the no-vibration note. Proofs: `a_bells_type_shows_the_rows_it_plays`, `showing_a_stored_type_saves_nothing` (run in `gtk::test_synced`). Expected: compile stub, FAIL, PASS.
- [x] 1.2 Setup: the six blocks are `BellRows` keyed by `SetupBell`, added to their expander (Preparation Time moved after the Starting Bell's rows). One wiring loop: Type saves `SlotEdit::signal_mode` for `key.slot(mode)`; Sound opens the chooser (BoxBreath category for phases, General otherwise); Pattern opens the vibrations chooser; a pick refreshes that block, the end bell also re-warms its preload. One refresh per block from `setup_slot_bell` plus the name subtitles. The four inner rows of the six blocks leave `timer_view.blp`; the expanders stay there with their names, titles and switches. The expanders' on/off switch saves in the same loop (`SlotEdit::on`; the end bell re-warms its preload); where each switch is shown from the store does not move. The six blocks' template children, `PhaseWidgets`, the three toggle builders, the two apply variants, `attach_revealer_row_click` calls per row and the stale "isn't ergonomic" comment go. The Cues toggle is declared in `timer_view.blp`. One `writable_app()` for the "loading writes nothing" closure where it still repeats. Existing tests rewritten to the new shape (`every_setup_bell_has_a_volume_row`, `the_cues_toggle_writes_nothing_while_it_loads`, `every_signal_choice_stays_selectable_without_vibration`).
- [x] 1.3 Interval-bell editor (`bells.rs`) builds its Type, Sound, Volume and Pattern rows with `BellRows`; its own snapshot save stays.

## 2. Android
- [x] 2.1 `SignalBody` in `main.slint`; PhaseCue goes; Starting Bell, End Bell, the phase `for` and the interval editor use it. `the_ui_uses_only_known_volume_slots` stays green.

## 3. Device
- [x] 3.1 GTK simulated run: every block switches Type, opens its choosers, keeps its volume; End Bell in two modes; editor of an interval bell.
- [x] 3.2 Emulator (screenshots, adb taps): the four Android blocks in each Type, in Russian; German skipped, no text changed.

## Decisions made while building
- Pre-build questions (fresh agent, 2026-11-27), answered from the files (my call):
  - The GTK editor's sound row keeps "Sound": every row keeps its app's current title.
  - Only the four inner rows move to `bell_rows.blp`; the six expanders stay in `timer_view.blp`.
  - The on/off switch's save joins the one loop; its display stays where it is today, so a failed read never shows an enabled phase as off.
  - The block's Type, revealers and subtitles show `setup_slot_bell`: the defaults when a read fails, nothing saved. A phase's Type kept its old value then; now it shows Sound.
  - The two widget tests need a display, like the rest of the GTK suite (AGENTS.md Commands); CI doesn't run the GTK crate.
- 1.1: both tests failed on the stub for the right reason (revealers and choice unchanged), pass with the code. They run on the house GTK test thread (`crate::gtk_test::run`); `gtk::test_synced` clashed with it.
- 1.2: `writable_app()` not added: after the rewrite the "loading writes nothing" check is in two places (`save_bell`, the Cues handler), each one line. `attach_revealer_row_click` moved into `BellRows::new`, since the editor's rows sit in revealers now too.
- 1.3 found on screen: a preferences group puts any non-row child (the revealers) below its card, so the editor's Sound, Volume and Pattern rows sat outside it. The editor's form is now a boxed `gtk::ListBox` inside the group, which looks the same and holds the revealers as rows.

## Simulated run 2026-11-27
- GTK (Xephyr 360x700, scratch data dir): Bells page looks as before; End Bell Type Vibration shows only Pattern and saves `timer_end_bell_signal_mode=vibration`; Box Breath's End Bell shows its own mode's value; Starting Bell switch on, Bell Sound pick (Gong) saved and shown, Preparation Time under the bell rows; a phase switch on seeds the rows, Type Both saved, its Sound opens the Box Breath category, its Pattern pick (Wave) saved and shown; interval-bell editor: rows inside the card, Both shows Pattern, Sound pick saved.
- Android (emulator, Russian): End Bell Sound/Vibration/Both, Starting Bell Vibration with Preparation Time under it, two phases in Vibration and Both, Inhale switched to Sound (saved: `in|1|sound`, `boxbreath_end_bell_signal_mode=both`), interval editor Sound and Both; "Звук" for phases, "Звук колокола" elsewhere, as before.

## Review round 1 (2026-11-27: our reviewer and /code-review)
- Reviewer 1 [IMPORTANT] Enter/Space on a revealer-wrapped Sound or Pattern row opened nothing (the editor's rows are new to this; the Setup rows had it before). Confirmed by a failing test; fixed in `attach_revealer_row_click` (the row's keyboard `activate` emits `activated`). Scenario added to the delta, test `enter_on_a_bells_sound_or_pattern_row_opens_it`.
- Reviewer 2 [MINOR] coverage is source-text for the Setup wiring: set aside, a refactor; the block itself has runtime tests.
- Reviewer 3 [MINOR] a phase without a stored row shows the slot default sound (the bowl) until the first pick seeds the row: set aside, the subtitle showed the same default before this change; changing `default_for` is a core behaviour change outside the proposal.
- /code-review 1 [IMPORTANT] the first keyboard fix only handled the inner row's `activate`; a real Enter goes to the list's wrapper row (checked in Xephyr: nothing opened). Fixed: the wrapper row takes focus and carries an Enter/Space shortcut that activates the row inside; the inner row gives up its Tab stop (a non-focusable wrapper made Tab skip the row, seen in Xephyr). Test rewritten to the wrapper's shortcut; Xephyr: Tab + Enter opens the chooser in the editor and on the Bells page.
- /code-review 2 [IMPORTANT] a shut revealer's list row left an empty strip with a line, hover and Tab stop (new in the editor; the Bells page had it before). Fixed: the wrapper row is hidden while shut and not activatable (`BellRows::add_to` fits it). Test `a_hidden_bell_row_leaves_no_strip`; the Bells page lost its old double lines too (seen in Xephyr). Setting the wrapper up from `notify::parent` crashed inside the list's insert (SIGSEGV in the test run), so `add_to` adds and then fits.
- /code-review 3 [nit] #197 now covers the editor too: its REFACTORING entry is updated in step 5.
- /code-review 4 [nit] `refresh_bell` reads the slot three times: set aside; one read would need the failed-read path (empty names and the toast) rebuilt by hand, for six local reads per page show. Noted under #524.
- /code-review 5, 6 [nit] stale PhaseCue comment and `cues_signal_toggle_host` in an Android comment: fixed.

## Review round 2 (2026-11-27: fix reviewer and /code-review, on the round 1 fixes)
- R2/CR [IMPORTANT] the focused wrapper row had no accessible name: it now carries the inner row's title as its label and an action row's subtitle as its description, kept in step on change (`speak_for`). Asserted in `enter_on_a_bells_sound_or_pattern_row_opens_it` (failed with `speak_for` removed).
- R2/CR [MINOR, pre-existing on the Bells page] the Volume wrapper was a dead extra Tab stop: the inner Volume row gives up its stop instead, the wrapper speaks for it. Xephyr: Tab goes Sound, Volume, slider, as the editor did on the base.
- R2 [MINOR] the scenario's test asserted only the revealers: `a_bells_type_shows_the_rows_it_plays` now checks the rows on screen in a list (a shut row's list row is gone); the separate strip test is folded into it. The Enter test checks Return, KP_Enter and space.
- CR [IMPORTANT] a failed save of a bell's Type toasted on the main page under the Bells page: `save_slot` anchors on the bell's expander (on the Bells page); this also covers the switch and picks, which had it before.
- CR [IMPORTANT] rows popped open without the slide (their list row was shown after the revealer had already jumped): `reveal` shows the list row first, the Volume revealer is set with Sound instead of bound to it. Xephyr with GTK_SLOWDOWN: Pattern caught mid-slide.
- CR [nit] `hide_if_shut` acted on any parent: only a `ListBoxRow` now.
- CR [nit] the editor's Type closure held its own toggle strongly (a cycle): weak now.
- CR [nit] after a failed read a phase showed default Type next to its kept switch: `refresh_bell` now leaves the Type as shown on a failed read, for every bell (the names still say the read failed). Changes my earlier call above: no defaults on a failed read.

## Review round 3 (2026-11-27: fix reviewer and /code-review, on the round 2 fixes)
- R3/CR [CRITICAL/IMPORTANT] `refresh_bell` keeping the Type on a failed read left an unsaved choice on screen after "Save failed" (a locked database fails the write and the reload's read), and one mode's End Bell Type next to another's volume: reverted to the slot's defaults on a failed read, as the session plays it and the Volume row shows (my first call; the round-2 nit is set aside: a phase can show its kept switch next to default rows after a failed read, saving nothing).
- R3/CR [CRITICAL, pre-existing] a failed Volume save toasted on the hidden main page: anchored on the bell's expander like `save_slot`.
- R3 [MINOR] the accessible-name test didn't prove the names follow a later subtitle: the test now sets the subtitles after `add_to` (as Setup does), so the Description is there only through the notify wiring. Exact values: gtk4-rs has no binding for `gtk_test_accessible_check_property`; set aside.
- R3 [MINOR] the slide fix has no host test (an unmapped revealer always jumps): set aside, checked in Xephyr with GTK_SLOWDOWN.
- R3 [part of 2] a failed read that only this read hits says nothing: set aside, pre-existing (`slot_bell_or_default` was silent before, the old start/end reads too); the readers returning Result are #502.
- CR [nit] the Cues handler saved Both on a toggle with no active choice: the early return is back.
- CR [nit] a screen reader may hear the wrapper and the inner row: unverified without Orca, set aside; the wrapper no longer gets an empty description (only an action row's subtitle).

## Review round 4 (2026-11-27: fix reviewer and /code-review, on the round 3 fixes)
- R4 [CRITICAL: TDD] the round-3 fixes had no failing test: source asserts added for `refresh_bell` showing `setup_slot_bell` (one `rows.show`), the Volume and `save_slot` anchors, and the Cues early return (in the existing source-test style; these paths need a database failure and a mapped page).
- R4 [IMPORTANT] a Volume flushed while the Bells page closes toasted on the page leaving: the expander anchors only while the Bells page is mapped, the view otherwise.
- R4 [MINOR] `subtitle()` is `Some("")` on a fresh row, so the description test passed without the notify wiring: empty subtitles are skipped, and the test asserts no description before the first subtitle (fails without the filter, checked).
- CR [nit] three stale comments (setup_boxbreath_phase_cues, timer_view.blp's Box Breath section, bell_rows.blp header): fixed.
- CR [nit] screen reader may hear wrapper and inner row: set aside again, unverified without Orca.
- CR [nit] a chooser opened after a failed read shows the defaults as current: set aside, pre-existing for the start and end bells; #502.
- CR [nit, rule "native pattern first"] the editor now uses the revealer rows instead of native rows with `set_visible`: set aside, decided and said back (one block in seven places, the slide as on the Bells page); the keyboard and screen-reader handling sits in `BellRows` once.
- CR [nit] a focused Sound or Pattern row hidden by a sync refresh drops focus: set aside, a sync changing the focused bell's Type while it is focused; the Bells page behaved so before.

## Review round 5 (2026-11-27: fix reviewer and /code-review, on the round 4 fixes; the last round without asking)
Janek 2026-11-27: "Fix all, round 6". Fixed:
- R5 [IMPORTANT, pre-existing] Preparation Time (switch and seconds), Interval Bells and "Cues during phases" anchor a failed save on the view: the toast lands on the main page under the Bells page. Fix: anchor on their own rows.
- R5/CR [MINOR] `bells_page.is_mapped()` is also false under a chooser: a Volume flushed by the chooser push toasts on the main page. Fix: test the window's navigation stack instead.
- CR [nit] `speak_for` keeps an old description when the subtitle turns empty: reset it instead.
- CR [nit] the block's Type saves Sound on a toggle with no active choice: early return as in the Cues handler.
Set aside:
- CR [pre-existing] a chooser opened after a failed read shows the defaults as current, now for phases too: #502.
- Round 5 fixes: the four switch handlers anchor on their own row; the Volume save anchors on the expander while the Bells page is in the window's stack (`bells_page_open`; Xephyr with a temporary print: open true, under a chooser true, after Back false, the level saved each time); `speak_for` resets the description when the subtitle empties (test fails without it); the block's Type saves nothing without an active choice (test fails without it). Source asserts for the anchors.
- Found while fixing, not in scope: the Session page's switches (stopwatch, keep awake, auto finish, label) anchor on the view too, with the same hidden toast. Into OPEN-ISSUES in step 5.

## Review round 6 (2026-11-27, Janek's go: fix reviewer PASS with minors, /code-review)
- R6 [MINOR] `bells_page_open` had only a source test: now `in_stack(page)`, tested with a real navigation view (`a_page_under_another_is_still_open`: pushed, under a chooser, popped).
- R6 [MINOR] the Preparation Time seconds can commit as the page closes: anchored like the Volume (`bells_page_anchor`).
- R6 [MINOR] the source assert's slice ran past its handler: takes the nearer end now.
- CR [IMPORTANT] a Volume flushed by a chooser push toasts on the Bells page under the chooser: rejected, that is the house rule in `post_toast` ("that page shows it also when the user only comes back to it, as when an editor pops"); the user sees it on the way back.
- CR [nit] the editor now has #197's revealer warnings too: #197 updated in step 5.
- CR [nit] `SetupBell::category` decides the chooser category in the shell: noted under #414's rest, which is that decision on Android.
- CR [pre-existing] the Session page switches: OPEN-ISSUES in step 5.
Minor only: no further round (review-rounds rule).

## /simplify (2026-11-27, four angles)
- Fixed (reuse + altitude): the "popped page" check moved into `db::post_toast` (`in_stack`): an anchor whose page has left its navigation stack toasts on the page in view. `bells_page_anchor` is gone; the Volume and Preparation seconds anchor on their rows again. Test moved to `db::tests::a_toast_follows_its_page_only_while_the_page_is_open`. Xephyr with a locked database: flipping a bell's Type shows "Save failed" on the Bells page and the Type springs back.
- Fixed: `show_no_vibration_note` uses `bell_rows::choice` (one parse); the stale "Vibration UI prototype" comment is gone.
- Deferred: #526 (Android volume range as a Slint global, -15 lines, needs an emulator check); the nested-list alternative for the revealer rows is written into #197's fix.
- Skipped: the editor's row clones under their old names (harmless, the closures clone anyway); six `bell_rows.ui` parses at startup (well under a millisecond each, a template class would be more code); `show()`'s second no-vibration note call (only if haptic can't change at runtime, unchecked).

## Hand-over
- Non-test lines vs base: +544 / -1201, net -657.
- APK (phone, arm64, debug): `meditate-android/android/app/build/outputs/apk/debug/app-debug.apk`, 21:46.
- Test steps (optional on the phone, already seen on the emulator): Setup > Bells: Starting Bell, End Bell, a Box Breath phase and an interval bell's editor each switch Type Sound / Vibration / Both and show Sound+Volume / Pattern / all three; the sound and pattern rows open their choosers.
- Commit message:

  gtk, android: one bell block

  Every bell (start, end, the four Box Breath phases, the interval-bell
  editor) shows the same Type, Sound, Volume and Pattern rows. Linux
  wrote them six times in the layout and six times in the code, Android
  four times; every change to them was made six or seven times.

  Linux loads one bell_rows.blp per bell, wired by one BellRows path
  that saves through core's slot writer. Its rows now open from the
  keyboard, speak to screen readers, leave no empty strip when hidden,
  and a failed save says so on the page in view. Android has one
  SignalBody component. REFACTORING #314, #466.
