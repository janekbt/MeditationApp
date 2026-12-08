# Cleanup from the old list (P17)

## Why
P17 (#58, #61, #85, #157, #167, #171, #175, #197, R12): leftovers from the old list. A just-saved session can be rolled back by a power cut before it syncs (#171), the Linux app claims a Rust floor it can't build with (#167), GNOME 51 warns at every start about the bell rows (#197), and dead code, a test that can't fail, wrong comments and unread config remain.

## What Changes
- **#171 Save and Edit are on disk when they return**: every write that makes or changes a session that exists nowhere else (Save at the end, crash recovery, a session added by hand, Edit) commits with a full sync to disk; every other write stays fast. SQLite can't change the level inside a transaction, so the switch happens at the outermost write only; a write nested in another one (a label merge) runs at the outer write's level. The `synchronous=NORMAL` comment says what a power cut can cost.
- **#197 Bell rows without the warning, slide kept**: each Sound, Volume and Pattern row sits in its own list inside its revealer, so libadwaita places it as a list row; its click now reaches the row, so the hand-made click gesture goes. The keyboard and screen reader code stays: the list's arrow keys only land on its own row around the revealer, so that row keeps the focus, opens the inner row on Enter and speaks for it (review round 1 checked it on screen). The inner lists draw no background of their own (`bell-reveal` in `style.css`), so the card shows through in dark style.
- **#167 Linux Rust floor 1.92**: `meditate-gtk/Cargo.toml` `rust-version`, `clippy.toml` `msrv` (and its comment), `build.sh`'s distro-rustc check. 1.92 is the highest `rust-version` of every locked crate (gtk4, glib, gio, pango, slint). Android and F-Droid stay on the pinned 1.95.
- **#175 Leftover config**: `meditate-android/manifest.yaml` goes with its mentions (Android `Cargo.toml` comment, `build.gradle` comment, AGENTS.md's protected list; the AndroidManifest.xml comment that names it stays, it is history and the file is protected); `cargo_profile_args` in `meditate-gtk/src/meson.build`; the Flatpak's `--talk-name=org.freedesktop.Notifications` and `org.gtk.Notifications` (notifications go through the portal).
- **#58, #61, #85 dead code**: core `clear_nextcloud_account`; the kind-change guard in `bells.rs` that only re-entry could trip; `Stopwatch`'s serde derives and their test; the test that gives Box Breath interval bells goes (core never gives it any, `preset_config.rs` `interval_bells: is_timer`); two hard-coded seed ids in `box_breath_phases.rs` become `seeds::BUNDLED_BOWL_UUID` and `BUNDLED_PATTERN_PULSE_UUID`; `count_labels_from_db` becomes `#[cfg(test)]` (only tests use it; `list_bell_sounds_for_category` stays, Android's chooser uses it).
- **#85 a test that can't fail**: `bell_rng_state_advances_deterministically_from_seed` gets a jitter and also checks that another seed gives other times.
- **#157 comments**: core `orchestrator.rs` batch file name, `db/mod.rs` module doc's busy timeout; Android `ui.rs` docs on the wrong item or with false claims (found by their text; the item's line numbers are stale).
- **Already done, only leave the list**: R12 (one `AudioFile` routine pulls and pushes both kinds), `service.rs::call` (#58), `chart_h`, `area`, `BellSoundCategory::General`, the "Throwaway" comments (#61), the Box Breath and bell sound list copies (#85).
- Left out: the Flatpak's secrets, feedbackd and MPRIS permissions stay (no portal fits; moving secrets to the portal would lose the stored password).

## Decisions
- #197: keep the slide, a list inside each revealer (Janek 2026-12-08).
- #171: full sync only at Save and Edit, plus the comment (Janek 2026-12-08).
- #167: floor 1.92 for the Linux app (Janek 2026-12-08, after checking F-Droid builds with 1.95).
- #175: all of it, with a reproducibility check of the APK before the commit (Janek 2026-12-08); the Flatpak uses portals (Janek).
- Undo and deletes stay on the fast write: nothing is lost if one rolls back (my call).
- Imports stay on the fast write: the file is still there to import again (my call).
- The durable Save is proved by a `#[cfg(test)]` count of durable commits; a power cut can't run on the host (my call).

## Capabilities
### Modified Capabilities
- `log`: a saved or edited session is on disk when Save returns.

## Impact
- Core: `db/mod.rs`, `db/sessions.rs`, `db/session_in_progress.rs`, `session/mod.rs` (a test), `timer.rs`, `db/box_breath_phases.rs`, `db/labels.rs`, `sync/settings.rs`, `sync/orchestrator.rs`; clippy at 1.92: `bells.rs`, `db/order_key.rs`, `db/starred_order.rs`, `format.rs`, `guided.rs`, `local_folder.rs`, `session/backup.rs`, `sync/webdav.rs`
- GTK: `bells.rs`, `timer/bell_rows.rs`, `data/ui/bell_rows.blp`, `data/style.css`, `src/meson.build`, `Cargo.toml`; clippy at 1.92: `stats/mod.rs`, `timer/imp.rs`, `window/mod.rs`
- Android: `src/ui.rs` (one comment, and 15 `if` + `if let` pairs made one let chain), `src/sounds.rs` (one let chain), `src/app.rs` (two source tests follow the new indentation), `manifest.yaml` deleted, `Cargo.toml` and `android/app/build.gradle` (comments only)
- Translations: none
- Data: none (no schema or event change)
- Android build environment: `manifest.yaml` deleted, comments in `Cargo.toml` and `build.gradle`; after the go on the commit message the commit is made locally, `build-aux/repro-probe.sh` builds it twice and compares, and it is pushed only if both APKs match (Janek's go 2026-12-08)
- Docs: AGENTS.md protected list, REFACTORING.md (P17 done, its items out), `clippy.toml` comment, BUILDING.md if it names 1.75 or 1.85
