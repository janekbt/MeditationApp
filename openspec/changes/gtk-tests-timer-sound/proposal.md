# GTK tests: timer, bells, sound and guided as widgets (P16 part b3)

## Why
P16 part b3 (#322, #339, #361, #380): 62 GTK tests still read source text for the Timer page, bells, sound and guided files, so a refactor breaks them without a behaviour change. b2 brought the test host that starts a seeded app (`gtk_test::start`) and the widget helpers; the Timer page already has widget tests (`setup_host`, `save_then_close_at_once`).

## What Changes
Tests only, plus three test-only lines (quiet host) and one lift. Nothing a user sees changes.
- **Widget tests instead of greps** (all 62, one change, Janek 2026-12-07 "ohne aufzuteilen"): each test drives the real Timer page, running page, chooser or row in a window that is never shown, with a seeded database, does what the user does (pick a mode, move a slider, Start, tick past the end, Save, Discard, tap a preset) and checks what is shown, stored and played. Tests and what each checks: tasks.md. Names and files stay, so no spec proof line changes.
- **Sessions run in the tests**: Start, ticks and the end go through `on_start`, `session_tick` and `react` on a started test app; time is moved by setting the session's boot-time start back, as `save_then_close_at_once` does. Where a test checks a bell, it checks the player in its slot (volume, playing) through a `#[cfg(test)]` reader in `sound.rs`, like `previewing()`.
- **A quiet test host** (my call): a test run never plays a bell on the speakers, shows a desktop notification or puts a media player in the top bar. Under `cfg(test)`: `sound::start` mutes every player (volume and playing state stay readable), `notify_complete` sets its existing `COMPLETE_SENT` mark without sending, `refresh_media` registers no MPRIS player. Guided files in tests are silent WAVs written by core's `lead_in::wav`, so the guided player needs no mute.
- **Lifts** (moves, same code):
  - `timer/imp.rs`: the delay to the next tick becomes `fn tick_wait(session, now)`, so a unit test checks "a little after the session's next second".
- **Stays a grep**, as one line each, where the host can't run it (same rule as b2): the Bluetooth lead-in wiring, a refused suspend block (cookie 0), the slider's pointer release (GTK sends no pointer event in a test), vibration in the pattern pages, the import log call (the log is process-wide), the guided size cap's toast (needs a 100 MB file). The structure rules stay whole: `no_other_module_creates_a_media_player`, `no_shell_code_reads_the_stored_file_path`, the `MediaFile::for_` creators list, escaped file URIs. Lines in `window/imp.rs` stay greps (Janek's rule for the window tests in b2).
- **Dropped asserts** that only pin shape (each named in tasks.md): names that must stay gone (the old Done page, `start_signals`, `session_start_time`, `FinishOvertime`), counts of calls (`write_ok` four times, one `CoreSession::start`, one `timer-stopped` emit, one `.duration_value_label` write). The behaviour each guarded gets a widget test.

## Decisions
- One change for all of b3 (Janek, 2026-12-07).
- Quiet test host: bells muted, no notification sent, no MPRIS player, three `cfg(test)` lines (my call).
- Unrunnable parts stay one-line greps (my call, b2's rule); window lines stay greps (Janek, b2).
- A started test app takes a real suspend block from the desktop while a test session runs, for well under a second (my call; released at pause or end, as in the app).

## Capabilities
None (`skip_specs: true`): no behaviour changes; no test named in a spec is deleted or renamed.

## Impact
- GTK tests in `timer/mod.rs`, `timer/imp.rs`, `application.rs`, `sound.rs`, `bells.rs`, `guided.rs`, `volume_row.rs`, `sounds.rs`, `preview_button.rs`; `main.rs` `gtk_test` helpers; production: the three quiet-host lines, `tick_wait`, `#[cfg(test)]` accessors on the Timer imp.
- Core, Android, translations, data, Android build environment: untouched.
- Docs: REFACTORING.md P16 row (b done; c, Android, left) and the GTK parts of #322, #339, #361, #380 go.
