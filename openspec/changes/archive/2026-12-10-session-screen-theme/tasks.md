# Tasks: session-screen-theme

Base: 158f980ef2eeb581f6a91d394bc1d4730b361f3c; suites on it: core 1752, GTK 243/245 (the two suspend tests fail while the screen is locked, also on the base), Android 386 (run on this tree right before its commit, same day)

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint`
- [x] 1 Understand
- [x] 2 Propose (approved: 2026-12-10, the maintainer "go")
- [x] 3 Build
- [x] 4 Review (our reviewer and `/code-review`), then `/simplify` after the last review
- [x] 5 Specs, docs, list (README features line; no OPEN-ISSUES entry for #27)
- [x] 6 Verify and hand over (the device checks went to REFACTORING.md "Hardware tests after the refactoring" at the maintainer's word, 2026-12-10)
- [x] 7 Ship

## Review Focus
- An old database / a device on the last release: the key is missing, so on = today's look; the old release ignores the key. Covered by "The value until set and after".
- A sync bringing the value while a session runs: phone follows at once, Linux at the next session (proposal, my call); no special case.
- Dark mode with the switch off: the page is the dark theme's surface, not black; that is "follows the theme".
- Guided and Stopwatch use the same running screen in both apps; covered by the same switch.
- Other languages: the subtitle at 360 px (MANUAL in the Android scenario).

## 1. Core
- [x] 1.1 Key `black_session_screen`: read (on until set), write; add to the unique-keys test. Files: `meditate-core/src/settings_keys.rs`. Proof: `the_session_screen_is_black_until_set`, FAIL then PASS.

## 2. Linux
- [x] 2.1 Appearance group right after the language group, switch row with subtitle, saves on toggle. Files: `meditate-gtk/src/preferences.rs`. Proof: `the_appearance_group_holds_the_black_session_switch`.
- [x] 2.2 Running page gets `.running-view-dark` only while on; the ring's track becomes the accent at 25 % alpha and a hollow bead clears its disc (cairo CLEAR) before its outline, so both read on any page with no fixed black; update `ring_tests::the_track_beside_a_hollow_bead_is_not_brighter`. Files: `meditate-gtk/src/window/imp.rs`, test in `window/mod.rs`. Proof: `the_session_page_is_black_only_while_set`.

## 3. Android
- [x] 3.1 Appearance switch under the accent colours; load, save, spring back after a failed save. Files: `ui/main.slint`, `src/ui.rs`. Proof: `the_appearance_group_holds_the_black_session_switch`.
- [x] 3.2 Running screen: `session-black` picks the dark scheme or the current theme for background, text and accent; `EndButtonView` gets an `in property <bool> dark` (today it hard-codes it) and `NoteField` is passed `dark: root.session-black`; `BellRingView`'s accent follows a `dark` input too. `session-black` is the Preferences switch's own property, set in `load_prefs`, so a failed save and a sync reload reach it; the window background already follows `running-canvas.background`, so the bar symbols follow. Files: `ui/main.slint`, `src/ui.rs`. Proof: `the_session_screen_takes_the_dark_roles` rewritten: every dark-scheme role and fixed colour in the running screen, `EndButtonView` and `BellRingView` sits behind the switch, and no theme colour stands alone, and the emulator in light mode, switch off and on.

## 4. Translations
- [x] 4.1 "Black Session Screen" and "Off: the session screen follows the light or dark theme" in nine languages, both apps; msgfmt --check; the GTK i18n tests.

## Notes
- Cold read (2026-12-10), my calls: Linux Appearance goes after the untitled language group, so the spec says "first titled group"; the Box Breath dot keeps its white body with the accent ring in both apps (it reads on light and dark pages, nothing to change); the GTK ring uses alpha plus CLEAR instead of looking up the page colour (`StyleContext::lookup_color` is deprecated); the bar-symbol requirement gets the switch in its session scenario.
- Review round 1 (our reviewer and `/code-review`, 2026-12-10), fixed:
  1. Phone forgot the switch after a restart or a pulled change (only `load_prefs` set it): `refresh` now reads it as the session screen opens (idle to running), which covers start, restart, recovery and sync. Test asserts it; seen failing without it.
  2. Linux switch stayed flipped after a failed save: a shared `save_switch` in preferences.rs springs it back like a bell's switch; the lead-in switch uses it too (it had the same gap). Test: `the_appearance_group_holds_the_black_session_switch` flips it without a database; seen failing without the spring-back.
  3. Phone read the switch in Preferences without saying a failure: `load_prefs` reads it through `setup_read` (says it, marks Setup to reload) and the switch can't be used while unreadable, as the lead-in. Test extended; seen failing first.
  4. Doc comments that ended up on the wrong items (GTK Bluetooth test, Android `void_controls`), and two Slint comments that still said the session screen is always black.
- Review round 2 (fix review and `/code-review`, 2026-12-10), fixed:
  1. A failed read of the switch as a session opens was silent: Android `refresh` reads through `db_read` (logs, says it, keeps what was shown); GTK through `read_or_say` (logs, says it, keeps the default black). Android test asserts the call.
  2. Phone: a failed save sets the switch back at once (`!v`), not only through the re-read, which can fail too. Test asserts it.
  3. Doc of `unreadable_row` had landed on `save_switch`; one more Slint comment said the window turns black.
  Set aside: "GTK falls back to black, Android to the last shown value". GTK builds the page fresh per session and has no shown value; the default look is its "keep", and the failure is said in both. Not worth a core helper for a rare read failure.
  No GTK test for the failed read at session start: starting a session without a database fails earlier in Start; the call is one line through the shared `read_or_say`.
- Review round 3 (fix review of round 2): PASS. Set aside its one minor: no GTK test for a read that errs at session start while the database exists; a source-text test is not wanted where the code can run, and making the settings read fail alone needs a fault hook the GTK tests don't have; the path is the shared `read_or_say`.
- Review round 3 `/code-review`: nits only, fixed: the read as a session opens also makes the switch usable again after an earlier failed read; the `.running-view-dark` comment in style.css; a rewrapped Slint comment. No further round (minor only).
- `/simplify` (2026-12-10), done:
  - GTK: one `crate::db::save_switch` (save, say a failure, spring back) for the bell switches and both preference switches; the bells' own copy is gone.
  - GTK ring: a clip leaves out the hollow beads instead of an offscreen group and CLEAR per frame; the two-page ring test still holds.
  - Android: one `load_black_session` for Preferences and the session screen's opening; one `save_switch` (spring back at once) for the four preference switches (Void-Controls, bells as alarm, Box Breath cues, black session screen): the other three now spring back too.
  - Android: `muted` and `faint-ink` merged (black mode: 70 % white where two labels had 67 %, not visible); the dot's white body is a named canvas colour, not a comment the test keys on; the slide-in test reads up to the next page instead of a fixed length.
  - Skipped: moving the read to the session-start hook (`on_state_changed`): a session recovered at app start never passes it, only `refresh`. Skipped: dropping the source-text pins in the Android test: `ui.rs` only builds for Android, so these are the only checks it can have on the host (house style).

## Step 6 hand-over (2026-12-10)
- Suites: core 1753, GTK 247 (all, screen unlocked), Android host 387; clippy (both lines) and Android-target clippy clean; check-specs green. Non-test lines +85 against the base (bells.rs -18 through the shared switch helper).
- Emulator (API 33, German, 360 px, light mode): the switch "Schwarzer Sitzungsbildschirm" with its subtitle in full under the accent colours, on until set; on: the session screen black as before; off (stored `false`): Timer page light, dark text, Pause/Speichern in the accent, Verwerfen red on a pale tint, the note field light; after a force-stop and relaunch a Box Breath session is light too (square, dot with white body and accent ring, buttons). Not seen: dark mode with the switch off (the night-mode switch restarted the app and the MCP server).
- Artifacts: GTK `meditate-gtk/builddir/src/meditate` (11:08); phone APK `~/.cache/meditate-test/session-screen-theme-phone-debug.apk` (11:09, arm64 debug).

Test steps for the maintainer (laptop and phone, light theme):
1. Preferences: "Erscheinungsbild" holds "Schwarzer Sitzungsbildschirm", on, with its subtitle (laptop: right under the language choice).
2. Start a session: black screen as before; status bar symbols light on the phone.
3. Switch it off, start a Timer session with interval bells: page light, ring and beads readable, buttons and note field (after Pause) light; phone status bar symbols dark.
4. A Box Breath session with it off: square and dot readable.
5. Optional: dark mode with it off: the session page is the dark theme's surface, not black.
6. After a sync, the other device follows (phone: at its next session).

Proposed commit message:
```
appearance: the session screen can follow the theme

During a session the screen was always black, also in the light
theme. Preferences now has "Black Session Screen" (on until set):
off, the session screen takes the light or dark theme's colours in
both apps. A failed save of a preference switch now springs it back
on the phone too. Nine languages.

Fixes #27
```
