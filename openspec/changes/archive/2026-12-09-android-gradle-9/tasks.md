# Tasks: android-gradle-9

Base: 87c8767b; suites on it (verified for rust-1-100, same commit):
core + Android 378 + 1737 passed; GTK 237 passed, 2 failed (Broadway
suspend inhibit, environment).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`,
      `slint:slint` (no .slint touched; loaded for the Android build)
- [x] 1 Understand
- [x] 2 Propose (approved: 2026-12-09, "go")
- [x] 3 Build
- [x] 4 Review (our reviewer and `/code-review`), then `/simplify`
      after the last review
      - our reviewer r1: F-Droid's Gradle claim wrong (gradlew-fdroid
        takes any version in gradle-transparency-log, fetched at build
        time; fixed in build.gradle comment, #209, proposal, with the
        fetch risk); release lint may fail on targetSdk 34 (checked by
        the repro probe's release builds); stale "AGP 7.3" comments in
        app.rs and the manifest (fixed); BUILDING.md wording (fixed);
        old ~/Android/gradle-8.5 and kotlinc on the laptop (deleted);
        Impact names the Linux C build (fixed).
      - /code-review r1: release lint (same as above); build.sh skipped
        the setup on an env.sh from the old build-tools pin (fixed: the
        skip also needs `build-tools/<pin>` in env.sh); wrapper without
        `distributionSha256Sum` (added, sum from services.gradle.org);
        #201 quoted the old `compileSdk 34` form (fixed); cargoNdkBuild
        packs the debug library on `./gradlew assemble` (pre-existing,
        nothing runs that: OPEN-ISSUES #563).
      - No second round: the fixes are comments, docs, the wrapper sum
        and build.sh's skip test, no app behaviour; the repro probe
        covers the build.
      - /simplify (4 agents): build.sh's per-pin skip test replaced by a
        hash of all `PINNED_` lines that setup-android.sh writes into
        env.sh (any pin change sets up again, the repro pins too);
        empty "Step 5: (none)" gone, steps renumbered; platform 35 no
        longer installed (nothing compiles against it; the emulator
        needs only its system image); CI no longer installs build-tools
        (AGP fetches its own there; that APK isn't the reproducible
        one), so 36.0.0 lives only in setup-android.sh; plugin portal
        dropped from settings.gradle (AGP comes from google());
        cargoNdkBuild comment trimmed (no cargo-ndk story).
        Skipped: one NDK version source for setup, build.gradle and CI
        (four copies predate this change, and the Renovate rule reads
        `PINNED_NDK`; a bigger rework than this change); the wrapper's
        generated `retries`/`retryBackOffMs` lines (Gradle writes them
        back on every wrapper run).
- [x] 5 Specs, docs, list (check-specs green; BUILDING.md, #201, #209, #563 new)
- [x] 6 Verify and hand over
- [x] 7 Ship (hardware test on REFACTORING.md list, Janek 2026-12-09)

## Review Focus
- F-Droid's rebuild uses its own Gradle launcher -> 9.6.0 is in its list
  (gradlew-fdroid `gradlew.py`, checked 2026-12-09).
- F-Droid strips signing lines by regex -> repro probe replays it
  (`fdroid-strip-signing.py`).
- AGP strips the .so with the pinned NDK (`ndkVersion`) -> repro probe;
  `.shstrtab` difference was the 26.8 failure.
- The dependency-metadata block stays out of the APK -> probe compares
  the whole payload; also `apksigner verify -v` lists only v2/v3.
- cc builds the C code (SQLite and others) -> repro probe identical.
- Kotlin 2 compiles our .kt differently -> APK runs on the emulator:
  start, a session, widget, file picker.
- A fresh machine without Gradle/kotlinc -> `./build.sh android --debug`
  needs neither (wrapper); the Fresh-system workflow is MANUAL.

## 1. Gradle, AGP, Kotlin
- [x] 1.1 Wrapper 9.6.0 (`./gradlew wrapper --gradle-version 9.6.0`, so
      the wrapper jar and scripts match). Files: `gradle/wrapper/*`,
      `gradlew*`. Proof: `./gradlew --version` says 9.6.0.
- [x] 1.2 AGP 9.5.3, Kotlin plugin removed; Gradle/AGP removals fixed.
      Files: `build.gradle`, `app/build.gradle`, `settings.gradle`,
      `gradle.properties`, `build-aux/bump-version.sh` (new `=` form).
      No opt-out switches. Proof: `./build.sh android --debug` builds,
      APK timestamp new, `--warning-mode all` shows no warning we can
      fix; `bump-version.sh` dry run in a scratch copy rewrites both
      version lines.
- [x] 1.2b Build-tools: AGP's default replaces 35.0.0 in
      `setup-android.sh` and `.github/workflows/flatpak.yml`. Proof: the
      build log fetches no SDK package.
- [x] 1.3 Kotlin 2 warnings or errors in `meditate-android/kotlin/`
      fixed. Proof: the same build, no Kotlin warnings.
- [x] 1.4 Emulator run of the debug APK: starts, a 1-minute timer
      session ends with its bell, the widget adds, the guided file picker
      opens. Proof: MCP/adb on the API 35 emulator.

## 2. cc
- [x] 2.1 `cargo update -p cc` (and what follows); bindgen still on
      syn 3.0.9; `cargo-sources.json` regenerated. Proof: lock diff shows
      only cc and its followers; suites green.

## 3. Setup script and Renovate
- [x] 3.1 Standalone Gradle/kotlinc gone from `setup-android.sh`;
      Renovate rules for them and the JDK-21 limit gone, JDK-17 comment
      fixed. Proof: `bash -n`; `setup-android.sh` re-run on this laptop
      is idempotent and env.sh has no GRADLE_HOME/KOTLIN_HOME;
      renovate-config parses (`npx json5` or python json5 if present,
      else review).

## 4. Proof for release
- [x] 4.1 Repro probe on the committed-tree hash: all identical.
- [x] 4.2 Clippy (both CI lines) and the suites, read to the end.

## Notes
- Pre-build check (fresh agent, 5 questions) answered in proposal.md
  Decisions: `=` syntax + bump-version.sh, build-tools, Kotlin via AGP,
  no opt-out switches, fallback order if F-Droid's rebuild fails.
- 1.2: build ran with `--warning-mode all`: no Gradle, AGP or Kotlin
  warning at all. AGP 9.5 fetched build-tools 36.0.0 on its own (now
  installed by the setup script and CI). Root `task clean` dropped (AGP's
  module clean covers it; nothing calls the root one); `jniLibs.srcDirs`
  dropped (it is AGP's default); `android.useAndroidX` and
  `nonTransitiveRClass` dropped (no AndroidX dependency; the latter is
  AGP 8+'s default).
- 1.4: API 35 emulator, MCP build: app starts, a Stopwatch session runs
  (foreground service, notification, media session), Discard works, the
  Guided "Open File" picker opens; no crash in logcat. The widget wasn't
  placed (no launcher automation); its code is unchanged, only compiled
  by Kotlin 2: covered by the phone test.
- 2.1: `cargo update -p cc` also moved bindgen to syn 2 and getrandom
  edges: reverted; cc 1.13.0 put in by hand (version, checksum, shlex
  1.3.0 dropped, cc and bindgen both on shlex 2.0.1);
  `cargo metadata --locked` accepts it. cargo-sources.json: only cc and
  shlex change.
- Suites after build: core + Android 378 + 1737 passed; GTK 237 + the same
  2 env failures; both clippy lines clean.
- 3.1: `bash -n` ok; renovate config evaluates (node), custom managers
  left: ndk, java, GNOME runtime, blueprint-compiler. Re-run on the
  laptop: idempotent, env.sh has no GRADLE/KOTLIN line.
- bump-version.sh: scratch-copy run 26.11.1 -> 26.12.0 rewrote both
  version lines in the `=` form. fdroidserver's vcsearch/vnsearch and the
  signing-strip regex accept `=` (read from fdroidserver master).
- Repro probe 1 (REF before /simplify): 29/29 identical, release lint
  passed. The 29th entry was AGP's `META-INF/version-control-info.textproto`
  ("no VCS found" in the probe's clones, the commit hash in a git
  checkout such as ours or F-Droid's): turned off (`vcsInfo.include =
  false`), as the probe can't compare it.
- Repro probe 2 (REF aa7b7946, final tree): 28/28 identical; release
  APK signed v2 only, signing block holds only v2 + padding (no
  dependency-metadata block).
- Non-test code lines (sh, gradle, json5, yml, rs, xml, properties) vs
  base: +57 -182.

## Hand-over
- APK: meditate-android/android/app/build/outputs/apk/debug/app-debug.apk
  (debug, arm64, 14:20).
- Phone test (`adb install -r`): the app starts; a short timer session
  rings its bells and ends; the home-screen widget shows the presets and
  starts one; Guided "Open File" opens the picker and plays a file. All
  as before: only the build tools changed.
- Before the next release: Flatpak CI (cc builds the Linux C code too),
  and F-Droid's rebuild (#209).

## Commit message
android: AGP 9.5, Gradle 9.6, built-in Kotlin; cc 1.13

The Android build moves from AGP 7.3 and Gradle 8.5 to AGP 9.5.3 and
Gradle 9.6.0 (wrapper with its SHA-256); AGP compiles the Kotlin
sources itself, so the Kotlin plugin goes. Gradle files in the
`prop = value` form, bump-version.sh with them; AGP's git-info file is
kept out of the APK. cc 1.2.60 -> 1.13.0 by hand (cargo update moved
bindgen to syn 2); syn stays held. The setup script drops the unused
standalone Gradle and kotlinc and platform 35, installs build-tools 36,
and env.sh carries a hash of the pins, so any pin change sets up again.
Repro probe identical (28/28). #563 found on the way.
