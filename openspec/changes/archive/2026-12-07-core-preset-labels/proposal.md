# core-preset-labels (P15 part 3b)

## Why
A preset saved with the label switch on and no label picked means "the mode's default label". That rule is written in four places (applying, the merge's retarget, the label resolver, switching the label on), and the subtitle forgot it: such a preset shows no label. When the default label was deleted, applying such a preset leaves the current label and the preset never shows as active (OPEN-ISSUES #498). Tapping a preset that is already applied takes the write lock first, so during a sync it waits and can say "Save failed" (#499). The label delete dialog counts sessions only, so a user can't see that presets lose the label too. REFACTORING #504.

## What Changes
- The mode's label is read as one value: the picked one, or the mode's default. A preset saved from Setup stores that real label. A preset stored without one (older presets, older app versions on another device) reads as its mode's default.
- A preset whose label no longer exists applies like any preset pinned to a deleted label: switch on, the row shows "(none, pick one)", the preset shows as active. This replaces the existing rule that a default merged away keeps the kept label for presets the merge did not reach.
- A preset with the mode's default label shows that label in its subtitle, in both apps.
- Applying a preset first looks, without the lock, whether anything would change; when nothing would, nothing is written. Anything that differs, also behind a switch, is written as today.
- The "Delete Label?" dialog says in one sentence how many sessions and, only when there are any, how many presets lose the label: "12 Sitzungen und 3 Voreinstellungen verlieren ihr Label."
- Left out: a migration of stored presets (reading fills the default, and older peers keep sending such presets anyway); switching off or pinning presets on a label delete (Janek chose the pinned behaviour).

## Decisions
- A preset whose label was deleted: like presets pinned to a deleted label (Janek, "Hinweis + wie gepinnt").
- The delete dialog names the presets: one sentence, "X sessions and Y presets lose the label", the presets part only when Y > 0, no brackets (Janek).
- No sessions but presets: "3 Voreinstellungen verlieren ihr Label."; neither: the existing "not used by any sessions" text (my call).
- Counted are presets with the label switch on whose label is this one; a preset with the switch off keeps nothing visible (my call).
- The dialog's counts are read in one read; a failed read says so instead of showing 0 (my call; GTK's `unwrap_or(0)` today hides it).
- A setup saved with the label switch off also stores the label behind it, the default when none was picked (my call; an older version applying it writes the same label behind the switch).
- The dialog's failed read says "Database unavailable", an existing string in both apps (my call).
- The "anything to change" look is sound, not complete: when in doubt it writes, as today (my call).

## Capabilities
### Modified Capabilities
- `presets`: the default label is a real label; deleted labels; subtitle; no lock for an applied preset.
- `labels`: the delete dialog names presets.

## Impact
- Core: `labels.rs` (one label reader, the delete impact with presets), `preset_config.rs` (read fills the default, snapshot, apply's look, retarget), `db/labels.rs` (merge uses the reader), `db/mod.rs` (`write_if` crate-visible).
- GTK: `labels.rs` (delete dialog body).
- Android: `ui.rs` (`delete_label_impact_text`), `ui/main.slint` (`Tr` strings).
- Translations: the session sentence is replaced by three (sessions, sessions and presets, presets only) plus a "{n} preset" piece, nine languages in both apps.
- Data: none. Preset JSON keeps its shape; older versions read a stored label as a pinned one.
- Android build environment: untouched.
- Docs: REFACTORING #504 out, P15 row; OPEN-ISSUES #498, #499 out.
