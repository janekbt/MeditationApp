# Tasks: library-majors

Base: b623906c; suites on it (run 2026-12-08 on the same tree): core +
Android 378 + 1736 passed; GTK 243 passed, 2 failed (the suspend
inhibit tests, no inhibit under Broadway: environment).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`;
      `slint:slint` (no Android UI change; ui.rs gets one match arm)
- [x] 1 Understand
- [x] 2 Propose (approved: Janek "go", 2026-12-09)
- [x] 3 Build (2026-12-09; 3.2 is the FP5 test at hand-over)
- [x] 4 Review (our reviewer and `/code-review`), then `/simplify`
      after the last review (3 rounds; non-test lines -119 vs base)
- [x] 5 Specs, docs, list (check-specs names the removed
      `only_a_store_may_fall_back_to_the_own_key_file` until the archive)
- [x] 6 Verify and hand over (emulator test by Claude; Janek "go", 2026-12-09)
- [x] 7 Ship

## Review Focus
- A Linux user whose password sits in the old key file (Phosh, or a
  save while the keyring was starting) -> "The old key files of an
  older release"; the sync's "enter the password" offer is core's
  existing `a_missing_password_offers_only_enter_password`.
- The keyring is locked or the prompt dismissed (not "no keyring") ->
  Save keeps the old "Unlock your keyring" text (existing tests).
- Outside Flatpak (Secret Service over D-Bus): no portal key check;
  `examples/keychain_smoke.rs` round-trip on the laptop.
- A database whose last failure was stored by this release, read by an
  older release: unknown serde name -> check how `failure()` treats an
  unparsable kind (no reason line, not a crash).
- Android: every JNI path (sessions in the background, bells,
  vibration, keychain, widget, file picking, volume/void controls) ->
  device test on the FP5; no host test reaches JNI.
- rusqlite 0.43: empty SQL is now an error -> no call site builds
  empty SQL (research); the suites cover the rest.

## 1. Crate bumps without code changes
- [x] 1.1 rusqlite "0.43", roxmltree "0.21" in meditate-core/Cargo.toml.
      Proof: all suites as on the base.
- [x] 1.2 gettext-rs "0.9"; `unsafe { setlocale(..) }` in main.rs with
      a SAFETY line (check `diag::init` starts no thread before it).
      Proof: `i18n::` tests, GTK suite.

## 2. oo7 0.7, no password file (Linux)
- [x] 2.1 oo7 "0.7", rust-version 1.95 (meditate-gtk/Cargo.toml,
      clippy.toml msrv). Core: typed keyring error (`NoKeyring` vs
      other) through runner.rs, credentials.rs, indicator.rs; Android
      maps the new key to its existing keystore text.
      Proof: `each_failure_records_its_reason` gets the no-keyring
      pair, FAIL then PASS.
- [x] 2.2 keychain.rs: portal open checks the portal key (< 4 bytes:
      NoKeyring); self-keyed backend, BackendChoice and weak-key code
      removed. Proof: `an_empty_portal_key_is_no_keyring` FAIL then PASS;
      `only_a_store_may_fall_back_to_the_own_key_file` deleted with its
      requirement.
- [x] 2.3 Old key files deleted unread on the first keyring use.
      Proof: `the_old_key_files_are_deleted_unread` FAIL then PASS.
- [x] 2.4 GTK texts: new string in preferences.rs (Save/Test) and
      window/imp.rs (status); 9 .po via build-aux/update-translations.sh.
      Proof: `no_keyring_says_how_to_fix_it`,
      `the_status_says_what_happened`, `every_language_translates_every_text`.
- [x] 2.5 Laptop round-trip: `examples/keychain_smoke.rs` against the
      desktop keyring; a test data dir with old files loses them.

## 3. jni 0.22 (Android)
- [x] 3.1 jni "0.22"; jni_call.rs, void_controls.rs, alarm_volume.rs,
      screen.rs per the 0.22 migration guide; the app.rs source test
      follows the new frame and exception handling. Proof: Android
      suite, CI clippy, Android target clippy (BUILDING.md) with no new
      warnings.
- [ ] 3.2 Debug APK on the FP5: Janek's device test (hand-over steps).

## 4. Build environment
- [x] 4.1 cargo-sources.json regenerated (the CI check passes locally).
- [x] 4.2 Repro probe on the uncommitted tree: all entries identical.

## Notes
- Pre-build questions (fresh agent), my calls:
  - "No keyring" (the new text): an empty portal key (< 4 bytes), or no
    Secret Service on the bus (outside Flatpak, or Flatpak without a
    secret portal falling back to the host). Locked, dismissed, any
    other failure: the old "Unlock your keyring" texts.
  - Stored failure name `NoKeyring`; an older release reads an unknown
    name as no reason line (settings.rs `LastFailure::read`).
  - The FP5 build is told apart by the APK's timestamp; no log line.
  - The Flatpak portal keyring path is unchanged in oo7 0.7
    (keyrings/default.keyring), so GNOME Flatpak users keep theirs.
- Build notes:
  - The keychain tests were written with the new keychain.rs, not
    before it; each was proven by breaking its behaviour (key length
    check, old-file delete, ServiceUnknown match, store text) and
    watching it fail, then restoring.
  - `no_keyring_says_how_to_fix_it` checks Save/Test's texts through
    `settings_error_text` and `store_error_text`; the keyring itself
    can't run in tests, and Save returns before storing the account.
  - Extra: `a_stored_password_reads_back` (file keyring in a temp dir)
    and `no_secret_service_on_the_bus_is_no_keyring`.
  - Core: `RunError::NoKeyring`, `credentials::KeyringError`,
    `SyncSettingsError::NoKeyring`; Android maps both to its keystore text.
  - 2.5: keychain_smoke passed against the laptop keyring (2026-12-09).
  - 3.1: `with_env` is jni 0.22's `attach_current_thread` (own local
    frame, catches and clears exceptions as `CaughtJavaException`);
    the app.rs source test pins that call instead of the old frame
    and clear lines. Android-target clippy: no warnings.
  - 4.2 probe ref: 3e54b2fb (temporary commit of the tree after 4.1).

## Review round 1 (reviewer + /code-review, 2026-12-09)
- Fixed, by Janek's decision: Flatpak only through the portal; the
  Secret Service permission is out of the manifest. No portal, a
  failing portal or an empty key is NoKeyring (reviewer 1, code-review 1).
- Fixed: `open_portal` takes the key and the opener, so the test proves
  a short key never opens and writes no file (reviewer 2).
- Fixed: `From<KeyringError> for RunError`, used by run_attempt and the
  test helper; `a_keyring_failure_shows_in_the_status` covers NoKeyring
  (reviewer 3).
- Fixed: `forget_old_key_files` (on first keyring use) deletes the old files and is what the keyring
  static is built from; the test calls it; the vacuous read is gone
  (reviewer 4).
- Fixed: scenario wording, Test only reads the keyring with an empty
  password field (reviewer 5); "no session bus" counts as no Secret
  Service (code-review 1).
- Doc: jni_call.rs says an exception pending before the call is put
  back, not hidden; jni's default policy, kept (code-review 2).
- Rejected: a failed delete of an old key file is only logged
  (reviewer 6): it is retried at every launch, and a message would
  give the user nothing to do.
- Rejected: the portal is asked for its key twice per open
  (code-review 4): oo7 keeps its keyring path private, and the portal
  returns the same stored per-app secret each time.
- Rejected: check-specs names the removed test (code-review 3): step 7
  merges the REMOVED delta.
- Not touched: `examples/keychain_smoke.rs` builds and runs unchanged
  on oo7 0.7, so it left the Impact list.
  - 4.2: probe on 3e54b2fb: 28/28 identical (2026-12-09).

## Review round 2 (reviewer + /code-review on the round-1 fixes, 2026-12-09)
- Asked Janek: portal-only cuts every Flatpak desktop without a secret
  portal (XFCE, Sway, MATE, Cinnamon, likely KDE), not only Phosh, and
  strands passwords the old release kept in their system keyring. He
  kept portal-only and chose a second text for Flatpak (proposal).
- Fixed: only no portal or an empty key is NoKeyring; any other portal
  failure is Failed ("try again"), so a portal still starting at login
  isn't "install a keyring" (code-review 6).
- Fixed: no session bus shows up as zbus `InputOutput` (NotFound,
  ConnectionRefused), not `Address`; the test builds that error
  (both reviews).
- Fixed: the empty-key case is logged with its length (reviewer 4).
- Fixed: "old key files" THEN says "with a usable keyring" (reviewer 3).
- New: #562 on OPEN-ISSUES, pre-existing: an unreadable portal keyring
  says "unlock" for ever (code-review 5).
- Rejected again: the double portal fetch (code-review 4): rebuilding
  oo7's private path ourselves risks orphaning every stored password
  if oo7 moves it; the portal returns its stored per-app secret.
- Not ours: the FlatPark registry manifest still grants the secrets
  permission (code-review 7); it lives in the FlatPark repo, to change
  with the release. Hand-over note.
- Release notes: say which Flatpak desktops lose sync (code-review 3,
  reviewer 1). Hand-over note.
- Noted: keychain_smoke runs oo7 directly, not keychain.rs
  (reviewer); the production host path is `oo7::Keyring::host()`,
  the same call the smoke test makes through `Keyring::new()`.

## Review round 3 (reviewer + /code-review on the round-2 fixes, 2026-12-09)
Minor findings only (code-review marked the first "important"; the
reviewer rated the same case minor and unlikely): fixed, no fourth round.
- Fixed: no portal service on the bus at all (`Portal(Zbus(ServiceUnknown
  | NameHasNoOwner))`) is no keyring too; `no_portal` and
  `not_on_the_bus` share the bus check; test case added.
- Fixed: the text tests no longer depend on running in or outside
  Flatpak (both texts pinned through `no_keyring_text_in`).
- Fixed: proposal "What Changes" and the `KeyringError::NoKeyring` doc
  say a failing portal is "try again".
- Rejected: the double portal fetch, a third time (see round 2).
- Rejected: on Phosh the Flatpak text says "no secret portal found"
  although its portal hands out an empty key: Janek chose the text; a
  portal without a key is, for the user, none.
- Open, needs a person: a Flatpak on XFCE/Sway/KDE shows whether
  xdg-desktop-portal leaves out the Secret interface (no keyring text)
  or fails the call (`Response`, "try again" text).

## /simplify (2026-12-09)
- Done: `RunError::Keyring(KeyringError)` replaces `Keyring(String)` +
  `NoKeyring` + the `From` impl (reuse, simplification, altitude).
- Done: Kotlin method name and signature are `jni_str!`/`jni_sig!`
  consts in `kotlin.rs` (checked when compiling); `call` and
  `register_natives` no longer parse or allocate per call (efficiency,
  altitude); `Method.sig` is test-only.
- Done: `first_use` inlined into the keyring static; `run` has one exit.
- Skipped: `SyncSettingsError::Keyring(KeyringError)`: it would carry the
  log text into a UI error type that deliberately has none.
- Skipped: `jni::native_method!` for the six natives: it takes the
  signature only in Rust type syntax, so each would carry it twice
  (the string the Kotlin test checks, and the typed one), with nothing
  keeping the two equal; tried, reverted.
- Skipped: unchecked casts instead of `cast_local` (nanoseconds per
  call); the check keeps a wrong Kotlin return type from being UB.

## Hand-over (2026-12-09)
Artifact: `meditate-android/android/app/build/outputs/apk/debug/app-debug.apk`
(debug, 09:54). Install: `adb install -r` it.

FP5 test steps (jni 0.22: every Kotlin bridge changed):
1. Start a Timer session with interval bells, screen off: bells ring,
   vibration fires, the notification shows the time; Stop works.
2. Guided session from an imported file: plays, pause/resume, ends.
3. Import a guided file (file picker) and export the log: both finish.
4. Alarm-channel bell with headphones out: volume raises and comes
   back afterwards (alarm_volume natives).
5. Void Controls: a tap during a session is recognised (void natives).
6. Widget: start a preset from the home-screen widget.
7. Sync: Settings, enter the Nextcloud password, Test, Save; restart
   the app, sync runs without asking (Keystore).
8. About: version, open URL, copy text, share.
Linux (Flatpak, GNOME): after the update the password is asked once
(old key files deleted), then kept. Only a Flatpak bundle can show it.

Release notes (hand-over): Flatpak on desktops without a secret portal
(Phosh, XFCE, Sway, MATE, Cinnamon, likely KDE) can no longer sync;
FlatPark registry manifest still grants `org.freedesktop.secrets`.

Proposed commit message:
    deps: roxmltree 0.21, rusqlite 0.43, gettext-rs 0.9, oo7 0.7, jni 0.22

    Linux keeps the sync password only in the system keyring: the
    Secret Service outside Flatpak, only the secret portal inside it
    (the secrets permission goes). The self-keyed fallback and its key
    files are gone; old files are deleted unread and the next sync asks
    for the password again. No usable keyring gets its own message.
    Android's JNI bridge moves to jni 0.22, with method signatures
    checked when compiling.

## Emulator test (2026-12-09, API 35, `--mcp` build, `-Xcheck:jni` on)
Passed, no JNI error in logcat or the diagnostics log: app start and
native registration; Timer session start, pause, resume, save, discard
with the foreground service and notification; starting bell plays
(media and alarm channel), volume steps read as float arrays, `raise`
and `restoreStep` without "set volume failed"; Keystore store, then read
after a restart (sync reaches the network); version name, open URL,
copy, share; Void-Controls face down pauses, face up resumes; guided
session plays and ends (events from Kotlin); file picker, Cyrillic file
name, import with progress; local-folder lengths; log export to CSV;
system colours; widget refresh calls.
Left for the FP5: vibration (the emulator has no vibrator), the widget
on a home screen, headphones, screen off.
Found, older than this change: #563 (diagnostics one line, buttons
break words), on OPEN-ISSUES under T.
