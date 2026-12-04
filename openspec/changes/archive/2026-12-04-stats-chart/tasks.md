# Tasks: stats-chart

Base: 0a93696cc3b046bf1eee186cb8c51814452401eb; suites on it: meditate-android 319 ok (2026-12-04; core and GTK untouched by this change).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint`
- [x] 1 Understand (said back, Janek "go" 2026-12-04)
- [x] 2 Propose (pre-build questions answered below; approved: Janek "go" 2026-12-04)
- [x] 3 Build (android 322; Android-target clippy clean)
- [x] 4 Review (round 1: reviewer + `/code-review`; round 2 minor-only; `/simplify` below)
- [x] 5 Specs, docs, list (check-specs green; REFACTORING: P9 done, #456 out, 244/510/601/602 updated, one hardware line)
- [x] 6 Verify and hand over (refactor package: android 322; clippy Android target and CI form clean; emulator check above; non-test LOC -68: app.rs +22, ui.rs -65, main.slint -25; hardware checks in REFACTORING.md)
- [x] 7 Ship (delta merged, archived, check-specs green; commit after Janek's go)

## Review Focus
- An empty history (no bars: empty paths), a period with one bar, a size report before the first data.
- A period switch whose read fails: the bars, and so the paths, stay those of the shown period.
- Bars/Line switched, then rotated, then switched back: the line matches the bars.
- The heatmap's layout at 360 px and wider: square cells, 3 px gaps, height as today; the today border and future opacity.
- Every insight variant keeps its icon.

## 1. Android
- [x] 1.1 (FAIL: empty line; then PASS) `chart_paths_fill_a_fixed_viewbox` (android, host): `chart_paths(&[0.0, 1.0])` gives line "M 250.00 100.00 L 750.00 0.00" and area "M 250.00 100.00 L 250.00 100.00 L 750.00 0.00 L 750.00 100.00 Z"; `chart_paths(&[])` gives two empty strings (R1.5).
- [x] 1.2 (FAIL; then PASS) `the_chart_redraws_from_what_it_shows` (android, source): main.slint has no `chart-kind-changed`, no `stat-plot-` and no hook on the kind toggle; both Paths have a 1000 x 100 viewbox with `fit: fill`; `render_chart` builds the paths with `app::chart_paths(&bars)` (R1.5).
- [x] 1.3 (FAIL; then PASS) `the_heatmap_is_one_list_changed_in_place` (android, source): main.slint has `in property <[ContribCellData]> stat-contrib-cells`, no `ContribCol`, one `pure function level-color(` used by cells and legend; `show_stats` uses `put_rows(ui.get_stat_contrib_cells()`; `InsightRow` has `icon: InsightIcon`, no `icon-id`.

## Pre-build questions (fresh agent), my calls
- The 320 x 120 fallback and the size callback: moot after R1.5 (no size report).
- The heatmap stays 13 x 7 (core's 91 cells): cell `(width - 12 * 3px) / 13`, x/y from `floor(i / 7)` and `mod(i, 7)`, height `7 * cell + 6 * 3px`.
- `InsightIcon` variants follow `InsightKey` (streak, trend-up, trend-down, preferred-time, typical-session, longest-session, milestone, daily-rhythm, no-data); the exhaustive match stays in ui.rs; Slint keeps a choice over the enum.
- `level-color` is a pure function on MainWindow.
- Tests 1.2 and 1.3 are source tests like the other ui.rs checks (ui.rs and Slint don't run on the host); no comment in the handler names `refresh_chart`.
- One bar: a lone `M x y` line and a flat area, as today.

## Emulator check (MCP debug APK, slint-api35, 39 sessions)
- Heatmap: 13 x 7 square cells, 3 px gaps, today ringed, future days dimmed, legend colours as the cells; every insight icon as before.
- Bars to Line: the line and area sit on the bar slots; rotated to landscape, the line follows the new width; back to portrait.

## Review round 1 (reviewer + /code-review)
- R1.1 (important, reviewer) The rotation test passed with the size never stored: asserts `PLOT_SIZE.set((w, h));` in the handler and `PLOT_SIZE.get()` in `draw_chart_paths`.
- R1.2 (minor, reviewer) Own `read`/`body` helpers duplicated `mod tests`' `slint_code`/`ui_fn`/`handler`: the three tests moved into `mod tests`, the module went.
- R1.3 (minor, reviewer) The toggle test only checked the callback name: also no `changed stat-chart-kind` and no `index-changed` on the kind SegmentedButton (failed with one added, then restored).
- R1.4 (minor, reviewer) The InsightRow comment: `accent` tints the icon and the title.
- R1.5 (pre-existing, /code-review) The plot's `init` size report fires before Rust registers its handler, so the line could stay drawn for 320 px until a width change. Gone at the root: the paths are built in a fixed 1000 x 100 viewbox and the Path stretches them (`fit: fill`, `i-slint-core/graphics/path.rs:284`: the points are transformed, the stroke stays 2 px); the size report, `PLOT_SIZE` and `draw_chart_paths` go. Test 1.1 is now `chart_paths_fill_a_fixed_viewbox` (failed against 320 x 120, then passed); 1.2 asserts the fixed viewbox and `fit: fill` on both Paths and no `stat_plot` in ui.rs.
- R1.6 (nit, /code-review) `level-color` sat inside the chart block: moved next to the heatmap's properties.
- Rejected, for Janek (pre-existing, /code-review): in Line mode the points sit at `(i + 0.5) / n` of the width while the bars have 2 px gaps, so the first and last points are about 1 px off their bar centres. Not visible at phone size; unchanged by this change.
- Noted for step 5 (both): REFACTORING.md:244 names `insight_icon_id`.
- Emulator after R1.5 (`fit: fill`): the line and area sit on the bar slots in portrait and stretch across the plot in landscape; the stroke is 2 px on the flat and the slanted parts alike; the heatmap cells stay square in landscape.

## Review round 2 (fix reviewer + /code-review on R1)
- R2.1 (nit, /code-review) The fit insets a Path by its stroke width (`items/path.rs:174-179`), so the 2 px line sat up to 1 px inside the unstroked area: the area Path gets `stroke-width: 2px` (no stroke colour, nothing drawn); asserted in `the_chart_redraws_from_what_it_shows` (failed without it).
- R2.2 (pre-existing, /code-review) The vibration editor's comments called its pixel-pinned viewbox "1000x100, same technique as the stats chart" and said a fixed viewbox can't work: both now say why it keeps pixels (its dots and touch mapping).
- Step 5 (both): REFACTORING.md 244, 510, 575-579, 601, 602.
- Round 2 was minor-only: fixed, no further round.

## /simplify (four angles)
- Done (reuse): the vibration editor's Line branch built the same line and area-to-baseline strings: one `app::polyline_paths(points, baseline)`, used by `chart_paths` and the editor (its strings are byte for byte as before); the editor's two branches return the pair.
- Done (efficiency): `write!` into the strings in place of a `format!` per point.
- Done (simplification): `stat-chart-kind` is a private property (no Rust reads it now); the heatmap's block comment no longer repeats `level-color`'s ramp.
- Done (altitude, test): the toggle check ends at the plot's `HorizontalLayout`, not at a brace's indentation.
- Skipped (simplification, the agent called it optional): inline `refresh_chart` into the period handler; its name carries the period revert and a test reads it.
- Accepted (altitude): the area's `stroke-width: 2px` is the smallest way to give both Paths the same fit inset.
