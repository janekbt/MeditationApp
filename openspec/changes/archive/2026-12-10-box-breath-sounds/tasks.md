# Tasks: box-breath-sounds

Base: a047a875310e6d0488e566421149a57cf4b5f00f; suites on it: core 1742 green (2026-12-09); GTK 242/244 and Android 382 from the same commit's own run (the 2 Broadway suspend tests fail on the base)

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (chooser row in main.slint)
- [x] 1 Understand
- [x] 2 Propose (approved: 2026-12-09)
- [x] 3 Build
- [x] 4 Review (our reviewer and `/code-review`), then `/simplify` after the last review
- [x] 5 Specs, docs, list
- [x] 6 Verify and hand over (the hearing checks went to REFACTORING.md "Hardware tests after the refactoring" at the maintainer's word, 2026-12-10)
- [x] 7 Ship

## Review Focus
- Another device on the last release pulls the five rows -> it lists them under Box Breath and plays nothing for them; no data is lost (proposal, Data). No scenario: old code.
- A Singing Bowl synced in later from an older device -> "The Singing Bowl from before" (the default is read, not written).
- The user deletes their own file that a phase used -> the row is gone, so the phase plays its default (same rule, same test).
- Renaming a breath sound -> kept as for bundled bells; the note stays because it follows the sound, not the name.
- Pause mid-phase -> the running sound stops with the other signals; after Resume the next phase starts a new one (existing stop path).
- Android Bluetooth lead-in -> the sound starts late by the lead-in, as every cue does; no change.
- Vibration-only phases -> nothing made or played; the pattern path is unchanged.
- Cache folder cleared while running -> the next cue makes its file again.
- Phase of 0 s (a hold) -> not cued today; unchanged.
- Another language -> sound names stay English (bundled names), the note is translated in nine languages in both apps.

## 1. The sound
- [x] 1.1 Make a breath sound as WAV bytes: style, direction, whole seconds. Files: `meditate-core/src/breath_sound.rs`. Proof: `a_breath_sound_lasts_exactly_its_phase`, `an_inhale_swells_and_an_exhale_fades`, Expected: FAIL then PASS
- [x] 1.2 Write the made sound to the cache once per style, direction and length, dropping the last of its direction (changed 2026-12-10). Files: `breath_sound.rs`. Proof: `a_breath_sound_is_made_once_and_replaces_the_last_of_its_direction`

## 2. The rows and lists
- [x] 2.1 Seed the five rows once under a new flag. Files: `seeds.rs`, `db/seeds.rs`. Proof: `an_existing_install_gets_the_breath_sounds_once`
- [x] 2.2 Each phase's choices. Files: `db/bell_sounds.rs`. Proof: `each_phase_lists_the_sounds_that_fit_it`
- [x] 2.3 The default for a phase without a fitting sound, used by the cue loader, the chooser tick and the phase rows. Files: `bells.rs`. Proof: `a_phase_without_a_fitting_sound_plays_its_default`

## 3. The session
- [x] 3.1 A phase cue carries its phase length, also when late (changed 2026-12-10 from the time left). Files: `session/effect.rs`, `session/mod.rs`. Proof: `a_phase_cue_carries_its_phase_length_also_when_late`

## 4. Linux
- [x] 4.1 Chooser per phase with the note, preview at the phase length, empty hint removed, nine translations. Files: `meditate-gtk/src/sounds.rs`, `po/*.po`. Proof: `the_inhale_chooser_notes_the_breath_sounds`, `cargo test -p meditate i18n::`
- [ ] 4.2 `dispatch_fire` plays the made file. Files: `timer/imp.rs`, `sound.rs`. Proof: MANUAL "Heard in a session"

## 5. Android
- [x] 5.1 Chooser items with the note (testable in `app.rs`), the line in `main.slint`, nine translations. Proof: `the_inhale_chooser_notes_the_breath_sounds`, `msgfmt --check`
- [ ] 5.2 Dispatch and preview play the made file. Files: `ui.rs`. Proof: MANUAL "Heard in a session"; layout at 360 px in German on the emulator

## Notes
- Hörproben for the five styles: `prototype.py` in this folder (air/ocean from the first half, hauch=Whisper, wind, natuerlich=Natural from the second); the Rust generator follows their filter and envelope settings.
- Builder check (fresh agent, 2026-12-09): 10 questions, all answered as my call in proposal.md Decisions (time left instead of whole seconds, made fresh per cue, fixed seed, -16 LUFS, Woodblock row reused, order as today, presets raw, failed write silent).
- Build notes (2026-12-09): each new test failed first for the right reason; `a_phase_cue_carries_the_time_left` was proven by breaking `box_breath_cue_effect` (left -> zero), which failed it. Extra tests beyond the spec: `each_cue_writes_its_phase_file_anew`, `the_same_length_gives_the_same_sound_and_never_clips`, `a_breath_sound_is_made_not_looked_up`, `a_preview_plays_the_phase_at_its_stored_length`.
- A phase now plays only a sound in its list: a stored uuid with no row (deleted, or a test's made-up "s1") plays the default. Two old tests used made-up uuids and now import a real sound.
- `list_bell_sounds_for_category` went (no caller left); `list_bell_sounds_for_slot` replaces it in both apps. The GTK chooser takes `Option<BellSlot>` (None: an interval bell, which lists the bells).
- GTK: a breath row's grey line is the note instead of "Bundled" (my call). Android's LibraryRow gained an optional grey second line.
- Render speed: a 20 s sound takes about 160 to 190 ms in a debug build on the laptop (opt-level 0); release is much faster. A debug APK on the phone may hitch briefly at a long phase's cue.
- Suites after build: core 1751, GTK 245 (all, the two suspend tests passed this time), Android host 383; clippy (both lines) and Android-target clippy clean.
- OPEN-ISSUES #179 (bundled Box Breath voice cues, so the phase chooser isn't empty) is covered by this change and left the list (step 5).

## Review round 1 (2026-12-09)
Our reviewer:
- R1 [CRITICAL] Android's Setup phase rows named the raw stored sound (Singing Bowl), not the one that plays. FIXED: `refresh_boxbreath_cues` names through `slot_sound_name`; test `the_phase_rows_name_the_sound_that_plays` (failed first), new scenario "The phone's phase rows".
- R2 [IMPORTANT] a failed write of the made sound is only logged, the cue silent. OPEN: a question for the maintainer (the approved proposal said silent; telling it needs new text in both apps).
- R3 [MINOR] Android wrote the sound under `files/meditate/breath`. FIXED: the app cache folder (`files/../cache`), as the proposal says.
- R4 [MINOR] a user's own phase file named like a breath sound shows twice. SET ASIDE: the note line tells them apart, nothing fails, and renaming either works; skipping a seed row would leave that device without the sound.
- R5 [MINOR] "has the note" decided in each app. FIXED: core `BellSound::lasts_its_phase`.
/code-review:
- C1 [important] Android sound in data folder: same as R3, FIXED.
- C2 [nit] the last block's level never reached its end value (sample ~-77 at the end, a click). FIXED: interpolate over the real block length; test `a_breath_sound_starts_and_ends_silent` (failed first).
- C3 [nit] a failed write or phase read is silent (GTK preview read error unlogged). With R2: a question for the maintainer.
- C4 [nit] the render time on the UI thread makes the sound overrun its phase by that time. A question for the maintainer (debug only ~0.2 s on the laptop).
- C5 [nit] the interval-bell list decided in each app. FIXED: `list_bell_sounds_for_slot(Option<BellSlot>)`, `None` = an interval bell; core test asserts it.
- C6 [nit] GTK Volume-row preview replayed a breath sound made for an older length. FIXED: matched by uuid and breath; `a_volume_is_saved_even_when_the_page_has_closed` extended (failed first).
- Maintainer, 2026-12-10: R2/C3 stay silent (as approved: rare, the log has it); C4 accepted (tiny in release, checked by ear on the device).

## Review round 2 (fixes, 2026-12-10)
Our reviewer: PASS.
- F1 [MINOR] R3 had no guard. FIXED: `a_breath_sound_is_made_in_the_cache` (source check, `bell_sound_path` runs only on Android).
/code-review (round 2):
- G1 [nit] Android preview: a failed phase read said so, then "playback failed" on top. FIXED: the read's failure returns `Err(None)`; `a_failed_phase_read_says_it_once`.
- G2 [nit] a cue under 1 ms before its phase end made a WAV with no samples. FIXED: at least one sample; `a_cue_at_the_very_end_of_its_phase_still_makes_a_playable_sound` (failed first).
- G3 [nit] ARCHITECTURE.md: `Fire.phase_left` and the made WAV described.
Minor fixes only: no third round.

## /simplify (2026-12-10)
Done:
- `Effect::Fire.phase` is `breath_sound::Breath` = `Option<(Phase, Duration)>`; the separate `phase_left` (zero for a bell) went, both apps pass it on as it is.
- Core `breath_sound::made(dir, style, breath)` makes the file and logs a failure; both apps call it (Android `cache_dir()`).
- `BellSlot::fits(slot, sound)` decides from one row; `list_bell_sounds_for_slot` filters `list_bell_sounds` with it, `slot_bell` reads one row instead of a list. `BellSlot::category(Option<BellSlot>)` is the one import-category rule (GTK, Android `ChooserTarget::category`).
- Renderer: `bells::xorshift64` instead of its own xorshift (same samples), `lead_in::wav` with a channel count instead of a second WAV writer, loudness summed in the loop, an f32 buffer, `plain()` shapes.
- GTK `sound::preview_breath` for the two preview reads; the seed test runs `NON_AUDIO_SEEDS`.
Skipped:
- `data_io::write_atomically` for the made file: it fsyncs, a delay at every cue for a cache file the next cue rewrites anyway.
- `bell_sound_file` writing the WAV itself: the sync orchestrator also resolves through it, which must not make files; `made` covers the shared part.
- Passing the slot instead of the breath through GTK's VolumeRow: the same number of parameters, and the restart key would then need the phase length anyway.
- `Session::start` through `phase_at(0)`: optional, unverified for a 0 s In.

## Made once (the maintainer, 2026-12-10, after the emulator check)
- Making a file at every cue was wasteful. Now: the cue carries the phase length, the file is made once per style, direction and length and reused; a new one drops the last of its direction (only that direction, else In and Out would remake each other every cycle). A late cue overruns by milliseconds into the hold, which is fine.
- `a_phase_cue_carries_the_time_left` became `a_phase_cue_carries_its_phase_length_also_when_late` (failed first: 7.4 s instead of 8 s); `each_cue_writes_its_phase_file_anew` became `a_breath_sound_is_made_once_and_replaces_the_last_of_its_direction` (failed first). The guard for a cue under 1 ms before its phase end (G2) and `a_cue_at_the_very_end_of_its_phase_still_makes_a_playable_sound` went: lengths are now whole phases, In and Out at least 1 s.

## Review round 3 (made once, 2026-12-10): our reviewer and /code-review
- No version in the cache name, so a retuned `render` would never reach a device with the file (both). FIXED: `breath-<phase>-v1-<style>-<ms>.wav`; cleanup matches by `breath-<phase>`, so older versions and this morning's `breath-out.wav` go too (test extended).
- A failed folder listing after the rename silenced a cue whose file was in place (both). FIXED: cleanup is best effort.
- Comment premise "a hold follows each breath" is wrong, holds can be 0 s (/code-review). FIXED: comment and proposal say the overrun is the tick's lateness, milliseconds; interval sounds stack in both apps, so nothing is cut.
- Stale `audio_files.rs` comment, double blank line in `effect.rs`. FIXED.
- SET ASIDE: a failed write stays silent, against the "only in the log" rule (reviewer CRITICAL, /code-review nit): the maintainer's explicit decision ("Stay silent", 2026-12-10).
- SET ASIDE: a cue seconds late after a suspend plays the whole phase: a running session blocks suspend on Linux, the phone keeps a wake lock; a few ms are the maintainer's accepted case.
- SET ASIDE: the session end cutting the last phase short (reviewer): Box Breath's target is cycle-aligned, so the end never falls inside a phase.
- SET ASIDE: a preview of another style drops the session's file (nit): the maintainer's rule (clear on each new file); it costs one remake.

## /simplify after round 3 (2026-12-10)
- Reuse: `audio_files::cached_file(dir, prefix, name, bytes)` (made once, written through `data_io::write_atomically`, other files of the prefix dropped) now serves the breath sounds and the GTK lead-in; GTK `forget_other_lead_ins` went. `BreathPattern::duration_for` instead of two hand-written conversions.
- Simplification and altitude: `SessionShape::pattern()`; `box_breath_cue_effect` reads the pattern itself, so `Session::start` needs no mode check and `cue_breath_phase` keeps one argument; `box_breath_phase_info` uses it too. `Effect::Fire.phase` renamed `breath` (it holds phase and length); the test's `left` is `length`.
- Efficiency: nothing; a miss renders on the UI thread once per new length (accepted).
- Suites: core 1752, GTK 243/245 (the two suspend tests fail while the desktop is locked, as on the base), Android host 386; clippy both lines, Android-target clippy, check-specs clean. Non-test lines +250 against the base.

## Emulator, made once (2026-12-10, 09:15)
- 6-2-8-2 over 2.5 cycles: `breath-in-v1-Air-6000ms.wav` and `breath-out-v1-Air-8000ms.wav` made once at their first cue and never rewritten; this morning's `breath-in.wav`/`breath-out.wav` dropped. Inhales start 18.000 s apart; only the session's first inhale waited ~0.12 s for its file. A tick up to ~0.16 s late lets the exhale's faded tail run that far into the hold.
- Artifacts rebuilt: GTK 09:12, phone APK 09:13, emulator APK 09:14 (both recompiled meditate-core).

## Step 6 hand-over (2026-12-10)
- Suites: core 1753, GTK 245, Android host 386; clippy (both lines) and Android-target clippy clean; check-specs green. Non-test lines +251 against the base (a new feature: the renderer is most of it).
- Emulator (API 33, German, 360 px): the Out row reads Air on an install whose phases were on the Singing Bowl; the Out chooser lists the five breath sounds, each with "Dauert so lang wie die Phase" wrapped onto two lines, Air ticked, nothing cut off.
- Emulator, 2026-12-10, everything short of hearing it: all four phase rows read Air or Woodblock on stored Singing Bowl phases; In and Out list the five breath sounds, holds list Woodblock only, an imported file lists on top in both (category box_breath) and never in the end-bell list. Preview writes breath-in/out.wav at the stored length (4.00 s, 6.00 s after a change), inhale rising, exhale falling, starting and ending at 0, five distinct styles. Sessions 4-4-4-4 and 6-2-8-2: one file per breath cue, as long as the time left (3.81 to 6.00 s), the player starts 0.03 to 0.15 s after the phase boundary and ends 0.06 to 0.17 s before the next Woodblock.
- Artifacts: GTK `meditate-gtk/builddir/src/meditate` (2026-12-10 06:05); phone APK `~/.cache/meditate-test/box-breath-sounds-phone-debug.apk` (06:06, arm64 debug).

Test steps for the maintainer (laptop and phone):
1. Bells page, Box Breath signals on, In and Out on: both rows read Air; the holds read Woodblock.
2. In's sound chooser: Air, Ocean, Whisper, Wind, Natural, each with the note; own files at the top. A hold's chooser: own files and Woodblock only.
3. Play each breath sound's preview: it swells (In) or fades (Out) over the stored phase length.
4. A 4-4-4-4 session, then one with long phases (e.g. 6-2-8-2): each inhale swells and ends as Hold starts, each exhale fades out as the next phase starts; the holds knock the Woodblock. Try a couple of styles; is the loudness close to the bells'?
5. With Bluetooth: the lead-in delays every cue alike.
Known: a debug build makes a long phase's sound in about 0.2 s, so it may start that much late and run that much over (accepted; tiny in release).

Proposed commit message:
```
box-breath: breath sounds that last as long as the phase

The Box Breath phase chooser was empty. The app now makes five breath
sounds (Air, Ocean, Whisper, Wind, Natural) as long as the phase,
made once per length and reused: an inhale swells, an exhale
fades, so the breath can follow the sound. In and Out list them with a note, the
holds list Woodblock; a phase still on the Singing Bowl plays Air or
Woodblock. Both apps, nine languages.

Fixes #26
```
