# Core tests (P16 part a)

## Why
P16 is the test package; part a is the core crate's share: #224, #233, #240, #262, #276, #290, #304. Core tests spell out whole structs where helpers exist, repeat each other, compare a function with its own copy or a constant with itself, and one sleeps a real second. Each refactor that adds a field or moves a rule pays for that in edits. Parts b (GTK: #322, #339, #361, #380) and c (Android: #432) follow as their own changes.

## What Changes
Tests only; no production code, nothing a user sees.
- Shorter test data through the helpers that exist (`sit`, `guided_session`, `synth_event`, `starting_cue`, `BellVolume::from_percent`, `push`, `sent`, `SessionSettings::default()`), and a few new small ones where a pattern repeats (`events_of(db)`, one `insert_sip`).
- Duplicate tests merged into one; tests that check nothing deleted: `by_hand`/`same` with the test comparing `from_db` with its copy, the coordinator test that re-implements `release`, the 1 s sleep test, the seeds and `format.rs` tests that compare constants with themselves.
- Two tests made to check what their name says: the empty push really checks the events folder is created (a `MKCOL` in `Scripted`'s request log), and the bundled-uuid test covers every bundled uuid (today it misses Woodblock, Kansho and six bell rows).
- `test_helpers.rs` tidied: insert/update and insert/rename pairs share one body, `drain_events` marks all in one transaction, `sample_event` uses `DEVICE_A`, `looks_like_uuid_v4` uses `Uuid::parse_str`, the module doc matches the visibility.
- Already done, leave the list: one of the five duplicate session pairs (empty import), the `runner.rs` near-copies (now one-line wrappers), the `preset_config.rs` `sync()` helper, most `labels.rs` `Event` literals, the inline `SessionSettings` literals.
- Not done, with reason: three of the four `impl WebDav` wrappers in `orchestrator.rs` (`LandsThenTimesOut`, `ListsAGhost`, `RefusesDeletes`) stay. `fake::Scripted` cannot script "upload lands, then fails", an extra listed name or a delete error; teaching it those adds more code than the wrappers. `ManifestGetFails` becomes `Scripted`.

## Decisions
- Split P16 into three changes, core first (Janek, "Go").
- `boot_time_now_advances_across_a_real_sleep` (10 ms) stays: it is the only test that the clock really moves; only the 1 s `unix_now` test goes (my call).
- The three `WebDav` wrappers above stay (my call, reason above; shown for Janek's go).
- `timer.rs`: the cited lines never existed; the two near-duplicate pairs there now (JSON round trip and "restart", elapsed twice) are merged (my call).

## Capabilities
None (`skip_specs: true`): no behaviour changes. No test named in a living spec is deleted or renamed (three `presets.rs` fuzz tests named in `presets/spec.md` are only made cheaper and keep their names).

## Impact
- Core tests in: `db/sessions.rs`, `db/events.rs`, `db/labels.rs`, `db/presets.rs`, `db/mod.rs`, `db/test_helpers.rs`, `db/bell_sounds.rs`, `db/interval_bells.rs`, `db/box_breath_phases.rs`, `db/vibration_patterns.rs`, `db/guided_files.rs`, `error.rs`, `audio_files.rs`, `sync/orchestrator.rs`, `sync/coordinator.rs`, `session/settings.rs`, `session/mod.rs`, `bells.rs`, `preset_config.rs`, `bell_volume.rs`, `seeds.rs`, `format.rs`, `time.rs`, `timer.rs`.
- GTK, Android, translations, data, Android build environment: untouched.
- Docs: REFACTORING.md (the seven items out; P16 row notes part a).
