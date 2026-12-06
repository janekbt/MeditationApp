# One rulebook for vibration patterns (P14 part 3, with #497)

## Why
The vibration editor's rules live in core and again in each app (REFACTORING #287, #369): GTK keeps its own hit radius, pick and 10 % snap (a second snap that differs from playback's at a half step), the 0.5-10 s limits are written in GTK and again in Android's layout, Preview truncates the length while Save rounds it, both editors build a blank throwaway pattern only to play it, and both write the same insert-or-update branch. GTK's feedbackd glue writes its D-Bus call three times and calls D-Bus on drop even for a pattern that never played (#377). The GTK editor also keeps state it doesn't need (#379, its vibration-editor bullet). Nothing a user sees changes.

## What Changes
- Core `vibration`: one snap to the 10 % grid for drag and playback (the playback one, with its half-step bias); one interpolation helper for Line playback and the Points resample; `split_into_chunks` returns each chunk with its start time (`chunk_start_offset_ms` goes); `EDITOR_DURATION_MIN_MS` / `EDITOR_DURATION_MAX_MS` and `duration_ms(seconds)` (on the 0.1 s step; the limits are the fields' own); `build_master_envelope(Shape)`; `EDITOR_INTENSITY_STEP` goes if nothing else uses it.
- Core `db`: `Database::save_vibration_pattern(edit_uuid: Option<&str>, name, Shape) -> Result<(uuid, changed)>`: insert when `None`, update otherwise.
- GTK editor: pick through `nearest_point` / `EDITOR_HIT_RADIUS_PX`, drag through `snap_intensity`, x through `point_x_fraction`; limits and length from core; Save through `save_vibration_pattern`; Preview plays the shape without a throwaway pattern. The `EDITOR_* as …` and `resample` aliases go. #379: `edit_uuid` a plain `Option`, no `name` copy (Save and the gate read the field), one clamp builder for the three, the x-axis label texts formatted when Duration or Points change instead of on every drag motion, the module doc says 10 %.
- GTK `vibration.rs`: one `vibrate(segments)` future for play and stop, the probe sharing its argument builder `(APP_ID, segments.to_vec()).to_variant()`; `PatternPlayback::play(app, Shape)`, its callers pass `pattern.shape()`; a handle on a device without haptics doesn't cancel on drop (an empty pattern's handle still does: its drop is what stops a buzz it replaced); the probe's doc on the probe, the history note out, chunks moved instead of cloned.
- Android: the Duration stepper's limits come from core (two properties set from Rust, as Points' minimum); Save through `save_vibration_pattern`; Preview and Save use the editor's shape directly (`ve_transient_pattern` goes); the session signal and a stored pattern's preview play through the same shape call, which returns the length it was given.
- How a stored pattern opens, in core for both apps (`editor_start`, `editor_start_new`, `points_limits`): its length on the 0.1 s step (at least one step), its stored points kept (#497), both fields' limits widened to reach them; the editor's own limits apply again once the user changes the length or Points.
- Left out: #377's "probe on the startup path": already done (it runs on a thread since the app start, `application.rs` `startup`); its REFACTORING line goes.

## Decisions
- Say-back accepted, and #379's vibration-editor bullet rides along (Janek, 2026-12-06).
- A half-step drag snap (65 % now lands on 70 % as playback plays it) and a Preview length rounded instead of cut are invisible (my call).
- From /simplify (user experience better, named at hand-over): a length is kept to the 0.1 s step the field shows in both apps (core `duration_ms` snaps; the limits are the fields' own, widened on open by `editor_start`). A typed 1.55 s on Linux saves as 1.6 s; the phone opens an older 1550 ms pattern as 1.6 s instead of cutting it to 1.5 s and writing 1500 on Save. Spec delta `vibration`.
- From /simplify: one borrowed `Shape` (length, points, kind) for playback and Save in core and both apps, `VibrationPattern::shape()` for a stored one.
- The one snap is also Android's drag snap (`intensity_from_y`): a half step rounds up there too, values are exact tenths; "no change" still holds (1e-6 compare) (my call).
- Saving an edit of a pattern a sync deleted meanwhile stays as today: nothing written, "no change" (my call: pure refactor).
- Android keeps Duration in tenths; its ms is `duration_ms(tenths / 10)` like GTK's (my call).
- Refactor package: commits after the simulated tests and Janek's go on the message; the device checks go to REFACTORING "Hardware tests after the refactoring".

- After five review rounds (Janek, 2026-12-06): fix forward, look for the simpler architecture first, three more rounds. The open moved into core (`editor_start`).
- #497 solved here (Janek, 2026-12-06): opening keeps the stored points, the limit applies on a change, in both apps.

## Capabilities
### Modified Capabilities
- `vibration`: a pattern's length is kept to the tenth in both apps; an opened pattern keeps its points (#497).

## Impact
- Core: `vibration.rs`, `db/vibration_patterns.rs`.
- GTK: `vibration_editor.rs`, `vibration.rs`, `vibrations.rs` and `timer/imp.rs` (callers of `play` pass the pattern's fields).
- Android: `src/ui.rs`, `ui/main.slint` (two properties), `src/app.rs` (source tests that name changed lines).
- Translations: none.
- Data: none.
- Android build environment: untouched.
- Docs: spec `vibration` (delta); OPEN-ISSUES.md (#497 out, #556 and #557 in, from the reviews); REFACTORING.md (#287, #369, #377 and #379's vibration-editor bullet out; P14 row; hardware-test lines); `meditate-core/README.md` only if the `vibration` line goes wrong.
