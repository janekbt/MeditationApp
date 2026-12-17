# Tasks: do-not-disturb

Base: 88350f74389e2dd937c612b16131cb48137ae766; suites on it: core 1757, Android 404 passed (2026-12-17). Uncommitted on the base, not part of this change: DEVICE-TESTING.md, build-aux/device-test/ (stay local).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint`
- [x] 1 Understand
- [x] 2 Propose (approved: 2026-12-17, the maintainer "Go")
- [x] 3 Build (after the rework: core 1760, Android 408 passed, all three clippy runs clean)
- [x] 4 Review (our reviewer and `/code-review`), then `/simplify` after the last review
- [x] 5 Specs, docs, list
- [x] 6 Verify and hand over (maintainer 2026-12-17: the emulator checks count as the device test)
- [x] 7 Ship

## Review Focus
- A second device: the per-mode key and the preset field sync; a phone without access shows the switch as stored and never writes it off by itself. "A phone without access, the switch stored on".
- An old database or an old preset: no key means off; "A preset from an older version".
- An older release editing a preset drops the field: accepted in design.md, as for Auto-Finish.
- Another language: "Do Not Disturb in German at 360 dp".
- The user's schedule starting during the session: "A schedule that starts during the session".
- The user deletes the "Meditate" rule in the system settings, or Android removes it when the access is taken away: the next start creates it again. Inside "A session turns Do Not Disturb on and its end turns it off" (MANUAL), no own scenario.
- A recovered session after a kill: the leftover cleanup turns the rule off at app start. "A session swiped away or killed".
- The user's own Do Not Disturb policy mutes media or alarms: Meditate's rule lets both through. "The bells sound under Do Not Disturb".
- Pause: Do Not Disturb stays. Inside "A session turns Do Not Disturb on and its end turns it off".
- Access taken away during a session: Android removes the rule with it, nothing to give back. No scenario.
- Android 8 and 9: "Not offered before Android 10".

## 1. Core
- [x] 1.1 Per-mode key `*_do_not_disturb`, reader default off, in `every_setting_key_is_its_own`, in the setup values. Files: `meditate-core/src/settings_keys.rs`, `preset_config.rs`. Proof: `do_not_disturb_is_remembered_per_mode`, FAIL then PASS.
- [x] 1.2 Preset field (serde default), snapshot and apply. Files: `meditate-core/src/preset_config.rs`. Proof: `a_preset_keeps_do_not_disturb`, `a_preset_from_before_do_not_disturb_applies_it_off`, FAIL then PASS.

## 2. Android
- [x] 2.1 Switch under Keep Screen Awake; turned on without access it is saved and opens the access page (after the redesign; a failed save springs it back). Files: `meditate-android/ui/main.slint`, `src/ui.rs`, `src/service.rs`, `src/kotlin.rs`, `kotlin/MeditateSessionService.kt`. Proof: `turning_do_not_disturb_on_without_access_asks_for_it`.
- [x] 2.2 After granting the access the switch is on without a second tap: since the redesign it is saved on at the tap, nothing waits for the way back. Files: `src/ui.rs`. Proof: `turning_do_not_disturb_on_without_access_asks_for_it`.
- [x] 2.3 The access page can't open: the switch springs back and the message shows. Files: `kotlin/MeditateSessionService.kt` (`askDndAccess` returns whether it opened), `src/service.rs`, `src/kotlin.rs`, `src/ui.rs`. Proof: `a_missing_access_page_says_so`, FAIL then PASS.
- [x] 2.4 No access is shown, not stored: Setup shows stored and access; a start without access shows the message and writes nothing. Files: `src/ui.rs`. Proof: `a_session_without_do_not_disturb_access_runs_without_it` (renamed from `..._turns_the_switch_off`), FAIL then PASS.
- [x] 2.5 Android 10 and later only: a `dnd-supported` property hides the row. Files: `ui/main.slint`, `src/ui.rs`, `kotlin/MeditateSessionService.kt`. Proof: `the_do_not_disturb_switch_needs_android_10`, FAIL then PASS.
- [x] 2.6 Meditate's own rule instead of the global filter: created on first use (again when gone), on at start, off at stop, task removal, destroy and leftover cleanup. Files: `kotlin/MeditateSessionService.kt`. Proof: the MANUAL scenarios on the emulator, API 33 and 35, by me; then the phone.
- [x] 2.7 Manifest permission line. Files: `android/app/src/main/AndroidManifest.xml`. Proof: `turning_do_not_disturb_on_without_access_asks_for_it`.
- [x] 2.8 Translations: four strings in the nine `.po` files, `msgfmt --check`. Proof: the Android translation tests.

## 3. Docs
- [x] 3.1 README features list.

## Hand-over

Artifact: `meditate-android/android/app/build/outputs/apk/debug/app-debug.apk` (debug, 11:24 on 2026-12-17). Suites: core 1762, Android 412; clippy x3 clean; check-specs; msgfmt.

FP5 test steps:
1. Timer, Session page: the Do Not Disturb switch under Keep Screen Awake. Turn it on: it stays on and Android's "Do Not Disturb access" page opens. Allow Meditate, back.
2. Start a session: the moon icon shows in the status bar; a message from another app stays silent. Pause: still silenced. Save: the moon is gone.
3. Your own DND on before a start: still on after Save.
4. During a session, Quick Settings DND tile off: stays off for the rest of that session.
5. During a session, Settings, Modes (or Do Not Disturb, Schedules), tap "Meditate": the running session comes to the front, still running.
6. Bells: with your DND set to mute media, the session's bells and a guided recording still sound.
7. Remove the access (Settings, Do Not Disturb access, Meditate off), start: "Allow Meditate to use Do Not Disturb" with Allow; Allow opens the page; grant, back: the moon shows for the rest of the session.
8. Swipe Meditate away during a session: DND ends.
9. A schedule (e.g. bedtime) that begins during a session: it stays on after Save.

Commit message (after the maintainer's go):

```
android: Do Not Disturb during a session

A per-mode switch on the Session page turns on Meditate's own
Do Not Disturb rule while a session runs (Android 10+), letting
media and alarms through so the bells still sound. Without the
access the switch opens Android's access page, and each start
asks with an Allow button. Presets carry the switch; where it
isn't shown (Linux, Android 8/9) a preset leaves it alone.

Fixes #35
```

## Notes
- Cold read (2026-12-17), answered as my calls: access is checked synchronously from Rust (`hasDndAccess`, `isNotificationPolicyAccessGranted`) before `service::start`, which gets the decision as one more bool extra; "the switch is turned off" at a start without access writes false to the setting; the service remembers the filter it set (PRIORITY, via `setInterruptionFilter`, targetSdk 34) and gives back only while the current filter still equals it (off-and-on again to the same kind can't be told apart, accepted); the leftover cleanup reads SharedPreferences in `stopLeftover`, so it needs no running service; the two app.rs tests are source-scan tests like the rest of the Android glue (it can't run on the host); the access page is `ACTION_NOTIFICATION_POLICY_ACCESS_SETTINGS` (the per-app page isn't supported everywhere); the message uses `show_notice` with `FAILURE_SECS`; Do Not Disturb is decided once at session start, flipping the switch mid-session waits for the next one; pause leaves it alone.
- Build: `do_not_disturb_is_remembered_per_mode` failed on a stub reader, both app.rs tests failed (no switch, old start call), all passed after the code; `void_controls_listen_only_during_a_session` names the start call and moved with it.
- Emulator, API 33 (2026-12-17): switch without access opens the access page, stays off; with access a session sets zen_mode 1 (ZEN_MODE_IMPORTANT_INTERRUPTIONS, enabler Meditate), pause and resume keep it, Save gives 0; already on before start stays 1; the user turning it off mid-session stays 0, the user picking alarms stays 3; a swipe from recents gives 0 at once; `am force-stop` leaves 1 until the app opens again, then 0; access withdrawn: the session runs, zen 0, the message shows.
- Emulator found: after a start without access Setup still showed the switch on (the store said off). Fixed with `ui.set_dnd_on(false)` when Setup shows that mode, test first (`a_session_without_do_not_disturb_access_runs_without_it` failed, then passed).
- Emulator found: the toggle's message ran out behind the access page. Asked the maintainer: drop it there (2026-12-17); test first, spec and proposal updated.
- Review round 1 (our reviewer + /code-review), checked against the code:
  - Fixed: a failed save at a start without access was covered by the message (now the message only after a landed write; superseded by 2.4, which writes nothing); stopLeftover's doc comment sat on dndAccess (moved back).
  - To the maintainer, decided: the user's schedule starting during a session was turned off at the end -> Meditate's own rule (2.6, 2.5); the switch needed a second tap after granting -> 2.2; presets -> 1.2.
  - My calls: a phone without access wrote the switch off and synced that to the user's other devices -> 2.4; the access page missing on some phones left the tap silent -> 2.3; stronger tests (the start's result, the setup values path) -> in 2.4 and 1.1.
  - Rejected: Do Not Disturb stays on after a kill until the app opens again (/code-review): the approved scenario "A session swiped away or killed" accepts it; a kill of a running foreground media session is rare, and the rule shows as "Meditate" so the user sees where it comes from. Rejected: move the on-and-access decision to core (/code-review): the access exists only on Android, the decision is one `&&`.
- Emulator, API 35, Meditate's own rule (2026-12-17): after granting, the switch turns on by itself (three rounds in a row, and also when granted on a later visit); a session sets rule "Meditate" STATE_TRUE, zen 1; pause and resume keep it, Save gives 0; the user's own DND turned on mid-session stays on after the end; DND already on before stays on; the user turning it off mid-session stays off; swipe gives 0; force-stop leaves 1 until reopening; access revoked: session runs at zen 0, the message shows; access granted or revoked while away: Setup follows on return. German, French, Russian at 360 dp: the subtitle wraps, nothing cut. API 26: the row is not there.
- Emulator found (API 35): Android wakes the app while the access page opens, so the first resume dropped the pending mode and granting did not turn the switch on. Fixed: the pending mode stays until access is granted, test first (`turning_do_not_disturb_on_without_access_asks_for_it` failed, then passed).
- Emulator found: access granted or taken away in the system settings while the app was away left Setup stale. Fixed: every return refreshes the switch from stored and access, test first.
- Review round 2 (two reviewers: data and sync, completeness; /code-review), checked against the code:
  - Fixed, my call: Do Not Disturb decided the active preset where the switch isn't shown (Linux, Android 8/9), so a synced "on" unmarked every older preset there, and a tap on one wrote it off for the phone with access. Now ignored where not shown, like a hidden Auto-Finish; scenario "Not shown, ignored for the active preset", test `a_hidden_do_not_disturb_does_not_change_the_active_preset` failed, then passed; GTK passes false, Android `dnd_supported()`.
  - To the maintainer, decided (2026-12-17): a phone without access showed the message at every start with no way to stop it -> "kommt dnd aktiviert auf dem handy an ohne berechtigung, dann wird so lange nachgefragt, bis genehmigt oder abgeschaltet wurde": Setup shows the stored value (switch on, can be turned off), every start says it. Tests changed first (failed, then passed); the resume no longer reloads Setup (it no longer depends on access), only a landed grant reloads it.
  - Gone with that: a failed read at the resume refresh flipped the switch off (both reviewers, /code-review): that refresh no longer exists.
  - Rejected: the rule failing to turn on only reaches the log (reviewer, /code-review): addAutomaticZenRule and setAutomaticZenRuleState worked on API 33 and 35, and the user switching off the "Meditate" mode in Android 15's Modes is the user's own choice made in the system, not a failure. Android 11 (API 30) emulator, 2026-12-17: the rule is created, a session gives zen 1, Save 0.
  - Rejected: a declined access request turns the switch on when access is granted later in the same process (/code-review): the tap asked for it, granting completes it; a recreate drops the pending mode, a second tap then does it.
  - Rejected: "Save current setup" on a phone without access saves the stored "on" (/code-review): that phone now shows it on, so what is saved is what is shown.
  - To the maintainer, decided (2026-12-17): the completion notice comes quietly while the rule is still on (/code-review) -> Do Not Disturb stays until Save or Discard, the end bell already says it.
  - Rejected: source-scan tests slice at byte offsets and may panic on a non-ASCII edit (/code-review): a panic fails the test as well, with its line.
- Emulator, API 30 (2026-12-17), after round 2: Meditate's rule created and switched (zen 1, Save 0); the active preset loses its mark once Do Not Disturb differs (the switch is shown there); access taken away: Setup shows the switch on, the start runs at zen 0 and shows the message; switched off: the next start shows nothing.
- Review round 3 (fix review + /code-review), checked against the code:
  - Fixed: one JNI call at every resume; the "no reload at every resume" test now counts the reloads (reviewer, minor).
  - To the maintainer, decided (2026-12-17): no way from the start's message to the access page (reviewer, /code-review) -> the message gets an Allow button opening the page; Rust now turns the rule on itself (`service::set_dnd`, the start's extra gone), so a grant during the session silences the rest of it (`DND_MISSED`, cleared at the end). Refresh moved onto the same `show_failure_with`. Tests first: five failed, then passed.
  - To the maintainer, decided (2026-12-17): the user's own policy muting media muted the bells (/code-review) -> Meditate's rule allows media and alarms (`ZenPolicy`), the rest stays the user's. Test `do_not_disturb_keeps_the_bells` failed, then passed.
  - Rejected again (already decided above): the rule failing only reaches the log; Do Not Disturb staying after a kill until the app opens; a declined request completed by a later grant; the manifest line (approved in proposal.md).
- Emulator, API 35, after round 3 (2026-12-17): a start without access shows the message with Allow; Allow opens the access page; granted and back, zen 1 during the same session, Save 0; a new rule carries allow media and alarms (dumpsys: alarms=allow media=allow, the rest the user's).
- Review round 4 (fix review + /code-review), checked against the code:
  - Fixed, my call: the last session's late off (STOP, onDestroy on Android's main thread) could undo the next session's on from Rust (both reviewers). Rust now turns the rule on and off itself, in order on its own thread (`service::set_dnd` at the start and the end); the service keeps only the swipe, `stopLeftover` the next start after a kill. Test `do_not_disturb_turns_on_and_off_in_order` failed, then passed.
  - Fixed, my call: the pending request and the missed start were per screen; the access page can cost the activity on a low-memory phone (/code-review). Now process-wide statics; same test.
  - Fixed, my call: the rule's id lived in SharedPreferences, so cleared app data left a second "Meditate" rule (/code-review). Now found by its condition; the preferences are gone; same test.
  - Rejected again (decided above): the rule failing only reaches the log; a declined request completed by a later grant; a failed read at the start runs without Do Not Disturb (as Keep Screen Awake, a rare read failure).
- Emulator, API 35, after round 4 (2026-12-17): on 1, pause 1, Save then Start within a second 1, Save 0; force-stop leaves 1, reopening gives 0. The swipe path didn't change in this round (the recents swipe didn't register on the emulator this time; it gave 0 earlier).
- Review round 5 (fix review + /code-review), checked against the code:
  - Fixed, my call: a preset applied where the switch isn't shown (Linux, Android 8/9) wrote Do Not Disturb, so an older preset tapped on Linux turned the phone's off through sync (/code-review). `apply` takes `dnd_shown` like `active_presets` and leaves the key alone; test `a_hidden_do_not_disturb_is_left_alone_by_a_preset` failed, then passed.
  - Found: the process-wide missed flag survived a new screen and could turn the rule on with no session (both). Asked the maintainer whether to question the design (five rounds): the state that waits for the way back from the access page kept breeding findings. Redesign, maintainer "Go" (2026-12-17): the switch is saved on at the tap (no pending request, no spring-back; "on without access" is a shown state since round 2, every start asks), the switch and the start's Allow share `allow_dnd`; the only state left is the running session's missed flag, per screen like the session itself, cleared at its end. Tests changed first (three failed, then passed).
  - Rejected: on a phone without the access page the message names a fix it can't reach (/code-review): decided in 2.3; rare (no Android 10+ phone without the page known here), and the switch turns it off.
  - Confirmed on the emulator: a tap on the "Meditate" rule in Android's Schedules started NativeActivity a second time inside Settings' task, and the running session ended. Asked the maintainer: a small activity that brings the running app forward (new Kotlin file, one non-exported manifest entry), "Kleine Weiterleitung" (2026-12-17). Test `the_rule_opens_the_running_app` failed, then passed.
- Emulator, API 35, after the redesign (2026-12-17): the switch without access is on at once and the access page opens; back without granting it stays on; a start shows the message with Allow, Allow opens the page, granted and back gives zen 1 in the same session; a tap on "Meditate" in Android's Schedules during a session brings the running session forward in its own task, zen stays 1; Save 0.
- Full review after the redesign (two reviewers + /code-review), checked against the code:
  - Fixed: a failed save of the switch didn't spring it back at once (data reviewer); test first.
  - Fixed: the round-5 preset fix had no scenario; added "Not shown, a preset leaves it alone". Task lines 2.1, 2.2, 2.8 updated to the code.
  - Rejected: a failed read at the start runs without Do Not Disturb, no message (as Keep Screen Awake; a rare read failure).
  - Fixed (completeness reviewer): the presets requirement now says "where the switch is shown"; Impact names the two GTK call sites.
  - Fixed (/code-review): the rule's target now brings the app forward through `appLaunch` with NEW_TASK | SINGLE_TOP | CLEAR_TOP, as the notification tap does: the app's own task, its running screen kept, a screen on top (the file picker) closed. Test first.
  - Fixed (/code-review): `kotlin_fn` cut companion-object functions at the companion's end, so some Kotlin asserts read the following functions too; it now ends at the function's own indent. All tests still pass with the stricter cut.
  - Rejected: the rule stays on after a force-stop or crash until Meditate is opened again (/code-review): the maintainer's decision, twice; onDestroy can't tell a kill from a normal end.
  - Rejected: an existing rule keeps its old policy (/code-review): no release ever created the rule, and no build of this change was installed on a phone yet, so every rule starts with the media-and-alarms policy.
  - Rejected: the start's message replaces a preset's Undo (/code-review): the start already commits a pending Undo (`finish_notice`) before the message.
  - Rejected: NOTICE_ACTION is never cleared (/code-review): the button only shows with a label, and only `show_failure_with` sets a non-Undo label; no case today.
- Emulator after the fixes (2026-12-17), app uninstalled first so the rule is created new (a rule made by an earlier dev build keeps its old target: seen on the API 30 emulator, where it still pointed at NativeActivity and the session ended): API 30 and 35, a tap on "Meditate" in Schedules during a session brings the running session forward in the app's own task, zen stays 1; Save 0.
- /simplify (four agents) after the last review:
  - Done: one resume flag (`resumed` from DROPS_DUE drives the drop files and the DND check, DND_RESUMED gone); `session_dnd` turns the rule on itself; `setDnd` uses `dndAccess`; `show_notice` clears the last notice's action (NOTICE_ACTION no longer outlives its notice); the `dnd_shown` local inlined; the duplicate Slint comment gone; core tests share `a_preset_keeps` and use `LAST_RELEASE_PRESET`; the new Android tests use `ui_code`/`slint_code`/`handler`, without asserts on names that never shipped.
  - Skipped: `dnd_shown` as a row of `ModeSetupVisibility` (altitude): the flag still has to reach `active_presets` and `apply`, so it adds a parameter to `setup_visibility` and its callers without removing one. The button action as an enum in `app::Notice` (altitude): `app.rs` is host-tested and doesn't know the Slint window; the stale action itself is fixed by the clear in `show_notice`. `kotlin_fn` indent as `&kt[line..at]` (simplification): wrong for signatures after `@JvmStatic` on the same line. Efficiency items: microseconds or binder calls once per session or start; a persisted on-flag is what the condition lookup replaced.
- Emulator, API 35, the remaining hand-over steps (2026-12-17): the Quick Settings off during a session stays off after a return through the launcher, the session still running (an `am start` without launcher flags starts a second screen and ends the session: a test-tool trap, not the app); another Do Not Disturb source turned on during the session stays on after Save; removing the task (as the recents swipe, `onTaskRemoved`) turns it off and ends the service; a Box Breath cue reaches the speaker output with zen 1 (recorded from the laptop's output monitor). The maintainer accepted these emulator checks as the device test.
