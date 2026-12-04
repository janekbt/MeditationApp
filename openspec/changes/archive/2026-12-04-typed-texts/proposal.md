# typed-texts

## Why
Both apps build the same sentences from core's typed keys, each with its own copy of the rules: which parts go in, in what order, which wording fits. The copies have drifted: Linux doesn't group digits, shows the Log's times in 24 h only, and shows a neutral check before the first sync where Android shows a coloured one. A check means a sync succeeded, so it is wrong in both before the first sync. The interval bell title glues " ±" and ", +" onto the title, so translators can't reorder it. REFACTORING #301 and #482 (package P10, second part; the first was typed-codes).

## What Changes
- **Preset subtitle:** core returns the parts in order (timing, the Box Breath phase lengths, the label name, the bell count). Each app only translates each part and joins them with " · ". The text stays the same.
- **Interval bell title:** one translatable template for each of three cases: with jitter, with step, and with both. The English text stays the same, and translators can now reorder it. Android keeps "+/-".
- **Import question:** core returns its sentences in order. Each app translates them. The text stays the same.
- **Stats insights:** core decides which of these the streak card says: "new record", "best was N" or "keep going". It also decides whether a trend goes up or down, for both the text and Android's arrow. The text stays the same.
- **Stats tiles:**
  - Core decides the "–" for no data on the streak tile too.
  - Linux groups digits by locale, like Android ("1.234" in German).
- **Log time on Linux:** follows the desktop's 12/24-hour setting, as Android follows the phone's. The Edit Session dialog follows it too: under 12 hours its Hour row reads "2 PM".
- **Sync symbol before the first sync:** in both apps, neutral sync arrows instead of a check. Core gives the tone of each state.
- **Core loses its string helpers:**
  - `format_time_of_day` and `mini_stat_or_dash` go.
  - The doc of `InsightKey::glyph` says it is Linux-only.
- Left out:
  - `is_savable_name` from #301, which exists since P4.
  - Android's insight icon type, which exists since stats-chart.

## Decisions
- Sync symbol before the first sync: neutral sync arrows in both apps, because a check already means a sync succeeded (Janek, 2026-12-04).
- Linux Log times follow the desktop's 12/24-hour setting (Janek, 2026-12-04).
- Linux groups digits in the Stats tiles like Android (Janek, 2026-12-04).
- Linux's Edit Session hour follows the clock setting too, like the phone (Janek, 2026-12-04).
- After the review (Janek, 2026-12-04): AM/PM goes before the time where the language puts it there (Chinese, Korean), in both apps, read from each platform's 12-hour pattern. Kotlin's `timeFormat` sends the pattern too.
- The Linux Hour row runs 0 to 23 and reads "12 AM" to "11 PM", with core formatting and reading it (Janek, 2026-12-04, after review round 4, replacing a 1-to-12 row with an AM/PM row).
- How Linux reads the 12/24-hour setting (my call):
  - It reads `clock-format` from `org.gnome.desktop.interface` through the desktop settings portal (`org.freedesktop.portal.Settings.ReadOne` over gio D-Bus), once per start. This works in and out of the Flatpak.
  - With no portal or no answer, it shows 24 h.
  - The AM/PM markers come from the locale (`nl_langinfo`). Where the locale has none, as in German, it shows "AM"/"PM".
  - A change of the setting shows after a restart.
- How Linux groups digits (my call): the separator comes from the locale (`nl_langinfo(THOUSEP)`), and an empty separator means no grouping. The grouping function and the clock rendering move from Android's `app.rs` to core, so both apps use one.
- The sync arrows icon (my call):
  - It is the Material "sync" icon as a bundled SVG in both apps: the Android assets, and the GTK gresource with `fill="currentColor"`.
  - It is drawn in the normal text colour, not a system icon name.
- Bell title templates (my call): "{every} ±{jitter}", "{every}, +{step}" and "{every} ±{jitter}, +{step}" on Linux, with "+/-" on Android. `{every}` is the existing "Every N min" text.

## Capabilities
### Modified Capabilities
- `stats`: streak and trend wording decided once; digits grouped on Linux; the streak tile's dash.
- `presets`: the subtitle's parts and order decided once.
- `bells`: the interval bell title as one template per case.
- `sync`: a neutral sync symbol before the first sync.
- `log`: Linux times, on cards and in Edit Session, follow the desktop clock setting.
- `backup-import`: the import question's sentences decided once.

## Impact
- Core:
  - `format.rs`: the preset subtitle parts, `group_digits`, `ClockFormat`, the time-of-day rendering and the 12-hour conversion; `format_time_of_day` and `mini_stat_or_dash` go.
  - `insights.rs`: `StreakNote` and `Trend`.
  - `data_io.rs`: the question's parts.
  - `sync/indicator.rs`: `tone()`.
- GTK:
  - `preset_subtitle.rs` (merged into its callers if it shrinks to a few lines)
  - `bells.rs`, `preferences.rs`, `stats/imp.rs`, `log/imp.rs`, `window/imp.rs`
  - a small clock and separator reader
  - the sync icon in the gresource
- Android:
  - `ui.rs`, and `app.rs`, which loses `group_digits`, `render_time_of_day` and `ClockFormat`'s rendering
  - `kotlin/MeditateAbout.kt`: `timeFormat` adds the locale's 12-hour pattern
  - `main.slint`: the sync icon state
  - `assets/sync.svg`
- Translations: three new bell title templates in each app in nine languages (GTK `po/`, Android `lang/`). The AM/PM choices themselves are the locale's markers, "AM"/"PM" where it has none. No other text changes.
- Data: none.
- Android build environment: untouched.
- Docs: REFACTORING.md (P10 done, #301 and #482 out), the living specs.
