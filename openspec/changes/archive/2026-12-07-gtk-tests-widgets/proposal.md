# GTK tests: widgets instead of source text (P16 part b2)

## Why
P16 part b2 (#322, #339, #361, #380): the remaining source-text tests of the Log, Stats, window, labels and Preferences still pin code shape, so a refactor breaks them without a behaviour change. b1 brought the shared helper and the widget-test host (`gtk_test`); the Log already has widget tests (`log_in_window`), and `MeditateWindow::new` runs in a test (`preferences.rs` `the_data_buttons_wait_for_a_running_job`).

## What Changes
Tests, small lifts so a test can reach past a file chooser, and a test host that starts its app. Nothing a user sees changes.
- **Widget tests instead of greps**: each test drives the real widget in a window that is never shown (app with a seeded in-memory database), does what the user does (pick a filter, edit and save, delete and Undo, answer a dialog, toggle a switch) and checks what is shown and what is stored. The tests and what each checks are in tasks.md. Names and files stay, so no spec proof line changes.
- **Test host** (Janek, 2026-12-07, from /simplify): `startup` keeps a database the app already has (it opens none and gives no sync a path; at a real start there is none yet), so `gtk_test::start` can register a seeded test app (its own bus name, `NON_UNIQUE`) and make it the running app. Its windows are then the app's: `data_changed` and messages with no page of their own reach them, and the toasts and page re-reads below are real tests.
- **Lifts** (moves, same code):
  - `preferences.rs`: the export's file dialog is built by `fn export_dialog(now) -> gtk::FileDialog`, so the test reads its suggested name.
  - `preferences.rs`: `import_file` keeps the file picker; what follows (read, ask, write) becomes `async fn import_path(app, dialog, path, format)`, so the test feeds it a file.
- **Stays a grep** (Janek, 2026-12-07: the three window tests need a shown window): `window/imp.rs` `the_window_poll_reloads_both_pages_on_a_new_day`, `the_ring_follows_every_frame`, `the_session_buttons_keep_their_place`. The same reason keeps, as one-line greps, the parts that need a mapped widget, a real server, a real sync or the keyring (my call, same rule): Stats' "toast only while on screen", the sync Test's failure mapping, the label-conflict call after a sync, `startup_clears_orphaned_audio_before_the_first_sync`, Sync Now's wiring (core keeps the refused list `pub(crate)`), and a few lines tasks.md names (one write for the Log's deletes, a failed re-read's mark).
- **Moved to b3** (timer, bells): `application.rs` `the_active_preset_is_marked`, `guided_track_stops_on_cores_signal`, `overtime_hero_reads_core`, `a_deleted_bell_takes_its_file`.
- **Not touched**: file checks that are the point (translations in `.po`, the stylesheet parse, metainfo screenshots, the shortcuts window).
- **Dropped asserts** that only pin shape and that a widget test can't see (my call, each named in tasks.md), for example "no `pub log_dirty` field" and "one `read_sessions` function".

## Decisions
- Window poll, ring and button-place tests stay greps (Janek, 2026-12-07).
- Timer and bell greps in `application.rs` go to b3 (my call).
- Parts needing a mapped widget, a server or `app.run` stay one-line greps (my call, same rule as Janek's).
- `gtk_test` gets the helpers the tests share (my call); the test host starts its app (Janek, "Jetzt in 16b2").

## Capabilities
None (`skip_specs: true`): no behaviour changes; no test named in a spec is deleted or renamed.

## Impact
- GTK tests in `log/mod.rs`, `application.rs`, `stats/imp.rs`, `labels.rs`, `preferences.rs`, `data_io.rs`, `sync_runner.rs`; `main.rs` `gtk_test`; production: the lifts in `preferences.rs` and `application.rs` (`about_dialog`), `startup`'s guard, `log/imp.rs` `layout` reading `get_visible()`, `show_edit_dialog` `pub(crate)`.
- Core, Android, translations, data, Android build environment: untouched.
- Docs: REFACTORING.md P16 row (b2 done) and the parts of #322, #339, #361, #380 it finishes.
