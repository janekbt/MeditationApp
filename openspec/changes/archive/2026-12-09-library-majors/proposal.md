# Library major versions (batch AA) and no password file on Linux

## Why
The update dashboard (#21) and OPEN-ISSUES batch AA list five crates a
major version behind (#204-#207, rusqlite 0.43 new); old majors get no
fixes. oo7 0.7 no longer reports an empty portal key, which our Phosh
fallback relied on, and the fallback itself is #387: the sync password
can end up in a file whose key sits next to it. Janek: remove it.

## What Changes
- rusqlite 0.41 -> 0.43 (bundled SQLite 3.54.0 -> 3.54.1), roxmltree
  0.20 -> 0.21: Cargo.toml only (#207).
- gettext-rs 0.7 -> 0.9: `setlocale` is now `unsafe` (#206).
- oo7 0.4 -> 0.7, Linux Rust floor 1.92 -> 1.95 (#205).
- Linux keyring: the app's own key file (`nextcloud-sync.keyring` +
  `nextcloud-sync.master`) is gone. The password lives only in the
  system keyring: the Secret Service outside Flatpak, only the secret
  portal inside it (the Flatpak loses `--talk-name=org.freedesktop.secrets`).
  No portal or an empty key (Phosh) counts as no keyring: Save, Test
  and sync refuse with a new message (#387); any other portal failure
  says to try again.
- Old key files (`nextcloud-sync.keyring`, `nextcloud-sync.master`):
  deleted unread on the first keyring use. The next sync asks for the
  password again, which then goes into the keyring.
- jni 0.21 -> 0.22.4 in meditate-android, the version Slint,
  android-activity and webbrowser already use (#204).
- Left out: material-colors 0.5 (#208) needs Rust 1.97, Android is
  pinned to 1.95; it waits for #209. oo7's other 0.7 changes, nothing
  we call.

## Decisions
- Scope: all four groups (Janek, 2026-12-09); material-colors dropped
  because of its Rust 1.97 floor.
- oo7 0.7, not 0.6 (Janek).
- Remove the Phosh fallback; with no usable keyring, refuse with a hint
  (Janek). No password in a file, ever.
- Flatpak talks to the keyring only through the portal; the Secret
  Service permission goes (Janek, after the review, 2026-12-09). Kept
  after round 2 showed the cost: every Flatpak desktop without a secret
  portal (Phosh, XFCE, Sway, MATE, Cinnamon, likely KDE) has no sync,
  and a password the old release kept in their system keyring is out
  of reach. GNOME is unchanged. The release notes must say so.
- Flatpak text: "No secret portal found to keep the password safe.
  Your desktop needs one for Meditate to sync." German: "Kein
  Secret-Portal gefunden, das das Passwort sicher aufbewahrt. Dein
  Desktop braucht eins, damit Meditate synchronisieren kann." Outside
  Flatpak the keyring text above stays (Janek).
- Old key files: delete them unread; the user enters the password again (Janek, replacing "move, then delete").
- Message: "No keyring found to keep the password safe. Install a
  keyring service, then try again." No vendor names (Janek). German:
  "Kein Schlüsselbund gefunden, der das Passwort sicher aufbewahrt.
  Installiere einen Schlüsselbunddienst und versuche es noch einmal."
- (my call) "Empty key" means shorter than 4 bytes, oo7 0.6's own rule.
- (my call) The kind of keyring failure is typed in core
  (`NoKeyring` vs any other failure), so the status, Save and Test pick
  the text; Android never reports `NoKeyring` and keeps its text.

## Capabilities
### Modified Capabilities
- `sync`: Linux keeps the password only in the keyring; a missing
  keyring is its own failure reason.

## Impact
- Core: `sync/runner.rs`, `sync/indicator.rs` (failure key),
  `sync/credentials.rs` (typed keyring error), Cargo.toml (rusqlite,
  roxmltree).
- GTK: `keychain.rs` (rewrite of the backend choice, migration),
  `preferences.rs`, `sync_runner.rs`, `window/imp.rs` (new text),
  `main.rs` (setlocale), Cargo.toml (oo7, gettext-rs, rust-version),
  clippy.toml msrv; Flatpak manifest (`--talk-name=org.freedesktop.secrets` out).
- Android: `jni_call.rs`, `void_controls.rs`, `alarm_volume.rs`,
  `screen.rs`, `app.rs` (source test), `ui.rs` (new failure key arm,
  existing text), Cargo.toml.
- Translations: two new Linux strings, 9 .po files. Android none.
- Data: no schema change. The failure kind is stored locally as a serde
  name; a new variant only. Old key files deleted as above.
- Android build environment: Cargo.toml and Cargo.lock (Janek's go),
  proven by the repro probe. cargo-sources.json regenerated.
- Docs: OPEN-ISSUES (#204-#207, #387 out; #208 notes Rust 1.97),
  sync spec.
