# third_party

Copies of the crates.io releases `i-slint-backend-android-activity 1.19.1`
and `i-slint-core 1.19.1` with four fixes merged into Slint's master after
1.19 branched (2026-11-06), cherry-picked unchanged:

- **The keyboard's composing word stays in the text** (slint-ui/slint#14216,
  merge 14feba7). No more flicker in the accent colour and no word that
  changes by itself (Meditate #210, GitHub #23). Backend only.
- **A magnifier while dragging a text handle** (#14827, merge e1a6c39).
  Backend, plus core `input.rs`/`window.rs` (the cursor stops blinking
  while the lens shows).
- **A double tap on a touch screen is a double click** (#14830, merge
  9d363cf), so it selects a word. Core `input.rs` and `window.rs`.
- **A tap on the cursor handle shows the text menu** (#14843, merge
  d600063). Backend only.

And three open pull requests, applied unchanged unless noted:

- **A text that changes after the start is measured again**
  (slint-ui/slint#15414 for issue #15205, Meditate #563). Core
  `item_rendering.rs`, `properties.rs`; its Skia test is left out. If
  upstream merges another fix for #15205 instead (#15411 is the
  alternative), that one counts. At its head d206b114.
- **No cursor handle on a read-only field** (slint-ui/slint#15623 at
  adaf2ab6), such as the Material DropDownMenu's field while its list is
  open. Core `items/text.rs`; its test is left out.
- **No blinking cursor in read-only text on Android** (slint-ui/slint#15625
  at 947b9600), the same field. Core `items/text.rs`, written inline in
  `visual_representation` instead of the PR's helper; its test is left
  out.

The Java helper is compiled into the APK (the crate's `build.rs` runs
javac and d8), so a change here is a change to the shipped app: run the
repro probe after touching either crate. `diff -r` against the registry
copies shows only these fixes (`androidwindowadapter.rs`, `javahelper.rs`,
`java/SlintAndroidJavaHelper.java`; core `input.rs`, `window.rs`,
`item_rendering.rs`, `properties.rs`, `items/text.rs`).

Delete these directories and the `[patch.crates-io]` entries in the
workspace `Cargo.toml` once a Slint release carries all seven fixes; both
crates must stay on the same version (the backend pins `=x.y.z` on core).

### Refreshing after a Slint upgrade

    for c in i-slint-backend-android-activity i-slint-core; do
        rm -rf third_party/$c
        cp -r ~/.cargo/registry/src/*/$c-<version> third_party/$c
        rm -f third_party/$c/.cargo-checksum.json third_party/$c/.cargo-ok third_party/$c/Cargo.lock
    done

then reapply whichever fix the release doesn't have yet (in a Slint
checkout: cherry-pick the merges onto the release tag, then `git diff
<tag> -- internal/core internal/backends/android-activity` applied with
`patch -p1` inside each copy; for the open #15414, apply the `internal/core`
hunks of `gh pr diff 15414 -R slint-ui/slint` at d206b114 without its
Skia test, and the `internal/core` hunks of `gh pr diff 15623` and `15625`), and regenerate `build-aux/cargo-sources.json`.

## meditate-android/material-1.0

Slint's Material library from Slint 1.19.1 (`ui-libraries/material/src`),
with these changes; `diff -r` against that shows only these four files:

- `ui/components/time_picker.slint`: open pull requests slint-ui/slint#14853
  at its head 0545cccb2 (the dial follows a drag, snaps and animates on
  lift, a minute tap snaps to 5) and #15417 at aa382f11ff on top (AM/PM
  kept with the 12-hour clock, the typed time returned, a changed hour or
  minute followed, the seconds kept). One overlap: the
  dial items are radio buttons, checked on `index == root.current_index`.
  Proof after a refresh: both PRs' tests (`tests/cases/input/material_time_picker.slint`,
  with its 12-hour hour field reading "12" and "3", and
  `material_time_picker_12_hour.slint`) pass against this file.
- `ui/components/date_picker.slint`: the year list comes from
  `DatePickerAdapter.year_list` (this year back to 2000), picking a year
  keeps the day and month, the year grid's row count rounds up, and the
  arrow icon turns around its centre.
- `ui/components/drop_down_menu.slint`: redraws its text on new items and
  at start.
- `ui/components/text_field.slint`: `font_family` for the mask-dot
  password font; the placeholder is announced only while the field is
  empty.

To refresh: copy the new release's `ui-libraries/material/src` over it and
re-apply these; replace #14853 and #15417 with the release's own time picker once
both are merged and released.
