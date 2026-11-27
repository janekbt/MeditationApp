# Tasks: one-bell-address

Base: d50d107 (gtk, android: the ring's faint track is one even shade); suites on it 2026-11-13: core 1572 green, Android 296 green, GTK 182 green

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (Android chooser glue in ui.rs/app.rs)
- [x] 1 Understand (P6 split in three, bells first; said back, Janek: "Go"; decisions in proposal.md)
- [x] 2 Propose (approved 2026-11-13, Janek: "Go")
- [x] 3 Build (core 1582, GTK 184, Android 297 green; clippy GTK+core all-targets, CI clippy and Android-target clippy clean)
- [x] 4 Review (our reviewer and `/code-review`), then `/simplify` after the last review (2 rounds, /simplify done)
- [x] 5 Specs, docs, list (check-specs green; REFACTORING: #281 #282 #284 #354 gone, #414 and #289 rests, P6 row, #521 deferred; OPEN-ISSUES: #422 gone, #365 "Missing" half; ARCHITECTURE: effective_signal_mode)
- [x] 6 Verify and hand over (2026-11-27: simulated run in both apps, Janek on the FP5: "beide tests bestanden")
- [x] 7 Ship (specs merged, archived 2026-11-27, check-specs green)

## Review Focus
- An old preset from the last release (phase words "holdin", kinds "fixed_from_start") -> "A preset from the last release".
- A preset synced from a newer version with an unknown value -> "A preset from a newer version names an unknown bell kind"; and its bells -> "A bell is edited while a synced preset can't be read".
- A garbage signal-mode setting in the database, then "Save current setup": the snapshot stores Sound (Both for the cues), as the session would play it. Today it copies the garbage. No scenario: it only arises from a damaged row; covered by a core unit test in 1.4.
- A missing Box Breath phase row: the slot reads as off with bowl and pulse, as today; the chooser still opens on bowl/pulse and the BoxBreath category -> unit test in 1.2.
- Session vs Timer: the starting bell only in Timer; the end bell per mode and not in stopwatch -> existing `starting_bell_cue_from_db`/`end_bell_cue_from_db` tests stay green unchanged.
- A preset with an empty sound id: apply still writes no sound -> existing preset tests; one added in 1.3.
- A second device: the new bell's one insert event carries the volume (payload already does) -> "A new bell with a changed volume".
- Another language: two new strings, nine translations each app.
- A failed read during the chooser open (Android): the chooser opens on the default as today; not changed here.

## 1. Core
- [x] 1.1 Key constants in `settings_keys` for starting bell active/sound/pattern/signal mode, interval bells active, Box Breath cues active; replace every bare string in core, GTK and Android (grep `"starting_bell_`, `"interval_bells_active"`, `"boxbreath_cues_active"`). Pure refactor, suites stay green.
- [x] 1.2 One reader and writer per `BellSlot` (sound, pattern, signal mode, volume, on/off), fallible, with today's defaults and the missing-phase rule; `bell_volume::{read, write, sound_uuid}`, `starting_bell_cue_from_db`, `end_bell_cue_from_db`, `read_volume` go through it. Proof: `every_slot_reads_what_it_writes` (core unit test: each slot written then read; a missing phase row reads off/bowl/pulse). Expected: compile stub, FAIL, PASS.
- [x] 1.3 `snapshot` and `apply` use the slot reader/writer; `snapshot` reads label, Keep Screen Awake and Auto-Finish through fallible readers (add `try_` variants where missing). Existing `a_setup_whose_bells_cannot_be_read_is_not_saved` and preset tests stay green; add a case: an empty sound id is not written.
- [x] 1.4 #282: typed `SignalMode`, `IntervalBellKind`, `BoxBreathPhaseId` in the preset structs with serde names matching today's words. Proofs: `stored_presets_read_and_write_the_same_words` (literal JSON in, same JSON out), `a_preset_with_an_unknown_entry_is_not_applied`. Snapshot of a garbage signal-mode setting stores Sound/Both (unit test). `format::preset_subtitle_parts` and `active_presets` follow.
- [x] 1.5 `rung_by_a_preset`: a preset of the mode that fails to read counts as ringing every bell. Proof: `an_unreadable_preset_keeps_every_bell`.
- [x] 1.6 #354: `insert_interval_bell(.., volume) -> uuid` in one write; `IntervalBell::new_default()`; one ordered kind list in core used by GTK's ComboRow and Android's `ie-kind` index. Proofs: `a_new_bell_with_its_volume_is_one_change`, `a_readded_preset_bell_is_one_change`. Update the ~30 test call sites.
- [x] 1.7 #284: keyed sound-name lookup (`find_bell_sound` behind a name query); `resolve_sound_name`/`resolve_pattern_name`/`phase_cue_names` return `Result`. Proof: `a_name_read_that_fails_is_an_error`.
- [x] 1.8 #289 smaller ones (list in proposal). Pure refactor, suites stay green.

## 2. GTK
- [x] 2.1 `timer/imp.rs`, `sound.rs`, `bells.rs` use the slot reader/writer and key constants; drop the dead "bowl" read (`_starting_bell_sound_legacy`).
- [x] 2.2 Unreadable preset: `an_unreadable_preset_says_so` (FAIL: today the tap returns silently), then the toast.
- [x] 2.3 Unreadable library: `an_unreadable_sound_library_says_so_once` (FAIL: today "Missing"), then empty names and one toast per refresh, Interval Bells list, bell edit page and Setup rows.
- [x] 2.4 New bell through `insert_interval_bell(.., volume)`, no look-up; kind list from core.
- [x] 2.5 Two strings in `po/` via `build-aux/update-translations.sh`, nine translations; `cargo test -p meditate i18n::`; `msgfmt --check`.

## 3. Android
- [x] 3.1 `ChooserTarget::{Bell(BellSlot), IntervalEditor}`; one `open_bell_chooser`, one `open_pattern_chooser`, one pick arm each, through core's slot reader/writer; `chooser_bell_volume` and `app::volume_slot` collapse into the slot. Existing chooser tests stay green; category (BoxBreath for phases) kept.
- [x] 3.2 Unreadable preset: `an_unreadable_preset_says_so` (FAIL: today "Save failed"), then the message.
- [x] 3.3 Unreadable library: `an_unreadable_sound_library_says_so_once`, then empty names and one message per refresh.
- [x] 3.4 #422: `a_new_bell_with_a_changed_volume_is_saved_once` (FAIL or proven existing), then the editor Save inserts with its volume, no find/update.
- [x] 3.5 Two strings in `lang/*/meditate-android.po`, nine languages; `msgfmt --check`.

## 4. Device
- [x] 4.1 Debug APK and GTK build; test steps for choosers, Setup rows, presets, a new bell.

## Notes
- Minor rulings marked "(my call)" are in proposal.md, Decisions.
- Pre-build questions (fresh agent, 2026-11-13), answered (my calls): `apply` keeps taking a parsed config, the JSON read returns its own error; unknown fields stay ignored; serde names per variant with explicit `rename` ("holdin", not "hold_in"); session start keeps its default fallback; the slot reader is raw, the Timer/stopwatch gates stay in the cue readers; any unparsable Timer preset protects every bell; `insert_interval_bell(db, &IntervalBell) -> uuid` mints the uuid, the preset re-add uses the private `insert_bell` with its own uuid and volume in one write; an out-of-range kind index gives the default kind; `phase_cue_names` returns `Result<Option<..>>`, an empty id still gives "Missing"; Android messages via `show_notice` with `Tr` texts in main.slint; one GTK message per page refresh.
- 1.2: `every_slot_reads_what_it_writes` and `an_unset_slot_reads_the_defaults` failed on the stub, pass. An end bell switched on is not written when unset (on is its default), so no key appears; my first assertion expected one and was wrong.
- 1.3: label, Keep Screen Awake and Auto-Finish were already read fallibly inside `snapshot` (by key); left as they are, no new `try_` readers needed. `a_preset_without_a_sound_keeps_the_slot_sound` passed at once (existing behaviour); a mutation that writes the empty sound makes it fail.
- 1.4: `stored_presets_read_and_write_the_same_words` passed at once (it guards the words, which the String fields kept); `a_preset_with_an_unknown_entry_is_not_applied` failed, passes. `a_damaged_signal_setting_is_saved_as_it_plays` was written after the snapshot change (code before test; the snapshot change came with the slot reader), it would fail on the base, which copied "loud". `format::preset_subtitle_parts` no longer needs its skip for unreadable kinds.
- 1.5: `an_unreadable_preset_keeps_every_bell` failed, passes.
- 1.6: `a_new_bell_with_its_volume_is_one_change` failed on the stub (volume dropped), passes. `a_readded_preset_bell_is_one_change` was written after the apply change; on the base the re-add was an insert plus an update, two events for the bell. A re-added preset bell gets a new uuid as before (not the preset's: the old row's uuid may carry a delete). The kind index moved from Android's `app.rs` (`bell_kind_index`/`bell_kind_from_index`, their two tests moved with it) to `IntervalBellKind::{ALL, index, from_index}`; GTK's ComboRow uses it too.
- 3.4: `a_new_bell_with_a_changed_volume_is_saved_once` (source test, ui.rs runs only on the phone) failed, passes; the editor's Save builds one `IntervalBell` from the original or `new_default()`. The create tap fills the editor from `new_default()`; `the_interval_editor_takes_cores_values` now checks for it. Removed an unused test closure (`body`, a warning on the base).
- 1.7: `a_name_read_that_fails_is_an_error` written with the new signatures (the base had none returning an error, so it could not compile there); `find_bell_sound` is `pub(crate)` for the keyed lookup.
- 2.2: `an_unreadable_preset_says_so` (GTK) failed, passes; the message shows on the page in view (`show_in_view`).
- 2.3: `an_unreadable_sound_library_says_so_once` (GTK source test) was written after the code; it fails on the base (no `library_read`). "Once": every failed row posts the same toast, which replaces itself. Setup's starting/end rows read their names through `slot_bell` (`slot_names`), replacing the key-based `lookup_*_name_for_setting`.
- 3.1: `ChooserTarget::{Bell(BellSlot), IntervalEditor}`; `open_bell_chooser`/`open_pattern_chooser` read the tick through core's slot reader, the picks write through `write_slot` (core's `edit_slot_bell`); the phase tag maps through `app::bell_slot` (was `volume_slot`), so `bb_phase`, `bb_phase_uuids` and `write_bb_phase` are gone; `chooser_bell_volume` reads core's `bell_volume::read`. The Setup toggles and Sound/Vibration/Both of the starting and end bell and of the phases write through `write_slot` too. Kept: `bell_chooser_current` and `BELL_CHOOSER_CATEGORY` (the import path and `finish_import` read them; deriving them is #414's "also derivable" bullet, left in REFACTORING).
- 2.1: GTK's starting/end switches and both choosers read and write through core's slot (`edit_slot_bell`, `slot_sound`, `slot_pattern`); `sound::preload_end_bell` reads the slot. The GTK Sound/Vibration/Both toggle builders still take a key: they are #314's rewrite (part 3).
- 1.8 (#289): `Channels`/`channel_allowed` folded into `effective_signal_mode` (their three tests became `a_bell_fires_only_what_both_gates_allow`); `ringing_jitter` builds its literal once; the dead store is gone (a do-while loop); `display` dropped from `session_bells_from_db`/`build_active_bells` (`FixedFromEnd` already skips without an end); `interval_bells_on` shared by the session and `bells_summary`, whose phase test uses `cue_for`; `same_settings` compares without cloning; `StarVisualState` and `default_starred_on_save` gone; the second clamp and `gain_over` in `bell_volume` gone. Not done (my call, shown to Janek): `ModeSetupVisibility`'s eight fields stay (each names one row's decision; three booleans would move the row rules into both apps); `edit_interval_bell`'s two clones stay (converting by reference moves the clones to the two list paths); the two summaries still read the stopwatch flag each (merging changes both apps' call sites and the summary tests for one settings read).
- 2.5/3.5: "Sounds and patterns can't be read" and "This preset can't be read" in nine languages, both apps; `msgfmt --check` passes (the Android files' header warnings are from before).

## Review round 1 (2026-11-13: reviewer agent + /code-review high)
Fixed:
- F1 (code-review): `edit_slot_bell` skipped a field whose new value equalled the decoded default, so picking the bowl where nothing was stored wrote nothing and a peer's older pick could replace it. Now a `SlotEdit` names the fields to set and each named field is written (raw-equal still writes nothing); `a_picked_default_is_stored` failed, passes. Every app caller and `preset_config::apply_slot` pass a `SlotEdit`; the phase mapping lives once (in `slot_bell`) and the `unreachable!` is gone.
- F2 (both): Android `SAYING` cleared on a 6 s timer; now it clears when the notice shows (`say_names_when_free`), and a notice already showing is not queued again. Source test updated.
- F3 (code-review): GTK `slot_names` read sound and pattern together, so a failed pattern read blanked the sound row too; now `slot_sound_name`/`slot_pattern_name`, each one read.
- F4 (reviewer): `a_new_bell_with_a_changed_volume_is_saved_once` could not fail; it now checks the editor's `IntervalBell { .. }` literal carries `volume,`.
- F5 (reviewer): `find_interval_bell_by_id` lost its last caller; deleted.
- F6 (reviewer): GTK's write guard (`no_write_result_is_dropped`) now lists `edit_slot_bell(`.
- F7 (reviewer): Android choosers opened nothing without a database; they open on the slot's defaults again (`setup_slot_bell`, `SlotBell::default_for`).
- F8 (reviewer): GTK's Box Breath phase switch, choosers and Sound/Vibration/Both write through `edit_slot_bell` too. GTK's starting and end bell Sound/Vibration/Both builders still write and read by key (same key and word as the slot writer): they are #314's rewrite in part 3.
- F9 (code-review): `interval_bells_on` had taken `interval_bells_count`'s doc line; moved back.
- F10 (code-review): Android's library read uses a `names_read` helper instead of borrowing `name_or_unreadable` for its side effect.
- F11 (code-review): the ~30 rewritten test literals no longer restate `new_default()`'s values.
- Proposal: the three #289 bullets not done are named there now.
Rejected:
- (code-review) "Last release presets with a damaged signal-mode word become unreadable without a migration": the apps only ever stored "sound", "vibration", "both" (checked in git history of `SignalMode::as_db_str`), the phase and bell tables have CHECK constraints, so only a damaged settings row copied by "Save current setup" could hold another word; such a preset then says "can't be read" and protects every bell, as decided. No migration for damage.
- (code-review) `chooser_bell_volume` reads the stored volume, which falls back to the middle without a database: GTK's chooser reads the same `bell_volume::read`; the stored value equals the slider while a chooser is open (the reviewer checked the same).

## Review round 2 (fix review: reviewer agent + /code-review high)
- Reviewer: PASS, two minors. Fixed: GTK's Box Breath rows read sound and pattern names on their own (`slot_sound_name`/`slot_pattern_name` with `BellSlot::BoxBreathCue`), as Android does; `phase_cue_names` lost its last caller and is deleted. Left for part 3 (#314): GTK's starting/end Sound/Vibration/Both builders write by key; noted at F8.
- /code-review round 2 (all minor). Fixed: `same_settings` destructures `self`, so a new field can't slip past the copy-on-edit check; Android's "can't be read" notice, once the snackbar is free, re-reads the libraries and fills the names in instead of a false alarm when they read again (source test updated); `set_box_breath_phase` is `#[cfg(test)]` (the sync round-trip test writes through `edit_slot_bell`); the alarm-volume guard checks every `bell_volume::read(` passes the chooser's slot; the proposal no longer lists `ModeSetupVisibility` as done.
- Rejected, round 2: (1) unreadable old presets with an unknown signal-mode word: as in round 1 (only damage can make one; no newer version exists that writes another word). (2) `slot_bell_or_default` falls back silently: the base did the same on every one of these paths (`read_bool`/`read_str` defaults); telling the user is OPEN-ISSUES #308 ("Setup's loaded values", P15). (3) `chooser_bell_volume` locks the database on the preview tap: the same handler already locks it for `bell_sound_path`, and GTK reads the same way. (4) GTK `slot_name` blames the library when a settings read fails, and reads five settings per name: the user's remedy is the same (a locked database), and a dozen indexed reads per refresh are negligible.
- Review rounds: 2 of 5; the last one found only minors, so no third round.

## /simplify (after round 2; four agents: reuse, simplification, efficiency, altitude)
Fixed:
- The slot defaults live once, in `SlotBell::default_for` (`SlotKeys.on_default` and `default_cue` gone; `slot_bell` falls back to it field by field).
- `settings_keys::try_read_signal_mode` beside `try_read_bool`; `read_signal_mode`, `slot_bell` and `snapshot`'s cues read use it.
- Core `slot_sound_name`/`slot_pattern_name` (one name each, error passed on); GTK's Setup rows and Android's `refresh_bell_rows` both use them, so a failed read blanks the name in both apps alike.
- `bell_volume::{read, write, sound_uuid}` deleted (one-line forwarders); callers use `slot_bell_or_default`/`edit_slot_bell` (GTK `setup_slot_bell`, Android `setup_slot_bell`); a chooser opens on one slot read for both its tick and its volume; GTK's `slot_sound`/`slot_pattern` gone.
- Android's "can't be read" wait loop is the existing `show_notice_when_free`, which now takes a `due` check (`names_still_unreadable`); the copy is gone.
- Android's phase handlers take the phase, not a string tag (no `expect` per tap).
- Android `chooser_bell_volume` reads through `setup_slot_bell`.
Skipped (my call):
- One `slot_keys(slot) -> Option` for both `slot_bell` and `edit_slot_bell`: brings the `unreachable!` back that round 1 removed.
- `IntervalBellKind::index` through `ALL.position`: the match makes the compiler flag a new kind; `kind_index_round_trips` guards the order.
- `default_for` and `IntervalBell::new_default` share bowl/pulse/Sound: different decisions (an unset slot, a new bell) that only happen to agree today.
- `bell_slot`'s phase arms via `BoxBreathPhaseId::from_db_str`, `BOXBREATH_CUES_ACTIVE_KEY` read by `read_bool`, serde via the db-string functions: Box Breath is part 2; the serde words are guarded by `stored_presets_read_and_write_the_same_words`.
- `SlotEdit` constructors, `apply_slot`'s seven arguments as a conversion from the preset structs, `BellSlot` moved next to `slot_bell`: deferred to REFACTORING (Deferred refactors), they touch every call site again for readability only.
- Efficiency: a few redundant single-row reads per tap or refresh (microseconds); folded in where the code above changed anyway.
Suites after: core 1583, GTK 184, Android 297; clippy (GTK+core all-targets, CI, Android target) clean; check-specs green.

## Hand-over
LOC: non-test, non-blank lines in .rs/.slint: -193 against the base.

Simulated run 2026-11-27 (Android emulator slint-api35 with the --mcp debug APK, GTK debug build in Xephyr, both on a scratch DB, settings checked in SQLite): steps 1, 2, 3, 5, 6, 7 and "This preset can't be read" pass in both apps. Re-apply after "Save Settings" changed no setting and wrote no event. A new interval bell is one row and one event, with its volume. A phase's sound chooser is empty in both apps because no Box Breath sounds are imported, the same as base d50d107. Left for the phone: step 4 (preview level, chooser previews at that level). Note: meditate-android/android/app/build/outputs/apk/debug/app-debug.apk is now the x86_64 emulator build; the FP5 has the right one (installed 2026-11-13).

Test steps (both apps unless named):
1. Setup, Timer: tap the Starting Bell's sound row. The chooser opens with the current sound ticked; pick another: the row shows its name. The same for its pattern, and for the End Bell (also in Box Breath and Guided, each mode keeps its own).
2. Switch the Starting and End Bell off and on, and change Sound/Vibration/Both: it stays after leaving Setup and coming back.
3. Box Breath: each phase's switch, Sound/Vibration/Both, sound and pattern pick work as before; the sound chooser opens on the Box Breath sounds.
4. A bell's volume slider: let go, the preview plays at the new level; leave and come back, the level is kept. Open the sound chooser from that bell: its previews play at that level.
5. Interval bells: create a new bell (phone: move its volume to 80 before Save). Exactly one new bell appears; open it again: volume 80. Its kind (Repeating, At time, Before end) shows as saved.
6. Presets: apply a Timer and a Box Breath preset saved before this build: they apply as before and show as active. "Save current setup" and apply it again: nothing changes.
7. Bell names: the Interval Bells list, the bell edit page and Setup rows show the same names as before; a deleted sound still shows "Missing".
The two new messages ("This preset can't be read", "Sounds and patterns can't be read") need a newer version's preset or a locked database; the tests cover them.

Proposed commit message:
core, gtk, android: one address per bell

Starting bell, end bell and Box Breath phases are read and written
through one core slot reader and writer, with every key a constant;
Setup, presets, the volume slider and both apps' choosers use it, and
a field set to its default is stored, so the choice syncs. Android's
choosers address a bell by its slot instead of four hand-written arms.

A new interval bell is one write with its volume (one sync event, no
second bell after a failed update on Android). Presets hold signal
mode, bell kind and phase as types with the same stored words; one
this version can't read is not applied and says so, and keeps every
bell from being edited in place. A sound or pattern name is read by its
id; when the library can't be read the name stays empty and the page
says so once, instead of "Missing".

Plus REFACTORING #289's smaller ones. REFACTORING P6 part 1: #281,
#282, #284, #354, most of #414 and #289; OPEN-ISSUES #422 and the
"Missing" half of #365.

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
