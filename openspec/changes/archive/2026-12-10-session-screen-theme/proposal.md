# Session screen follows the theme on request

## Why
During a session the screen is always black with light buttons, also in
the light theme (GitHub #27). A user in the light theme wants the session
screen light too. The black screen stays the default: it was chosen for
meditating in low light (#15).

## What Changes
- Preferences, group "Appearance": a switch "Black Session Screen", on until set, with the subtitle "Off: the session screen follows the light or dark theme". Synced like the other preferences.
- Off: the session screen (Timer, Stopwatch, Box Breath, Guided) draws its page, text, buttons, ring, square and note field in the current theme's colours; on the phone the system bar symbols follow the page as everywhere else.
- On: everything as today.
- Left out: a per-mode switch, and a third choice "always light" (the issue asks for following the theme).

## Decisions
- A switch in Preferences, on until set (the maintainer, 2026-12-10).
- Wording: "Black Session Screen" / "Schwarzer Sitzungsbildschirm", subtitle "Off: the session screen follows the light or dark theme" / "Aus: Der Sitzungsbildschirm folgt dem hellen oder dunklen Design" (the maintainer, 2026-12-10).
- Phone: in the existing Appearance group under the accent colours; Linux: a new Appearance group right after the language choice, before Statistics (the maintainer, 2026-12-10).
- The value syncs, like every other preference (my call).
- A change applies at once on the phone (Slint binding) and from the next session on Linux, where the session page is built at start; no special case for a running session (my call, the no-session-special-cases rule).

## Capabilities
### Modified Capabilities
- `appearance`: the session screen is black only while the switch is on.
- `preferences`: the Appearance switch; Linux group order.

## Impact
- Core: `settings_keys.rs` (key, read with default on, write).
- GTK: `preferences.rs` (Appearance group), `window/imp.rs` (the dark class only while on; the bell ring's track and hollow beads drawn so they read on any page).
- Android: `ui/main.slint` (running screen: one `session-black` property picks the dark scheme or the current theme; `EndButtonView`, `NoteField` and `BellRingView` follow it; the Appearance switch), `src/ui.rs` (load, save, show the stored value after a failed save), `src/app.rs` (tests).
- Translations: two new strings in both apps, nine languages each.
- Data: one new synced setting key; no schema or event change, no migration.
- Android build environment: untouched.
- Docs: README features list if it mentions the black screen; none else.
