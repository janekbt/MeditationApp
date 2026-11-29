# Tasks: count-and-minutes

Base: 6ae691dd9cbcd4b176647bf796be3395939e3a2a; suites on it: meditate-core 1673 + integration 4, 11, 3 ok (2026-11-29, rerun now); meditate-android 313 and meditate (GTK) 197 ok at this same commit (stats-reads ship).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (no `.slint` change; `ui.rs` glue only)
- [x] 1 Understand (said back; decision: "0m" under 30 s everywhere, Janek 2026-11-29)
- [x] 2 Propose (approved: Janek "go" 2026-11-29)
- [x] 3 Build (suites: core 1669 + 4, 11, 3; android 313; gtk 197; clippy host all-targets, CI form and Android target clean)
- [x] 4 Review (round 1: reviewer + `/code-review`, minor-only: fixed, no more rounds; `/simplify` applied)
- [x] 5 Specs, docs, list (check-specs green; DECISIONS: the typed-key example; REFACTORING: #295, #296 out, the #338, #339, #482 and R13 pointers, P9 row, two hardware lines; no OPEN-ISSUES item)
- [x] 6 Verify and hand over (refactor package: after /simplify core 1669 + 4, 11, 3; android 313; gtk 198; clippy host all-targets, CI form and Android target clean; check-specs green; non-test LOC 60,891 -> 60,758 (-133); hardware checks in REFACTORING.md)
- [x] 7 Ship (2026-11-29: deltas merged, folder archived, check-specs green)

## Review Focus
- Another language: the merged arms call ngettext/`@tr` with n = 1, which picks the singular form the `One` arm picked; every singular carries `{n}` (ru, pl checked; the rest checked by grep), so no text changes.
- Zero: `hm_secs_key`/`hm_compact_key` give the dash only for exactly 0 s; `hm_mins_key(0)` stays "0m"; a zero count of bells shows no chip, of intervals "None enabled", of streak days the invitation.
- Negative seconds (a clock moved back): `round_mins` clamps to 0, as `goal` and `log_card_minutes` did.
- 100 h and more: `hm_compact_key` still drops the minutes.
- An old database, a second device: nothing stored changes.

## 1. One rounding rule (#295)
- [x] 1.1 Proof (FAIL: left Empty, right MinsOnly(0); then PASS): `stats_totals_round_to_the_nearest_minute` asserts `hm_compact_key(29 s) == MinsOnly(0)` and the dash for 0 s: FAIL, then `round_mins`, `hm`, the three keys rebuilt on it: PASS. The other h/m tests keep their values (`hm_mins_key` tests take minutes); `hm_secs_key_emits_empty_only_for_zero` and `hm_compact_key_emits_empty_for_zero` folded into it. `hm_mins_key` is the one split; `hm_secs_key` and `hm_compact_key` sit on it.
- [x] 1.2 `contrib`, `goal`, `date_math`, `bells::legacy_minutes`, `log_card_minutes` on `round_mins`. Refactor: their existing tests stay green.

## 2. Counts without the English rule (#296)
- [x] 2.1 `StreakKey { Zero, Days }`, `IntervalsCountKey { None, Enabled }`, `SessionCountKey` out, `PresetSubtitleParts.bells: usize`; both apps' callers. Refactor: the existing key and subtitle tests change their expected shape only.

## Pre-build questions (fresh agent), my calls
- None that matter. `round_mins(secs: i64) -> i64`, clamping negatives inside; the u64/u32 callers convert at the call.
- `SessionCountKey`'s doc names toasts that never used it; it goes with the type.

## Review round 1 (reviewer + /code-review), minor only
- R1.1 GTK heatmap screen-reader name: a day under 30 s read "no sessions". Janek: every past day reads "{date}: {mins} minutes", "no sessions" goes (obsolete in the nine po files via update-translations.sh). Proof: `meditate-gtk/src/stats/imp.rs::a_heatmap_day_reads_its_minutes_even_at_zero` FAIL ("no sessions") then PASS.
- R1.2 Test indentation in `preset_subtitle_parts_counts_the_bells_that_ring`: fixed.
- R1.3 Proposal named a private `hm`: reworded (the split is `hm_mins_key`).
- R1.4 Android goal hero lines too long: one `mins` closure.
- R1.5 REFACTORING.md stale lines (#295, #296, #338 bullet, #339 bullet, R13): step 5.
- Rejected: `PresetSubtitleParts.bells` back to an `Option` (/code-review nit): #296's fix asks for a plain count; "0 shows no chip" is no decision of its own.

## /simplify
- Done: `hm_secs_key` and `hm_compact_key` take `secs: i64` (GTK `secs_to_duration` and five Android `Duration` wrappers gone, no `try_from`); `bells` field shorthand; the stale streak comment; DECISIONS.md's `IntervalsCountKey` example.
- Done (reuse): the "Recovered N min session" notice truncated (`/ 60`) in both apps; it now uses `log_card_minutes`, like its Log card (log delta; the shells' one call is glue, the rule's test is `log_card_minutes_rounds_to_nearest_and_floors_at_one`).
- Skipped: a "had practice" flag or key on `ContribCell` to keep "no sessions" (altitude): Janek chose "{date}: {mins} minutes" for every past day, so there is nothing left to tell apart.
- Skipped: `streak_key`/`intervals_count_key` as trivial matches: #296's fix keeps them; the zero case is the decision.

## Commit message (proposed)
core: one minute rule, counts without the English plural split

#295: seconds become minutes by one `round_mins` (Stats, heatmap, goal,
week card, bells, Log cards, the recovered-session notice) and one
hours-and-minutes split. Under 30 s a Stats time reads 0m everywhere;
the dash means no practice. The laptop heatmap reads every past day's
minutes to screen readers.

#296: the count keys lose their One/Many split; the plural call picks
the form per language, so no text changes.
