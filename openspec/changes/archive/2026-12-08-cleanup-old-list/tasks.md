# Tasks: Cleanup from the old list (P17)

Base: 06c0bbb3; suites on it: core 1733 green, Android 373 green, GTK 236 green (run at ea128860, same code)

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (loaded; Android touched in comments only)
- [x] 1 Understand (said back; decisions in proposal.md)
- [x] 2 Propose (approved: Janek "Go" 2026-12-08; pre-build agent: eleven questions, folded into the tasks)
- [x] 3 Build (core 1733, GTK 236, Android 373 green; all three clippy runs clean, Android target too)
- [x] 4 Review (our reviewer and `/code-review`), then `/simplify` after the last review (two rounds, then /simplify; below)
- [x] 5 Specs, docs, list (deltas log and bells; check-specs green; REFACTORING.md P17 done and its items out; OPEN-ISSUES #387 notes the Phosh case; AGENTS.md protected list)
- [x] 6 Verify and hand over (see Hand-over)
- [x] 7 Ship (Janek "okay top, go" 2026-12-08)

## Review Focus
- An edit that changes nothing -> "An edited session is saved" (no write, so no durable commit).
- The connection's mode after a durable write, also after a failed one -> 1.1 checks later writes run at NORMAL again, also after a failed save.
- An import of many sessions -> stays NORMAL (my call: the file can be imported again); 1.1 checks an import makes no durable commit.
- The sync connection -> untouched, it never runs Save or Edit.
- A save nested in another write (`merge_labels` updates sessions inside its own write) -> 1.1: it still succeeds and adds no durable commit.
- Bell rows: click, Enter, screen reader name, focus, the slide, the separators -> 2.1, plus one look on screen (broadway).
- A Linux build with rustc 1.85 to 1.91 -> now refused by the build script up front instead of failing halfway.
- Flatpak notifications without the direct names -> checked on the laptop Flatpak (5.2).
- The APK after manifest.yaml goes -> `build-aux/repro-probe.sh`, byte for byte (5.3).

## 1. #171 Save and Edit on disk
- [x] 1.1 Tests `saving_a_session_writes_it_through_to_disk`, `saving_an_edit_writes_it_through_to_disk` (core `db/sessions.rs`): a `#[cfg(test)]` count of outermost commits that ran with `PRAGMA synchronous` reading 2 (FULL), read inside the write. The end-of-session Save (`insert_session_counting_local_play`), crash recovery (`finalize_session_in_progress`), `insert_session` (added by hand) and a changing `update_session` add one each; a no-op update, `merge_labels` (update nested in its own write, which must still succeed), an import, a delete and a settings write add none; afterwards `PRAGMA synchronous` reads 1 (NORMAL), also after a save that failed (rollback first, then back to NORMAL). Expected: FAIL (no count) then PASS. Code: one `durably(|| ...)` helper in `db/mod.rs`: when the connection is in autocommit it sets FULL, runs the write, sets NORMAL whatever the result; nested it only runs the write. Used by those four. The comment at the pragma says a power cut may roll back the last commits of other writes, and that session saves are written through.

## 2. #197 Bell rows
- [x] 2.1 GTK widget test `a_bells_rows_sit_in_lists_inside_their_revealers` (`timer/bell_rows.rs`): no row in a bell block has a `GtkRevealer` as parent, each sits in a `GtkListBox` (`selection-mode: none`, class `bell-reveal`); a click (`activate`) on the Sound and Pattern row opens it. Expected: FAIL then PASS. Code: `bell_rows.blp` wraps each revealed row in a `Gtk.ListBox`, `style.css` `list.bell-reveal { background: none; }`; the click gesture (`attach_revealer_row_click`) goes. The outer row's focus, Enter shortcut and `speak_for` stay (round 1: without them the arrow keys skip the rows), still proved by `enter_on_a_bells_sound_or_pattern_row_opens_it`. Looked at off screen in light and dark.

## 3. Dead code and the test that can't fail (#58, #61, #85)
- [x] 3.1 Delete core `sync/settings.rs::clear_nextcloud_account` and any export.
- [x] 3.2 `bells.rs` kind-change handler: drop only the `populating_for_kind` early return (only re-entry trips it); the `set(true)`/`set(false)` around the jitter and step writes stay, the time rows' handler reads them. Proof: GTK suite green.
- [x] 3.3 `timer.rs`: drop `Serialize`/`Deserialize` from `Stopwatch`, its round-trip test and the module doc's persistence claim.
- [x] 3.4 `session/mod.rs`: delete `box_breath_session_fires_interval_bells` (Box Breath never gets interval bells: `preset_config.rs` `interval_bells: is_timer`); `tick_running` stays as it is.
- [x] 3.5 `box_breath_phases.rs` recompute defaults use `seeds::BUNDLED_BOWL_UUID` and `seeds::BUNDLED_PATTERN_PULSE_UUID`.
- [x] 3.6 `count_labels_from_db` (and its re-export) becomes `#[cfg(test)]`; `list_bell_sounds_for_category` stays (Android `ui.rs` `populate_bell_chooser`).
- [x] 3.7 `bell_rng_state_advances_deterministically_from_seed`: an interval bell every 5 min with a 2 min jitter; the same seed gives the same ring times, seed 43 gives other times, and it rings through the half hour. Break: jitter 0 makes the "other seed" assert fail.

## 4. Comments (#157)
- [x] 4.1 `orchestrator.rs` push doc: `<min_lamport:014>__<batch_uuid>.json`; `db/mod.rs` module doc: 1 s for the app, 8 s for sync.
- [x] 4.2 Android `ui.rs`, found by their text: the doc of a gone in-flight session struct (delete); the widget deep-link doc onto `try_widget_deep_link` (also: drops the tap on an unsaved ended session, brings Timer forward); the guided import doc onto `present_guided_import_dialog`; the label-delete doc onto `delete_label_impact_text`; false claims (sync not real, text not through `Tr`, Timer length not persisted, Guided not shipping, keep-awake not real, engines missing, asset paths not done). Each still there is fixed; each gone is noted here. Proof: the Android suite stays green (its tests cut fixed slices of `ui.rs`).

## 5. Config (#167, #175)
- [x] 5.1 #167: `meditate-gtk/Cargo.toml` `rust-version = "1.92"`, `clippy.toml` `msrv = "1.92"` and its comment, the build script's distro check `>= 92`; BUILDING.md where it names the old floor. 1.92 is the highest `rust-version` of every locked crate. `clippy.toml` is workspace-wide, so core and Android lint at 1.92 too (they build with 1.95). Proof: both clippy commands of AGENTS.md warning-free (lints new at 1.92 are fixed, never allowed).
- [x] 5.2 #175 Linux: drop `cargo_profile_args` from `meditate-gtk/src/meson.build`; drop the two Notifications talk-names from `build-aux/io.github.janekbt.Meditate.json`. Proof: Flatpak bundle built as BUILDING.md says (memory rules), installed on the laptop, a session ended: "Meditation complete" shows.
- [x] 5.3 #175 Android: delete `meditate-android/manifest.yaml`, its comments in `meditate-android/Cargo.toml` and `android/app/build.gradle`, its line in AGENTS.md's protected list. Proof: the debug APK builds without the file; after Janek's go on the commit message the commit is made locally, `build-aux/repro-probe.sh` builds that commit twice from clean clones, both APKs match, and only then it is pushed.

## 6. List
- [x] 6.1 REFACTORING.md: P17 row done; #58, #61, #85, #157, #167, #171, #175, #197 and R12 out (the S section emptied).

## Review round 1 (2026-12-08, reviewer agent and /code-review high)
- Fixed: the inner lists painted the view colour, a darker band in dark style (rendered off screen before and after) -> `bell-reveal` class, asserted in 2.1.
- Fixed: with the outer row not focusable, Down skipped the Sound, Volume and Pattern rows (probed off screen: focus stayed on Type, then jumped past). Handing the focus inward left no way out with the arrows. -> the base's keyboard code is back (outer row focusable, Enter shortcut, `speak_for`); only the click gesture goes; the spec's test `enter_on_a_bells_sound_or_pattern_row_opens_it` is back too (/code-review: check-specs would have failed).
- Fixed: a Save right after a failed undo (a transaction left open) ran at NORMAL (`durably` skipped the switch, `tx()` then ended the transaction; break: count 3, not 4; the round-2 reviewer's "it failed" reads a guard that was never there) -> `durably` ends that transaction first, as `tx()` does (one `end_unowned_tx` for both, round 2); asserted in `saving_a_session_writes_it_through_to_disk`.
- Fixed: the no-op edit now also asserts no new event.
- Fixed: proposal Impact names the clippy rewrites; task 3.7 text matches the test.
- Rejected: "a kept session saved inside `set_session_in_progress` is not durable" (/code-review). A power cut rolls that whole write back, the snapshot delete with it, so the kept session is rescued again at the next start; nothing is lost (the reviewer agent came to the same result).
- Accepted, not changed: Save in the Log's edit dialog (GTK, main thread) and Save, Add and Edit on the phone (UI thread) now wait for one fsync of the WAL. No data risk; one look on the Librem 5 and the FP5 goes into REFACTORING.md's hardware tests.
## Review round 2 (2026-12-08, fix review agent and /code-review high): no important finding
- Fixed: the stray-transaction cleanup was written twice (`tx`, `durably`) -> one `end_unowned_tx`.
- Fixed: the bell-row test's comment says activation, not click; a bells delta names `a_bells_rows_sit_in_lists_inside_their_revealers`, so check-specs pins it.
- Rejected: "a failed switch back to NORMAL leaves every later write slow, only logged". It needs SQLite to fail a pragma (out of memory); the cost is speed, never data, and the next Save tries again. Nothing the user could act on.
- Not changed, for a person: whether Orca says "list" for the one-row inner lists. The inner rows take no focus, the focused outer row speaks the name as before; goes into REFACTORING.md's hardware tests.
- Left for step 5/6: REFACTORING.md items out (6.1), the repro probe (5.3).

## /simplify (2026-12-08, four angles)
- Done: `fit_list_row` gets the row from `BellRows`' fields instead of walking the layout (reuse and simplification both); one `#[cfg(test)] Database::synchronous` for the test counter and the tests; a redundant label-count assert in a sessions test goes; the build script reads the floor from `meditate-gtk/Cargo.toml`, and `clippy.toml` says to keep its `msrv` equal (altitude).
- Skipped: switching to FULL only after `write_if`'s lock-free look (efficiency): saves microseconds for more code; the agent advised against it too. A `rust-version` in core's or the workspace `Cargo.toml` instead of `clippy.toml`'s `msrv` (altitude): those files are protected build environment, not in Janek's go; `clippy.toml` keeps core at the floor meanwhile. `durably` and `tx()` both checking for a stray transaction (altitude): no smaller form, the agent advised no change.

## Hand-over
- Suites: core 1733, GTK 237 (one new test), Android 373, all green; clippy GTK+core, CI clippy core+Android, and Android-target clippy clean; check-specs green.
- Non-test lines: -71 with the deleted `manifest.yaml` (75); the rest about +4 (the durable-save helper, the three inner lists and their CSS, against the click gesture, dead code and let chains).
- Debug APK built without `manifest.yaml`. Before the push: local commit, `build-aux/repro-probe.sh` on it, push only if both APKs match (5.3).
- Hardware checks went to REFACTORING.md (refactor package rule): the save hitch on Librem 5 and FP5, Orca on the bell rows.
- Proposed commit message:

```
cleanup: durable session saves, bell rows in lists, old list done (P17)

Saving a session (at its end, recovered after a crash, added by hand)
or an edit now writes through to disk, so a power cut right after
Save can't roll it back before it syncs; other writes stay fast.
A bell's Sound, Volume and Pattern rows sit in a list of their own
inside their revealer, so GNOME 51 no longer warns about them and the
hand-made click gesture goes. The Linux app's Rust floor is 1.92,
what its crates need; the lints at that floor are fixed. The Flatpak
sends notifications only through the portal, and
meditate-android/manifest.yaml, read by nothing, is gone. Dead code,
a test that could not fail and stale comments go too.

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
Claude-Session: https://claude.ai/code/session_012WGZUPYHL7TurMz6YSFVJs
```

## Notes
- Built 2026-12-08:
  - 1.1 failed first on the missing durable commit (count 0), then passed. Break: without the outermost guard, `merge_labels` fails with SQLite's "Safety level may not be changed inside a transaction".
  - 2.1 failed first ("not in a list"), then passed. Off-screen render (broadway, thrown away): one line per row, no gaps, no background of its own.
  - 3.7 break: jitter 0 makes the "other seed" assert fail.
  - 4.2: of the listed Android `ui.rs` items all had been fixed before except "just Log for now" on the tab change (fixed). The four docs sit on their functions; keep-awake, `Tr`, Timer length, Guided, engines, asset paths: no false claim left.
  - 5.1: lifting `msrv` to 1.92 turned on lints for newer std calls: clippy's `--fix` rewrote 15 spots in core and GTK (`is_none_or`, `is_multiple_of`, `inspect_err`) and 16 in Android (`if` + `if let` into one let chain, Android is edition 2024); their indentation straightened by hand. Two Android source tests carried the old indentation in their needle and follow it (`a_failed_read_says_so_and_changes_nothing`, `a_bell_vibrates_when_its_sound_starts`).
  - 5.2: no Flatpak build on this laptop (memory rule). Checked instead with the installed Flatpak (GNOME 51 runtime) and a user override removing the two names: GIO inside the sandbox sent `org.freedesktop.portal.Notification.AddNotification`, the portal passed it on to GNOME Shell. Override reset afterwards.
  - 5.3: the debug APK builds without `manifest.yaml` (09:09). The repro probe waits for the local commit.
- OPEN-ISSUES.md: the kstring note named meditate-gtk's 1.75; now 1.92.
- Later (Janek 2026-12-08, "passwortproblem machen wir später"): the GTK keychain's self-keyed fallback (Phosh, portal gives an empty key) stores its key next to the encrypted file. Goes onto OPEN-ISSUES.md in step 5.
- Pre-build agent (2026-12-08): the durable switch must sit at the outermost write (SQLite refuses it inside a transaction); Save is `insert_session_counting_local_play`, plus crash recovery and hand-added sessions; `list_bell_sounds_for_category` is used on Android; the outer revealer list row must keep hiding; the repro probe compares two builds of one commit, not with the base; 1.92 checked as the highest `rust-version` in the lock; Box Breath: only the impossible test goes. All folded into the tasks.
- Already done at the base, only leave the list: R12 (`pull_files`/`push_files` walk one `audio_files` list), `service.rs::call`, `chart_h`, `area`, `BellSoundCategory::General`, the Throwaway comments, the Box Breath and bell sound list copies.
