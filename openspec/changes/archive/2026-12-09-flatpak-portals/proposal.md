# Flatpak asks only for what no portal gives

## Why
Janek wants the Linux app to hold as few sandbox grants as possible,
using portals instead. Our manifest still lists the MPRIS bus name,
which Flatpak grants every app by default. FlatPark's copy of the
manifest is still from October: it also grants the keyring and both
notification bus names, which the app no longer uses (keyring: portal
only since #387; notification: portal since bf8fdc38).

## What Changes
- Our manifest drops `--own-name=org.mpris.MediaPlayer2.io.github.janekbt.Meditate`.
- FlatPark's registry manifest drops the same line, `org.freedesktop.secrets`,
  `org.freedesktop.Notifications` and `org.gtk.Notifications`, its
  `flatpark.yml` drops the secrets entry under `dangerous_permissions`,
  and the comments on the kept grants are reworded. A pull request
  there, sent only on Janek's word and only once the next release is
  out: FlatPark installs 26.11.1, which still uses the Secret Service
  directly (#387 and bf8fdc38 came later).
- RELEASE.md: a `finish-args` change reaches FlatPark by a pull request
  after the release that carries it.
- Kept, no portal exists: wayland, fallback-x11, ipc, dri, pulseaudio,
  network (WebDAV sync), org.sigxcpu.Feedback (vibration on the Librem 5).
- Left out: dropping X11 fallback or GPU access (not portal questions).

## Decisions
- Remove the MPRIS line although we kept it on 2026-11-05 as "redundant
  but harmless": Janek, 2026-12-09 ("Go" on the say-back).
- Prepare the FlatPark PR; send it only on Janek's word: Janek, 2026-12-09.
- Test on the beta CI bundle with the dropped names refused by a
  temporary `flatpak override --user --no-talk-name=…` instead of a new
  build: no local flatpak-builder, and the change only drops lines
  Flatpak already grants or the app no longer calls (my call).

## Capabilities
### Modified Capabilities
- `distribution`: the sandbox grants the Linux app asks for

## Impact
- Core: none
- GTK: none (code unchanged)
- Android: none
- Translations: none
- Data: none
- Android build environment: untouched
- Docs: the manifest; FlatPark registry manifest (PR)
