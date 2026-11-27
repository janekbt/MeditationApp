# Tasks: one-chooser-category

Base: 37a6d4d (gtk, android: one bell block); suites on it 2026-11-27 before its push: core 1571 + integration, GTK 189, Android 298 green

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (ui.rs)
- [x] 1 Understand (said back, Janek 2026-11-27: "passt")
- [x] 2 Propose (approved 2026-11-27, Janek: "go")
- [x] 3 Build (core 1572, GTK 189, Android 299 green; clippy GTK+core all-targets, CI clippy and Android-target clippy clean)
- [x] 4 Review (our reviewer and `/code-review`), then `/simplify` after the last review (2 rounds; /simplify done)
- [x] 5 Specs, docs, list (check-specs green; no delta, pure refactor; REFACTORING: #414 out, P6 ticked, #289 to P15, #528 deferred; OPEN-ISSUES: #527 found)
- [x] 6 Verify and hand over (2026-11-27: core 1572 + integration, GTK 189, Android 299 green; clippy GTK+core all-targets, CI clippy and Android-target clippy clean; emulator run below)
- [x] 7 Ship (no delta to merge, archived 2026-11-27, check-specs green)

## Review Focus
- Import a sound from a Box Breath phase's chooser: it is stored as a Box Breath cue and shows in that list, ticked as before (the tick is the chooser's ticked row, not a copy).
- A rename or delete while the chooser is open: the list keeps its category and tick.
- The interval editor's chooser: bells, as today.
- No database: `populate_bell_chooser` returns early as today; the ticked row is then empty, as the rename refill already treats it.

## 1. Core
- [x] 1.1 `BellSlot::category()`. Proof: `bell_volume.rs::only_a_box_breath_cue_chooses_among_the_cues` (Starting, End in each mode, each phase, expected values by hand). Stub FAIL, then PASS.

## 2. GTK
- [x] 2.1 `choose_bell` uses `slot.category()`; `SetupBell::category` goes. Covered by 1.1 and the GTK suite.

## 3. Android
- [x] 3.1 `ChooserTarget::category()`. Proof: `app.rs::the_interval_editor_chooses_among_the_bells` (IntervalEditor and one phase). Stub FAIL, then PASS.
- [x] 3.2 `ui.rs`: one thread-local for the open bell chooser's target; `open_bell_chooser` writes it (its `at` and `current` parameters go, four call sites); `finish_import`, `bell_names_changed`, the pick handler and the preview's `chooser_bell_volume` read it; `BELL_CHOOSER_CATEGORY`, `bell_chooser_current`, `repopulate_bell_chooser` and the `bell_chooser_target` Rc go. The source test at `app.rs:5608` follows the new call; the comments at `ui.rs:4174-4180` follow too.

## 4. Device
- [x] 4.1 Emulator: open a phase's sound chooser, import a sound, rename it, delete it; open the Starting Bell's and the interval editor's chooser.

## Decisions made while building
- Pre-build questions (fresh agent, 2026-11-27), answered from the files (my call):
  - The pattern chooser's target stays an Rc: #414 is about the sound category only.
  - `finish_import` reads the tick from the chooser's rows without a page check; the rows stay filled after a close, as the copy did.

## Review round 1 (our reviewer + /code-review)
- Fixed: the chooser's fill is one `refill_bell_chooser(ui)`, used at open and after an import, rename, delete or pull; it ticks the target's stored sound (Setup slot or the editor's staged one), not the rows on screen. This closes /code-review's pull case (a stored sound that only arrived by a pull after the chooser opened). Not closed: rows left over after a failed open, since `populate_bell_chooser` returns early without a database (round 2). Source test `a_pull_follows_the_guided_file_and_refills_choosers` pins the refill and that `finish_import` stores in the target's category (checked: switching the import to General fails it).
- Fixed: the stale "Bells group" comment ("global, not per-mode") with no code under it.
- Set aside (reviewer, minor): tick lost after a failed refill read; moot now, the refill re-reads the stored sound.
- Rejected (/code-review, nit): the interval editor's General in core. It is a constant, not a rule over inputs; a core function returning one value moves no decision.

## Review round 2 (fix review + /code-review)
- Fixed (minor): the source test also pins that opening fills through the refill and that the editor ticks its staged sound.
- Set aside (minor): a failed slot read during a refill ticks the slot's default sound; opening already did so at base, and it needs a database read error.
- /code-review round 2: pinned that opening sets the target before the refill (nit). Pre-existing, outside #414, put on OPEN-ISSUES for Janek: a failed open leaves the previous chooser's rows; a failed list read empties the chooser silently; the pattern chooser keeps its on-screen tick after a pull (its target is still an Rc, the nit on two shapes goes with it).

## /simplify
- Applied: `chooser_bell_volume` reads `BELL_CHOOSER_TARGET` itself; `open_bell_chooser`'s comment no longer repeats the refill's; proposal.md says the refill ticks the stored sound.
- Skipped: one "stored or staged cue" helper for the three target matches (the editor's fields are separate Slint properties, about three lines each, the exhaustive match catches a new target); the extra slot read per refill (it is round 1's fix, rare actions); dropping the `BoxBreathCue` line of the Android test (it proves `Bell` defers to the slot); looser source asserts (the file's style).

## Hand-over
- Emulator (x86_64 MCP build, 2026-11-27): Exhale's chooser lists the Box Breath sounds (none bundled, so empty, as at base); an imported sound lands there; picked, it is ticked on reopen; renamed twice, list and tick stay; deleted, the list empties. The End Bell's chooser lists the bells with Singing Bowl ticked. The interval editor's chooser lists the bells; after staging Gong, a rename of Bell keeps Gong ticked.
- GTK not run on screen: its change is `key.category()` to `slot.category()` with the same mapping (core test).
- No hardware behaviour in this change.
- Commit message:

  core, gtk, android: one chooser category

  Which sounds the bell chooser lists is decided once, by the bell
  (core BellSlot::category). Android keeps the open chooser's target
  in one place and fills the chooser from it at open, import, rename,
  delete and pull, ticking the bell's own sound. Closes P6; #289's
  kept items move to P15.

  Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
