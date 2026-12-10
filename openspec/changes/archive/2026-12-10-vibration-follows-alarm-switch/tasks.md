# Tasks: vibration-follows-alarm-switch

Base: 7d698f5b32e950aefbf9f3cc510e10607510bcac; suites on it: core 1754, GTK 248, Android 389 (2026-12-10, the #28 run on this tree)

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint`
- [x] 1 Understand
- [x] 2 Propose (approved: 2026-12-10, the maintainer "go", text included)
- [x] 3 Build
- [x] 4 Review (round 1: our reviewer and `/code-review`; fixes were test, spec and wording only, no second round), then `/simplify` after the last review (done)
- [x] 5 Specs, docs, list (no doc names the vibration usage; #32 not in OPEN-ISSUES; check-specs names the removed test until the archive)
- [x] 6 Verify and hand over (the phone checks went to REFACTORING.md "Hardware tests after the refactoring" at the maintainer's word, 2026-12-10)
- [x] 7 Ship

## Review Focus
- Android below 13: the `AudioAttributes` branch must carry the same choice.
- Switch flipped during a session: read at each vibration, like the sound; no session case.
- Unreadable database: reads as off (existing path), no new code.
- Screen off during a session: media vibrations from a background process are dropped; the session's foreground service should count as foreground. Emulator check (dumpsys vibrator_manager) and the maintainer's phone.
- Other languages: the changed string in nine `.po` files, `msgfmt --check`.

## Tasks
- [x] Phone: test `vibrations_follow_the_alarm_switch` (Kotlin: both branches pick USAGE_ALARM or USAGE_MEDIA from `alarm`; Rust: both callers pass `bells_as_alarm()`), then the code
- [x] Phone: the new text in `main.slint` and the nine `.po` files; the Preferences pin in `app.rs` updated first

## Notes
- AOSP `VibrationSettings` (13 to 15, read 2026-12-10): alarm intensity off drops USAGE_ALARM (IGNORED_FOR_SETTINGS), media has its own setting; Battery Saver and background processes drop USAGE_MEDIA (foreground = process state up to IMPORTANT_FOREGROUND).
- Cold read (fresh agent), my calls: the old test `vibrations_are_alarms_on_every_android` is replaced by the new one (its requirement is REMOVED); I write the nine translations as in every change, the reviewer reads them; the pin in `the_bells_group_holds_the_alarm_switch` moves to the new text first; `vibrate_pattern` covers bells and both previews, plus the pulse; `bells_as_alarm()` is never called while `lock_db()` is held. Should the screen-off check show bells dropped while locked, I stop and ask before building further.
- Build: `vibrations_follow_the_alarm_switch`, the Preferences pin and the two caller pins failed first (4 failures, the missing argument and text); after the code: Android 389 passed; clippy (CI line, Android target) clean; nine `.po` pass `msgfmt --check` (only the old header warnings). check-specs names the removed test until the archive merges the delta.
- Emulator (API 33, German, Android "Alarm vibration" off, `dumpsys vibrator_manager`), switch off: start bell Usage=MEDIA finished; 1-min Timer, screen locked: end bell finished, also a 10 s pattern after the service stopped (app at process state 15); Do Not Disturb alarms only (zen_mode 3): both finished. Switch on: Usage=ALARM, ignored_for_settings (the #32 case, by choice). Found: a media vibration running when the screen turns off is cut (cancelled_by_screen_off, start bell 10 s, power pressed at 3 s); alarm vibrations are not. Question to the maintainer.
- Review round 1, /code-review: end bell and end-button pulse after the service stops: not reproduced (10 s end bell finished in the background; a vibration once started is not cut by the app leaving the foreground). DND: tested, passes. Android 9 to 12 strength for media vs alarm: not checkable on the API 33 emulator; the maintainer's phone is 15. German "vibriert" ungrammatical: question to the maintainer (approved text). Caller pin counted a text pattern: now every `vibrate_waveform(` line must pass `bells_as_alarm()`. Review Focus screen-off cases: now in the spec's MANUAL lines.
- Review round 1, our reviewer: the end bell race (same as above, not reproduced); scenarios only had source pins: MANUAL lines added; the text scenario names `the_bells_group_holds_the_alarm_switch` too; German grammar (as above).
- The maintainer (2026-12-10): a media vibration cut when the screen turns off stays as it is; German second sentence: "Die Glocken spielen und vibrieren dann über den Alarmkanal, was die sicherste Option ist."
- /simplify: the flag is `as_media` (Kotlin `asMedia`) like the audio path, callers pass `!bells_as_alarm()`; the two older pins no longer repeat the new argument; the new test keeps only the two usage choices and the callers. Kept: reading the switch inside haptics (would pull the database into the vibrator code); `MeditateAudio`'s attributes (sound content type, private). Efficiency: nothing.
- Verify (after /simplify): Android 389 passed; clippy (CI line, Android target) clean; `.po` checked. Non-test lines: +16 / -18. Not re-run on the emulator after the rename; the pins tie `!bells_as_alarm()` to `asMedia` → MEDIA.
- Artifact: `~/.cache/meditate-test/vibration-follows-alarm-switch-phone-debug.apk` (16:36, arm64 debug).
- Phone test steps:
  1. Android settings, Vibration: "Alarm vibration" off, "Media vibration" on. Meditate, Preferences: "Play Bells as Alarm" off. A pattern's play button in the chooser: it vibrates.
  2. A 1-minute Timer with a Vibration start and end bell, lock the phone after the start bell: the end bell vibrates.
  3. "Play Bells as Alarm" on, play a pattern: nothing vibrates (Android drops alarm vibrations now). Turn "Alarm vibration" back on: it vibrates.
  4. Preferences in German: the text above the switch reads "... Die Glocken spielen und vibrieren dann über den Alarmkanal, was die sicherste Option ist."
- Proposed commit message:
  android: vibration follows "Play Bells as Alarm"

  Every vibration went out as an alarm vibration, so turning off
  Android's "Alarm vibration" silenced the bells. Vibrations now go out
  as media like the sound, and as an alarm only with "Play Bells as
  Alarm" on; the text above the switch says so.

  Fixes #32
