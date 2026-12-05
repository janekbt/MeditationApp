# android-bridges

## Why
Part 1 of P13 (Android Rust and Kotlin structure): Kotlin and the bridge to it. About 30 Rust-to-Kotlin calls are written out by hand, each loading the class, building its arguments, typing its signature and logging its own failure, guarded by a 190-line source parser (#438). The most data-sensitive decisions on the phone (when a bell raises the alarm or media step and when the user's step comes back) and the Void-Controls gesture detection live in Kotlin with no test that runs (#441). The Kotlin side has a dozen smaller copies and stale docs (#442). Five bugs sit in the same code: a rotation during a file pick leaves an invisible screen (#445), a pause or resume can start a media session nothing stops (#449), the widget can start another preset than it shows (#450), a pick whose provider fails the name query does nothing (#448), and an unreadable subfolder of the Local Folder hides its files without a word, on both apps (#534). REFACTORING #438, #441, #442; OPEN-ISSUES #445, #449, #450 (KK), #448, #534 (FF).

## What Changes
- Every Rust-to-Kotlin call goes through one typed path: each Kotlin method is one constant (class, name, signature), one call function loads and caches the class and logs a failure once; a null string means "none". The source parser goes; one test checks each constant against its Kotlin `@JvmStatic fun`. The system colours come in one call, dates are formatted with a cached formatter per pattern.
- Bell volume: the decisions (save the user's step on the first raise, notice a takeover, put the step back only while the stream is still at the app's step, keep a crash's leftover) move into a pure Rust function tested by value; Kotlin reads the stream, asks it, sets the stream and writes the prefs. The lead-in constants come from core instead of copies under a grep test. Prefs are committed once per decision.
- Void-Controls: the turn and shake detector moves into a pure Rust state machine with the same seven tuned constants, tested by value; Kotlin feeds it each sensor reading through a native method that Rust registers at startup (no `main.rs` change).
- Picker: the drop file is named after the target, so Kotlin no longer maps "import-insight" to "insight" and back; the CSV targets are listed once.
- Notification texts (fallback title and line, channel names, "Meditation complete") come translated from Rust like the buttons; `strings.xml` keeps `app_name`, `widget_empty` and the audio file fallback name.
- The #442 list: one slot map in MeditateAudio, intents built once, the import's dead checks and per-chunk buffers, one copy-in block, dead `clearPassword`, `theme.rs` roles listed once, curves read at the first bell, `guided.rs` parsing through core, `sync_runner.rs` folded into its caller, stale docs. Already done before: the walk's document ids, application context in the listeners. Skipped with reasons in `tasks.md`: the media bitmap's size, `theme` private, the theme test's own HSL. `widget_lotus` waits for Janek (its file is under `android/`).
- #445: a recreated picker activity finishes itself in Kotlin (no manifest change).
- #449: pause and resume reaching a stopped service stop it, and `stop_leftover` clears the live flag.
- #450: widget rows have ids from their uuid.
- #448: a failed name query falls back to the generic name inside the error path, so the pick goes on or says why.
- #534 (both apps): a subfolder that can't be read keeps its files as they were (not missing), and the end of the scan says so.
- Left out: Kotlin unit tests (they would need a Gradle change); the logic moves to Rust instead. The manifest's `configChanges` for #445 (a Kotlin fix suffices).

## Decisions
- Part 1 first of three (Janek, 2026-12-05); scope as said back ("go").
- #534 applies to Linux too: core's walk skips an unreadable subfolder the same way (found while planning; told to Janek).
- #534 message (Janek): folders only: "1 folder couldn't be read" / "{n} folders couldn't be read"; files only as today; both: one sentence, "{files} and {folders} couldn't be read", built from "{n} file"/"{n} files" and "{n} folder"/"{n} folders". Both apps, nine languages.
- Kotlin calls into Rust through `RegisterNatives` from Rust at startup (my call): NativeActivity loads the library with `dlopen`, so a plain `external fun` would not find its symbol; nothing in the protected build files changes.
- #450: ids from the uuid's hash rather than `hasStableIds() = false` (my call: keeps the launcher's row animation).
- Notification strings deleted from `android/app/src/main/res/values*/strings.xml` (Janek, 2026-12-05: text resources only, no Gradle or manifest content).
- #448: the generic file name when the name query fails (my call: the file itself may still be readable; if the copy fails too, its error shows as today).

## Capabilities
### Modified Capabilities
- `guided`: an unreadable subfolder keeps its files and is reported; a pick without a name still imports.
- `bells`: the alarm step's raise and restore rules, now tested.
- `timer`: the Void-Controls detector's rules, now tested; pause or resume never leaves a media session behind; notification texts from the app's catalogue.
- `presets`: a widget row starts the preset it shows.

## Impact
- Core: `db/local_guided_files.rs` (the walk reports skipped subfolders, the scan keeps their files), `local_folder.rs` (`ScanReport` counts folders).
- GTK: `local_folder.rs` (the new messages), `po/` (new msgids, nine languages).
- Android: `src/jni_call.rs` and every bridge (`about`, `insets`, `keychain`, `audio`, `haptics`, `guided`, `widget`, `service`, `screen`, `system_colors`, `alarm_volume`, `theme`, `sync_runner`, `lib.rs`), `src/ui.rs` (callers, the scan message), `src/app.rs` (the JNI table test), `kotlin/` (all files touched by the items above), `android/app/src/main/res/values*/strings.xml` (notification strings removed), `lang/` (notification texts and the scan messages, nine languages).
- Translations: the #534 messages in both apps; the notification texts move from `strings.xml` into Android's `.po` (existing translations carried over).
- Data: none (the Kotlin volume prefs keep their keys).
- Android build environment: only text resources in `android/app/src/main/res/values*/strings.xml` (approved by Janek); no Gradle file, manifest, `main.rs` or `build.rs` change.
- Docs: REFACTORING.md (#438, #441, #442, P13 row), OPEN-ISSUES.md (#445, #449, #450, #448, #534 out), ARCHITECTURE.md if it describes the JNI path, the four specs.
