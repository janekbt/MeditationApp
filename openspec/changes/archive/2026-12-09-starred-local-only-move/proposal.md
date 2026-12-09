# Starred Files move when they hold only local files (#29)

## Why
#29: on the phone, a Starred Files row moves with the finger and the drop
line shows, but after the drop the list is unchanged. It happens when
Starred Files holds only local files (no imported one), and it never
worked there. Cause: the order keys come from `key_between`
(`meditate-core/src/db/order_key.rs`), which gives no key when a row has
no keyed neighbour on either side. With no imported file nothing carries
a key, so no row ever gets one and the move writes nothing. The same gap
puts a newly starred local file in name order instead of last.

## What Changes
- `order_key::key_between(None, None, ..)` gives a key from now, as it
  already does with only a neighbour above. One shared fix: moving
  (both apps) and starring take it.
- Old databases: local files starred without a key keep their name
  order until the first move or star, which keys them in that order
  (`key_unkeyed_locals`, unchanged).

## Decisions
- (my call) Fix in `key_between`, not in the starred-files code: the
  "no neighbours" case is the gap, and its other callers (presets,
  Manage Imports) never reach it with two or more rows.

## Capabilities
### Modified Capabilities
- `guided`: Starred Files move with only local files in them.

## Impact
- Core only; GTK and Android take it unchanged. No UI text, no
  translations, no schema or sync change (local keys never sync).
- Android build environment: untouched.
