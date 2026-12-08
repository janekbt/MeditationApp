# Tasks: dependency-patch-bumps

Base: be9b503b27e1ea269238d2e74df6137574a0a794; suites on it: core +
Android 378 + 1736 passed; GTK 243 passed, 2 failed
(`timer::tests::a_paused_session_lets_the_computer_suspend`,
`a_running_session_blocks_suspend`: no suspend inhibit under Broadway,
environment, not code).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`;
      `slint:slint` loaded by the hook (no Android UI touched)
- [x] 1 Understand
- [x] 2 Propose (approved: 2026-12-08)
- [x] 3 Build
- [x] 4 Review (our reviewer and `/code-review`), then `/simplify`
      after the last review
- [x] 5 Specs, docs, list (check-specs green; RELEASE.md names the new CI check; no OPEN-ISSUES item)
- [x] 6 Verify and hand over
- [x] 7 Ship

## Review Focus
- New or removed crates beyond the four -> `cargo update --precise`
  per crate, then the lockfile diff lists only the named ones.
- APK reproducibility -> repro probe on the uncommitted tree.
- The Renovate job still runs -> after the push to beta, with Janek's
  go: `gh workflow run renovate.yml --ref beta`, the run must end with
  'Repository result: done' (the job checks it).

## 1. Lockfile
- [x] 1.1 `cargo update -p <crate> --precise <v>` for glib 0.22.11,
      serde_json 1.0.157, uuid 1.29.3, ureq 3.5.2. Files: Cargo.lock.
      Proof: lockfile diff shows only those plus ureq-proto and the
      windows-sys removal; all three suites as on the base.
- [x] 1.2 Repro probe on the uncommitted tree (BUILDING memory: temp
      tree commit, `REF=<hash>` build-aux/repro-probe.sh). Proof: every
      payload entry identical.
- [x] 1.3 Regenerate build-aux/cargo-sources.json with the RELEASE.md
      generator (Janek allowed the download). Proof: all 692 registry
      crates of Cargo.lock listed with the lockfile's sha256, none extra.

## 2. Renovate
- [x] 2.1 renovate.yml: action SHA ebcbb513d07ead4d9c0c2139064301db05e84a3e
      (# v46.3.15), renovate-version 44.264.1. Proof: `gh api` confirms
      the tag's SHA; YAML parses.

## Notes
- Pre-build questions (fresh agent), my calls: any crate moving beyond
  the named ones plus ureq-proto and the windows-sys removal stops the
  build and goes to Janek. Repro ref: temp index + `git write-tree` +
  `git commit-tree`, no branch moves. One commit for everything
  (/spec step 7).
- 1.1 result: only the named crates moved (plus ureq-proto, windows-sys
  removed). Suites as on the base: 378 + 1736 passed, GTK 243 passed and
  the same 2 environment failures. Both clippy runs clean.
- 2.1 result: v46.3.15 is a lightweight tag on ebcbb513; ghcr.io serves
  renovate 44.264.1 (HTTP 200); YAML parses.
- 1.2 probe ref: f5279f79 (temp commit, no branch), log
  ~/.cache/repro-probe-deps.log.
- Review 1 (/code-review): (a) cargo-sources.json out of sync with
  Cargo.lock: holds (095670b1 regenerated it in the same commit), fixed
  in task 1.3. (b) ureq 3.5.2 body limit now on decoded bytes:
  rejected, the events folder is compacted at 50 files (orchestrator.rs
  ~36), so a listing stays far below 10 MB. (c) windows-sys 0.59 removal
  repoints arboard, errno, gio-sys, tempfile, rustix to windows-sys
  0.61.2/0.52.0: Windows-only targets, neither APK nor Flatpak builds them.
- Review 1 (our reviewer): same two findings as /code-review (a) and
  (c); proposal now lists cargo-sources.json and the windows-sys edges.
  It also set aside the ureq body limit (not a realistic listing size).
- /simplify: reuse, simplification, efficiency: no code findings; two
  stale lines in tasks.md fixed (task 1.3 added). Altitude: lockfile and
  cargo-sources.json drift is only caught 10 min into the Flatpak build
  -> done: flatpak.yml `metadata` job compares the registry crates of
  both files (tested: passes now, fails on the old cargo-sources.json
  naming the five crates). Skipped its second half (pin a copy of the
  generator script): the check catches drift whichever generator ran,
  and vendoring an upstream script adds a file to maintain.
- 1.2 result: 28/28 payload entries byte-identical across both paths.

## Hand-over
No behaviour change, so no device test; Janek's go on the message ships.
After the push: watch Flatpak CI on beta (with Janek's go, also
`gh workflow run renovate.yml --ref beta`). Then delete
~/.cache/meditate-repro.

Commit message:

    deps: glib, serde_json, uuid, ureq patch updates; Renovate 44.264

    glib 0.22.11, serde_json 1.0.157, uuid 1.29.3, ureq 3.5.2 (with
    ureq-proto 0.7.2); windows-sys 0.59 leaves the lockfile. ureq stays
    on 3.5: 3.6 moves rustls to aws-lc-rs, a C library built with cmake.
    cargo-sources.json regenerated, and CI's metadata job now fails at
    once when it no longer lists exactly the crates of Cargo.lock.
    Renovate action v46.3.15, image 44.264.1. Repro probe identical.
