# Core kept items (P15 part 3c)

## Why
The last part of P15: the three kept REFACTORING items #303, #487 and #289 (from P6), and the bug #309 that waits for #303's lead-in bullet. Most of it is duplicated or misplaced code; two parts change what a user sees: the export file is named differently in the two apps, and a typed lead-in length is rounded twice.

## What Changes
- The export file has one name in both apps, from core: `meditate-backup-YYYY-MM-DD_HHMMSS.csv` (Android today: `meditate-sessions-YYYY-MM-DD.csv`).
- A sync pass whose status write fails afterwards returns (and logs) its real outcome instead of a database error. Nothing visible: both apps only log that result, and the status shown comes from the database, which the next pass writes again.
- The lead-in length is rounded once to 10 ms (0.1049 s is 100 ms, not 110 ms); 1.235 s and 1.005 s stay 1240 ms and 1010 ms.
- Android builds the lead-in noise once per length instead of on every bell (no visible change; a hardware check goes to REFACTORING.md).
- The two walkers over stored audio files use one id rule (the name up to the first `.`); deleting a sound still leaves a `.part` to the startup sweep, since it may be a download in flight.
- Everything else is code only, nothing visible: see tasks.md groups 4 to 6.
- Left out, with Janek's approval to strike them: `ModeSetupVisibility` (#289; collapsing it moves the Setup row rules into both apps), two devices compacting at once (#487 sync bullet; one user practically never triggers it, a real fix needs conditional WebDAV writes). The #487 claim "a push error replaces the pull error" is no longer true (`orchestrator.rs` returns the pull error) and leaves the list.
- Already done before this change, leave the list: `x_label_kind`, `seeds.rs` literals, the `insights.rs` percent change, Android's editor preview counter, `media_tap`, `set_breathing` clamping, the default import name, the misplaced `format.rs` docs, `CONTRIB_COLS/ROWS`.

## Decisions
- Export name: Linux's `meditate-backup-YYYY-MM-DD_HHMMSS.csv` for both (Janek).
- `ModeSetupVisibility` and the compaction race: struck with their reason (Janek).
- The week start lookup moves from core to GTK (Janek, after asking why).
- Rounding once keeps a float-noise guard (`+ 1e-9` before rounding hundredths) so 1.005 s (1.00499… as a float) still gives 1010 ms as today (my call).
- Android's noise cache: `lead_in()` still reads the switch and length on every bell (so a change or a synced change counts at once) and caches only the samples of the last length, as GTK caches one WAV per length; the JNI copy per bell stays (passing it only on a Bluetooth route needs Kotlin to report the route first) (my call).
- "Now" for the export name comes from a new core `time::now_local_naive()` (as `today_local`), not from glib's clock (my call).
- Kotlin's fallback name when none is passed becomes `meditate-backup.csv` (my call).

## Capabilities
### Modified Capabilities
- `backup-import`: the export file's name.
- `preferences`: the lead-in length is rounded once.

## Impact
- Core: `date_math`, `time`, `format`, `data_io`, `local_folder`, `preview` (doc), `goal`, `seeds`, `audio_files`, `contrib` (doc), `lead_in`, `settings_keys`, `preset_config`, `session` (media anchor), `sync/runner`.
- GTK: `stats/imp.rs` (week start, chart unit), `data_io.rs` (export name, one CSV reader), `mpris.rs`, `timer/imp.rs` (setup summaries), `format.rs` (week start moved in).
- Android: `ui.rs` (lead-in cache, export name, preset snapshot without JSON, setup summaries), `app.rs` (CSV format, media anchor, log grouping, source tests), `kotlin/MeditateFilePickerActivity.kt` (fallback name).
- Translations: none.
- Data: none (no schema, setting or event change).
- Android build environment: untouched.
- Docs: REFACTORING.md (#289, #303, #487 out, P15 row ticked, hardware line), OPEN-ISSUES.md (#309 and the #487 sync bullet out), living specs through the deltas.
