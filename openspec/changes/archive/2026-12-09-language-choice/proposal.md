# Choose the app's language (#25)

## Why
Both apps only follow the system language. A user who wants Meditate
in another language than the rest of the system can't, and the
maintainer has to switch the whole system to check a translation.
GitHub #25 asks for a language choice with a "follow system" option.

## What Changes
- Preferences in both apps get a Language row: System, then English
  and the nine translations, each named in its own language.
- The choice is kept per device and never synced.
- After a change, a message offers "Restart"; the button restarts the
  app in the new language. (A session can't run while Preferences is
  open, so there is no special case for it.)
- Android: month and day names follow the chosen language; the
  phone's region and its regional preferences (first day of the week,
  numbering) and the 24-hour switch stay as set. Linux: dates keep
  following the system's Formats, as today.
- Left out: switching without a restart (Linux would have to rebuild
  every page); the Android home-screen widget's two own texts
  ("no starred items", "Audio file") keep the system language, since
  the launcher draws them.

## Decisions
- Restart: a message with a "Restart" button after each change
  (Janek, 2026-12-09); nothing special during a session, since the
  language can't be changed during one (Janek).
- Option names: "System" first, then English, Deutsch, Español,
  Français, Italiano, Nederlands, Polski, Português (Brasil), Русский,
  中文（简体）; the names are never translated (my call).
- Placement: Linux, a ComboRow "Language" in its own untitled group
  at the top of Preferences; Android, a "Language" dropdown at the top
  of Preferences, like the app's other dropdowns, with no heading, as
  the Linux group has none (my call).
- Message: "Restart Meditate to use the new language" with the button
  "Restart", up while Preferences shows a pick Meditate doesn't run in:
  Linux as a banner at the top of Preferences, Android as a row under
  the Language chooser (Janek, 2026-12-09, after the reviews: a toast or
  snackbar that stays kept clashing with the app's other messages).
- Android swaps only the language in the phone's locale: a choice with
  its own region (pt_BR, zh_CN) brings it, otherwise the phone's region
  stays; the regional preferences always stay (Janek, 2026-12-09).
- Choosing "System" again restores whatever the system language was,
  also after a restart from inside the app (my call).

## Capabilities
### Modified Capabilities
- `translations`: the user can override the system language per device.

## Impact
- Core: `settings_keys.rs` (stored choice, list of languages),
  `startup.rs` (read the choice before the app opens its database).
- GTK: `main.rs` (LANGUAGE before gettext, restart by exec after the
  app quits), `preferences.rs` (row and banner).
- Android: `ui.rs` (pick the chosen translation, Language row,
  restart row, restart call), `app.rs` (code to tag), `ui/main.slint`
  (chooser, restart row), `kotlin/MeditateAbout.kt` (set the Java
  locale, restart the app).
- Translations: "Language", "System" (Linux; Android already has it),
  "Restart Meditate to use the new language", "Restart"; nine
  languages, both apps.
- Data: one device-local key in `sync_state`; no schema change, no
  sync event.
- Android build environment: untouched (no manifest change; the
  restart uses the launch intent).
- Docs: README features list.
