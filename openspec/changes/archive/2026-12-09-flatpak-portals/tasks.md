# Tasks: flatpak-portals

Base: 456ff982. Suites on the base not run: no Rust, Slint or build
file changes, only Flatpak manifests (reason for skipping).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`,
      `slint:slint` (hook-required; no Android UI touched)
- [x] 1 Understand (say-back approved: 2026-12-09, "Go")
- [x] 2 Propose (approved: 2026-12-09, "Go")
- [x] 3 Build (the scenario is MANUAL: Janek's check in step 6)
- [x] 4 Review (our reviewer and `/code-review`), then `/simplify`
      - /code-review r1: no findings.
      - our reviewer r1, all minor, fixed: FlatPark comment said "no bus
        grants" above the Feedback grant (reworded, own line); the
        notification shows only with the window unfocused (in the
        scenario now); the requirement named "manifests" although
        FlatPark's waits for the release (now our manifest; FlatPark via
        RELEASE.md); the file-chooser check tested no dropped grant
        (removed); bookkeeping (ticked, audit result recorded).
      - No second round: comments, spec wording, tasks only.
      - /simplify: efficiency none; simplification: RELEASE.md sentence
        and FlatPark comment shortened, task 3 and the scenario tightened;
        skipped as against formats.md: dropping Decisions, Review Focus,
        Why, review notes and the kept-grants line. Reuse: RELEASE.md
        no longer re-explains FlatPark's sweep. Altitude: a CI check
        that both manifests match skipped, FlatPark's sweep already
        compares them.
- [x] 5 Specs, docs, list (RELEASE.md; no other doc names the grants)
- [x] 6 Verify and hand over (Janek, 2026-12-09: the laptop test goes onto
      REFACTORING.md's hardware list, then go; override file deleted)
- [x] 7 Ship

## Review Focus
- A Flatpak without the default MPRIS grant (older than 1.10): the
  GNOME 51 runtime needs a current Flatpak anyway.
- A desktop without a secret portal: inside the sandbox the app never
  talks to the Secret Service; it keeps no password there and says how
  to get a keyring (#387).
- Phosh: notifications via the portal since bf8fdc38, unchanged.

## Tasks
- [x] 1 (moved to the hardware list) Scenario check first: beta CI bundle (run 48288204052, 8f2badf5)
      installed on the laptop, the four names refused by a user override
      (in place); Janek's desktop check: media control, notification,
      password checked; override reset afterwards.
- [x] 2 Drop the MPRIS line from build-aux/io.github.janekbt.Meditate.json.
- [ ] 3 FlatPark: branch drop-meditate-grants in ~/.cache/flatpark,
      uncommitted: four grants and the secrets `dangerous_permissions`
      entry gone; audit-descriptor.mjs exits 0. PR on Janek's word, after
      the next release (26.11.1 still talks to the Secret Service).
- [x] 4 RELEASE.md: finish-args changes reach FlatPark by PR after the
      release (done while writing the proposal; doc only).

## Questions from the fresh read (answered)
- FlatPark PR timing: after the next release, see task 3 (my call,
  forced by 26.11.1's keychain).
- Does refusing the MPRIS name in the override prove anything? Flatpak
  adds its default MPRIS grant apart from the override, so the run
  shows exactly the state without the manifest line: the media control
  must still show. That is the claim; no more is needed (my call).

## Hand-over
Installed on the laptop: beta CI bundle (run 48288204052, 8f2badf5),
user override refusing the MPRIS, secrets and both notification names
(`~/.local/share/flatpak/overrides/io.github.janekbt.Meditate`, there
was none before: delete it after the test).

Test steps (Janek, laptop):
1. Start Meditate from the app grid, start a 1-minute Timer session:
   the media control (top bar / quick settings) shows it with its time.
2. Switch to another window before it ends: the end notification shows.
3. Sync settings: save the Nextcloud password (or see the saved one),
   quit Meditate, start it again: the password is still there.

Commit message:
    flatpak: drop the MPRIS bus grant

    Flatpak lets every app own its MPRIS name, so the line granted
    nothing. Password, notifications and file choice already go through
    portals; the grants left (display, sound, network, feedbackd) have
    none. FlatPark's copy still grants the keyring and notification
    names, which 26.11.1 needs; RELEASE.md notes the pull request after
    the next release.
