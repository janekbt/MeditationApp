# Release runbook

How to cut a release of both shells. Written for an AI operator
(Claude or similar) working with Janek; a human can follow it too.
Steps marked **[judgment]** need actual reading/writing/verifying,
not just command execution — do them properly, they are the point
of this document. Everything happens on `beta`; `main` only moves
at the very end.

One version number covers the whole repo (date scheme `yy.m.p`,
Android `versionCode` = `yymmpp`). Both shells bump together even
if only one changed — same commit, same version, no drift.

## 0. Preconditions

- Working tree clean, `beta` up to date with `origin/beta`.
- Ask Janek what this release is (or read it from the work just
  landed) — you need that for the release notes.

## 1. [judgment] Pre-release sweep

Do these BEFORE bumping, so fixes land in the release:

- **Untranslated strings:** every user-visible string added since
  the last release must be in the Tr catalogue / @tr() and have
  entries in ALL NINE Android po files (`meditate-android/lang/`)
  and the GTK po files (`meditate-gtk/po/`) where applicable.
  Check coverage — every msgid in `lang/de/...po` must exist with
  a non-empty msgstr in the other eight; write the missing
  translations yourself (match each language's established
  terminology; correct plural forms — fr/pt_BR `n>1`, pl/ru three
  forms, zh_CN one). Validate every file:
  `msgfmt --check -o /dev/null <file>`.
- **README.md:** read it end to end; new features present, stale
  claims gone, links resolve.
- **Updates:** read the "Dependency Dashboard" issue. Its "Detected
  Dependencies" must still list every pin in `build-aux/setup-android.sh`
  (NDK, Gradle, Kotlin, JDK) and the Flatpak manifest (GNOME runtime,
  blueprint-compiler); a pin missing there means its line changed and
  `.github/renovate-config.json5` no longer matches it, and the issue must
  show no "Repository problems" section (a source that moved). The
  `gnome-NN` container is in `flatpak.yml` twice; move both.
- **cargo-sources.json:** the Flatpak build runs cargo offline, so
  every crates.io package in `Cargo.lock` must be listed; CI's
  "Validate metadata" job fails otherwise. Regenerate it in the same
  commit as any `Cargo.lock` change. Check what changed since the last
  regeneration:

      git diff $(git log -1 --format=%H -- build-aux/cargo-sources.json) -- Cargo.lock

  If the only changes are the version lines of the workspace's own
  crates (`meditate`, `meditate-android`; every release bump does
  that, and `meditate-core` stays at 0.0.0), nothing to do. Otherwise regenerate
  (needs Debian's `python3-aiohttp` and `python3-tomlkit`):

      curl -fsSL -o /tmp/flatpak-cargo-generator.py https://raw.githubusercontent.com/flatpak/flatpak-builder-tools/master/cargo/flatpak-cargo-generator.py
      python3 /tmp/flatpak-cargo-generator.py Cargo.lock -o build-aux/cargo-sources.json
- **Screenshots:** if the UI changed visibly, recapture the
  fastlane screenshots for all 10 locales. The main screen:
  `build-aux/android-screenshots.sh [adb-serial]` does all of the
  below for `1-timer.png` (light and dark, joined by
  `build-aux/compose-screenshot.py`). By hand for other screens: set the app language
  per locale with
  `adb shell cmd locale set-app-locales io.github.janekbt.Meditate --locales <tag>`,
  `am force-stop` + relaunch between locales (the recreate races
  you otherwise), NEVER send taps without first confirming
  Meditate is the foreground app (`dumpsys window`, current
  focus), and verify no locale leaked the wrong language
  (pixel-diff the nav strip across locales — identical nav strips
  mean a leak). Reset with the same command minus `--locales`.
  Linux: recapture the light/dark composites in
  `meditate-gtk/data/screenshots/composite-*.png` (README and store
  listing) from a light and a dark window screenshot each (same window
  size), joined with `build-aux/compose-screenshot.py LIGHT DARK OUT 25`.
  Run the dev build on a copy of the Flatpak data
  (`~/.var/app/io.github.janekbt.Meditate/data/meditate`) under
  `unshare -rn`, with the account rows removed from the copy's
  `sync_state`, so it can't sync and shows no sync warning.

## 2. Bump

    build-aux/bump-version.sh          # or: bump-version.sh yy.m.p

Stamps gradle, both Cargo.tomls, meson, the Flatpak manifest,
inserts skeletons for the metainfo release entry and the
en-US fastlane changelog, and moves the metainfo screenshot links
to the new tag. Run `cargo check --workspace` once so
Cargo.lock picks up the crate version bumps.

## 3. [judgment] Release notes

- Write the real notes into the metainfo `<release>` entry
  (`meditate-gtk/data/io.github.janekbt.Meditate.metainfo.xml.in`
  — replace the TODO; user-facing tone, no commit-speak) and into
  `fastlane/metadata/android/en-US/changelogs/<versionCode>.txt`
  (≤ 500 chars, bullet style — look at 260701.txt).
- Translate the fastlane changelog into ALL nine other locale
  dirs (`de-DE`, `es-ES`, `fr-FR`, `it-IT`, `nl-NL`, `pl-PL`,
  `pt-BR`, `ru-RU`, `zh-CN` — same `<versionCode>.txt` name).
- GTK metainfo release notes are translated through the gettext
  pipeline: regenerate the template and merge it into the languages
  ([BUILDING.md → Translations](BUILDING.md#translations)), then
  translate the new entries in each `meditate-gtk/po/*.po`.

## 4. Verify

All must pass before anything is tagged. Releases build on **JDK 17**
(see [BUILDING.md → Android toolchain](BUILDING.md#android-toolchain)); `env.sh`
from a current `setup-android.sh` points there unless your shell exports
another `JAVA_HOME`. Confirm:

    . ~/.config/meditate-android/env.sh && "$JAVA_HOME/bin/java" -version   # must say 17
    echo "$JAVA_HOME"   # must be /usr/lib/jvm/java-17-openjdk-amd64 (Debian 12's, like F-Droid), never ~/Android/jdk-*
    cargo test -p meditate-core -p meditate-android --lib
    cargo test --workspace          # GTK shell included
    cargo clippy -p meditate-core -p meditate-android --lib -- -D warnings
    build-aux/check-specs.sh
    cd meditate-android/android && ./gradlew :app:assembleRelease   # exit-code gate, never grep
    ./gradlew --stop

- appstream sanity: `appstreamcli validate --no-net
  meditate-gtk/data/io.github.janekbt.Meditate.metainfo.xml.in`
  (CI runs this too — fail here, not there).
- Commit everything on beta (terse message, e.g.
  `release: 26.8.1`), push, then dispatch Flatpak CI on beta:
  `gh workflow run flatpak.yml --ref beta` and WAIT for green
  (~35 min; poll `gh run view`). Do not proceed on red.
- When `build.sh` or `build-aux/setup-android.sh` changed since the last
  release, also run the fresh-system build ([BUILDING.md → CI](BUILDING.md#ci))
  and wait for all eight jobs to be green.
- **[judgment] On-device check:** build the optimised release type
  signed with the debug key, `MEDITATE_SIGNING=/nonexistent ./build.sh android`,
  install that on the phone (`adb install -r
  meditate-android/android/app/build/outputs/apk/release/app-release.apk`)
  and let Janek confirm the release works before tagging. The
  release-key APK is only for publishing: it can't install over a
  debug-key install.
- **[judgment] Linux check, when `runtime-version` in the manifest
  changed since the last release:** download `meditate-aarch64.flatpak`
  from the green run, install it on the Librem 5 and let Janek run one
  timer session (bells, vibration, the end notification) before
  tagging. Also check that the run has both `meditate-<arch>.tar.gz`
  and that `bin/meditate` in the aarch64 one is an aarch64 binary.

## 5. Tag and publish (needs Janek's explicit go)

ORDER MATTERS. F-Droid's `UpdateCheckMode: Tags` picks up a new tag
automatically, and their build fetches `Binaries` for
that version straight away. A tag visible before its APK is published makes
that build fail and stalls the update. So the APK goes up first, and the tag
becomes visible only once the asset is confirmed reachable.

`gh release create` creates the tag remotely if it is missing, and a DRAFT
release does not create it at all — so draft, upload, verify, publish:

    git checkout main && git merge --ff-only beta
    git tag v<version>                 # local only, do NOT push the tag yet
    git push origin beta && git push origin main   # branches only, no --tags

Push the branches first: GitHub can only target a commit it already has, so a
draft release against an unpushed commit fails with "target_commitish is
invalid". Pushing a branch creates no tag, so nothing triggers F-Droid.

    cd meditate-android/android
    JAVA_HOME=/usr/lib/jvm/java-17-openjdk-amd64 ./gradlew --no-daemon assembleRelease
    ./gradlew --stop
    cp app/build/outputs/apk/release/app-release.apk /tmp/Meditate-<version>.apk
    apksigner verify --print-certs /tmp/Meditate-<version>.apk   # see 5a — must be the release key
    gh release create v<version> /tmp/Meditate-<version>.apk --draft \
        --target $(git rev-parse v<version>) \
        --title "Meditate <version>" --notes-file <release notes>

`--target` is required while the tag is local-only. A draft does not create
the tag; publishing does, so the asset is live before anything can see it:

    gh release edit v<version> --draft=false
    curl -sIL -o /dev/null -w '%{http_code}\n' \
        https://github.com/janekbt/MeditationApp/releases/download/v<version>/Meditate-<version>.apk   # must be 200

    git push origin --tags             # usually a no-op; the release made it
    git checkout beta

- Never update the fdroiddata recipe to a version whose APK is not live yet;
  a maintainer can trigger CI at any moment and the build will fail on the
  missing binary.

### 5a. Why the APK steps above are strict (reproducible builds)

F-Droid rebuilds the tag and distributes *our* signed binary only if its
rebuild matches, so a tag without a published APK stalls the update
instead of shipping it. The build must use **JDK 17** and the dexer from
**build-tools 31.0.0** — F-Droid's buildserver has both (its verification
server lacks the dexer, so the recipe must install it, see section 5), and
`rust-build.sh` pins the dexer so the Java helper slint embeds in the .so
comes out identical on both sides (that d8 crashes on newer JDKs). A
release build stops when that d8 or the android-34 platform is missing
and names the `sdkmanager` package to install (an `ANDROID_D8_JAR` or
`ANDROID_JAR` set by the caller replaces the pin, so leave them unset).

- Copy to the final NAME first. `gh` takes the asset name from the file's
  basename; `path#Label` sets only a display label, so uploading
  `app-release.apk#Meditate-x.y.z.apk` publishes it as `app-release.apk`
  and the `Binaries:` URL 404s — F-Droid then silently stops updating.
- The asset name must match `Binaries:` in the fdroiddata recipe
  (`Meditate-%v.apk`); the `curl` check above confirms it.
- Signing uses `~/.config/meditate-android/signing.properties`. If that
  file is missing the build silently falls back to the debug keystore
  and F-Droid will REJECT the upload. The `apksigner verify` above
  must print SHA-256 `4b2e69c3c52a2b9d5e63b2f301df9773cd95f740860ef7dd680b986cbca59970`.
- Never let a release build run without the remap flags in
  `rust-build.sh`; they are what makes F-Droid's rebuild match ours.
  `build-aux/repro-probe.sh` re-checks this if a verification fails.

### 5b. Attach the Flatpak bundles (REQUIRED for Linux users)

Flathub is not available to this app, so the GitHub release is the ONLY way
Linux users get a build. A release without the bundles ships nothing for the
primary target.

The bundles come from the Flatpak CI run dispatched on `beta` in step 4.
`main` fast-forwards to that same commit and pushing it starts no run, so
that run already is the tagged commit's run. Once the release is published:

    build-aux/attach-flatpaks.sh <version>

It pulls `meditate-{x86_64,aarch64}.flatpak` and the app trees
`meditate-{x86_64,aarch64}.tar.gz` from that exact run and uploads them as
`meditate-<version>-<arch>.flatpak` and
`meditate-<version>-linux-<arch>.tar.gz`. It refuses to run if no
successful run exists for the tag's commit, so the files always match the
tag rather than whatever was built last, and it downloads all four before
uploading any.

The tarballs are what FlatPark installs: its package downloads them at
install time and finds new releases twice a day by the
`linux-<arch>.tar.gz` names. Don't rename them or change their layout
(one `meditate/` directory holding the `/app` tree) without updating the
package in github.com/flatpark/flatpark first. A `finish-args` change
in `build-aux/io.github.janekbt.Meditate.json` reaches that package
(and its `flatpark.yml` permission list) by a pull request after the
release that carries it.

- Do NOT cancel the step 4 run on the release commit, even when later
  pushes make it look redundant. Its artifacts are the release. If it was cancelled,
  re-run it: `gh run rerun <id>`, or `gh workflow run flatpak.yml --ref <tag>`.
- Batch documentation and recipe commits into one push BEFORE tagging, so
  there are no redundant runs tempting you to cancel in the first place.

- F-Droid picks the new tag up automatically (`UpdateCheckMode: Tags`
  in the fdroiddata recipe, `metadata/io.github.janekbt.Meditate.yml` in
  fdroiddata. `build-aux/fdroid-metadata-draft.yml` is the
  initial-submission draft and is not kept current.) If a recipe change is ever
  needed, fdroiddata build entries must pin the FULL commit hash,
  never the tag name (maintainer rule). A release that changes a pin the
  recipe repeats (`ndk:`, the Rust version, the JDK) needs that MR: the
  bot copies the last build entry, so its old pin would rebuild a
  different APK. Merge it with the tag, our APK live first.
- The recipe's `prebuild` installs the pinned SDK parts itself, before
  the Rust lines: `sdkmanager 'build-tools;31.0.0' 'platforms;android-34'`.
  Without them F-Droid's verification server rebuilt with another d8 and
  marked every version up to 26.11.1 not reproducible (#34). Not in the
  recipe yet: the release after 26.11.1 needs a recipe MR anyway (its
  Rust and NDK pins changed); add the line there.
- The metainfo release notes are what the About dialog shows.

## 6. Afterwards

- Verify `git describe` on main says the new tag.
- Update any project memory / plan docs that track "latest
  shipped version".
- Back on `beta` for further work.

## Beta releases

A beta is a GitHub **pre-release** for testers, outside F-Droid. It
follows steps 1–4 above, with these differences:

- **Version:** an ordinary number from `bump-version.sh` (e.g. 26.9.0,
  versionCode 260900). Android only installs higher versionCodes, so
  every later beta and the final release take the next numbers — the
  final release after a 26.9.0 beta is 26.9.1 or later.
- **Tag:** `v<version>-beta` (e.g. `v26.9.0-beta`). The fdroiddata
  recipe only checks tags matching `^v[0-9.]+$`, so F-Droid never sees
  a beta; the next plain tag becomes the F-Droid update as usual. Never
  give a beta a plain `v<version>` tag.
- **Notes:** mark the metainfo entry `type="development"` and add
  `-beta` to the tag in its screenshot links (the GTK tests check it);
  delete the fastlane changelog skeleton (F-Droid never builds the beta).
- **APK:** release build on JDK 17, signed with the release key (check
  it as in 5a), so it installs over the F-Droid version and back without
  losing data. Asset name `Meditate-<version>-beta.apk`.
- **Publish** (needs Janek's explicit go): push the branch, then only
  the beta tag; dispatch Flatpak CI on the tag
  (`gh workflow run flatpak.yml --ref v<version>-beta`) and wait for
  green; `gh release create v<version>-beta <apk> --prerelease --title
  "Meditate <version> beta" --notes-file <notes>`; then
  `build-aux/attach-flatpaks.sh <version>-beta`. Check every asset URL
  returns 200 and the previous release is still marked "Latest".

## Known traps (learned the hard way)

- `versionCode` must strictly increase; the script enforces it.
- Slint bundled-translation selection needs the FULL locale tag
  (pt-BR → pt_BR bundle, then base language) and must run before
  any Rust-composed string is built — both already handled in
  `build_ui`, don't reorder.
- The mode-chip row clips long labels — keep chip translations
  compact ("Resp. cuadrada", "Кв. дыхание"), full names belong to
  the running view.
- A moved meson path fails CI ~10 minutes in, a stale
  `cargo-sources.json` fails "Validate metadata" at once; the
  pre-release sweep exists because of both.
- gradle builds: gate on exit code, never on grepping the log.
- The release keystore is the app's identity and has no backup but
  Janek's: losing `~/.config/meditate-android/` means no further
  updates can EVER be shipped to installed users (a different key
  forces uninstall + reinstall). Treat it like the only copy.
