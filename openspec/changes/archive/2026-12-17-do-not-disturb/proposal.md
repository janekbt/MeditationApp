# Do Not Disturb during a session

## Why
GitHub #35 (lemmerk): notifications can interrupt a session. The phone
should turn on Do Not Disturb while a session runs and give the phone
back as it was afterwards.

## What Changes
- Android 10 and later: a "Do Not Disturb" switch on Setup, per mode,
  under Keep Screen Awake, off by default. A session started with it on
  turns on Meditate's own Do Not Disturb rule ("Meditate" in the system's
  Do Not Disturb settings) and turns that rule off when the session ends.
  The user's own Do Not Disturb and schedules are never touched.
- Without the system access, turning the switch on saves it and opens
  Android's "Do Not Disturb access" page. A session whose
  switch is on but whose phone has no access runs without it and says
  "Allow Meditate to use Do Not Disturb", at every start until the access
  is granted or the switch turned off; Setup shows the switch as stored,
  so it can be turned off there. The message has an Allow button that
  opens the access page; granted during the session, the rest of it is
  silenced (maintainer, after review round 3).
- Meditate's rule lets media and alarms through, so the bells and the
  guided recording sound whatever the user's policy mutes (maintainer,
  after review round 3).
- A session the app could not end itself (swiped away, killed) turns the
  rule off at once on a swipe, after a kill at the next app start.
- A preset saves the switch and sets it again when applied, like Keep
  Screen Awake; a preset saved before it existed applies it as off.
- Left out: Linux. GNOME has no interface a Flatpak can use for Do Not
  Disturb; the only way is write access to all of dconf, a large sandbox
  hole for a small feature. Left out too: Android 8 and 9 (no app-owned
  rule there), a choice of Do Not Disturb kind.

## Decisions
- Per mode on Setup, under Keep Screen Awake (maintainer).
- The kind is the phone's own Do Not Disturb with the user's exceptions
  (maintainer); as Meditate's own rule with the default policy, so a
  schedule starting during the session survives its end, and on Android 15
  the user can adjust the "Meditate" mode (maintainer, after the review).
- Android 8 and 9 don't show the switch (maintainer, with the rule).
- After granting the access the switch is on without a second tap
  (maintainer, after the review): it is saved on at the tap, so nothing
  waits for the way back (after review round 5, maintainer "Go").
- A preset carries the switch (maintainer, after the review).
- AndroidManifest.xml gets `ACCESS_NOTIFICATION_POLICY` (maintainer).
- AndroidManifest.xml gets `MeditateDndRuleActivity`, the target of a tap on
  the rule in Android's settings (maintainer, after review round 5).
- Texts: "Do Not Disturb", "Silence notifications during a session",
  "Allow Meditate to use Do Not Disturb" (maintainer, variant A, the
  message shortened by the maintainer; only at a session start: turning
  the switch on shows the access page alone, which covered the message
  until it timed out, maintainer 2026-12-17).
- Default off (my call).
- Pause keeps Do Not Disturb on; only the end gives it back (my call:
  a pause is still the session).
- A start without access doesn't write the switch off, so a synced choice
  made on a phone with access isn't turned off by one without (my call,
  after review round 1); Setup shows the stored value and every start
  asks until granted or turned off (maintainer, after review round 2).
- Where the switch isn't shown (Linux, Android 8 and 9) it doesn't
  decide which preset is active, like a hidden Auto-Finish (my call,
  after review round 2).
- When the access page can't open (some low-memory phones lack it), the
  switch springs back and the message shows (my call, after the review).
- The rule's name is "Meditate", untranslated like the app's name (my call).

## Capabilities
### Modified Capabilities
- `timer`: a running phone session can silence notifications.
- `presets`: a preset carries Do Not Disturb.

## Impact
- Core: `settings_keys.rs` (per-mode key, reader, default off),
  `preset_config.rs` (the setup values, the preset field, snapshot, apply).
- GTK: two call sites pass `dnd_shown = false` (`active_presets`, `apply`); its presets carry the field through core.
- Android: `ui/main.slint` (switch), `src/ui.rs` (toggle, resume, start, Setup),
  `src/service.rs` and `src/kotlin.rs` (bridge), `kotlin/MeditateSessionService.kt`
  (the rule: create, on at start, off at stop, task removal, destroy and
  leftover cleanup).
- Translations: four new strings in the nine Android `.po` files; none in GTK.
- Data: one new per-mode setting key; one additive field in the preset JSON
  (`design.md`), no schema change, no migration.
- Android build environment: one `<uses-permission>` line and one
  `<activity>` entry in AndroidManifest.xml, both approved; a new Kotlin
  file `MeditateDndRuleActivity.kt`.
- Docs: README features list.
