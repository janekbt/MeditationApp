# Tasks: dependency-dashboard

Base: 810a3b972b797f6e0e34144733d92627d94e81a2; suites on it: core +
Android 378 + 1737 passed (no Rust changes in this change, so the GTK
suite is not run).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`,
      `slint:slint` (hook; no Android UI touched)
- [x] 1 Understand
- [x] 2 Propose (approved: 2026-12-09)
- [x] 3 Build
- [x] 4 Review (our reviewer and `/code-review`), then `/simplify`
      after the last review
- [x] 5 Specs, docs, list (check-specs green; BUILDING.md, #209)
- [x] 6 Verify and hand over (no device check: nothing the app does changes)
- [x] 7 Ship (go: Janek 2026-12-09)

## Review Focus
- bindgen on syn 2 after the lock edit -> `Cargo.lock`'s bindgen entry
  lists `syn 3.x`; the repro probe builds the APK.
- A crate other than hashlink/syn moves, or one is added -> lock diff
  check (stop rule).
- Gradle 9.9.3 with AGP 9.5.3 and JDK 17 -> the repro probe builds with
  it; F-Droid's launcher -> 9.9.3 is in gradle-transparency-log.
- APK reproducibility -> repro probe on the uncommitted tree.
- Flatpak offline build -> cargo-sources.json lists exactly the
  registry crates of Cargo.lock (flatpak.yml metadata check).
- The Renovate rules match -> after the push, with Janek's go:
  `gh workflow run renovate.yml --ref beta`; the list no longer shows
  ureq 3.6 or java-jdk 27, still ends with 'Repository result: done'.

## 1. Lockfile
- [x] 1.1 `cargo update -p hashlink -p syn@3.0.9`, then
      `cargo update -p bindgen`. Proof: lock diff is hashlink and syn
      only, bindgen lists syn 3.0.10; core + Android suites as on the
      base; CI clippy clean.
- [x] 1.2 Regenerate build-aux/cargo-sources.json with the RELEASE.md
      generator. Proof: the flatpak.yml metadata comparison passes.

## 2. Gradle
- [x] 2.1 `./gradlew wrapper --gradle-version 9.9.3
      --gradle-distribution-sha256-sum <published sum>` in
      meditate-android/android/, run twice so the 9.9.3 jar and
      `gradlew*` write themselves, as in android-gradle-9 (then
      `./gradlew --stop`). Proof:
      `./gradlew --version` says 9.9.3; the properties file carries
      the SHA-256 Gradle publishes for 9.9.3.
- [x] 2.2 Repro probe on the uncommitted tree (temp index + `git
      write-tree` + `git commit-tree`, `REF=<hash>`
      build-aux/repro-probe.sh). Proof: every payload entry identical.

## 3. Renovate
- [x] 3.1 renovate.yml: renovate-version 45.24.7; renovate-config.json5:
      `{ matchDepNames: ["ureq"], allowedVersions: "!/^3\\.6\\./" }` and
      `{ matchPackageNames: ["java-jdk"], allowedVersions: "/^17(\\.|$)/" }` (after /simplify; CI JDK 21 -> 17),
      one comment line each. Proof: ghcr.io serves the tag; json5
      parses; the post-push run in Review Focus.

## Notes
- Pre-build questions (fresh agent), my calls: all wrapper files
  regenerated as in android-gradle-9; build.gradle's comment stays
  (AGP's minimum); ureq hides only 3.6.x; the repro probe proves the
  new tree reproduces itself, as for every build-env change; bindgen
  moving within 0.73 is expected, not a stop (it stayed 0.73.2 in the
  trial); #209 rewritten, memory note updated (hold lifted); one
  commit.
- Build results: lock diff is hashlink 0.12.3 and syn 3.0.10 only;
  bindgen 0.73.2 and prettyplease 0.3.0 on syn 3.0.10 (the two updates
  in one call did not split syn; `-p bindgen` then moved nothing).
  Suites as on the base: 378 + 1737 passed; CI clippy clean.
  cargo-sources.json: CI's set comparison passes. Wrapper: Gradle 9.9.3
  on JDK 17, SHA-256 4f2135b7... as published; jar and gradlew.bat
  rewritten (gradlew unchanged). Repro probe (REF 17931321): 28/28
  identical. ghcr.io serves 45.24.7; the config parses (node eval).
- The #209 recovery is proven by the trial before the proposal (scratch
  worktree, 2026-12-09): `cargo update -p syn@3.0.9` put bindgen on syn
  2.0.119; `cargo update -p prettyplease` left it there; `cargo update
  -p bindgen` put it on syn 3.0.10.
- Review 1 (reviewer: PASS, no findings; /code-review: three nits,
  all fixed): the ureq rule's comment says a later release shows on
  purpose; the #209 recovery trial recorded above; proposal Impact
  wording. Minor only, so no second round.
- /simplify (4 angles; efficiency: none): the ureq rule's comment points
  to Cargo.toml instead of repeating the reason; #209 lost its orphaned
  ureq remark and says the bindgen step once; CI's android-apk job now
  uses JDK 17 (as releases do), so one `matchPackageNames: ["java-jdk"]`
  17 rule replaces the `java` rule and the planned 21 rule. CI only, no
  app behaviour, so no fix review; proof: YAML and config parse, the
  APK built on 17 in the repro probe, and the post-push CI run.

## Commit message
```
deps: Gradle 9.9.3, syn 3.0.10, hashlink 0.12.3; Renovate 45.24

Clears the update dashboard (#21). The syn hold ends: after a lock
update, `cargo update -p bindgen` puts bindgen back on syn 3 (#209).
Renovate stops listing ureq 3.6 (aws-lc) and holds every JDK at 17;
CI's sideload APK now builds on 17 like a release. Gradle wrapper
regenerated with its SHA-256; cargo-sources.json regenerated.
Repro probe identical.
```
