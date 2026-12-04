# stats-chart (P9: #456)

## Why
The phone's Stats chart reads the database again (up to 365 days) when
Bars/Line is switched, though Slint switches the renderer itself, and on
every size report (startup, rotation), though only the line's pixel
coordinates depend on the size. Every Stats refresh hands the heatmap 13
new column models, so Slint rebuilds all 91 cells. The heatmap's level
colours are written twice and the insight icon is an int decoded by a
nine-way ladder.

## What changes
- Android: `chart-kind-changed` and its handler go; the SegmentedButton's
  two-way binding to `stat-chart-kind` is all the toggle needs.
- The line and area are built in a fixed 1000 x 100 viewbox that the
  Path stretches over the plot (`fit: fill`; the stroke stays 2 px), so a
  size change needs no Rust at all (review R1.5). The size report
  (`stat-plot-size`, `stat-plot-w`/`-h`, the plot's `init` and `changed`
  handlers) goes. The path geometry moves to a pure `app::chart_paths(bars)`.
- The heatmap is one flat `stat-contrib-cells: [ContribCellData]` (91,
  column-major) placed by x/y in Slint and updated with `app::put_rows`;
  `ContribCol` goes.
- One `pure function level-color(int)` for the cells and the legend.
- `InsightRow.icon` is a Slint `export enum InsightIcon`.
- Visible: nothing.

## Decisions
- Janek, 2026-12-04: the package as said back (go).
- My call (review R1.5): Slint's `fit: fill` in place of a size report kept in a Rust `Cell`, as approved; same look, less code, and the startup report that could be lost goes with it.

## Where it reaches
- Android: `src/ui.rs`, `src/app.rs` (`chart_paths`, tests), `ui/main.slint`.
- Core, GTK: none (GTK draws with Cairo on demand). Translations: none.
  No schema, sync, migration or build-environment change.
- Docs: stats spec (delta), REFACTORING.md (#456 out, P9 done, a hardware line).
