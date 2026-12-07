//! User-facing duration formatting + the typed translatable-key
//! enums the shells consume.
//!
//! Two halves:
//!   - **Plain formatters** (`format_time`, `format_hhmm`, etc.) —
//!     pure number-to-string for digit-only output (`"01:30"`,
//!     `"4:23"`) that needs no localization. The typed-key helpers
//!     below are the i18n-clean route for anything that has
//!     translatable copy.
//!   - **Typed translatable keys** (`HmKey`, `StreakKey`,
//!     `SyncedAgoKey`, `BellTitleKey`, `PresetSubtitlePart`,
//!     `DateGroupKey`, …) — every helper that produces user-visible
//!     text returns a typed enum capturing every choice the shell
//!     needs to render; the shell maps each variant to its
//!     gettext / ngettext template. Tests in core assert on the
//!     typed value, never on rendered strings.

use crate::bells::DisplayMode;
use std::time::Duration;

pub fn parse_hms_duration(s: &str) -> Option<Duration> {
    let parts: Vec<&str> = s.split(':').collect();
    // Last component may be fractional ("30.5"); leading components must be integers.
    // Use checked_* throughout so a hostile import row ("99999999:59:59")
    // returns None rather than panicking in debug builds or silently
    // wrapping in release.
    match parts.as_slice() {
        [m, sec] => {
            let m: u64 = m.parse().ok()?;
            let sec: f64 = sec.parse().ok()?;
            let sec = sec.round();
            if !(0.0..=u64::MAX as f64).contains(&sec) {
                return None;
            }
            let total = m.checked_mul(60)?.checked_add(sec as u64)?;
            Some(Duration::from_secs(total))
        }
        [h, m, sec] => {
            let h: u64 = h.parse().ok()?;
            let m: u64 = m.parse().ok()?;
            let sec: f64 = sec.parse().ok()?;
            let sec = sec.round();
            if !(0.0..=u64::MAX as f64).contains(&sec) {
                return None;
            }
            let total = h
                .checked_mul(3600)?
                .checked_add(m.checked_mul(60)?)?
                .checked_add(sec as u64)?;
            Some(Duration::from_secs(total))
        }
        _ => None,
    }
}

pub fn parse_insighttimer_datetime(s: &str) -> Option<chrono::NaiveDateTime> {
    // InsightTimer export has shipped both shapes across versions/locales:
    //   "10/15/2024 6:30:00 AM"   (12-hour with AM/PM)
    //   "04/20/2026 08:21:14"     (24-hour)
    // Try both so a mixed import works either way.
    chrono::NaiveDateTime::parse_from_str(s, "%m/%d/%Y %l:%M:%S %p")
        .or_else(|_| chrono::NaiveDateTime::parse_from_str(s, "%m/%d/%Y %H:%M:%S"))
        .ok()
}

const SESSION_MILESTONES: &[i64] = &[10, 25, 50, 100, 250, 500, 1000, 2500, 5000];

/// Returns `(target, distance_to_target)` for the next session-count milestone,
/// or `None` past the highest milestone.
pub fn next_session_milestone(count: i64) -> Option<(i64, i64)> {
    SESSION_MILESTONES
        .iter()
        .copied()
        .find(|&t| t > count)
        .map(|t| (t, t - count))
}

/// Heatmap level (0–4) for a day's meditated minutes against a daily goal.
/// Bands are percentages of the goal: 0 / 1–32 / 33–79 / 80–119 / 120+.
/// `mins <= 0` → 0; `goal_mins <= 0` (no goal set) → max level on any activity.
pub fn minutes_to_level(mins: i64, goal_mins: i64) -> u8 {
    if mins <= 0 {
        return 0;
    }
    if goal_mins <= 0 {
        return 4;
    }
    let pct = mins.saturating_mul(100) / goal_mins;
    match pct {
        0..=32 => 1,
        33..=79 => 2,
        80..=119 => 3,
        _ => 4,
    }
}

/// Seconds as whole minutes, rounded half up; negatives count as 0.
/// The one minute rule of the Log, Stats, the goal and the bells.
pub fn round_mins(secs: i64) -> i64 {
    secs.max(0).saturating_add(30) / 60
}

/// An "h/m" display, rendered by the shell (unit words, the dash).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HmKey {
    /// No practice at all: the dash.
    Empty,
    MinsOnly(u64),
    HoursOnly(u64),
    HoursMins(u64, u64),
}

/// Minutes where 0 is data (the goal): 0 reads "0m".
pub fn hm_mins_key(mins: i64) -> HmKey {
    let mins = mins.max(0) as u64;
    match (mins / 60, mins % 60) {
        (0, m) => HmKey::MinsOnly(m),
        (h, 0) => HmKey::HoursOnly(h),
        (h, m) => HmKey::HoursMins(h, m),
    }
}

/// A Stats time: rounded like the Log; only 0 s is the dash.
pub fn hm_secs_key(secs: i64) -> HmKey {
    if secs <= 0 {
        return HmKey::Empty;
    }
    hm_mins_key(round_mins(secs))
}

/// `hm_secs_key` for the tiles and the axis: 100 h and more drop the minutes.
pub fn hm_compact_key(secs: i64) -> HmKey {
    match hm_secs_key(secs) {
        HmKey::HoursMins(h, _) if h >= 100 => HmKey::HoursOnly(h),
        k => k,
    }
}

pub fn format_time(d: Duration) -> String {
    let total = d.as_secs();
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// Audio-duration display: same as `format_time` but without
/// zero-padding the leading component. "2:30" / "1:00:00" instead of
/// "02:30" / "01:00:00". Used for compact metadata (Guided file
/// duration row, log card chip). The distinction matters: a stable-
/// width clock display picks `format_time`; a free-flowing inline
/// label picks `format_duration_brief`.
pub fn format_duration_brief(secs: u32) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Pre-rendered hero label for the Setup view's idle state. When
/// stopwatch mode is on the hero shows "00:00" (the upcoming
/// count-up baseline); otherwise it shows the configured target
/// duration in `HH:MM`. The shell resolves the right `target_secs`
/// per mode (Timer's countdown / Box-Breath's session length /
/// Guided's probed file length) and passes it in.
pub fn idle_hero_label(display: DisplayMode, target_secs: u32) -> String {
    if display.is_stopwatch() {
        "00:00".to_string()
    } else {
        format_hhmm(target_secs)
    }
}

/// Counter-strip label on the Box-Breath running page. Stopwatch
/// sessions show only the elapsed (no slash); fixed-duration
/// sessions show `elapsed / target`. Re-uses `format_time` so the
/// label format matches the rest of the running view.
pub fn box_breath_counter_label(elapsed: Duration, target: Option<Duration>) -> String {
    match target {
        Some(t) => format!("{} / {}", format_time(elapsed), format_time(t)),
        None => format_time(elapsed),
    }
}

/// Minute-precision "HH:MM" render of a session-length seconds value.
/// Used by the Setup view's hero label and the Duration row's value
/// suffix where seconds aren't shown (minute-aligned by the spinner).
/// Hours zero-pad to two digits to keep the label width stable.
pub fn format_hhmm(secs: u32) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    format!("{h:02}:{m:02}")
}

// ── Translatable subtitle helpers ────────────────────────────────────
//
// Pattern: core returns a typed key/struct capturing the structural
// decision; the shell maps each variant to a localized string via its
// own i18n stack. See `feedback_meditate_i18n_typed_keys` memory.

/// The interval-bells subtitle: "None enabled" or a count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntervalsCountKey {
    None,
    Enabled(usize),
}

pub fn intervals_count_key(enabled_count: usize) -> IntervalsCountKey {
    match enabled_count {
        0 => IntervalsCountKey::None,
        n => IntervalsCountKey::Enabled(n),
    }
}

/// Classifies a `Database::open` failure. Shell maps each variant to
/// translatable AdwStatusPage copy in the recovery error window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DbOpenFailureKey {
    /// On-disk DB was written by a newer build than this one.
    /// Downgrade would silently corrupt; user must install a matching
    /// version or move the file aside.
    SchemaTooNew { db: u32, build: u32 },
    /// Any other failure (IO, permission denied, locked, on-disk
    /// corruption). The diag log carries the specific cause.
    Other,
}

pub fn db_open_failure_key(err: &crate::db::DbError) -> DbOpenFailureKey {
    match err {
        crate::db::DbError::SchemaVersionTooNew { db, build } => {
            DbOpenFailureKey::SchemaTooNew { db: *db, build: *build }
        }
        _ => DbOpenFailureKey::Other,
    }
}

/// Reason a session-save attempt failed. Shell maps each variant
/// to a translatable toast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionSaveFailureKind {
    DbUnopened,
    StorageError,
}

/// Diag-log line for a session-save failure. The `session_save_failed:`
/// prefix is greppable across versions.
pub fn session_save_failure_log_message(
    kind: SessionSaveFailureKind,
    detail: &str,
) -> String {
    match kind {
        SessionSaveFailureKind::DbUnopened => {
            format!("session_save_failed: db unopened (detail: {detail})")
        }
        SessionSaveFailureKind::StorageError => {
            format!("session_save_failed: storage error: {detail}")
        }
    }
}

/// The Setup streak chip: an invitation at 0, else the days.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreakKey {
    Zero,
    Days(u32),
}

pub fn streak_key(streak: u32) -> StreakKey {
    match streak {
        0 => StreakKey::Zero,
        n => StreakKey::Days(n),
    }
}

/// Log-card hero "minutes" display from a session's duration_secs.
/// Negatives clamp to zero, rounds to the nearest minute, then
/// floors at 1 so a Log row always shows a non-zero hero number.
/// (A 0-minute session lands on the Log because save still ran;
/// "0" would look broken, so we surface as "1 min" instead.)
pub fn log_card_minutes(duration_secs: i64) -> u64 {
    round_mins(duration_secs).max(1) as u64
}

/// A card's rounded minutes in seconds: a day caption sums these, so
/// its total agrees with the cards under it.
fn log_card_total_secs(duration_secs: i64) -> i64 {
    log_card_minutes(duration_secs) as i64 * 60
}

/// One Log day: the positions of its shown rows and what their cards add up to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogDay {
    /// When the day's first shown row started; its header shows this date.
    pub start_unix: i64,
    pub rows: Vec<usize>,
    pub total_secs: i64,
}

/// Group newest-first `(start_unix, duration_secs, hidden)` rows into
/// days: neighbouring shown rows of one local day are one day. A hidden
/// row (waiting for Undo) counts nowhere.
pub fn log_days(rows: impl IntoIterator<Item = (i64, i64, bool)>) -> Vec<LogDay> {
    let mut days: Vec<(String, LogDay)> = Vec::new();
    for (i, (start_unix, secs, hidden)) in rows.into_iter().enumerate() {
        if hidden { continue; }
        let key = date_group_key(start_unix);
        if days.last().map_or(true, |(k, _)| *k != key) {
            days.push((key, LogDay { start_unix, rows: Vec::new(), total_secs: 0 }));
        }
        let (_, day) = days.last_mut().expect("pushed above");
        day.rows.push(i);
        day.total_secs += log_card_total_secs(secs);
    }
    days.into_iter().map(|(_, day)| day).collect()
}

/// Custom Time's hours limit: 23, or an edited session's own longer
/// length (#5), so it can be set back after it was lowered.
pub fn duration_hours_max(original_secs: Option<u32>) -> u32 {
    original_secs.map_or(23, |secs| (secs / 3600).max(23))
}

/// Duration a Log edit saves, from the dialog's whole hours and
/// minutes. `original_secs` is the edited session's length (`None`
/// when adding one). The dialog can only show whole minutes, so while
/// it still shows the session's own length, rounded down, the user
/// didn't touch it and the exact seconds stay: a note-only edit must
/// not turn 20m34s into 20m00s. `None` when there is nothing to save,
/// a new session with no duration.
pub fn log_edit_duration_secs(original_secs: Option<u32>, hours: i64, minutes: i64) -> Option<i64> {
    let picked = hours.max(0) * 3600 + minutes.max(0) * 60;
    let secs = match original_secs {
        Some(orig) if picked == i64::from(orig / 60 * 60) => i64::from(orig),
        _ => picked,
    };
    (secs > 0).then_some(secs)
}

/// A Stats tile's count: nothing to count shows a dash, not a flat "0".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MiniStatValue {
    NoData,
    Value(i64),
}

pub fn mini_stat_value(n: i64) -> MiniStatValue {
    if n == 0 {
        MiniStatValue::NoData
    } else {
        MiniStatValue::Value(n)
    }
}

/// What a Stats tile shows when there is nothing to count.
pub const NO_DATA: &str = "–";

impl MiniStatValue {
    /// The dash, or the count grouped with the locale's separator `sep`.
    pub fn text(self, sep: &str) -> String {
        match self {
            Self::NoData => NO_DATA.into(),
            Self::Value(n) => group_digits(n, sep),
        }
    }
}

/// Group an integer's digits with the locale separator
/// ("2875" → "2.875" for de). Empty separator = no grouping.
pub fn group_digits(n: i64, sep: &str) -> String {
    let raw = n.unsigned_abs().to_string();
    let mut out = String::with_capacity(raw.len() + 4);
    if n < 0 {
        out.push('-');
    }
    for (i, c) in raw.chars().enumerate() {
        if i > 0 && (raw.len() - i) % 3 == 0 {
            out.push_str(sep);
        }
        out.push(c);
    }
    out
}

/// "Synced N ago" granularity bucket. Step boundaries: under a
/// minute → JustNow; under an hour → Minutes; under a day → Hours;
/// else → Days. Shell maps each variant to its gettext-translated
/// template ("Synced {n} minutes ago" etc.). The decision is
/// portable; the strings are not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncedAgoKey {
    JustNow,
    Minutes(u64),
    Hours(u64),
    Days(u64),
}

/// Bucket `secs_ago` into a `SyncedAgoKey` granularity. Negative
/// inputs (clock jump after a sync, peer's `last_sync_unix_ts` in
/// the future) clamp to `JustNow` rather than "synced -3 minutes
/// ago", which would look like a bug.
pub fn synced_ago_key(secs_ago: i64) -> SyncedAgoKey {
    let s = secs_ago.max(0) as u64;
    if s < 60 {
        SyncedAgoKey::JustNow
    } else if s < 3600 {
        SyncedAgoKey::Minutes(s / 60)
    } else if s < 86_400 {
        SyncedAgoKey::Hours(s / 3600)
    } else {
        SyncedAgoKey::Days(s / 86_400)
    }
}

/// One part of a preset row's subtitle, in the order shown; the apps
/// translate each and join them with " · ".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PresetSubtitlePart {
    Stopwatch,
    Minutes(u32),
    /// The Box Breath phase lengths, "4-7-8-0".
    Breath(String),
    Label(String),
    /// Bells that ring; never 0.
    Bells(usize),
}

/// A preset row's subtitle: the timing, the label if it still exists
/// in `label_names` (uuid to name), the bells that ring. `None` when
/// the preset can't be read.
pub fn preset_subtitle(config_json: &str, label_names: &std::collections::HashMap<String, String>) -> Option<Vec<PresetSubtitlePart>> {
    use crate::preset_config::{PresetConfig, PresetTiming};
    use PresetSubtitlePart::*;
    let cfg = PresetConfig::from_json(config_json).ok()?;
    let length = |stopwatch: bool, secs: u32| if stopwatch { Stopwatch } else { Minutes(secs / 60) };
    let mut parts = match cfg.timing {
        PresetTiming::Timer { stopwatch, duration_secs } => vec![length(stopwatch, duration_secs)],
        PresetTiming::BoxBreath { stopwatch, inhale_secs, hold_full_secs, exhale_secs, hold_empty_secs, duration_secs } => vec![
            Breath(format!("{inhale_secs}-{hold_full_secs}-{exhale_secs}-{hold_empty_secs}")),
            length(stopwatch, duration_secs),
        ],
    };
    if let Some(name) = cfg.label_shown().and_then(|u| label_names.get(u)) {
        parts.push(Label(name.clone()));
    }
    // Only bells that ring count; Box Breath rings no interval bells.
    let bells = match cfg.timing {
        PresetTiming::Timer { stopwatch, duration_secs } if cfg.interval_bells.enabled => {
            let limits = crate::bells::RingLimits {
                end: (!stopwatch).then_some(u64::from(duration_secs)),
                signal: cfg.cues_signal_mode,
            };
            cfg.interval_bells
                .bells
                .iter()
                .filter(|b| b.enabled && limits.rings(b.kind, b.time, b.jitter, b.signal_mode))
                .count()
        }
        _ => 0,
    };
    if bells > 0 {
        parts.push(Bells(bells));
    }
    Some(parts)
}

/// Bounds + default for the preparation-time silence in seconds.
///
/// Min 5 s — anything shorter feels accidental. Max 5 min — keeps the
/// SpinRow tractable and avoids a "the app froze" reading. Default 30 s
/// is long enough to settle, short enough to feel snappy.
pub const PREP_SECS_MIN: u32 = 5;
pub const PREP_SECS_MAX: u32 = 300;
pub const PREP_SECS_DEFAULT: u32 = 30;

/// Decide whether to enter the Preparing state at session start.
///
/// `Some(d)` means schedule a prep tick of `d` and play the starting
/// bell at the end of it; `None` means skip prep and go straight to
/// Running. A 0-second prep is treated as "no prep" — bouncing through
/// Preparing for an instant would just create a flicker.
pub fn prep_target_duration(prep_active: bool, prep_secs: u32) -> Option<Duration> {
    if prep_active && prep_secs > 0 {
        Some(Duration::from_secs(u64::from(prep_secs)))
    } else {
        None
    }
}

/// Resolve the prep silence the shell should put in
/// `SessionSettings::prep_secs` from persisted state: `None` when prep
/// is off, when the starting bell is off (silence with no bell is just
/// waiting for nothing), or when the configured secs degenerate.
pub fn prep_plan_from_db(db: &crate::db::Database) -> crate::db::Result<Option<Duration>> {
    use crate::settings_keys::{read_bool, PREPARATION_TIME_ACTIVE_KEY, STARTING_BELL_ACTIVE_KEY};
    let active = read_bool(db, PREPARATION_TIME_ACTIVE_KEY, false)? && read_bool(db, STARTING_BELL_ACTIVE_KEY, false)?;
    Ok(prep_target_duration(active, prep_secs_from_db(db)?))
}

/// The stored preparation length, clamped (`parse_prep_secs`).
pub fn prep_secs_from_db(db: &crate::db::Database) -> crate::db::Result<u32> {
    let stored = db.get_setting(crate::settings_keys::PREPARATION_TIME_SECS_KEY, &PREP_SECS_DEFAULT.to_string())?;
    Ok(parse_prep_secs(&stored))
}

/// Parse a settings-table preparation-time value into a clamped u32:
/// `PREP_SECS_DEFAULT` for anything `u32::from_str` rejects, in-range
/// integers clamped to `[PREP_SECS_MIN, PREP_SECS_MAX]`.
pub fn parse_prep_secs(s: &str) -> u32 {
    s.parse::<u32>()
        .map_or(PREP_SECS_DEFAULT, |n| n.clamp(PREP_SECS_MIN, PREP_SECS_MAX))
}

/// `YYYY-MM-DD` of the local-time day the unix timestamp falls on.
/// Used as a HashMap grouping key for log sessions, not shown to
/// the user. Empty string on the rare arithmetic edge case where
/// chrono can't represent the timestamp locally.
pub fn date_group_key(unix_secs: i64) -> String {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_opt(unix_secs, 0)
        .single()
        .map(|dt| dt.format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

/// Local wall-clock time of day, which each app shows in the
/// device's clock convention. `None` on out-of-range timestamps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeOfDayKey {
    pub hour: u8,
    pub minute: u8,
}

fn time_of_day_key(unix_secs: i64) -> Option<TimeOfDayKey> {
    use chrono::{TimeZone, Timelike};
    chrono::Local
        .timestamp_opt(unix_secs, 0)
        .single()
        .map(|dt| TimeOfDayKey {
            hour: dt.hour() as u8,
            minute: dt.minute() as u8,
        })
}

/// The device's clock convention, with its locale's AM and PM markers
/// and where its language puts them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClockFormat {
    H24,
    H12 { am: String, pm: String, marker: MarkerAt },
}

/// Where a 12-hour time puts AM or PM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkerAt {
    /// "2:05 PM"
    After,
    /// "오후 2:05", or Chinese as glibc writes it
    Before,
    /// "下午2:05", Chinese as Android writes it
    BeforeTight,
}

impl MarkerAt {
    /// From the platform's 12-hour pattern, where `token` stands for the
    /// marker: glibc's "%p %I时%M分" with "%p", ICU's "ah:mm" with "a".
    pub fn from_pattern(pattern: &str, token: &str) -> Self {
        match pattern.trim_start().strip_prefix(token) {
            None => Self::After,
            Some(rest) if rest.starts_with(char::is_whitespace) => Self::Before,
            Some(_) => Self::BeforeTight,
        }
    }
}

/// An hour 0 to 23 on a 12-hour clock: 1 to 12 (0 and 12 read 12).
fn to_twelve_hour(hour: u8) -> u8 {
    match hour % 12 { 0 => 12, h => h }
}

/// A 12-hour clock's hour and half back to an hour 0 to 23.
fn from_twelve_hour(h12: u8, pm: bool) -> u8 {
    h12 % 12 + if pm { 12 } else { 0 }
}

impl ClockFormat {
    /// A 12-hour clock with the locale's markers, "AM" and "PM" where
    /// the locale has none (German).
    pub fn twelve_hour(am: &str, pm: &str, marker: MarkerAt) -> Self {
        let or = |m: &str, default: &str| if m.is_empty() { default } else { m }.to_string();
        Self::H12 { am: or(am, "AM"), pm: or(pm, "PM"), marker }
    }

    /// An hour 0 to 23 as the Hour field shows it: "14", or "2 PM".
    pub fn hour_text(&self, hour: u8) -> String {
        self.clock_text(hour, None)
    }

    /// "14" or "14:05"; under a 12-hour clock "2 PM" or "2:05 PM",
    /// with AM or PM where the language puts it.
    fn clock_text(&self, hour: u8, minute: Option<u8>) -> String {
        let Self::H12 { am, pm, marker } = self else {
            return minute.map_or(hour.to_string(), |m| format!("{hour:02}:{m:02}"));
        };
        let h12 = to_twelve_hour(hour);
        let time = minute.map_or(h12.to_string(), |m| format!("{h12}:{m:02}"));
        let mark = if hour >= 12 { pm } else { am };
        match marker {
            MarkerAt::After => format!("{time} {mark}"),
            MarkerAt::Before => format!("{mark} {time}"),
            MarkerAt::BeforeTight => format!("{mark}{time}"),
        }
    }

    /// The hour 0 to 23 typed into the Hour field: "14", "2 PM", or a
    /// bare "2", which keeps `current`'s half of the day. `None` when
    /// it isn't an hour.
    pub fn parse_hour(&self, text: &str, current: u8) -> Option<u8> {
        let text = text.trim().to_lowercase();
        let Self::H12 { am, pm, .. } = self else {
            return text.parse().ok().filter(|h| *h < 24);
        };
        let (am, pm) = (am.to_lowercase(), pm.to_lowercase());
        let half = if text.contains(&pm) { Some(true) } else if text.contains(&am) { Some(false) } else { None };
        let number = match half {
            Some(is_pm) => text.replacen(if is_pm { &pm } else { &am }, "", 1),
            None => text,
        };
        let n: u8 = number.trim().parse().ok()?;
        match (half, n) {
            (Some(is_pm), 1..=12) => Some(from_twelve_hour(n, is_pm)),
            (None, 1..=12) => Some(from_twelve_hour(n, current >= 12)),
            (None, 0 | 13..=23) => Some(n),
            _ => None,
        }
    }
}

/// A timestamp's local time of day in the clock convention; empty
/// when out of range.
pub fn time_of_day_text(unix_secs: i64, fmt: &ClockFormat) -> String {
    time_of_day_key(unix_secs).map(|k| k.text(fmt)).unwrap_or_default()
}

impl TimeOfDayKey {
    /// "14:05", or "2:05 PM" under a 12-hour clock.
    pub fn text(&self, fmt: &ClockFormat) -> String {
        fmt.clock_text(self.hour, Some(self.minute))
    }
}

/// Section-header classification for a log row's local date. The
/// shell maps `Today` / `Yesterday` to translated strings, and
/// renders `SameYearOther` / `EarlierYearOther` via its locale-
/// aware datetime formatter (gtk uses `glib::DateTime::format`,
/// Android uses its native one).
///
/// `EarlierYearOther` is `SameYearOther`'s mirror with the year
/// emitted alongside the date, so callers don't have to re-check
/// the year branch themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateGroupKey {
    Today,
    Yesterday,
    SameYearOther,
    EarlierYearOther,
}

/// Classify a unix timestamp into its section header kind relative
/// to `now_unix`. Local-timezone-aware (uses chrono::Local for both
/// timestamps). Caller supplies `now_unix` so tests can pin a
/// reference moment without messing with the system clock.
pub fn date_group_kind(unix_secs: i64, now_unix: i64) -> DateGroupKey {
    use chrono::{Datelike, TimeZone};
    let Some(then) = chrono::Local.timestamp_opt(unix_secs, 0).single() else {
        return DateGroupKey::EarlierYearOther;
    };
    let Some(now) = chrono::Local.timestamp_opt(now_unix, 0).single() else {
        return DateGroupKey::EarlierYearOther;
    };
    if then.year() == now.year() && then.ordinal() == now.ordinal() {
        return DateGroupKey::Today;
    }
    let yesterday = now.date_naive().pred_opt();
    if let Some(yest) = yesterday {
        if then.date_naive() == yest {
            return DateGroupKey::Yesterday;
        }
    }
    if then.year() == now.year() {
        DateGroupKey::SameYearOther
    } else {
        DateGroupKey::EarlierYearOther
    }
}

/// Whether a date shown on its own (the longest-session insight)
/// carries its year: the Log header rule, only for an earlier year.
pub fn date_shows_year(unix_secs: i64, now_unix: i64) -> bool {
    date_group_kind(unix_secs, now_unix) == DateGroupKey::EarlierYearOther
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_macros::assert_matches;

    #[test]
    fn custom_time_keeps_an_edited_sessions_hours() {
        assert_eq!(duration_hours_max(None), 23, "Setup");
        assert_eq!(duration_hours_max(Some(3600)), 23, "a short session");
        assert_eq!(duration_hours_max(Some(30 * 3600 + 59)), 30, "a 30 h session, also after it was lowered");
    }

    #[test]
    fn the_longest_session_names_its_year_only_from_an_earlier_year() {
        let now = local_noon(2026, 10, 22);
        assert!(date_shows_year(local_noon(2025, 3, 3), now));
        assert!(!date_shows_year(local_noon(2026, 3, 3), now));
    }

    #[test]
    fn format_time_zero_shows_double_zero() {
        assert_eq!(format_time(Duration::ZERO), "00:00");
    }

    #[test]
    fn format_duration_brief_under_one_hour_is_m_ss() {
        assert_eq!(format_duration_brief(0), "0:00");
        assert_eq!(format_duration_brief(7), "0:07");
        assert_eq!(format_duration_brief(60), "1:00");
        assert_eq!(format_duration_brief(150), "2:30");
        assert_eq!(format_duration_brief(59 * 60 + 59), "59:59");
    }

    #[test]
    fn format_duration_brief_over_one_hour_is_h_mm_ss() {
        assert_eq!(format_duration_brief(3600), "1:00:00");
        assert_eq!(format_duration_brief(3661), "1:01:01");
        assert_eq!(format_duration_brief(2 * 3600 + 5 * 60 + 9), "2:05:09");
    }

    #[test]
    fn idle_hero_label_stopwatch_renders_double_zero() {
        assert_eq!(idle_hero_label(DisplayMode::Stopwatch, 600), "00:00");
        assert_eq!(idle_hero_label(DisplayMode::Stopwatch, 0), "00:00");
    }

    #[test]
    fn idle_hero_label_no_stopwatch_renders_target_as_hhmm() {
        assert_eq!(idle_hero_label(DisplayMode::Countdown, 10 * 60), "00:10");
        assert_eq!(idle_hero_label(DisplayMode::Countdown, 3600), "01:00");
    }

    #[test]
    fn box_breath_counter_label_stopwatch_shows_elapsed_only() {
        assert_eq!(
            box_breath_counter_label(Duration::from_secs(75), None),
            "01:15",
        );
    }

    #[test]
    fn box_breath_counter_label_fixed_shows_elapsed_over_target() {
        assert_eq!(
            box_breath_counter_label(Duration::from_secs(0), Some(Duration::from_secs(300))),
            "00:00 / 05:00",
        );
        assert_eq!(
            box_breath_counter_label(Duration::from_secs(90), Some(Duration::from_secs(300))),
            "01:30 / 05:00",
        );
    }

    #[test]
    fn format_hhmm_renders_zero_padded_hours_and_minutes() {
        assert_eq!(format_hhmm(0), "00:00");
        assert_eq!(format_hhmm(60), "00:01");
        assert_eq!(format_hhmm(60 * 60), "01:00");
        assert_eq!(format_hhmm(60 * 60 + 7 * 60), "01:07");
        // Seconds are truncated to the minute.
        assert_eq!(format_hhmm(59), "00:00");
        assert_eq!(format_hhmm(60 + 59), "00:01");
    }

    // ── intervals_count_key ───────────────────────────────────────────

    #[test]
    fn intervals_count_key_zero_is_none() {
        assert_eq!(intervals_count_key(0), IntervalsCountKey::None);
    }

    #[test]
    fn streak_key_partitions_into_zero_and_days() {
        assert_eq!(streak_key(0), StreakKey::Zero);
        assert_eq!(streak_key(1), StreakKey::Days(1));
        assert_eq!(streak_key(365), StreakKey::Days(365));
    }

    #[test]
    fn log_edit_keeps_the_seconds_of_an_untouched_duration() {
        assert_eq!(log_edit_duration_secs(Some(20 * 60 + 34), 0, 20), Some(1234));
        assert_eq!(log_edit_duration_secs(Some(3600 + 5), 1, 0), Some(3605));
    }

    #[test]
    fn log_edit_keeps_a_session_shorter_than_a_minute() {
        assert_eq!(log_edit_duration_secs(Some(45), 0, 0), Some(45));
    }

    #[test]
    fn log_edit_saves_a_changed_duration_in_whole_minutes() {
        assert_eq!(log_edit_duration_secs(Some(20 * 60 + 34), 0, 25), Some(1500));
        assert_eq!(log_edit_duration_secs(Some(20 * 60 + 34), 1, 20), Some(4800));
    }

    #[test]
    fn log_edit_adds_only_a_session_with_a_duration() {
        assert_eq!(log_edit_duration_secs(None, 0, 0), None);
        assert_eq!(log_edit_duration_secs(None, 0, 10), Some(600));
        assert_eq!(log_edit_duration_secs(Some(0), 0, 0), None);
    }

    fn local_noon(y: i32, m: u32, d: u32) -> i64 {
        use chrono::TimeZone;
        chrono::Local.with_ymd_and_hms(y, m, d, 12, 0, 0).single().unwrap().timestamp()
    }

    fn day_summary(days: &[LogDay]) -> Vec<(Vec<usize>, i64)> {
        days.iter().map(|d| (d.rows.clone(), d.total_secs)).collect()
    }

    #[test]
    fn a_log_day_totals_what_its_cards_show() {
        let (today, yesterday) = (local_noon(2026, 3, 11), local_noon(2026, 3, 10));
        let days = log_days([(today, 20 * 60, false), (today - 60, 10 * 60 + 20, false), (yesterday, 5 * 60, false)]);
        // 10:20 shows as 10 min, so the day reads 30 min.
        assert_eq!(day_summary(&days), [(vec![0, 1], 30 * 60), (vec![2], 5 * 60)]);
        assert_eq!((days[0].start_unix, days[1].start_unix), (today, yesterday));
        // Two 10m40s cards read "11 min" each; the caption said 21m (#35).
        assert_eq!(log_days([(today, 640, false), (today, 640, false)])[0].total_secs, 22 * 60);
        assert_eq!(log_days([(today, 10, false)])[0].total_secs, 60, "a card never shows 0");
        assert!(log_days([]).is_empty());
    }

    #[test]
    fn a_hidden_session_leaves_its_log_day() {
        let (today, yesterday) = (local_noon(2026, 3, 11), local_noon(2026, 3, 10));
        // The 10:20 one is deleted: the day reads 5 min; a day whose only
        // session is deleted is gone.
        let days = log_days([
            (today, 10 * 60 + 20, true),
            (today, 5 * 60, false),
            (yesterday, 7 * 60, true),
        ]);
        assert_eq!(day_summary(&days), [(vec![1], 5 * 60)]);
        // A shown row after hidden ones still joins its day.
        let days = log_days([(yesterday, 7 * 60, true), (yesterday, 3 * 60, false)]);
        assert_eq!(day_summary(&days), [(vec![1], 3 * 60)]);
        assert_eq!(days[0].start_unix, yesterday);
    }

    #[test]
    fn log_card_minutes_rounds_to_nearest_and_floors_at_one() {
        assert_eq!(log_card_minutes(0), 1);
        assert_eq!(log_card_minutes(29), 1, "29s rounds to 0 min, floor to 1");
        assert_eq!(log_card_minutes(30), 1);
        assert_eq!(log_card_minutes(60), 1);
        assert_eq!(log_card_minutes(89), 1, "89s rounds to 1.48 → 1 min");
        assert_eq!(log_card_minutes(90), 2);
        assert_eq!(log_card_minutes(4 * 60 + 45), 5, "a recovered 4:45 reads 5 min, as its card");
        assert_eq!(log_card_minutes(60 * 15), 15);
        assert_eq!(log_card_minutes(-100), 1, "negative clamps to 0 then floors");
    }

    #[test]
    fn an_empty_tile_shows_a_dash() {
        assert_eq!(mini_stat_value(0).text("."), "–");
        assert_eq!(mini_stat_value(42).text("."), "42");
        assert_eq!(mini_stat_value(2875).text("."), "2.875");
    }

    #[test]
    fn digits_group_by_the_given_separator() {
        assert_eq!(group_digits(0, "."), "0");
        assert_eq!(group_digits(999, "."), "999");
        assert_eq!(group_digits(1000, "."), "1.000");
        assert_eq!(group_digits(2875, "."), "2.875");
        assert_eq!(group_digits(1234567, " "), "1 234 567");
        assert_eq!(group_digits(-1000, "."), "-1.000");
        // Empty separator = no grouping.
        assert_eq!(group_digits(123456, ""), "123456");
    }

    #[test]
    fn synced_ago_key_partitions_at_minute_hour_day() {
        assert_eq!(synced_ago_key(0), SyncedAgoKey::JustNow);
        assert_eq!(synced_ago_key(59), SyncedAgoKey::JustNow);
        assert_eq!(synced_ago_key(60), SyncedAgoKey::Minutes(1));
        assert_eq!(synced_ago_key(3599), SyncedAgoKey::Minutes(59));
        assert_eq!(synced_ago_key(3600), SyncedAgoKey::Hours(1));
        assert_eq!(synced_ago_key(86_399), SyncedAgoKey::Hours(23));
        assert_eq!(synced_ago_key(86_400), SyncedAgoKey::Days(1));
        assert_eq!(synced_ago_key(7 * 86_400), SyncedAgoKey::Days(7));
    }

    #[test]
    fn synced_ago_key_clamps_negative_to_just_now() {
        assert_eq!(synced_ago_key(-30), SyncedAgoKey::JustNow);
        assert_eq!(synced_ago_key(i64::MIN), SyncedAgoKey::JustNow);
    }

    #[test]
    fn intervals_count_key_carries_count() {
        assert_eq!(intervals_count_key(1), IntervalsCountKey::Enabled(1));
        assert_eq!(intervals_count_key(99), IntervalsCountKey::Enabled(99));
    }

    // ── db_open_failure_key ─────────────────────────────────────────

    #[test]
    fn db_open_failure_key_schema_too_new_carries_versions() {
        let err = crate::db::DbError::SchemaVersionTooNew { db: 5, build: 2 };
        assert_matches!(
            db_open_failure_key(&err),
            DbOpenFailureKey::SchemaTooNew { db, build } => {
                assert_eq!(db, 5);
                assert_eq!(build, 2);
            }
        );
    }

    #[test]
    fn db_open_failure_key_other_variants_collapse_to_other() {
        let decode_err = crate::db::DbError::Decode("bad".to_string());
        assert_eq!(db_open_failure_key(&decode_err), DbOpenFailureKey::Other);
        let dup_err = crate::db::DbError::DuplicateLabel("focus".to_string());
        assert_eq!(db_open_failure_key(&dup_err), DbOpenFailureKey::Other);
    }

    // ── session_save_failure_log_message ────────────────────────────

    #[test]
    fn session_save_failure_db_unopened_log_message_format() {
        let msg = session_save_failure_log_message(
            SessionSaveFailureKind::DbUnopened,
            "with_db_blocking returned None",
        );
        assert!(
            msg.starts_with("session_save_failed:"),
            "log line must use greppable prefix; got {msg:?}"
        );
        assert!(msg.contains("db unopened"));
        assert!(msg.contains("with_db_blocking returned None"));
    }

    #[test]
    fn session_save_failure_storage_log_message_format() {
        let msg = session_save_failure_log_message(
            SessionSaveFailureKind::StorageError,
            "SqliteFailure(SQLITE_FULL): disk full",
        );
        assert!(msg.starts_with("session_save_failed:"));
        assert!(msg.contains("storage error"));
        assert!(msg.contains("SQLITE_FULL"));
        assert!(msg.contains("disk full"));
    }

    #[test]
    fn session_save_failure_kinds_distinguishable_in_log() {
        let a = session_save_failure_log_message(SessionSaveFailureKind::DbUnopened, "x");
        let b = session_save_failure_log_message(SessionSaveFailureKind::StorageError, "x");
        assert_ne!(a, b, "kinds must produce different log lines");
    }

    // ── preset_subtitle ───────────────────────────────────────────────

    use crate::preset_config::{
        PresetBoxBreathCues, PresetConfig, PresetEndBell, PresetIntervalBell,
        PresetIntervalBells, PresetLabel, PresetStartingBell, PresetTiming,
    };

    fn cfg_to_json(cfg: &PresetConfig) -> String {
        serde_json::to_string(cfg).unwrap()
    }

    fn timer_cfg(stopwatch: bool, duration_secs: u32) -> PresetConfig {
        PresetConfig {
            label: PresetLabel::default(),
            starting_bell: PresetStartingBell::default(),
            interval_bells: PresetIntervalBells::default(),
            end_bell: PresetEndBell::default(),
            timing: PresetTiming::Timer { stopwatch, duration_secs },
            cues_signal_mode: crate::bells::SignalMode::Both,
            keep_screen_awake: false,
            auto_finish: false,
            box_breath_cues: PresetBoxBreathCues::default(),
        }
    }

    fn box_breath_cfg(
        stopwatch: bool,
        duration_secs: u32,
        in_secs: u32,
        hold_in: u32,
        out_secs: u32,
        hold_out: u32,
    ) -> PresetConfig {
        PresetConfig {
            label: PresetLabel::default(),
            starting_bell: PresetStartingBell::default(),
            interval_bells: PresetIntervalBells::default(),
            end_bell: PresetEndBell::default(),
            timing: PresetTiming::BoxBreath {
                stopwatch,
                inhale_secs: in_secs,
                hold_full_secs: hold_in,
                exhale_secs: out_secs,
                hold_empty_secs: hold_out,
                duration_secs,
            },
            cues_signal_mode: crate::bells::SignalMode::Both,
            keep_screen_awake: false,
            auto_finish: false,
            box_breath_cues: PresetBoxBreathCues::default(),
        }
    }

    /// The parts of a subtitle without label names to look up.
    fn parts(json: &str) -> Vec<PresetSubtitlePart> {
        preset_subtitle(json, &std::collections::HashMap::new()).unwrap()
    }

    /// How many bells the subtitle names.
    fn bells(cfg: &PresetConfig) -> usize {
        parts(&cfg_to_json(cfg)).iter().find_map(|p| match p {
            PresetSubtitlePart::Bells(n) => Some(*n),
            _ => None,
        }).unwrap_or(0)
    }

    #[test]
    fn preset_subtitle_returns_none_for_corrupt_json() {
        let names = std::collections::HashMap::new();
        assert!(preset_subtitle("not json", &names).is_none());
        assert!(preset_subtitle("", &names).is_none());
    }

    #[test]
    fn preset_subtitle_lists_its_parts_in_order() {
        use PresetSubtitlePart::*;
        let names = std::collections::HashMap::from([("u-1".to_string(), "Walking".to_string())]);
        let ring = PresetIntervalBell {
            kind: crate::db::IntervalBellKind::FixedFromStart,
            time: crate::bells::BellTime::new(2, crate::bells::TimeUnit::Min),
            jitter: crate::bells::BellTime::ZERO,
            step: crate::bells::BellTime::ZERO,
            sound_uuid: "s".into(),
            enabled: true,
            signal_mode: crate::bells::SignalMode::Both,
            vibration_pattern_uuid: crate::db::VibrationPatternUuid::default(),
            volume: Default::default(),
            uuid: Default::default(),
        };
        let mut cfg = timer_cfg(false, 600);
        cfg.label = PresetLabel { enabled: true, uuid: Some("u-1".into()) };
        cfg.interval_bells = PresetIntervalBells { enabled: true, bells: vec![ring.clone(), ring] };
        assert_eq!(
            preset_subtitle(&cfg_to_json(&cfg), &names),
            Some(vec![Minutes(10), Label("Walking".into()), Bells(2)]),
        );
        let mut breath = box_breath_cfg(false, 600, 4, 7, 8, 0);
        breath.label = cfg.label.clone();
        assert_eq!(
            preset_subtitle(&cfg_to_json(&breath), &names),
            Some(vec![Breath("4-7-8-0".into()), Minutes(10), Label("Walking".into())]),
        );
        assert_eq!(parts(&cfg_to_json(&box_breath_cfg(true, 0, 4, 4, 4, 4))), vec![Breath("4-4-4-4".into()), Stopwatch]);
        assert_eq!(parts(&cfg_to_json(&timer_cfg(true, 600))), vec![Stopwatch]);
    }

    #[test]
    fn preset_subtitle_skips_a_deleted_label() {
        let names = std::collections::HashMap::from([("u-1".to_string(), "Walking".to_string())]);
        let mut cfg = timer_cfg(false, 600);
        let only_time = Some(vec![PresetSubtitlePart::Minutes(10)]);
        // A label that no longer exists, one switched off.
        for label in [
            PresetLabel { enabled: true, uuid: Some("gone".into()) },
            PresetLabel { enabled: false, uuid: Some("u-1".into()) },
        ] {
            cfg.label = label;
            assert_eq!(preset_subtitle(&cfg_to_json(&cfg), &names), only_time);
        }
    }

    #[test]
    fn preset_subtitle_names_the_default_label() {
        // Saved by an older version: the label on, none picked.
        let names = std::collections::HashMap::from([
            (crate::seeds::DEFAULT_TIMER_LABEL_UUID.to_string(), "Meditation".to_string()),
            (crate::seeds::DEFAULT_BREATHING_LABEL_UUID.to_string(), "Box-Breathing".to_string()),
        ]);
        let mut cfg = timer_cfg(false, 600);
        cfg.label = PresetLabel { enabled: true, uuid: None };
        assert_eq!(preset_subtitle(&cfg_to_json(&cfg), &names), Some(vec![PresetSubtitlePart::Minutes(10), PresetSubtitlePart::Label("Meditation".into())]));
        let mut breath = box_breath_cfg(false, 600, 4, 4, 4, 4);
        breath.label = cfg.label.clone();
        assert_eq!(preset_subtitle(&cfg_to_json(&breath), &names).unwrap().last(), Some(&PresetSubtitlePart::Label("Box-Breathing".into())));
        cfg.label.enabled = false;
        assert_eq!(preset_subtitle(&cfg_to_json(&cfg), &names), Some(vec![PresetSubtitlePart::Minutes(10)]), "off shows none");
    }

    /// A preset counts only what rings at its length and under its signal setting.
    #[test]
    fn a_preset_counts_only_bells_that_can_ring() {
        let fixed = |min: u32, signal: crate::bells::SignalMode| PresetIntervalBell {
            kind: crate::db::IntervalBellKind::FixedFromStart,
            time: crate::bells::BellTime::new(min, crate::bells::TimeUnit::Min),
            jitter: crate::bells::BellTime::ZERO,
            step: crate::bells::BellTime::ZERO,
            sound_uuid: "s".into(),
            enabled: true,
            signal_mode: signal,
            vibration_pattern_uuid: crate::db::VibrationPatternUuid::default(),
            volume: Default::default(),
            uuid: Default::default(),
        };
        let mut cfg = timer_cfg(false, 600);
        cfg.cues_signal_mode  = crate::bells::SignalMode::Vibration;
        cfg.interval_bells = PresetIntervalBells {
            enabled: true,
            bells: vec![fixed(5, crate::bells::SignalMode::Both), fixed(15, crate::bells::SignalMode::Both), fixed(20, crate::bells::SignalMode::Both), fixed(6, crate::bells::SignalMode::Sound)],
        };
        assert_eq!(bells(&cfg), 1);
    }

    #[test]
    fn preset_subtitle_counts_the_bells_that_ring() {
        let one_bell = PresetIntervalBell {
            kind: crate::db::IntervalBellKind::Interval,
            time: crate::bells::BellTime::new(5, crate::bells::TimeUnit::Min),
            jitter: crate::bells::BellTime::ZERO,
            step: crate::bells::BellTime::ZERO,
            sound_uuid: "s".into(),
            enabled: true,
            signal_mode: crate::bells::SignalMode::Sound,
            vibration_pattern_uuid: crate::db::VibrationPatternUuid::default(),
            volume: Default::default(),
            uuid: Default::default(),
        };

        let mut cfg = timer_cfg(false, 600);
        // Disabled → no chip.
        cfg.interval_bells = PresetIntervalBells { enabled: false, bells: vec![one_bell.clone()] };
        assert_eq!(bells(&cfg), 0);

        // Enabled but empty → no chip.
        cfg.interval_bells = PresetIntervalBells { enabled: true, bells: vec![] };
        assert_eq!(bells(&cfg), 0);

        cfg.interval_bells = PresetIntervalBells { enabled: true, bells: vec![one_bell.clone()] };
        assert_eq!(bells(&cfg), 1);

        cfg.interval_bells = PresetIntervalBells {
            enabled: true,
            bells: vec![one_bell.clone(), one_bell.clone(), one_bell.clone()],
        };
        assert_eq!(bells(&cfg), 3);

        // Only bells that ring count: not a switched-off one, not a
        // "before end" one under the stopwatch, none in Box Breath.
        let off = PresetIntervalBell { enabled: false, ..one_bell.clone() };
        let before_end = PresetIntervalBell { kind: crate::db::IntervalBellKind::FixedFromEnd, ..one_bell.clone() };
        cfg.interval_bells = PresetIntervalBells {
            enabled: true,
            bells: vec![one_bell.clone(), one_bell.clone(), off, before_end],
        };
        assert_eq!(bells(&cfg), 3);
        cfg.timing = PresetTiming::Timer { stopwatch: true, duration_secs: 600 };
        assert_eq!(bells(&cfg), 2);
        cfg.timing = PresetTiming::BoxBreath {
            stopwatch: false, inhale_secs: 4, hold_full_secs: 4, exhale_secs: 4, hold_empty_secs: 4, duration_secs: 600,
        };
        assert_eq!(bells(&cfg), 0);
    }

    #[test]
    fn format_time_pads_under_minute() {
        assert_eq!(format_time(Duration::from_secs(5)), "00:05");
    }

    #[test]
    fn format_time_under_hour_shows_minutes_seconds() {
        assert_eq!(format_time(Duration::from_secs(65)), "01:05");
    }

    #[test]
    fn format_time_at_hour_adds_hours_segment() {
        assert_eq!(format_time(Duration::from_secs(3661)), "01:01:01");
    }

    #[test]
    fn parse_hms_duration_accepts_minutes_seconds() {
        assert_eq!(parse_hms_duration("1:30"), Some(Duration::from_secs(90)));
    }

    #[test]
    fn parse_hms_duration_accepts_hours_minutes_seconds() {
        assert_eq!(
            parse_hms_duration("1:30:45"),
            Some(Duration::from_secs(5445))
        );
    }

    #[test]
    fn parse_hms_duration_rejects_garbage() {
        assert_eq!(parse_hms_duration("garbage"), None);
        assert_eq!(parse_hms_duration(""), None);
        assert_eq!(parse_hms_duration("60"), None); // single component is ambiguous
        assert_eq!(parse_hms_duration("1:30:45:00"), None);
        assert_eq!(parse_hms_duration(":30"), None);
    }

    #[test]
    fn parse_hms_duration_rejects_overflowing_input() {
        // Pasted Insight Timer row with a u64-overflowing minutes
        // field used to panic in debug builds (overflow-checks on)
        // and wrap silently in release. Now: None.
        assert_eq!(parse_hms_duration("99999999999999999999:59:59"), None);
        assert_eq!(parse_hms_duration("18446744073709551615:1"), None);
        // h * 3600 overflows even when h itself fits in u64 — needs
        // the intermediate checked_mul to catch it. u64::MAX / 3600
        // ≈ 5.12e15; any h above that wraps without checked_mul.
        assert_eq!(parse_hms_duration("9999999999999999:0:0"), None);
        // Negative seconds via "-1.5" parses as a valid f64 but
        // shouldn't survive the as-u64 conversion either.
        assert_eq!(parse_hms_duration("1:-1.5"), None);
    }

    #[test]
    fn parse_hms_duration_rounds_fractional_seconds() {
        // 1:30.5 = 1m 30.5s → rounds to 91s
        assert_eq!(parse_hms_duration("1:30.5"), Some(Duration::from_secs(91)));
        // 1:30.4 → rounds down to 90s
        assert_eq!(parse_hms_duration("1:30.4"), Some(Duration::from_secs(90)));
        // Three-part with fractional last component.
        assert_eq!(
            parse_hms_duration("1:00:30.5"),
            Some(Duration::from_secs(3631))
        );
    }

    #[test]
    fn stats_totals_round_to_the_nearest_minute() {
        // Like the Log's minutes (#55); under 30 s is 0m, only 0 s the dash.
        for key in [hm_compact_key, hm_secs_key] {
            assert_eq!(key(40), HmKey::MinsOnly(1));
            assert_eq!(key(29), HmKey::MinsOnly(0));
            assert_eq!(key(3570), HmKey::HoursOnly(1));
            assert_eq!(key(3665), HmKey::HoursMins(1, 1));
            assert_eq!(key(0), HmKey::Empty);
        }
        assert_eq!(round_mins(29), 0);
        assert_eq!(round_mins(30), 1);
        assert_eq!(round_mins(-90), 0);
    }

    #[test]
    fn hm_mins_key_emits_mins_only_zero_at_zero() {
        // Goal-progress display: 0m is meaningful, not "no data".
        assert_eq!(hm_mins_key(0), HmKey::MinsOnly(0));
        assert_eq!(hm_mins_key(-5), HmKey::MinsOnly(0));
        assert_eq!(hm_mins_key(1), HmKey::MinsOnly(1));
        assert_eq!(hm_mins_key(60), HmKey::HoursOnly(1));
        assert_eq!(hm_mins_key(61), HmKey::HoursMins(1, 1));
        assert_eq!(hm_mins_key(100 * 60 + 1), HmKey::HoursMins(100, 1));
    }

    #[test]
    fn hm_compact_key_truncates_at_100h() {
        assert_eq!(hm_compact_key(80), HmKey::MinsOnly(1));
        assert_eq!(hm_compact_key(3600), HmKey::HoursOnly(1));
        assert_eq!(hm_compact_key(3661), HmKey::HoursMins(1, 1));
        // h >= 100 drops the minute component — keeps the heatmap-cell label narrow.
        assert_eq!(
            hm_compact_key(100 * 3600),
            HmKey::HoursOnly(100),
        );
        assert_eq!(
            hm_compact_key(100 * 3600 + 60),
            HmKey::HoursOnly(100),
        );
    }

    #[test]
    fn minutes_to_level_buckets_at_thresholds_0_33_80_120_percent_of_goal() {
        // Bands are percentages of the daily goal, not absolute minutes.
        // With goal=100, the percentage and the minutes happen to match.
        assert_eq!(minutes_to_level(0, 100), 0);
        assert_eq!(minutes_to_level(1, 100), 1);
        assert_eq!(minutes_to_level(32, 100), 1);
        assert_eq!(minutes_to_level(33, 100), 2);
        assert_eq!(minutes_to_level(79, 100), 2);
        assert_eq!(minutes_to_level(80, 100), 3);
        assert_eq!(minutes_to_level(119, 100), 3);
        assert_eq!(minutes_to_level(120, 100), 4);
        assert_eq!(minutes_to_level(1000, 100), 4);
    }

    #[test]
    fn minutes_to_level_scales_with_goal() {
        // 18 mins against a 15-min goal = 120% → level 4 (high achievement).
        assert_eq!(minutes_to_level(18, 15), 4);
        // Same 18 mins against a 100-min goal = 18% → level 1.
        assert_eq!(minutes_to_level(18, 100), 1);
    }

    #[test]
    fn minutes_to_level_handles_no_goal_and_negative() {
        // No goal set → any positive activity clips to max level.
        assert_eq!(minutes_to_level(60, 0), 4);
        // Negative goal also treated as no goal.
        assert_eq!(minutes_to_level(60, -1), 4);
        // Negative minutes → no activity.
        assert_eq!(minutes_to_level(-5, 100), 0);
    }

    #[test]
    fn next_session_milestone_returns_target_and_distance() {
        // (target, distance_to_target).
        assert_eq!(next_session_milestone(0), Some((10, 10)));
        assert_eq!(next_session_milestone(9), Some((10, 1)));
        assert_eq!(next_session_milestone(10), Some((25, 15)));
        assert_eq!(next_session_milestone(24), Some((25, 1)));
        assert_eq!(next_session_milestone(499), Some((500, 1)));
        assert_eq!(next_session_milestone(2499), Some((2500, 1)));
        assert_eq!(next_session_milestone(4999), Some((5000, 1)));
    }

    #[test]
    fn next_session_milestone_returns_none_past_ceiling() {
        assert_eq!(next_session_milestone(5000), None);
        assert_eq!(next_session_milestone(5001), None);
        assert_eq!(next_session_milestone(10_000), None);
    }

    #[test]
    fn parse_insighttimer_datetime_handles_am_and_pm() {
        let am = parse_insighttimer_datetime("10/15/2024 6:30:00 AM").unwrap();
        assert_eq!(am.to_string(), "2024-10-15 06:30:00");
        let pm = parse_insighttimer_datetime("10/15/2024 6:30:00 PM").unwrap();
        assert_eq!(pm.to_string(), "2024-10-15 18:30:00");
    }

    #[test]
    fn parse_insighttimer_datetime_handles_24_hour() {
        // Some InsightTimer exports are 24-hour without AM/PM.
        let dt = parse_insighttimer_datetime("04/20/2026 08:21:14").unwrap();
        assert_eq!(dt.to_string(), "2026-04-20 08:21:14");
        let evening = parse_insighttimer_datetime("04/20/2026 20:00:00").unwrap();
        assert_eq!(evening.to_string(), "2026-04-20 20:00:00");
    }

    #[test]
    fn parse_insighttimer_datetime_rejects_garbage() {
        assert_eq!(parse_insighttimer_datetime(""), None);
        assert_eq!(parse_insighttimer_datetime("not a date"), None);
        // ISO format is rejected — this parser is for InsightTimer's specific shape.
        assert_eq!(parse_insighttimer_datetime("2024-10-15T06:30:00"), None);
        // Month 13 is invalid in either format.
        assert_eq!(parse_insighttimer_datetime("13/01/2024 08:30:00"), None);
    }

    // ── parse_prep_secs ──────────────────────────────────────────────
    // Settings-table values for the Preparation-Time SpinRow round-trip
    // through this helper so the shell never has to think about garbage,
    // empty strings, or out-of-range values from a future hand-edit.

    #[test]
    fn parse_prep_secs_constants_have_expected_shape() {
        // Min / max bound a "settle in" silence — long enough to feel
        // intentional, short enough not to feel like a frozen UI.
        assert_eq!(PREP_SECS_MIN, 5);
        assert_eq!(PREP_SECS_MAX, 300);
        assert_eq!(PREP_SECS_DEFAULT, 30);
        // Default must lie in the allowed range. const block so the
        // check fires at compile time — a future edit that breaks the
        // invariant fails to build, not at test-run time.
        const { assert!(PREP_SECS_MIN <= PREP_SECS_DEFAULT && PREP_SECS_DEFAULT <= PREP_SECS_MAX); }
    }

    #[test]
    fn parse_prep_secs_passes_through_in_range() {
        assert_eq!(parse_prep_secs("5"), 5);
        assert_eq!(parse_prep_secs("30"), 30);
        assert_eq!(parse_prep_secs("60"), 60);
        assert_eq!(parse_prep_secs("300"), 300);
    }

    #[test]
    fn parse_prep_secs_clamps_below_min() {
        assert_eq!(parse_prep_secs("0"), PREP_SECS_MIN);
        assert_eq!(parse_prep_secs("4"), PREP_SECS_MIN);
    }

    #[test]
    fn parse_prep_secs_clamps_above_max() {
        assert_eq!(parse_prep_secs("301"), PREP_SECS_MAX);
        assert_eq!(parse_prep_secs("100000"), PREP_SECS_MAX);
    }

    #[test]
    fn parse_prep_secs_falls_back_to_default_on_garbage() {
        assert_eq!(parse_prep_secs(""), PREP_SECS_DEFAULT);
        assert_eq!(parse_prep_secs("garbage"), PREP_SECS_DEFAULT);
        // Negative — u32 parse fails, default kicks in.
        assert_eq!(parse_prep_secs("-5"), PREP_SECS_DEFAULT);
        // Stray decimals — u32 parse fails, default kicks in.
        assert_eq!(parse_prep_secs("30.0"), PREP_SECS_DEFAULT);
    }

    // ── prep_target_duration ─────────────────────────────────────────
    // Decides whether the timer should enter the Preparing state. The
    // shell calls this once at on_start; Some(d) → schedule prep,
    // None → skip prep and go straight to Running.

    #[test]
    fn prep_target_duration_returns_some_only_when_active_and_positive() {
        assert_eq!(
            prep_target_duration(true, 30),
            Some(Duration::from_secs(30))
        );
        assert_eq!(
            prep_target_duration(true, PREP_SECS_MIN),
            Some(Duration::from_secs(u64::from(PREP_SECS_MIN)))
        );
        assert_eq!(
            prep_target_duration(true, PREP_SECS_MAX),
            Some(Duration::from_secs(u64::from(PREP_SECS_MAX)))
        );
    }

    #[test]
    fn prep_target_duration_is_none_when_inactive() {
        // Switch off → no prep, regardless of seconds value.
        assert_eq!(prep_target_duration(false, 30), None);
        assert_eq!(prep_target_duration(false, 0), None);
    }

    #[test]
    fn prep_target_duration_is_none_when_zero_seconds() {
        // A 0-second prep is just "no prep" — don't bounce through
        // the Preparing state for an instant.
        assert_eq!(prep_target_duration(true, 0), None);
    }

    #[test]
    fn date_group_key_renders_local_yyyy_mm_dd() {
        // 2025-04-17 12:00 UTC will be 2025-04-17 in any tz between
        // -12 and +12 hours away. The test isn't strict on the
        // exact local day; it just checks the format.
        let key = date_group_key(1_744_891_200);
        // YYYY-MM-DD is 10 chars with dashes at fixed positions.
        assert_eq!(key.len(), 10);
        assert_eq!(&key[4..5], "-");
        assert_eq!(&key[7..8], "-");
    }

    #[test]
    fn time_of_day_follows_the_clock_format() {
        let k = |hour, minute| TimeOfDayKey { hour, minute };
        assert_eq!(k(0, 5).text(&ClockFormat::H24), "00:05");
        assert_eq!(k(14, 5).text(&ClockFormat::H24), "14:05");
        let h12 = ClockFormat::H12 { am: "AM".into(), pm: "PM".into(), marker: MarkerAt::After };
        assert_eq!(k(0, 5).text(&h12), "12:05 AM");
        assert_eq!(k(11, 59).text(&h12), "11:59 AM");
        assert_eq!(k(12, 0).text(&h12), "12:00 PM");
        assert_eq!(k(14, 5).text(&h12), "2:05 PM");
        assert_eq!(k(23, 45).text(&h12), "11:45 PM");
    }

    #[test]
    fn the_marker_goes_where_the_language_puts_it() {
        assert_eq!(MarkerAt::from_pattern("%I:%M:%S %p", "%p"), MarkerAt::After);
        assert_eq!(MarkerAt::from_pattern("", "%p"), MarkerAt::After);
        assert_eq!(MarkerAt::from_pattern("%p %I时%M分%S秒", "%p"), MarkerAt::Before);
        assert_eq!(MarkerAt::from_pattern("h:mm a", "a"), MarkerAt::After);
        assert_eq!(MarkerAt::from_pattern("a h:mm", "a"), MarkerAt::Before);
        assert_eq!(MarkerAt::from_pattern("ah:mm", "a"), MarkerAt::BeforeTight);
        assert_eq!(MarkerAt::from_pattern("a\u{202f}h:mm", "a"), MarkerAt::Before);
        let at = |marker, am: &str, pm: &str| TimeOfDayKey { hour: 14, minute: 5 }.text(&ClockFormat::H12 { am: am.into(), pm: pm.into(), marker });
        assert_eq!(at(MarkerAt::After, "AM", "PM"), "2:05 PM");
        assert_eq!(at(MarkerAt::Before, "오전", "오후"), "오후 2:05");
        assert_eq!(at(MarkerAt::BeforeTight, "上午", "下午"), "下午2:05");
        // A locale without markers (German) shows AM and PM.
        assert_eq!(TimeOfDayKey { hour: 14, minute: 5 }.text(&ClockFormat::twelve_hour("", "", MarkerAt::After)), "2:05 PM");
        assert_eq!(ClockFormat::twelve_hour("上午", "下午", MarkerAt::BeforeTight), ClockFormat::H12 { am: "上午".into(), pm: "下午".into(), marker: MarkerAt::BeforeTight });
    }


    #[test]
    fn the_hour_field_reads_and_types_in_the_clock_format() {
        let h12 = ClockFormat::twelve_hour("AM", "PM", MarkerAt::After);
        let texts: Vec<String> = [0, 1, 11, 12, 13, 14, 23].iter().map(|&h| h12.hour_text(h)).collect();
        assert_eq!(texts, ["12 AM", "1 AM", "11 AM", "12 PM", "1 PM", "2 PM", "11 PM"]);
        assert_eq!(ClockFormat::twelve_hour("上午", "下午", MarkerAt::BeforeTight).hour_text(14), "下午2");
        assert_eq!(ClockFormat::H24.hour_text(14), "14");
        // Every hour reads back as itself.
        for fmt in [h12.clone(), ClockFormat::H24] {
            for hour in 0..24 {
                assert_eq!(fmt.parse_hour(&fmt.hour_text(hour), 0), Some(hour));
            }
        }
        // Typed: a marker in any case, or a bare number in the current half.
        assert_eq!(h12.parse_hour("2 pm", 9), Some(14));
        assert_eq!(h12.parse_hour("12am", 15), Some(0));
        assert_eq!(h12.parse_hour("2", 15), Some(14));
        assert_eq!(h12.parse_hour("2", 9), Some(2));
        assert_eq!(h12.parse_hour("12", 15), Some(12));
        assert_eq!(h12.parse_hour("12", 9), Some(0));
        assert_eq!(h12.parse_hour("14", 9), Some(14), "a 24-hour number still works");
        assert_eq!(h12.parse_hour("noon", 9), None);
        assert_eq!(h12.parse_hour("13 PM", 9), None);
        assert_eq!(ClockFormat::H24.parse_hour("7", 15), Some(7));
        assert_eq!(ClockFormat::H24.parse_hour("24", 15), None);
    }

    #[test]
    fn date_group_kind_classifies_today_yesterday_and_other() {
        // Pin a reference moment: 2025-04-17 12:00 UTC. Build the
        // expected unix offsets by working in seconds.
        let now_unix = 1_744_891_200_i64;
        let day = 86_400_i64;
        // Same instant → Today.
        assert_eq!(date_group_kind(now_unix, now_unix), DateGroupKey::Today);
        // ~12 hours ago might be the same local day or yesterday
        // depending on test machine TZ; either is fine.
        let result_12h = date_group_kind(now_unix - 12 * 3600, now_unix);
        assert!(matches!(result_12h, DateGroupKey::Today | DateGroupKey::Yesterday));
        // Two days ago → SameYearOther (April still).
        assert_eq!(
            date_group_kind(now_unix - 2 * day, now_unix),
            DateGroupKey::SameYearOther,
        );
        // ~400 days ago → EarlierYearOther (crosses calendar year).
        assert_eq!(
            date_group_kind(now_unix - 400 * day, now_unix),
            DateGroupKey::EarlierYearOther,
        );
    }
}
