# Tasks: guided-focus-one-client

Base: 33188a9f94c51a0e060402e750b76408e6f90d45; suites on it: Android 395 passed (2026-12-16); core and GTK untouched by this change. Uncommitted on the base: REFACTORING.md trims from the 2026-12-16 hardware tests (not part of this change).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` not needed (no Android UI touched)
- [x] 1 Understand
- [x] 2 Propose (approved: 2026-12-16, the maintainer "Go"; cold read: no questions)
- [x] 3 Build
- [x] 4 Review (our reviewer and `/code-review`: one round, nits only), then `/simplify` after the last review (done)
- [x] 5 Specs, docs, list (check-specs green; no doc names the lookup; nothing for OPEN-ISSUES)
- [x] 6 Verify and hand over (Android suite 395 passed, host clippy clean, debug APK built 2026-12-16 14:18 and installed on the FP5; waiting for the device test)
- [x] 7 Ship (2026-12-16, the maintainer: commit and push)

## Review Focus
- A stop from the notification (the service's context) and a stop from the app (the activity) -> both give back the request the start made (the test pins every focus call to the application context).
- A preview in Manage Files, then a session -> same functions, same context; covered by the same test.
- A resume that Android refuses -> `markFocusLoss`, unchanged.
- A stale listener from before an app update -> gone with the process; nothing to migrate.

## 1. One context for the audio focus
- [x] 1.1 Extend `the_guided_player_owns_its_audio_focus` (Kotlin can't run on the host, so it reads the file like today): `requestFocus` and `abandonFocus` get the AudioManager from `context.applicationContext`. Files: `meditate-android/src/app.rs`, `meditate-android/kotlin/MeditateGuided.kt`. Proof: FAIL on the base, then PASS; device test.

## Notes
- Build: the extended test failed on the base ("requestFocus: one AudioManager"), passed after the two lines. Suite: 395 passed.
- Review round 1, our reviewer: PASS, no findings (a focus-loss callback already queued just before a stop could reach the next start: set aside, needs another app taking the audio within milliseconds).
- Review round 1, /code-review: (3) nit, accepted: the test now checks every AudioManager lookup in the file, not only the two functions (breaking check: one lookup back on the caller's context fails it). (1) pre-existing, set aside: a stale listener posts the current playback's number; with one AudioManager no stale request is left, and the proposal left the tagging out. (2) pre-existing, set aside: `abandonAudioFocusRequest` only throws when the system server is gone, which restarts the app's audio anyway. (4) nit, set aside: normalising the context at the entry points instead of at the lookups is the same rule moved; the file-wide test keeps it. (5) nit, set aside: a bug found and fixed in one change leaves nothing open for OPEN-ISSUES.md. Test-only fix: no second round.
- /simplify: the two lookups now use MeditateAudio's existing `audioManager` helper, made shared and based on `context.applicationContext` (reuse + simplification, merged); the bells' volume and device calls get the same single instance, the same global state. The test asserts the guided player has no `getSystemService` of its own and the helper uses the application context (breaking check: the helper back on the caller's context fails it). Altitude and efficiency: clean (an AudioManager field next to `focusRequest` would be the same size plus a field). Suite: 395 passed.

## Hand-over
APK: `meditate-android/android/app/build/outputs/apk/debug/app-debug.apk` (debug, 2026-12-16 14:18, installed on the FP5). Non-test lines: -3 against the base.

Test steps on the FP5:
1. Guided, any file: Start Session, Pause in the app, Resume, Pause from the notification, Resume from the notification, then Pause and Discard.
2. Start Session again: the track plays, no "Couldn't start playback".
3. Discard it; `adb shell dumpsys audio` lists no Meditate entry under "Audio Focus stack entries".
4. A Timer session with bells: bells ring as before (they share the AudioManager lookup now).

Commit message (after the device test and go):
```
android: one AudioManager for the guided track's audio focus

A guided start after a paused and resumed session showed "Couldn't
start playback" until the app restarted. The player asked for the
audio through the application context at the start, through the
activity at a resume and gave it back through the service; Android
files each AudioManager's request separately, so one stayed behind and
its loss cancelled the next start. Every lookup now goes through
MeditateAudio's shared one, on the application context.
```

## Device check (2026-12-16, by Claude on the FP5, the maintainer unlocked it)
Guided brahmavihara-1: Start, Pause and Resume in the app, pause and play through the media control: one focus entry throughout, always the same AudioManager (before the fix a resume added a second one). Discard: no Meditate entry left in the focus stack. Start again: the session runs and the track plays. Bell test in Preferences plays; no exception in the log. No session saved (3153 as before).
