# Tasks: one-breath-rule

Base: 82cb5bc (core, gtk, android: one address per bell); suites on it 2026-11-27: core 1565 green, Android 297 green, GTK 184 green

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (main.slint phase tiles and cues, ui.rs)
- [x] 1 Understand (said back, Janek 2026-11-27: "ja"; decisions in proposal.md)
- [x] 2 Propose (approved 2026-11-27, Janek: "go")
- [x] 3 Build (core 1570 + integration green, GTK 185, Android 298; clippy GTK+core all-targets, CI clippy and Android-target clippy clean)
- [x] 4 Review (our reviewer and `/code-review`), then `/simplify` after the last review (2 rounds, /simplify done)
- [x] 5 Specs, docs, list (check-specs green; REFACTORING: #285 #286 #400 #455 #500 gone, P6 row, #522-#524 deferred, #502 note; OPEN-ISSUES: #308 Box Breath part)
- [x] 6 Verify and hand over (2026-11-27: simulated run in both apps; Janek waived the phone cue test: "das passt schon, ich winke das erstmal so durch")
- [x] 7 Ship (specs merged, archived 2026-11-27, check-specs green)

## Review Focus
- A preset or event from the last release with phase words "in"/"holdin"/"out"/"holdout" -> existing `stored_presets_read_and_write_the_same_words` and the box_breath_phase event tests stay green unchanged after the enum merge.
- An out-of-range stored phase (0 inhale, 99 hold, from an old version or sync) -> `clamp_from_raw` still clamps on read; existing `clamp_from_raw_*` tests stay green.
- A step that leaves the pattern unchanged -> "Stepping at a limit": nothing written, no sync event.
- A length commit equal to the stored length -> `edit_breathing` writes nothing (part of `a_breath_edit_starts_from_the_stored_pattern`).
- A missing Box Breath phase row in the one-query read -> the phase reads as off, as today (unit test in 1.4).
- Another language: no new strings.
- Rotation / a reload of Setup on Android while a cue row is open -> the model is refilled in place through `put_rows`; checked on the emulator (4.1).

## 1. Core
- [x] 1.1 #286: merge `BoxBreathPhaseId` into `Phase` (serde and `as_db_str` move with it); `phase_to_id` goes; `Phase::min_secs()`; `clamp_from_raw` uses it; `phase_min_secs(u8)` and `CYCLE_MIN_SECS` go; `phase_at` tail `unreachable!()` and its doc fixed; `breath.rs:139`-style docs corrected. Pure refactor: suites stay green.
- [x] 1.2 `BreathPattern::adjusted(phase, delta) -> Option<Self>`. Proof: `a_step_past_a_limit_changes_nothing` (plus a step inside the limits). Expected: compile stub, FAIL, PASS.
- [x] 1.3 #500: `settings_keys::edit_breathing(db, |pattern, secs|)`. Proofs: `a_breath_edit_starts_from_the_stored_pattern`, `a_breath_edit_that_cannot_read_writes_nothing`. Expected: compile stub, FAIL, PASS.
- [x] 1.4 #285: `box_breath_cues_from_db` and any other four-call reader use `list_box_breath_phases()`; a missing row reads off (unit test). Pure refactor otherwise.
- [x] 1.5 `PresetTiming::box_breath_from_db(db, stopwatch)`. Proof: `a_box_breath_preset_takes_the_stored_pattern`. Expected: compile stub, FAIL, PASS.

## 2. GTK
- [x] 2.1 `adjust_phase` and `set_breathing_duration_secs` through `edit_breathing`, the cell follows only a stored value; snapshot through `box_breath_from_db`; `constructed` uses `box_breath()`. Proof: `a_breath_change_starts_from_the_stored_pattern` (FAIL on base: steps from `self.breathing_pattern`).
- [x] 2.2 The four `wire_boxbreath_phase` / `refresh_boxbreath_phase_row` calls and the subtitle match become one table of phase widgets. Pure refactor.

## 3. Android
- [x] 3.1 `on_bb_adjust` and the length commit through `edit_breathing`; `breathing_to_change` goes; snapshot through `box_breath_from_db`. Existing `a_breath_pattern_that_cannot_be_read_is_never_written_back_as_the_default` rewritten to the new calls.
- [x] 3.2 #455: `bb-phase-max` and per-phase minima seeded from core; PhaseTile drops its literal 20. Proof: `the_phase_limits_come_from_core` (FAIL on base: literal 20 and `min-seconds: 1/0`).
- [x] 3.3 #400: `[BbPhaseRow]` model of four rows (seconds, min-seconds, active, signal mode, sound and pattern names, volume, tag) via `put_rows`; titles and icons stay `@tr`/images in Slint picked by the index; PhaseCue and PhaseTile blocks as `for`; one set of callbacks with the index; `bbc_phase_handlers!` and the 20 `bbc-*` properties go; #285's sound library read once per refresh with core's `sound_name`. Existing `app.rs` tests stay green; emulator check in 4.1.

## 4. Device
- [x] 4.1 Emulator (Android) and Xephyr (GTK) run by me: phase steps at the limits, a length change, cue rows (switch, Type, sound, pattern, volume) per phase, a preset saved and applied in Box Breath; nothing hardware-only expected, ask Janek only if a sound or vibration check is needed.

## Notes
- Pre-build questions (fresh agent, 2026-11-27), answered (my calls):
  - `edit_breathing` compares against the clamped read; on a change it writes all five through `set_setting`, which skips a key whose stored text is the same, so only changed keys send events. Read and write inside one `tx()`.
  - `edit_breathing` clamps the length with `clamp_session_secs`; Android's 0 h 0 min is then stored as 60 s (it already read back as 60 s).
  - Android keeps its `RELOADING` guard: the call goes through `write_breathing`, now built on `edit_breathing`.
  - Both apps: the tiles and the length show only what was stored; a failed write leaves the screen as it was.
  - The tiles' grid becomes a `for` if Slint's GridLayout takes a repeater (check the docs first); else two `for`s over the row pairs.
  - A failed one-query read of the four phase rows leaves the rows as they are, silently, as today; readers that return `Result` are #502 (P15).
  - #400 is the largest part and invisible; if it grows beyond the plan, it splits into its own change (asked first).
- 1.1: pure refactor, suites green after it (1565). `duration_for` is used in production (session, session_in_progress), so it stays, now over `secs(phase)`; `phases()` maps `secs` too.
- 1.2: `a_step_past_a_limit_changes_nothing` failed on the stub, passes.
- 1.3: `a_breath_edit_starts_from_the_stored_pattern` failed on the stub, passes. `a_breath_edit_that_cannot_read_writes_nothing` passed on the stub (a stub that writes nothing writes nothing); a mutation that reads with the default instead still fails the whole edit, because the renamed table also fails the write. No setup on the host fails only the read; the test guards the outcome, `edit_breathing`'s body passes the read error on.
- 1.4: `a_box_breath_phase_without_a_row_gives_no_cue` passed at once (existing behaviour, kept through the one-query read).
- 1.5: `a_box_breath_preset_takes_the_stored_pattern` failed on the stub, passes.
- 2.1: `a_breath_change_starts_from_the_stored_pattern` failed on the base, passes. The hero now refreshes after a phase step too (it shows the cycle-aligned length, which a step changes). `breathing_populating` and `save_breathing_settings` went with the cached writes. Stale doc comments before `setup_volume_rows` removed.
- 2.2: one `phase_widgets(phase)` table; `every_setup_bell_has_a_volume_row` adjusted (it matched the old literal call).
- 3.1: Android's length commit now shows the stored (clamped) length after a save.
- 3.2: `the_phase_limits_come_from_core` failed on the base, passes.
- 3.3: the tiles are two `HorizontalLayout`s of two (GridLayout's row/col must be constants, so no repeater there); the cue rows a `for` with two-way bindings to the row fields. `bell_slot` maps a phase by its stored word through core. #285's "library listed per phase" was already gone: part 1 made `resolve_sound_name` a keyed read.
- Review round 1 (our reviewer PASS / NEEDS FIXES; /code-review high, 6 findings). Fixes:
  - F1 (both, important): `edit_breathing` took the write lock for an edit that changes nothing; now reads and compares first, locks only for a change, reads again under the lock (`edit` is `Fn`). Proof: `a_breath_step_at_a_limit_takes_no_lock` (fails with the early return removed).
  - F2 (code-review nit): `edit_breathing` keeps the edited pattern in range (`clamp_from_raw`); a line in `a_breath_edit_starts_from_the_stored_pattern`.
  - F3 (code-review nit): `active_presets` takes the Box Breath timing from `box_breath_from_db`; a failed read shows no preset active, as a failed snapshot already did.
  - F4 (code-review nit): Android's first fill of a phase row starts from 4-4-4-4 and the default volume, not zeros.
  - F5 (code-review nit): `every_setup_bell_has_a_volume_row` checks the install again (`setup_volume_rows` and `phase_widgets`), not a name count.
  - Left for the emulator (4.1): the two-row tile layout at 360 px in a long language (code-review nit).
  - Accepted as is: the read-failure test can't tell a defaults write from a passed-on error (both fail on the renamed table; `set_setting` reads before it writes) and the GTK/Android scenario tests are source checks, the house pattern for shell code (our reviewer, minor).
- Review round 2 (fixes F1-F5): our reviewer PASS, no findings; /code-review high: minor only, fixed without a further round: Android's start falls back to 4-4-4-4 for a row not filled yet (as F4); `BbPhaseRow` moved off SoundChoice's comment; `refresh_breathing_tiles` doc; `phases()` from `Phase::all()`; `cycle_aligned_target_secs` doc. Pre-existing, kept: a failed one-query read of the phase rows gives no cues for the whole session (before: per phase), silently; named under #502 (step 5). The tile widths across the two rows: emulator check (4.1).
- /simplify (four angles): applied: the phase titles once (`bb-phase-titles`), one `bb_phase(index)`, the phase rows filled at startup so the 4-4-4-4 default lives only in `edit_bb_phases`, GTK `refresh_phase_tiles` over `Phase::all()`, a leftover tuple in the subtitles. Skipped: inlining GTK `set_breathing_duration_secs` (source tests find it by name); the extra read in `edit_breathing` (the price of no lock for an unchanged edit); the hero refresh on a step (two label sets). Deferred to REFACTORING: #522 (a preset's timing read by core, Timer too), #523 (cues by phase as an array), #524 (GTK phase subtitles from the rows in hand). Suites green after it: core 1571, GTK 185, Android 298; clippy all three clean.
- 4.1 found on the emulator in Russian: two rows of tiles let the left column drift (each row sized its own tiles). The tiles are now two columns of two (a column takes its widest title, as the old grid did); checked aligned in Russian, and a + lands on the right phase.

## Simulated run 2026-11-27 (by me)
- Linux (Xephyr, scratch data dir): + and − step the stored value; − at 0 and + at 20 write no event; a pattern changed under the page (exhale 4 -> 9 in the database) is kept by the next Inhale step and the tile shows 9; "Save Settings" stores 7-0-20-4 and marks it active; applying 4-7-8-0 and Undo restore the pattern; Bells page: master switch, Exhale switch and Type write the right phase rows.
- Android (emulator, x86_64 --mcp build): tiles show the stored pattern, − disabled at 0 and + at 20 from core; Bells page: four phase rows with dividers, switch, Type, pattern chooser (name shows after a pick), volume saved to the right phase with its Stop pill; "Save Settings" stores 4-7-20-0; a 4-4-4-4 preset then Start: 10:08 target, "Breathe out" at 0:10; Russian titles in full, columns aligned.

## Hand-over
- Artifacts: GTK `meditate-gtk/builddir/src/meditate` (16:44); phone APK `meditate-android/android/app/build/outputs/apk/debug/app-debug.apk` (arm64, 17:01).
- Phone test (hardware only): Box Breath, Bells page: switch on "Cues during phases", give Inhale a sound and Exhale a vibration, start a short session: each phase change rings or vibrates as set, Inhale from the first second.
- Proposed commit message:

      core, gtk, android: one breath rule

      Box Breath's step rule, limits and phase type live once in core.
      A phase step, a new length and "Save current setup" start from
      the pattern as stored, read and written in one write; on Linux a
      failed read stored 4-4-4-4 and synced it. An unchanged step takes
      no lock. Android's phase tiles and cue rows are one four-row
      model with the limits from core; GTK wires its phases in a loop.

      REFACTORING #285, #286, #400, #455, #500; OPEN-ISSUES #308 (the
      Box Breath part).
