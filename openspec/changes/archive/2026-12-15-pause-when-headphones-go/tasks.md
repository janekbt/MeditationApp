# Tasks: pause-when-headphones-go

Base: 5f9002ac1868b427dbbbbae1b19f95dc7182ba5b; suites on it: Android 393 passed (2026-12-15); core and GTK untouched by this change

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (no Android UI touched, loaded by the gate)
- [x] 1 Understand
- [x] 2 Propose (approved: 2026-12-15, the maintainer "Go")
- [x] 3 Build
- [x] 4 Review (our reviewer and `/code-review`: two rounds, the second minor only), then `/simplify` after the last review (done)
- [x] 5 Specs, docs, list (check-specs: only the living guided spec's old test name until the archive; README has no line on it; #33 is a GitHub issue, not in OPEN-ISSUES)
- [x] 6 Verify and hand over (Android suite 395 passed, clippy host and aarch64 clean, debug APK built 2026-12-15 18:47; waiting for the device test)
- [x] 7 Ship (2026-12-15, the maintainer: hardware checks to the REFACTORING.md list, commit and push)

## Review Focus
- A second pair still connected when one goes -> Android sends no "noisy" then; nothing pauses (no test: Android's broadcast, device test covers one pair).
- The device callback reports every connected output once when it is registered -> a "back" tap with no unplug pause does nothing (`headphones_coming_and_going_leave_other_states_alone`).
- A Bluetooth earbud flickering off and on within a second -> pause then resume, the expected outcome (unplug test).
- The app restarted (recovery) during the unplug pause -> stays paused; the mark lives only in memory (proposal, my call).
- Preparation phase -> the headphones' button pauses there too; same rule (`toggle_action`), covered by the shared path, not a separate case.
- A guided track: its own unplug receiver went, so the pause must come from the session (guided delta scenario; device test).
- A guided preview in Manage Files when the headphones go -> keeps whatever it does today; checked while building (task 3.1).
- Bells already stop when the output changes (existing bells rule) -> unchanged.

## 1. The decision (app.rs)
- [x] 1.1 Tests `unplugged_headphones_pause_and_replugging_resumes` and `headphones_coming_and_going_leave_other_states_alone`: two new taps (headphones gone, headphones back); gone while running gives Pause, the pause is marked as the headphones'; back gives Resume only while that mark stands; any Pause or Resume through `pause_or_resume` clears it; gone while paused or in overtime and back while running give nothing. Files: `meditate-android/src/app.rs`. Proof: FAIL on a stub, then PASS.
- [x] 1.2 The tick loop marks the pause after a "gone" tap applied Pause. Files: `meditate-android/src/ui.rs`. Proof: the unplug test pins the mark right after the button (it failed until the line existed); device test.

## 2. Listening (Kotlin)
- [x] 2.1 Test `the_session_service_hears_headphones_come_and_go` (Kotlin can't run on the host, so it reads the service): onCreate registers the noisy receiver and a device callback, they write the two new codes, onDestroy unregisters both; the code table in `SessionTap` lists them in Kotlin's order (extend the existing code-order test). Files: `kotlin/MeditateSessionService.kt`, `kotlin/MeditateAudio.kt` (headphone types shared). Proof: FAIL then PASS.

## 3. Guided
- [x] 3.1 The guided track's session unplug receiver goes; `disconnected_headphones_pause_the_track` is removed (its scenario now points at the unplug test). Check what a preview does on unplug before removing anything it uses. Files: `kotlin/MeditateGuided.kt`, `src/app.rs`. Proof: suite green, device test.

## Notes
- Cold read, my calls: (1) a guided preview keeps stopping when the headphones go: the noisy receiver in MeditateGuided stays for previews only, a session track no longer registers it. (2) "back" is written only when, after an added device, media is routed to headphones again (`MeditateAudio.headphones` non-null), not on an added mic. (3) a pause from a call or a failed track clears the mark like any `pause_or_resume`. (4) "gone" pauses during preparation too, as the headphones' button does. Order: the mark is set after `invoke_end_button_tap`, which itself clears it. New tap codes 9 and 10, after Shake.
- Build: the unplug, listening and code-order tests failed on stubs; `headphones_coming_and_going_leave_other_states_alone` passed on the stub (it always answered nothing). Breaking check: "back" without the mark fails it and the unplug test. Suite: 395 passed.
- The guided player can't tell a preview from a session track, so `startAudio` got a `session` flag (JNI signature in `kotlin.rs`, `guided::play` already had it); its unplug receiver registers only for a preview. The listening test replaced `disconnected_headphones_pause_the_track`.
- The service's receivers are fields, registered in onCreate, unregistered in onDestroy; the listening test was adjusted to that shape after its first run (it looked for them inside onCreate).
- Review round 1, our reviewer: (1) CRITICAL, accepted: Android sends "noisy" only while media plays or an app holds the audio, so a silent Timer between bells may never hear it; "gone" now also comes from the device list (a headphone output removed and none left). Noisy stays, as it comes first for a guided track; a second "gone" finds the session paused. (2) a blank line too many: fixed.
- Review round 1, /code-review: (1)+(2) IMPORTANT, accepted: "back" checked the media route (can lag for Bluetooth) and fired on any added device while some headphones were connected; "back" and "gone" now look at the added/removed devices themselves (`MeditateAudio.isHeadphones`: an output of the bells' headphone types). Test `the_session_service_hears_headphones_come_and_go` pins both; it failed until the Kotlin change. (3) a guided session track has no fallback receiver if the service's registration fails: set aside, registering a system broadcast receiver and a device callback in a running service does not fail in practice, and the old receiver would double the pause path. (4) "gone" pauses in preparation: intended (proposal, my call, as the headphones' button). (5)(6) RELEASE.md, other change. (7) the decision sits in the Android shell, not core: set aside, the behaviour is Android-only by the maintainer's decision (Linux left out), and it sits next to `session_tap`, which already decides the headphones' button there. (8) the mark's order is pinned by source distance in ui.rs: kept, it's the codebase's way of pinning glue order; a failure points straight at the two lines.
- Review round 2, /code-review: (1) "back" may resume before Android moves media to returning Bluetooth earbuds: kept for the device test; Android adds the device and routes it in the same policy step, and a bell rings through MeditateAudio, which aims at the headphones media plays on when it rings. Device check: guided session, earbuds off and on, no speech from the speaker. (2) `getDevices` may still list the removed device inside onAudioDevicesRemoved: set aside, AudioManager builds the added/removed arrays by comparing the old list with the new one it just read, so the list is already the new one; the device test covers it (silent Timer, earbuds off). (3) a second pair or a USB DAC still connected: no pause, by the proposal (media and bells move to it, not to the speaker). (4) F-Droid build: other change. (5) decision in the shell, (6) failure only logged: set aside as in round 1. (7) RELEASE.md: other change. (8) the route comment sat above the new functions: moved back to `headphones()`.
- Review round 2, our reviewer: PASS; the proposal's "gone" decision line still named only the noisy broadcast: updated.
- /simplify: the headphones' mark is now set where the decision is made (`session_tap`'s "gone" arm) and cleared only by a resume, so `mark_unplugged`, the ui.rs lines and the source-order pin in the unplug test went (breaking check: clearing on every toggle fails the unplug test); one set of headphone types in MeditateAudio (`isHeadphones`, also used by `headphones()`), with a line on why `anyHeadphones` reads the device list; the code-order test uses `TAPS.len()`; shorter comments, a TAG constant in the service. Skipped: a Kotlin "sent gone" flag to save the 10 s tap wake lock of the registration report and of a doubled "gone" (it would copy Rust's decision into Kotlin; the cost is one short wake lock per session start or unplug); dropping the `toggle_action` check in "back" (it keeps a stale mark from resuming anything but a pause); reusing `MeditateAudio.audioManager` (private, a one-line lookup). Suite: 395 passed.

## Hand-over
APK: `meditate-android/android/app/build/outputs/apk/debug/app-debug.apk` (debug, 2026-12-15 18:47). Non-test lines: about +68 (new behaviour).

Test steps on the FP5 (no other media app playing or paused, so nothing else holds the audio):
1. Timer 5 min with Bluetooth earbuds, interval bell every minute. After the start bell switch the earbuds off: the session pauses at once, no bell from the speaker. Switch them on: it resumes by itself.
2. Same with wired or USB-C headphones: pull them, plug them back in.
3. Box Breath with sounds, earbuds off and on: pauses and resumes the same way.
4. Guided session with earbuds: off pauses session and speech (no speech from the speaker), on resumes both, also no speech from the speaker on the way back.
5. Earbuds off (paused), tap Resume, then Pause, then earbuds on: stays paused.
6. Earbuds off during the overtime of a Timer: nothing changes.
7. Manage Files: play a preview with earbuds, switch them off: the preview stops.

Commit message (after the device test and go):
```
android: pause the session when the headphones go (#33)

Only a guided track paused when the earbuds disconnected; a Timer or
Box Breath ran on and its next bell rang from the loudspeaker. Now
every session pauses when the last headphones go (Android's noisy
broadcast or the device list, as noisy only comes while media plays)
and resumes by itself when headphones come back, unless the user
paused or resumed in between. Phone only: Linux does not watch the
output live.

Fixes #33
```
