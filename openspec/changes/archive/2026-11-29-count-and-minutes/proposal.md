# count-and-minutes (P9: #295, #296)

## Why
Seconds become minutes by the same `(secs + 30) / 60` in seven places, and the
hours-and-minutes split is written three times; the copies already disagree
under 30 s (a Stats tile shows "–", the longest-session row "0m"). The count
keys split One from Many, an English rule: every `One` arm calls the same
plural function as `Many`, and the translations pick the form per language.

## What changes
- Core `format::round_mins(secs)`: the one rounding rule (half up, negatives
  are 0), used by `contrib`, `goal`, `date_math` (today counts from 1 minute),
  `bells::legacy_minutes`, `log_card_minutes` and the h/m keys.
- One hours-and-minutes split, `hm_mins_key`, now taking minutes (its callers
  have minutes); `hm_secs_key` adds "zero is the dash", `hm_compact_key` adds
  the 100 h rule on top of `hm_secs_key`.
- Decision (Janek): under 30 s a Stats time reads "0m" everywhere; the dash
  only means no practice at all.
- `StreakKey { Zero, Days(n) }`, `IntervalsCountKey { None, Enabled(n) }`;
  `SessionCountKey` and `BellsCountKey` go, the callers pass the count
  (`PresetSubtitleParts.bells: usize`, 0 = no chip).

## Where it reaches
- Core: `format.rs`, `contrib.rs`, `goal.rs`, `date_math.rs`, `bells.rs`.
- GTK: `format.rs`, `log/imp.rs`, `timer/imp.rs`, `preset_subtitle.rs`.
- Android: `ui.rs` (streak, intervals, bells, goal hero).
- Translations: none; every singular already carries `{n}` (checked in both
  apps' nine languages), so the text stays the same.
- Docs: the stats spec (the 29 s scenario), REFACTORING.md (#295, #296 out,
  the #338 and #339 bullets that point at #296, the P9 row).
- No schema, sync, migration or build-environment change.

Dropped: removing `log_card_total_secs`; it goes with the Log sections in
log-sections (#329).
