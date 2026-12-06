# Tasks: vibration-one-rulebook

Base: 39017470; suites on it: meditate-core 1703, meditate-android 369, meditate (GTK) 230, green (2026-12-06).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (Android `main.slint` changes)
- [x] 1 Understand (said back; Janek took #379's editor bullet in, 2026-12-06)
- [x] 2 Propose (approved: Janek "go" 2026-12-06; pre-build agent: nine questions, all answered in the files: empty-pattern handle keeps its drop stop, one `play` shape signature, Android's third caller, deleted-meanwhile edit as today, Android's open-cut left, 3.1 test scope, Android drag snap, label texts in both handlers, GTK chart offset for the pick)
- [x] 3 Build (core 1706, android 370, gtk 232 green; clippy GTK+core and Android target clean)
- [x] 4 Review (nine rounds: five, then three and three more approved by Janek; the last minor-only; /simplify after round 2 and again below)
- [x] 5 Specs, docs, list (check-specs green; REFACTORING #287 #369 #377 and #379's editor bullet out, P14 row, hardware lines; OPEN-ISSUES #497 out, #556 #557 #558 in; no other doc names a removed item)
- [x] 6 Verify and hand over (core 1707, android 370, gtk 235; clippy GTK+core and Android target clean; check-specs green; non-test lines -95; device checks in REFACTORING.md)
- [ ] 7 Ship

## Review Focus
- A half-step value (0.95, 0.05) dragged in the editor: lands where playback plays it -> 1.1.
- A pattern longer than one feedbackd call (more than 10 segments): each later chunk fires at the same time as before -> 1.3 (offsets equal the old `chunk_start_offset_ms` values).
- Duration at the limits (0.5 s, 10 s) and a value between tenths: Save and Preview give the same ms in each app -> 1.4.
- Save of an unchanged edit: still "no change", no Undo -> 1.5.
- Save while the name was taken meanwhile (a sync): still said under the field, both apps -> existing tests and code path unchanged.
- A handle on the laptop (no feedbackd) dropped: no D-Bus call -> 2.2. An empty pattern's handle replacing a running buzz still stops it on drop -> 2.2.
- An edit saved after a sync deleted the pattern: nothing written, page closes as "no change", as today -> 1.5.
- Drag pick near the chart edge (GTK's chart starts at the y-label width): core's pick is given chart-relative coordinates -> device check (no gesture on the host); the pick math itself is 1.x / existing core tests.
- Strings: none.

## 1. Core
- [x] 1.1 One snap. Proof: `vibration.rs::the_editor_snaps_where_playback_plays` (0.95 and 0.05 snap to 1.0 and 0.1, as `build_master_envelope` plays them). Expected FAIL today (0.95 snaps to 0.9).
- [x] 1.2 One interpolation helper. Proof: existing Line-envelope and resample tests stay green.
- [x] 1.3 `split_into_chunks` returns `(offset_ms, chunk)`. Proof: the chunk tests rewritten to the pairs, offsets written by hand as today (0, 800, 1600…, and 850). Stub-compile, FAIL, PASS.
- [x] 1.4 `EDITOR_DURATION_MIN_MS` 500, `EDITOR_DURATION_MAX_MS` 10000, `duration_ms(seconds)` (since /simplify: on the 0.1 s step; the limits are the fields' own). Proof: `vibration.rs::a_length_is_kept_to_the_tenth`.
- [x] 1.5 `save_vibration_pattern`. Proof: `db/vibration_patterns.rs::save_inserts_a_new_pattern_and_edits_an_old_one` (None: a new uuid, changed; the same uuid unchanged: not changed; a new shape: changed and stored; an unknown uuid: nothing written, not changed).
- [x] 1.6 `build_master_envelope(Shape)` (since /simplify; first three values). Proof: existing envelope tests moved to the new call.

## 2. GTK
- [x] 2.1 Editor through core (pick, snap, x, limits, length, Save, Preview without throwaway pattern; aliases out). Proof: existing suite and clippy; pick/snap are core-tested.
- [x] 2.2 `vibration.rs`: one `vibrate`, the variant built by GLib, a never-played handle doesn't cancel on drop. Proofs: `vibration.rs::vibrate_args_are_app_id_and_segments` (type `(sa(du))`, values), `vibration.rs::a_pattern_that_never_played_sends_no_stop` (laptop app without haptic: `play` gives a handle that doesn't cancel on drop; with an empty shape the handle still cancels; the no-haptic check runs first, so the test sees only the first; the empty case is read off the code). The args test passed at once (it pins the hand-built variant before the GLib-built one replaced it); the never-played test FAILED, then PASS.
- [x] 2.3 #379 editor bullet: `edit_uuid` plain, no `name` copy, one clamp builder, label texts formatted in the Duration and the Points handler (only the texts: widths need the drawing context), doc 10 %; the `resample` tests call `resample_envelope`. Proof: existing editor tests (`a_bundled_pattern_opens_as_a_copy` reads the name from the editor's initial value).

## 3. Android
- [x] 3.1 Duration limits from core (`ve-duration-min` / `ve-duration-max` in tenths, set from Rust beside `ve-points-min`). Proof: `app.rs::the_duration_limits_come_from_core` (source test, as the editor's other wiring tests: the layout has no literal 5/100, Rust sets both when the editor opens (create: core's limits; edit: `editor_start`'s); the check reads only the `ve-duration-stepper` block; the assertions at `app.rs` 6036-6037 updated).
- [x] 3.2 Save through `save_vibration_pattern`; Preview, a stored pattern's preview and the session signal (`ui.rs` 424) play through the shape call, which returns the given length; `ve_transient_pattern` goes. Proof: the source tests at `app.rs` 3764, 6755, 6833, 6836 updated; suite green.

## Device checks (to REFACTORING "Hardware tests after the refactoring")
- Librem 5: in the pattern editor, drag a point, preview, save; play a pattern over 10 segments from the chooser: it buzzes as before, no jump at the half.
- Phone: Duration stops at 0.5 s and 10 s; Preview and Save as before.

## Review round 1
Spec reviewer (PASS, 3 minor) and /code-review high (1 important, 2 pre-existing, 4 nits):
- Fixed: `vibrate` checks the cancel again after the bus lookup (the #77 guard the old chunk task had); it takes a `cancelled` closure, `stop` passes `|| false`.
- Fixed: the first chunk is told by its index, not by a 0 ms offset (a Bar pattern with more points than ms has 0 ms segments).
- Fixed: the editor page was never freed (pre-existing: Save held its own button, handlers held the drawing area; my change added the name row). The page's widgets are now held weakly from their own handlers, the name gate takes the text. Proof: `vibration_editor.rs::a_closed_pattern_editor_is_freed` FAILED (16 widgets alive), then PASS.
- Fixed (docs): `PatternPlayback`'s `cancel_on_drop` doc, the empty-pattern comment (its drop at session Stop or page leave stops the buzz before it), core's `EDITOR_HIT_RADIUS_PX` and `nearest_point` docs, the never-played test's doc (the probe never ran there).
- Rejected: a test for "an empty shape's handle still cancels on drop": only reachable with haptics; reading the two returns and their comments is the check, and the device check covers it (spec reviewer 3).
- Out of scope, asked at hand-over: GTK keeps a typed Duration like 1.55 s (checked with a SpinRow test: 1550 ms stored); Android opens it cut to 1.5 s and a Save there writes 1500. Pre-existing (code-review).

## Review round 2 (the fixes)
Fix reviewer: PASS, nothing to fix. /code-review high: no new bug; 3 nits, 2 pre-existing:
- Fixed (nit): Android's x-axis times through core's `point_x_fraction` (same values, n = 1 too); `lerp_at`'s doc says non-empty; the module doc names Android's `haptics`.
- Asked at hand-over (pre-existing): an edit Saved after a sync deleted the pattern is dropped without a word, both apps (now one rule in `save_vibration_pattern`, kept as today per the proposal); Android's cut-on-open length (round 1).
Minor only: no third round.

## /simplify (after round 2)
Four angles. Reuse: none. Efficiency: none (it confirmed the x-label cache). Simplification and altitude:
- Done: one length rule in core, `duration_ms` snaps to the 0.1 s step (`EDITOR_DURATION_STEP_MS`) and clamps to the limits; the phone opens a stored length through it. Behaviour change, user experience better (a typed 1.55 s saves as the 1.6 s the field shows; the phone no longer cuts 1550 to 1500 on Save): spec delta added. Proofs: `vibration.rs::a_length_is_kept_to_the_tenth` FAILED (1550), then PASS; `app.rs::the_duration_limits_come_from_core` extended, FAILED against the old `/ 100` open, then PASS. This settles round 1's open question.
- Done: one borrowed `Shape` (length, points, kind) for `build_master_envelope`, `save_vibration_pattern`, GTK `PatternPlayback::play`, Android `vibrate_pattern`; `VibrationPattern::shape()`; the editors' `with_shape`. The core envelope tests call `p.shape()`.
- Done: every chunk is scheduled by its start time (equal deadlines run in order), no first-chunk branch.
- Done: the duration test no longer asserts the constants against themselves.
- Skipped: dropping the x-axis label cache (simplification 1): it is #379's approved item (no formatting per drag motion), and the efficiency angle confirms the saving.
- Skipped: moving `clamp()` for `timer/imp.rs`'s inline clamp (reuse, optional, outside the change).

## Review round 3 (the /simplify fixes)
Fix reviewer (PASS, needs fixes: 1 important, 2 minor) and /code-review high (4 nits, 1 pre-existing):
- Fixed: the GTK Duration field holds the stored length: an opened one through core's rule (1550 -> 1.6, bundled Pulse 400 -> 0.5), a typed one written back (1.45 shows 1.4 in binary but stores 1.5: now the field says 1.5). So the axis, the Points cap, Preview and Save read one number, the same as the phone's. Proof: `vibration_editor.rs::the_duration_field_shows_the_stored_length` FAILED (1550 opened as 1.55), then PASS; scenario added to the delta.
- Kept on purpose, now said in the delta: an older off-step length (1550) saved untouched stores 1.6 s as a change with Undo.
- Fixed (docs): `PatternPlayback`'s first doc sentence; tasks 1.4 and 1.6 and the proposal name the code as it is.
- Accepted as is: the phone scenario's proof is a source test (the project's way for Slint glue); the THEN rests on `duration_ms`'s core test.
- Asked at hand-over (pre-existing, second time): an edit Saved after a sync deleted the pattern is dropped without a word.

## Review round 4 (the Duration field)
Fix reviewer: PASS, 2 minor. /code-review: see below.
- Fixed: GTK opened a pattern with more points than its length allows without resampling (pre-existing: Points showed 10, Save stored 24; the phone caps on open). `Editor::new` resamples to core's cap. Proof: `the_duration_field_shows_the_stored_length` extended (24 points at 1.0 s open as 10) FAILED, then PASS; scenario added to the Points requirement (MODIFIED in the delta).
- Fixed: the test also checks the editor took the written-back length (Points cap 15 for 1.5 s; passed at once: the nested notify does it).
/code-review high (round 4): 2 important, 2 nits, 1 pre-existing:
- Already fixed: the Linux editor kept 24 points (reviewed before the fix above landed).
- Fixed: `duration_ms` clamped to the editor limits, so a copy of bundled Pulse (400 ms) would have saved as 500 and an imported 15 s pattern as 10 s. It now only snaps to the 0.1 s step; the limits stay the fields' own. Proof: `a_length_is_kept_to_the_tenth` (0.4 -> 400, 15 -> 15000) FAILED (500), then PASS; Pulse scenario added to the delta; the GTK open test keeps 0.4.
- Fixed (spec): the phone scenario no longer promises an Undo (the phone has none after Save).
- Step 5 (REFACTORING.md) not done yet at review time: done in step 5.
- Asked at hand-over (pre-existing, third time): an edit Saved after a sync deleted the pattern is dropped without a word.
Fix review round 5 (NEEDS FIXES, 2 important) and /code-review high (2 pre-existing, 3 nits) all came from the length and points rule: lengths outside 0.5-10 s showed and stored differently per app (the phone's Save commit clamped Pulse's 4 tenths to 5), a pattern with fewer than 3 points kept them, the GTK write-back was untested for typing + Enter, the open-time cap lived in both apps. Janek: fix forward, check for a simpler architecture first, three more rounds (2026-12-06).

## Redesign of the open (after round 5)
- Root: each app turned a stored pattern into editor values on its own. Now core's `editor_start(duration_ms, &[f32]) -> EditorStart` does it once: the length on the 0.1 s step, the Duration field's limits widened to reach it, the points resampled into `EDITOR_POINTS_MIN..=` the cap. Proof: `vibration.rs::a_stored_pattern_opens_within_the_editor` FAILED (stub), then PASS.
- GTK: `Editor::new` takes `editor_start`; the field's limits are the editor's; the field snaps to its 0.1 s ticks (`snap_to_ticks`), so a typed value is the tenth it shows; the write-back handler, `stored_s` and GTK's own cap go. Proof: `the_duration_field_shows_the_stored_length` (Pulse shows 0.4; 2 points open as 3; "1.45" typed and confirmed lands on a tenth the field shows and the Points cap follows) FAILED (2 points stayed), then PASS.
- Android: `on_pattern_edit` takes `editor_start`, sets the field's limits per pattern (create resets them to core's), the open-time `ve_clamp_points` goes. Proofs: `the_duration_limits_come_from_core`, `an_opened_pattern_keeps_the_points_cap`, `editing_a_pattern_loads_its_stored_points_and_kind` updated; the first two FAILED, then PASS.
- Spec delta: Pulse keeps 0.4 s on both apps (shown and stored), typed between tenths, fewer points; the Points requirement says "between the fewest and the cap".

## Review round 6 (the open redesign)
Spec reviewer (PASS, needs fixes: 1 important, 3 minor) and /code-review high (1 important, 2 nits):
- Fixed: GTK's Duration handler used the raw value; a +/- step leaves 1.2999… for a shown 1.3 and floored the Points cap to 12 (the phone: 13). It reads the tenth through `duration_ms`. Proof: `the_duration_field_shows_the_stored_length` extended (1.4 s, 14 points, one - step: cap and Points 13) FAILED (12), then PASS.
- Fixed (both reviews): a synced length under 50 ms opened as 0 s with the field's minimum 0, and Save stored a silent 0 ms. `editor_start` opens it at one step (100 ms). Proof: `a_stored_pattern_opens_within_the_editor` (30 ms -> 100) FAILED (0), then PASS.
- Fixed (spec): the 1.55 scenario went (on Linux the field's own snap decides; "stored = shown" is the 1.45 scenario); the proposal no longer says `duration_ms` clamps; task 3.1 says where the limits are set.
- Kept, device check: every chunk, the first too, goes through a 0 ms timeout (one main-loop pass later than before; equal deadlines keep their order). In the Librem 5 line of the hardware checks.
- Kept: the phone's limit properties have no Slint default; both ways onto the editor page set them first.

## Review round 7 (the round-6 fixes)
Spec reviewer (PASS, 3 minor) and /code-review high (2 pre-existing, 1 nit):
- Fixed: a new pattern's start in core too (`editor_start_new`), used by both apps; Android sets Duration and Points from either start in one `ve_open`. Proof: `a_stored_pattern_opens_within_the_editor` (new pattern) FAILED (stub), then PASS; the Android source tests point at `ve_open`, FAILED, then PASS.
- Fixed (test): the 1.4 s, one - step case also saves and reads back 1300 ms and 13 points.
- Fixed (doc): the Librem 5 hardware line asks that the buzz starts with the bell's sound (the first chunk now goes through a 0 ms timeout).
- Out of scope, on OPEN-ISSUES: #556 (a Linux preview that plays nothing shows Stop), #557 (an edit saved after a sync deleted the pattern is lost silently).
- Kept: an empty pattern replacing a running buzz leaves it playing (the spec's "a bell without vibration leaves a running vibration alone").
- Found while writing OPEN-ISSUES: rounds 4 and 6 capped the points on open in both apps, against Janek's #497 decision (opening keeps stored points). Asked; Janek: solve #497 here.

## #497 in this change
- Core: `editor_start` keeps the stored points and widens the Points field to reach them (`points_min`, `points_max`); `points_limits(duration_ms)` gives the editor's own limits for a change. Proof: `a_stored_pattern_opens_within_the_editor` (24 points at 1.0 s kept, field 3..24; 2 points kept, field 2..20) FAILED, then PASS.
- GTK: the Points field opens with those limits; a Duration or Points change sets the editor's own limits and clamps (a clamp comes round through the Points handler and resamples). Proof: `opening_a_pattern_keeps_its_points` (24 shown and saved untouched; one - step: 10, saved 10) FAILED (10 shown), then PASS.
- Android: `ve_open` sets the Points limits from the start; `ve_points_limits` replaces `ve_clamp_points` for both changes; the startup Points minimum goes. Proof: `an_opened_pattern_keeps_its_points` (renamed from `an_opened_pattern_keeps_the_points_cap`), FAILED, then PASS.
- Spec: the Points requirement is MODIFIED to "opens with its stored points, the cap on a change"; the living spec's old test name goes at archive.

## Review round 8 (#497 and the starts)
Spec reviewer (PASS, 3 minor) and /code-review high (1 important, 7 nits):
- Fixed (important): removing #497 from OPEN-ISSUES had also removed the unnumbered "heartbeat rewrites the snapshot after Save" bullet below it; restored where it was.
- Fixed: a change of Duration brings Duration's own limits back too, in both apps (an opened Pulse copy's field reached 0.4 s; after a + step it stops at 0.5 s). Proofs: `the_duration_field_shows_the_stored_length` (Pulse: + then 0.4 stays 0.5) and `an_opened_pattern_keeps_its_points` (the phone's Duration handler resets the limits), both FAILED, then PASS.
- Fixed: a stored pattern with no points opens with the fewest (3 at 0.5), so there is something to drag. Proof: `a_stored_pattern_opens_within_the_editor` FAILED (empty), then PASS.
- Fixed: the GTK Points subtitle on open names the field's limit; `with_shape` copies the points, so no borrow is held through Save's write; the startup-seeds test no longer counts `ve_open`'s line; the stale comments; the living spec names the renamed test (check-specs green).
- Kept, device check: same-deadline chunks rely on GLib's order (only a pattern with 0 ms segments has them); in the Librem 5 line.
- Kept: the phone clamps a typed Points value twice (the stepper, then the editor's limits); the result is right and one resample.
Minor only besides the restored bullet: no further round.

## Review round 9 (the round-8 fixes)
Spec reviewer (PASS, 3 minor) and /code-review high (3 nits): minor only, no further round.
- Fixed: the GTK Points subtitle names the length's cap on open (an opened pattern may hold more, #497), so it never claims 24 at 1.0 s and never needs a change to become true. Proof: `opening_a_pattern_keeps_its_points` (subtitle "up to 10") FAILED ("up to 24"), then PASS.
- Fixed: the 15 s case has its scenario and test (one Duration - step: 10.0 s, upper 10, Points cap 24 named, Save 10000). Passed at once: round 8's reset made it so; removing that reset fails it (14.9 stays).
- Fixed: the restored heartbeat bullet has its own heading, #558, in DD's row; the proposal's `duration_ms` line.
- Skipped: a core helper for "reset Duration's limits and clamp" (code-review): the limits are core's constants already; what remains is each widget's own clamp call, platform glue.
- Noted: a stored length above 10 s on an exact half-step (16150 ms) rounds down in float; only long imports, both apps the same.

## /simplify (after round 9)
Two agents, four angles. All done:
- The GTK editor keeps the length as stored, in ms (`duration_ms: Cell<u32>`), as core does; the float-residue note goes with it.
- The fields' open limits are not kept on the editor: `Editor::new` hands core's `EditorStart` back for building the two adjustments.
- `editor_start_new` is `editor_start` on the default length and points.
- Android turns tenths into ms directly (`tenths * 100`), as `ve_points_limits` does.
Suites green after: core 1707, android 370, gtk 235; clippy GTK+core and Android target clean; check-specs green. Non-test lines vs base: -95.

## Hand-over
- Refactor package (P14 part 3) with #497: commits after the simulated tests and Janek's go on the message; the device checks are in REFACTORING.md "Hardware tests after the refactoring" (vibration-one-rulebook lines: Librem 5 drag/preview/save/long pattern/bell start and Stop; phone Duration limits, Pulse copy 0.4 s, a pattern with more points than its length keeps them).
- Visible changes to name: a length typed between tenths on Linux lands on the tenth the field shows; an older off-step length (1550 ms) opens as 1.6 s and saves so; an opened pattern keeps its points and an out-of-range length or count until the user changes Duration or Points (#497); a damaged pattern with no points opens with 3; the Points subtitle names the length's cap.

Proposed commit message:

    vibration: one rulebook in core for both editors; opening keeps a pattern's points

    P14 part 3 (REFACTORING #287, #369, #377, #379's editor bullet)
    and OPEN-ISSUES #497.

    Core owns the editor rules: one 10 % snap for drag and playback,
    one interpolation, chunks with their start times, the length on
    the 0.1 s step, one Save, a borrowed Shape for playback and Save,
    and how a pattern opens: its points kept (#497), the fields
    reaching a stored length or count outside their limits, the
    editor's own limits again after a change.

    GTK uses these instead of its own copies, writes feedbackd's
    Vibrate once, sends no stop for a handle that never played, and
    the pattern editor frees itself when it closes. Android opens,
    limits and saves the same way.

    Found in review, listed: #556, #557, #558.
