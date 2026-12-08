# Failures say what to do

## Why
A failure that shows "Save failed" or "Database unavailable" leaves the user without a plan (Janek, 2026-12-08: "Nur eine Fehlermeldung ist nicht genug. Der Nutzer muss auch darüber informiert werden, wie das Problem vermutlich am besten gelöst werden kann."). Some failures show nothing at all, or show an empty list as if the data were gone (OPEN-ISSUES batch EE: #545, #365, #527, #366, #525, #347, #556, #559, #344, #247). Database and read failures almost never happen, so they get the simplest handling: whatever was on screen stays as it was.

## What Changes
- Every failure message in both apps also says what to do (table below). Messages that already say it stay.
- On a failed read or write, nothing on screen changes: shown rows stay, a switch springs back, a window or page stays open, a chooser doesn't open. Never an empty list that looks like lost data.
- #545 Log (both apps): a failed read keeps the rows shown and says so; on a first load the page stays empty without "No sessions yet".
- #365, #527 lists and choosers (both apps): sounds, patterns, presets, labels, guided and local files keep their rows on a failed read and say so; an Android chooser whose read fails doesn't open (today it shows the previous chooser's rows or an empty list). The pattern chooser refills from the stored pattern, not its own tick.
- #366 Linux bell switch: springs back when its save fails.
- #525 Linux label switch: its failure shows on the Session page, not under it.
- #347 Linux: closing the window in the 5 s after a delete, when the delete fails: the window stays open with the message.
- #556 Linux pattern preview that plays nothing: stays on Play and says so, as Android does.
- #559 both apps: Save whose label can't be read fails like any failed Save (the session stays to save again), instead of saving it without its label.
- #344 Linux database-open window: the text says what to do, "Open Data Folder" goes, a "Diagnostics" button opens the diagnostics log. Android's screen gets the same texts.
- #247 core: the bundled patterns seed although the user has a pattern of the same name (today it fails at every start).
- One read message and one save message replace the per-page variants ("Settings/Stats/Sounds and patterns can't be read", "Database unavailable"): fewer strings, the page in view already says what was being read.
- Left out: #489 is already fixed (`an_unreadable_preset_says_so`); #251 (a corrupt pattern plays nothing) is covered by #556 for the preview, a session bell stays silent (rule: rare failures get no effort). Android's silent failed bell sound (GTK says "Couldn't play bell sound") stays for batch FF.

## The messages
Old → new, English source and the German translation. Also the inline "Save failed" under a name field and the guided restore's Undo toast take the new save text. Unchanged: "This preset no longer exists" (the widget's own case), the confirm and empty-state texts, "Missing", "not found", the vibration notes, "Database damaged" (already says Export), the sync settings checks ("Enter a password" and so on), "No password saved" (has Enter Password), the wiped-server dialog, the import-lines dialog.

### Database (both apps)
| Old | New (en) | Neu (de) |
|---|---|---|
| Save failed | Couldn't save. Try again in a moment; if it keeps failing, free up storage. | Speichern fehlgeschlagen. Versuche es gleich noch einmal; klappt es weiter nicht, gib Speicherplatz frei. |
| Delete failed | Couldn't delete. Try again in a moment; if it keeps failing, free up storage. | Löschen fehlgeschlagen. Versuche es gleich noch einmal; klappt es weiter nicht, gib Speicherplatz frei. |
| Settings can't be read / Stats can't be read / Sounds and patterns can't be read / Database unavailable (on reads) / new: the Log, labels, guided files | Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate. | Meditate kann seine Daten gerade nicht lesen. Versuche es gleich noch einmal; passiert es weiter, starte Meditate neu. |
| Settings can't be read, the session didn't start | The session didn't start: Meditate can't read its data right now. Try again in a moment. | Die Sitzung hat nicht begonnen: Meditate kann seine Daten gerade nicht lesen. Versuche es gleich noch einmal. |
| Couldn't save session: storage error | Couldn't save the session. Try saving again in a moment; if it keeps failing, free up storage. | Die Sitzung konnte nicht gespeichert werden. Versuche gleich noch einmal zu speichern; klappt es weiter nicht, gib Speicherplatz frei. |
| Couldn't save session: storage unavailable | Couldn't save the session. Restart Meditate: the session comes back to be saved. | Die Sitzung konnte nicht gespeichert werden. Starte Meditate neu: Die Sitzung kommt zum Speichern zurück. |
| This preset can't be read | This preset was made by a newer Meditate. Update Meditate to use it. | Dieses Preset stammt aus einer neueren Meditate-Version. Aktualisiere Meditate, um es zu nutzen. |
| «{name}» is already taken / This name is already in use | unchanged, plus "Pick another name." | unverändert, plus „Wähle einen anderen Namen.“ |

### Start (both apps)
| Old | New (en) |
|---|---|
| Database is newer than this app + body | Title unchanged. Body: "Your data was saved by a newer version of Meditate (database version {db}, this app reads up to {build}). Install the newest Meditate; your data stays as it is." |
| Couldn't open database + body | Title unchanged. Body: "Check that this device has free storage, then restart Meditate. If it still fails, report it and attach the diagnostics." Buttons (Linux): Diagnostics, Quit. |
| Some defaults couldn't be created. Meditate tries again at the next start. | Some defaults couldn't be created. Free up storage; Meditate tries again at the next start. |
| The session from before the crash couldn't be saved. Meditate tries again at the next start. | unchanged plus "If this repeats, free up storage." |

### Sync (both apps; the reasons are also the Test connection result)
| Old | New (en) |
|---|---|
| Network error | No connection to the server. Check the internet connection, then sync again. |
| Authentication failed | The server refused the login. Check the username and app password in Preferences. |
| Server error / Server error ({status}) | The server had a problem ({status}). Sync again later. Without a status: The server had a problem. Sync again later. |
| The server redirected the address | The server redirected the address. Check the WebDAV URL in Preferences. |
| The server's reply can't be read | The server's reply can't be read. Check the WebDAV URL in Preferences, or update Meditate. |
| Not a WebDAV folder | Not a WebDAV folder. Check the WebDAV URL. |
| Local database error | The synced data couldn't be stored on this device. Free up storage, then sync again. |
| A file couldn't be saved on this device | A synced file couldn't be saved on this device. Free up storage, then sync again. |
| The password couldn't be read | The password couldn't be read. Unlock your keyring, then sync again. (Linux only) |
| {name}: too large to sync | …: too large to sync. Import a smaller copy of it. |
| {name}: too large to download | …: too large to download. Import it on this device instead. |
| {name}: too large for the server | …: too large for the server. Ask its admin to raise the upload limit. |
| {name}: the server is full | …: the server is full. Free up space on the server. |
| {name}: can't be read on this device | …: can't be read on this device. Import it again. |
| {name}: couldn't be saved on this device | …: couldn't be saved on this device. Free up storage. |
| {name}: refused by the server ({status}) | …: refused by the server ({status}). Check the folder's permissions on the server. |
| Keyring write failed / Keyring read failed (Linux) | The password couldn't be saved (read) in the keyring. Unlock your keyring and try again. |
| Keystore write failed / Keystore read failed (Android) | The password couldn't be saved (read). Try again; if it keeps failing, restart the phone. |
| Test failed (Linux, worker crash) | The test couldn't run. Restart Meditate. |

### Playback (Linux, and Android where it has the message)
| Old | New (en) |
|---|---|
| Couldn't play bell sound | Couldn't play the bell sound. Check the sound output, or pick another sound. |
| Couldn't start playback / Couldn't start playback: {error} | Couldn't start playback. Check the sound output and that the file still plays, then try again. (The raw English `{error}` goes to the log only.) |
| Guided audio stopped playing | Guided audio stopped playing. Check the sound output, then start the session again. |
| This file took too long to open | This file took too long to open. Copy it to this device and try again. |
| Couldn't keep the computer awake for the bells | Couldn't keep the computer awake for the bells. Turn off automatic suspend while you meditate. |

### Guided files, Local Folder, import and export
| Old | New (en) |
|---|---|
| Folder not reachable | Folder not reachable. Check that it still exists, or choose it again. |
| {n} file(s)/folder(s) couldn't be read | … couldn't be read. Check they play in another app, then refresh. |
| File not found in the local folder | File not found in the local folder. Refresh to look for it again. |
| Couldn't read audio file (Android) | Couldn't read the audio files. Meditate tries again at the next refresh. |
| Couldn't open the folder picker (Android) / File picker error: {error} (Linux) | Couldn't open the file picker. Restart Meditate and try again. |
| Picked file has no local path (Linux) | This file can't be opened from there. Copy it to this computer first. |
| Export failed: {error} / Export failed | Couldn't export. Choose another place to save it, or free up storage. |
| Import failed: {error} / Import failed, see Diagnostics (sessions file) | Couldn't import this file. Check that it is a sessions export from Meditate, Insight Timer or Meditation Assistant. |
| Import failed (audio file) | Couldn't import this file. Try another audio file. |
| Delete failed: {error} (every session) | the new "Couldn't delete" above |
| This file has no audio track | This file has no audio track. Pick an audio file. |
| Over 100 MB, too large to sync | Over 100 MB, too large to sync. Pick a smaller file. |
| Nothing in this file can be imported. (Android) | Nothing in this file can be imported. Check that you picked the right format. |
| File error / Database error inside export and import (Linux) | log only; the toast is the export or import text above |
| File is larger than 10 MB | This sound is larger than 10 MB. Pick a shorter sound. |

## Decisions
- Scope: all failure messages of both apps now, not only EE's (Janek, 2026-12-08).
- Rare failures: nothing on screen changes; the message says the next step (Janek, 2026-12-08).
- #557, #488 not fixed; #451 waits with #387 (Janek, 2026-12-08; done in 9a82974b).
- #344: the text says what to do; "Open Data Folder" goes; a Diagnostics button stays for developers (Janek, 2026-12-08).
- #559: Save fails when the label can't be read (my call: "nothing changes", no new mechanism; reading the label at Start would add a field to the session start).
- #556: on a computer without vibration the preview says the existing "This device can't vibrate, so nothing plays"; with vibration and nothing to play (an empty or broken pattern) it says the playback text (my call: true for each cause, no new string).
- #247: a user's own "Pulse" keeps its name, so bells set to the bundled Pulse show "Missing" until another pattern is picked (my call: the user's pattern wins, the row says so already).
- #347: after a failed delete the cards are back; a second close just closes and the sessions stay (my call: nothing changes).
- #559: the label is read in the same database call as the save, so an unreadable label is a failed save by construction (my call).
- "no database" on a read shows the read text too (my call: restarting is in it).
- 6 s instead of 4 only for the failure notices, not for "Session saved" and other notices (my call).
- Linux Diagnostics opens the About dialog, whose Troubleshooting page holds the log (libadwaita can't open that page directly; my call).
- The wording in the tables, and the German above (open: Janek reacts to the tables).
- One shared read message instead of one per page (my call: the page in view says what was read).

## Capabilities
### Modified Capabilities
- `messages`: every failure says what to do; rare failures change nothing on screen (the per-area behaviours above live here too, so the rule stays in one place).

## Impact
- Core: `db/seeds.rs` (#247); the typed keys whose texts change stay as they are (texts live in the apps).
- GTK: `db/mod.rs` (one read and one save text), `application.rs`, `bells.rs`, `timer/imp.rs`, `timer/bell_rows.rs`, `log/imp.rs`, `window/imp.rs`, `vibration.rs`, `vibrations.rs`, `vibration_editor.rs`, `presets.rs`, `sounds.rs`, `labels.rs`, `guided.rs`, `local_folder.rs`, `preferences.rs`, `sound.rs`, `stats/imp.rs`.
- Android: `ui.rs` (`db_read`, `landed`, choosers, `load_log_page`, `session_label_id`), `ui/main.slint` (`Tr` texts), `kotlin/` untouched.
- Translations: about 45 changed strings per app, nine languages each; the old msgids leave the catalogs.
- Data: none.
- Android build environment: untouched.
- Docs: `openspec/specs/messages` (and the areas above via deltas), AGENTS.md hard rule "Every failure tells the user what happened" gets "and what to do"; DECISIONS.md the two rules; OPEN-ISSUES.md batch EE done, #489 and #251 out.
