# Tasks: typed-texts

Base: 9902fb29ebba2ff3bb35195ff9f0a3c169027712; suites on it: meditate-core 1673 ok, meditate-android 319 ok, meditate 197 ok (2026-12-04).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint`
- [x] 1 Understand (said back 2026-12-04, Janek "go"; three decisions in proposal.md)
- [x] 2 Propose (approved: Janek "Go" 2026-12-04)
- [x] 3 Build (core 1673, android 316, gtk 198; clippy CI form, GTK form and Android target clean; hand checks 2.3, 2.4, 3.2 after the review)
- [x] 4 Review (round 1: reviewer PASS with five minor, `/code-review` five nits; fixes below), then `/simplify` (six fixes below)
- [x] 5 Specs, docs, list (check-specs green; REFACTORING: P10 ticked, #301 and #482 out, three stale notes on done work dropped; no OPEN-ISSUES item fixed; living specs merge at ship)
- [x] 6 Verify and hand over (after rounds 2 to 5 and the second /simplify: core 1674, android 316, gtk 198; earlier: core 1673, android 316, gtk 198; clippy CI form, GTK form and Android target clean; hand checks above; non-test LOC +10 against 9902fb2: the Linux clock reader, AM/PM dialog and sync arrows are new, the twice-written compositions -170; phone APK 15:45)
- [x] 7 Ship (deltas merged, archived, check-specs green; Janek "Go" 2026-12-04)

## Review Focus
- A preset whose config can't be read: empty subtitle, as today -> existing `preset_subtitle_parts_returns_none_for_corrupt_json`, kept for the new function.
- A preset with a label switched off but a uuid set: no label part, as today -> `preset_subtitle_skips_a_deleted_label` also covers the switched-off label.
- A negative number in `group_digits` (never shown, kept as today) -> the moved test keeps its `-1000` case.
- The portal answers with something other than "12h"/"24h", or not at all, or slowly: 24 h; the read is one D-Bus call with a short timeout at start -> `the_desktop_clock_setting_picks_the_hours` for the value; the timeout is checked by hand (no portal on the test machine: the GTK test run must not hang).
- A locale without AM/PM markers (German) under a 12-hour setting: "AM"/"PM" -> `time_of_day_follows_the_clock_format` takes the markers as given; the fallback is in the GTK reader, tested with empty markers.
- Midnight and noon in 12-hour: 12:00 AM and 12:00 PM -> the moved test keeps both.
- Sync states other than "set up, never synced" keep their symbol (spinner, warning, check, hidden) -> `the_sync_symbol_claims_success_only_after_a_sync` lists every state.
- An import question with one unreadable line and readable others: only the first sentence -> same test, second case.
- Another language reorders the bell title -> the templates are whole sentences; the translation tests prove each language has them.

## 1. Core
- [x] 1.1 (FAIL with a `None` stub; then PASS) `preset_subtitle_lists_its_parts_in_order`, `preset_subtitle_skips_a_deleted_label` (core `format.rs`): `preset_subtitle(config_json, &label_names)` returns `Vec<PresetSubtitlePart>` (`Stopwatch`, `Minutes(u32)`, `Breath { inhale, hold_full, exhale, hold_empty }`, `Label(String)`, `Bells(u32)`), `None`/empty for corrupt JSON. Replaces `preset_subtitle_parts` and its struct; the old tests move to the new shape. Expected: FAIL (stub) then PASS.
- [x] 1.2 (FAIL with stub note and trend; then PASS) `the_streak_card_names_record_best_or_keep_going`, `a_trend_of_zero_counts_as_up` (core `insights.rs`): `CurrentStreak { days, note: StreakNote }` with `Record`, `BestWas(u32)`, `KeepGoing`; `WeekOverWeek`/`ThirtyDayTrend { trend: Trend, pct: u32, .. }` with `Up`/`Down` and the size; `is_accent` and `glyph` follow; `glyph`'s doc says Linux-only. Expected: FAIL then PASS.
- [x] 1.3 (FAIL with an empty stub; then PASS) `the_import_question_lists_its_sentences_in_order` (core `data_io.rs`): `ImportQuestion::sentences()` returns `Vec<ImportSentence>` (`Line { line, what }`, `More(usize)`, `NothingImportable`). Expected: FAIL then PASS.
- [x] 1.4 (FAIL with a `Success` stub; then PASS) `the_sync_symbol_claims_success_only_after_a_sync` (core `sync/indicator.rs`): `SyncIndicatorState::tone()` returns `SyncTone` (`Hidden`, `Busy`, `Warning`, `Success`, `Waiting`) for every state; `OkNoTs` is `Waiting`. Expected: FAIL then PASS.
- [x] 1.5 (all four FAIL with stubs, the moved ones too, since they were re-written in core first; then PASS) `digits_group_by_the_given_separator`, `time_of_day_follows_the_clock_format`, `an_empty_tile_shows_a_dash` (core `format.rs`): `group_digits`, `ClockFormat` and `time_of_day_text(key, &fmt)` move from Android `app.rs` with their tests; `mini_stat_or_dash` and `format_time_of_day` go; the dash test is on `mini_stat_value`. Expected: the moved tests PASS at once (behaviour exists; check by breaking `group_digits`); the dash test PASS at once likewise.

## 2. Linux
- [x] 2.1 (translation test FAIL with one Russian entry emptied, restored: PASS) Preset subtitle, bell title (three templates "{every} ±{jitter}", "{every}, +{step}", "{every} ±{jitter}, +{step}"), import question, insights and tiles render core's parts. Proof: `bell_title_names_time_jitter_and_step_with_their_units` stays green with the same English text; `every_language_translates_every_text` FAIL until the nine `po/*.po` get the three strings (through `build-aux/update-translations.sh`), then PASS; `msgfmt --check` on each.
- [x] 2.2 (written with its stub, implementation added before the first run; proved by breaking "12h": FAIL, restored: PASS) `the_desktop_clock_setting_picks_the_hours` (gtk `format.rs`): `clock_format(portal_value: Option<&str>, am, pm)` gives 12 h only for "12h", 24 h otherwise; empty markers become "AM"/"PM". The portal read (gio D-Bus `ReadOne`, 500 ms timeout, once per start) and `nl_langinfo` for markers and the separator are glue. Expected: FAIL then PASS.
- [x] 2.4 (core test FAIL with stubs, then PASS; dialog checked by hand: Add Session at 15:25 under 12h shows Hour 3, AM or PM: PM, Minute 25; its spin rows have no accessible actions, so Save was not driven, the conversion is the core test) `twelve_hour_fields_round_trip_every_hour` (core `format.rs`): `to_twelve_hour(hour) -> (h12, pm)` and `from_twelve_hour(h12, pm) -> hour` for all 24 hours, 0 -> (12, AM), 12 -> (12, PM). Then the Edit Session dialog (gtk `log/imp.rs`): under 12 hours the Hour row is 1 to 12 and an `AdwComboRow` offers AM/PM; Save converts back. Expected: FAIL then PASS; the dialog by hand under a 12-hour setting.
- [x] 2.3 (by hand, scratch data, desktop set to 12h and back to 24h: neutral arrows in the header before the first sync; Log card "2:05 PM"; Sessions tile "2.875"; streak "new record", week down arrow, 30-day "-2%"; preset subtitle "15 min · Meditation") The sync symbol: `window/imp.rs` maps `tone()`; `Waiting` shows the bundled `meditate-sync-symbolic` icon untinted. Proof: by hand on the laptop: neutral arrows before the first run; in German, Stats shows a grouped session count and "–" tiles on an empty database; a 12-hour desktop setting shows "2:05 PM" in the Log.

## 2b. Added after the review (Janek, 2026-12-04)
- [x] 2.5 (replaced by R5.1 below, Janek's one-field design; FAIL with a stub that kept PM, then PASS, while it stood) `stepping_past_eleven_switches_am_and_pm` (core `format.rs`): `ClockFormat::pm_after_step(from, to, pm)` flips AM to PM when a 12-hour field reaches 12 from below, and PM to AM when it leaves 12; never at midnight (the date stays); H24 keeps it. The Linux dialog calls it on every Hour change. Expected: FAIL then PASS; the dialog by hand.
- [x] 2.6 (core FAIL with an After-only stub; GTK and Android tests FAIL while their readers still set After; then PASS) `the_marker_goes_where_the_language_puts_it` (core `format.rs`): `ClockFormat::H12` carries `MarkerAt` (`After` "2:05 PM", `Before` "오후 2:05", `BeforeTight` "下午2:05"), read from the platform's 12-hour pattern by `MarkerAt::from_pattern(pattern, token)`: Linux `nl_langinfo(T_FMT_AMPM)` with "%p", Android Kotlin `DateFormat.getBestDateTimePattern(locale, "hma")` with "a", sent as a fourth part of `timeFormat` ("12|AM|PM|ah:mm"; a missing part reads as After). Expected: FAIL then PASS; `clock_format_parses_both_conventions` and `the_desktop_clock_setting_picks_the_hours` take the pattern.

## 3. Android
- [x] 3.1 (`ui_text_is_translated_whole` FAIL for de until the nine po files had the three strings, then PASS; Android-target clippy clean after dropping four `.into()`) `ui.rs` renders core's parts for the preset subtitle, bell title (three Tr templates with "+/-"), import question, insights, insight icon (`Trend`), tiles and sync state; `app.rs` loses `group_digits`, `render_time_of_day` and `ClockFormat`'s type (its `parse` of the JNI string stays). Proof: `ui_text_is_translated_whole` FAIL until the nine `lang/*/LC_MESSAGES/meditate-android.po` get the three strings, then PASS; `msgfmt --check` on each; Android-target clippy clean.
- [x] 3.2 (emulator, Russian: the three bell titles "Каждые 120 с +/-1 мин, +5 с", "Каждые 9 мин +/-30 с", "Каждые 9 мин, +30 с"; streak "1 день · рекорд: 15" with the down arrow on the week card; tiles "15 дн.", "42"; Log "12:32"; preset subtitle "15 мин · Meditation". State 4 not seen: the app syncs at once on start, also offline, so a test account turns to the password warning before a frame; the asset compiled into the APK) `main.slint`: a fifth indicator state draws `assets/sync.svg` in the on-surface colour for `Waiting`. Emulator check: set up a sync account with an unreachable server, the arrows show before the first run; Stats tiles, a preset subtitle, an interval bell with jitter and step, an import with bad lines, all as before.

## Notes
## Pre-build questions (fresh agent), my calls
- The 30-day trend body keeps its sign: the shells write "+{pct}" for `Up` and "-{pct}" for `Down` from the size, so "+0%", "+12%" and "-12%" read as today.
- Android's three templates use Slint's positional placeholders: "{0} +/-{1}", "{0}, +{1}", "{0} +/-{1}, +{2}" in `Tr` (main.slint); their msgids join the `ids` list in `ui_text_is_translated_whole`, which only checks listed ids (task 3.1).
- `ClockFormat` moves to core; Android's JNI-string parse becomes a free `parse_clock_format(&str)` in `app.rs`, its callers follow.
- `preset_subtitle` returns `Option<Vec<PresetSubtitlePart>>`; `None` for corrupt JSON keeps the existing test.
- The source tests in `app.rs` that quote the sync indicator's lines in `ui.rs` follow the `tone()` mapping, asserting the same.
- The GTK icon gets an app-specific name (`meditate-sync-symbolic`), so no system theme replaces it.
- The tiles' shell side (streak dash through `mini_stat_value`, the Linux separator from the locale) has no host test: checked by hand on Linux in German (`LANG=de_DE.UTF-8`) and on the emulator (tasks 2.3, 3.2).
- The GTK source test `a_missing_password_shows_in_the_status` and the Android one quoting `NeedsPassword` follow the new one-line arms, asserting the same text; the warning symbol is covered by `the_sync_symbol_claims_success_only_after_a_sync`.
- Three Android tests moved to core with their functions (`render_time_of_day` x2, `group_digits`), so the Android count is 316 (base 319) and core gains them.
- The sync arrows are Material Symbols "sync" in both apps (Android assets use Material Symbols already).

## Review round 1 (reviewer + /code-review)
- R1.1 (minor, reviewer; nit, /code-review) Portals before 1.17 lack `ReadOne`: falls back to `Read`, whose value comes wrapped twice (checked on this laptop with gdbus: `(<'24h'>,)` and `(<<'24h'>>,)`). Fixed.
- R1.2 (minor, reviewer; nit, /code-review) The first read blocked the main thread up to 500 ms and could cache a timeout as 24 h: read on a thread at startup (`read_clock_format`, 5 s), `clock_format()` gives 24 h until it lands. Fixed. Limit: Log rows built before the answer show 24 h until the next rebuild.
- R1.3 (minor, both) The Slint comment named the deleted `mini_stat_or_dash`: now `render_mini_stat`. Fixed.
- R1.4 (minor, reviewer) No test for a bell with only a step: "Every 9 min, +30 s" added to `bell_title_names_time_jitter_and_step_with_their_units`. Fixed.
- Rejected (minor, reviewer) The app-side join of the import sentences, the arrows icon and the "14:05" text are not host-tested: the decisions are core's and tested; the mappings are one match each, and the hand checks above saw them.
- Open, for Janek (nit, /code-review): in the Linux dialog under 12 h, stepping Hour from 11 to 12 doesn't flip AM/PM, so 11:30 AM stepped up saves as 00:30. Android not checked.
- Open, for Janek (nit, /code-review): the marker always follows the time ("2:05 下午"); Chinese puts it first. Android had this already; Linux now shows it too.
- No second round: both reviews found only minor issues (rule: minor-only, fix, no more rounds).

## /simplify (reuse, simplification, efficiency, altitude)
- S1 (altitude, simplification) The Linux dialog branched four times on the clock: core `ClockFormat::hour_fields`, `hour_from_fields` and `hour_range`, H24 the identity; `twelve_hour_fields_round_trip_every_hour` covers both formats. `to_twelve_hour`/`from_twelve_hour` are private now. Done.
- S2 (altitude, simplification) The streak tile matched `Value(_)` and called `none.text("")` for the dash: core `NO_DATA`, both apps match `NoData` explicitly. Done.
- S3 (altitude) Both apps put the 30-day sign back by hand: core `Trend::sign()`, asserted in `a_trend_of_zero_counts_as_up`. Done.
- S4 (altitude) `time_of_day_key(..).map(text).unwrap_or_default()` in both apps: core `time_of_day_text`. Done.
- S5 (simplification) Android parsed the clock format twice in `build_ui` (REFACTORING #458 lists it): parsed once. Done.
- S6 (simplification) `let count = bells;` in a test: dropped. Done.
- Efficiency and reuse: no findings.
- After: core 1673, gtk 198, android 316; clippy CI form, GTK form and Android target clean.

## Hand-over
- Phone APK: meditate-android/android/app/build/outputs/apk/debug/app-debug.apk (2026-12-04 16:26, Kotlin's `timeFormat` changed). No hardware-only check.
- Non-test LOC against 9902fb2: +36 (the clock reader, the marker place, the Hour row's reading and typing, the sync arrows are new; the compositions both apps wrote twice are gone).
- Proposed commit message:

  android, gtk: sentences built once in core, Linux follows the clock and digit settings

  Both apps assembled the same sentences from core's keys on their
  own: the preset subtitle, the interval bell title, the import
  question, the streak and trend cards, the empty tile and the sync
  symbol. Core now returns the parts and each app only translates
  them; the bell title is one translatable sentence per case.

  Linux now groups digits in the Stats tiles and shows Log times and
  the Edit Session hour ("2 PM") by the desktop's 12/24-hour setting.
  AM/PM goes before the time where the language puts it there, in
  both apps. Both apps show neutral sync arrows instead of a check
  before the first sync.

  REFACTORING #301, #482 (P10 done).

## Review round 2 (the two additions only)
Fixes for the reviewers: task 2.5 (`ClockFormat::pm_after_step`, the Linux dialog's `connect_value_notify` on the Hour row) and task 2.6 (`MarkerAt`, `from_pattern`, `TimeOfDayKey::text`, GTK `clock_format_from` with `T_FMT_AMPM`, Android `parse_clock_format` with the fourth part, Kotlin `timeFormat` sending `getBestDateTimePattern(locale, "hma")`). After: core 1675, gtk 198, android 316; clippy CI form, GTK form and Android target clean.

### Round 2 findings (reviewer: PASS, three minor; /code-review: two important, four nits)
- R2.1 (important, /code-review) Log rows built before the clock answer kept 24 h: once a 12-hour answer lands, the Log is rebuilt (`data_changed` with `log`). Fixed.
- R2.2 (minor, reviewer; important, /code-review) Page Up/Down across noon (9 to 12, 12 to 7) left AM/PM: the flip now follows reaching or leaving 12, not the exact 11/12 pair; test cases added. Fixed.
- R2.3 (minor, reviewer; nit, /code-review) 11 PM up to 12 AM kept the date, moving a session 23 hours: no flip at midnight; the scenario and test say so. Fixed.
- R2.4 (minor, reviewer; nit, /code-review) A no-break space after the marker read as tight: any whitespace counts; test case with U+202F. Fixed.
- Rejected (nit, /code-review): Japanese "aK:mm" hours 0 to 11; Japanese is not one of the nine languages.
- Rejected (nit, /code-review): "AM"/"PM" fallbacks untranslated where the locale has none (de, ru, pl): not checked whether Android shows the same Latin markers for these locales; 12-hour time is rare in them.

### Round 3 findings (reviewer: PASS, one minor; /code-review: one important, five nits)
- R3.1 (minor, reviewer; important, /code-review) A typed hour over 12 PM (1 for 1:30 PM) flipped to AM: `pm_after_step` takes the row's page size and flips only for a step of one, a page, or a page clamped at 12; a typed hour keeps the AM or PM picked. Test cases for 1 typed over 12 PM and 12 over 1 AM. Fixed.
- R3.2 (nit, /code-review) The empty-marker fallback was a Linux-only decision: core `ClockFormat::twelve_hour`, used by both apps; asserted in `the_marker_goes_where_the_language_puts_it`. Fixed.
- R3.3 (nit, /code-review) A hand-built `Refresh { log: true, .. }`: `Refresh::LOG`. Fixed.
- Rejected (nit, /code-review): the Log rebuild after a late clock answer drops Load more's pages: the same as every sync-driven Log refresh today, and it happens once, seconds after start.
- Rejected (nit, /code-review): a dialog opened before the answer stays in 24 h: display and save use the same format, nothing is saved wrong.
- Rejected (nit, /code-review): Japanese "aK:mm": not one of the nine languages (as R2).
- After: core 1675, gtk 198, android 316; clippy CI form, GTK form and Android target clean.

## Redesign of the Linux hour row (Janek, 2026-12-04, after round 4)
Rounds 2 to 4 kept finding cases in the AM/PM switching between a 1-to-12 Hour row and an AM/PM row (typed hours, midnight, pages). Janek chose one Hour row that runs 0 to 23 and reads "2 PM": no AM/PM row, no switching.
- [x] R5.1 (FAIL with empty stubs; then PASS) `the_hour_field_reads_and_types_in_the_clock_format` (core): `ClockFormat::hour_text` ("12 AM" to "11 PM", "下午2", "14"), `ClockFormat::parse_hour(text, current)` (a marker in any case, a 24-hour number, or a bare 1 to 12 in the current half). Replaces `hour_fields`, `hour_from_fields`, `hour_range`, `pm_after_step` and their tests; task 2.5's rule is gone.
- [x] R5.2 The Linux dialog: the Hour row 0 to 23 with `connect_output` (`hour_text`) and `connect_input` (`parse_hour`); the AM/PM row and its "AM or PM" string are gone (obsolete in the po files, as the files keep them). By hand: Add Session at 16:11 under 12 h shows "Hour 4 PM" and no AM/PM row.

### Round 4 findings (reviewer: PASS, two minor; /code-review: one important, three nits, one pre-existing)
- R4.1 (minor, reviewer; important, /code-review) A typed hour a step or page from noon still flipped AM/PM; R4.2 (nit) single steps jumped 11 hours at midnight: both gone with the one-field redesign above (R5).
- R4.3 (nit, /code-review) The `Read` fallback ran after any `ReadOne` failure (two timeouts on a slow portal): only after `UnknownMethod`. Fixed.
- R4.4 (nit, /code-review) Chinese reads "下午 2:05" on Linux (glibc's pattern has a space) and "下午2:05" on the phone (ICU's has none): each follows its platform, as the spec says; the `MarkerAt` docs now say so.
- Rejected (pre-existing, /code-review) No portal answer means 24 h whatever the locale prefers: as before this change; a desktop without the GNOME key has no setting to follow.
- After R4/R5: core 1674, gtk 198, android 316; clippy CI form, GTK form and Android target clean.

### Round 5 findings, the last allowed round (reviewer: two important, two minor; /code-review: two important, four nits, one pre-existing)
- R5.3 (important, both) Text the Hour row can't read ("noon", "24") went through GTK's error path with no value: the input handler returns the current hour instead. Fixed.
- R5.4 (important, both) "12 PM" might be cut in a row sized for "23": checked on screen, the row grows; "오전 12" (Korean, local midnight via TZ) and "12 AM" show in full. No change needed.
- R5.5 (nit, /code-review) A dialog opened before the clock answer stayed 24 h: the handlers read `clock_format()` each time. Fixed.
- R5.6 (pre-existing, /code-review) Save read the hour without the text still being typed: `update()` on both rows first. Fixed.
- R5.7 (minor, reviewer) The test now asserts hour 14 reads "2 PM" literally; (nit, /code-review) `to_twelve_hour` returns only the hour. Fixed.
- Rejected (minor, reviewer) Markers with dots or spaces ("p. m.") must be typed as the locale writes them: none of the nine languages' glibc markers has them, and the stepper buttons work for every locale.
- Rejected (nit, /code-review, as R2/R3) "AM"/"PM" as the fallback where the locale has none (de, ru, pl) is not translated: for Janek to decide.
- Rejected (nit, /code-review) No GSettings read without a portal: the Flatpak always has the portal; outside it, 24 h as before.
- No sixth round without Janek's go (rule: at most five).
- After: core 1674, gtk 198, android 316; clippy CI form, GTK form and Android target clean.

## /simplify, second pass (after round 5)
- S7 (efficiency, altitude) The portal read ran on its own thread with blocking calls and a hop back: async `bus_get_future`/`call_future` on the main context; the locale reads run there too. Checked by hand: "Hour 4 PM" at 16:25 under 12 h. Done.
- S8 (altitude, simplification) `with_marker` had an unreachable H24 branch and both callers matched the clock again: one `clock_text(hour, minute)`. Done.
- S9 (simplification) `time_of_day_key` private (only `time_of_day_text` uses it); the Log's one-line `format_time_of_day` wrapper inlined; the save handler's `u8` round-trip dropped; `MarkerAt` imported in app.rs; `parse_hour` copies the text only when a marker is found. Done.
- After: core 1674, gtk 198, android 316; clippy CI form, GTK form and Android target clean.
