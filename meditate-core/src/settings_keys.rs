//! Per-mode setting-table key dispatchers.
//!
//! Every shell stores its UI state in the same `settings` table
//! (key/value rows). For knobs that exist *per mode* (signal-mode,
//! keep-screen-awake, stopwatch toggle, label active, default label
//! UUID), the key string is a function of the mode. Keeping these in
//! one place means the GTK shell, the Android shell, and any future
//! shell read and write to the same rows.
//!
//! All functions take `SessionMode` (the canonical mode enum) and
//! return a stable `&'static str` key. The keys are wire format:
//! never edit one without a DB migration.

use crate::db::{Database, SessionMode, SignalMode};

/// Signal-mode override: which channels (sound / vibration / both /
/// neither) are allowed to fire for each mode. Per-bell signal_mode
/// AND-combines with this to decide whether a particular bell rings.
pub fn signal_mode_key_for_mode(mode: SessionMode) -> &'static str {
    match mode {
        SessionMode::Timer => "timer_signal_mode",
        SessionMode::Guided => "guided_signal_mode",
        SessionMode::BoxBreath => "boxbreath_signal_mode",
    }
}

/// Per-mode keep-screen-awake toggle. Each mode persists independently
/// because their session pacing differs (Timer counts down, Box Breath
/// runs at the user's chosen pace, Guided plays a file).
pub fn keep_screen_awake_key_for_mode(mode: SessionMode) -> &'static str {
    match mode {
        SessionMode::Timer => "timer_keep_screen_awake",
        SessionMode::Guided => "guided_keep_screen_awake",
        SessionMode::BoxBreath => "boxbreath_keep_screen_awake",
    }
}

/// Per-mode Auto-Finish: a countdown saves itself at its end.
pub fn auto_finish_key_for_mode(mode: SessionMode) -> &'static str {
    match mode {
        SessionMode::Timer => "timer_auto_finish",
        SessionMode::Guided => "guided_auto_finish",
        SessionMode::BoxBreath => "boxbreath_auto_finish",
    }
}

pub fn auto_finish_from_db(db: &Database, mode: SessionMode) -> bool {
    read_bool(db, auto_finish_key_for_mode(mode), false)
}

/// Per-mode End Bell config (2026-07-17, was one flat key set
/// shared across modes in both shells — a design bug: a guided
/// track and a Timer session should be able to want different end
/// chimes). Four keys per mode; no fallback to the dead flat
/// `end_bell_*` keys (pre-publication no-compat policy — reconfigure
/// once per mode).
pub fn end_bell_active_key_for_mode(mode: SessionMode) -> &'static str {
    match mode {
        SessionMode::Timer => "timer_end_bell_active",
        SessionMode::Guided => "guided_end_bell_active",
        SessionMode::BoxBreath => "boxbreath_end_bell_active",
    }
}

/// Per-mode End Bell sound uuid (see `end_bell_active_key_for_mode`).
pub fn end_bell_sound_key_for_mode(mode: SessionMode) -> &'static str {
    match mode {
        SessionMode::Timer => "timer_end_bell_sound",
        SessionMode::Guided => "guided_end_bell_sound",
        SessionMode::BoxBreath => "boxbreath_end_bell_sound",
    }
}

/// Per-mode End Bell vibration-pattern uuid.
pub fn end_bell_pattern_key_for_mode(mode: SessionMode) -> &'static str {
    match mode {
        SessionMode::Timer => "timer_end_bell_pattern",
        SessionMode::Guided => "guided_end_bell_pattern",
        SessionMode::BoxBreath => "boxbreath_end_bell_pattern",
    }
}

/// Per-mode End Bell volume, in percent (`crate::bell_volume`).
pub fn end_bell_volume_key_for_mode(mode: SessionMode) -> &'static str {
    match mode {
        SessionMode::Timer => "timer_end_bell_volume",
        SessionMode::Guided => "guided_end_bell_volume",
        SessionMode::BoxBreath => "boxbreath_end_bell_volume",
    }
}

/// Starting Bell volume, in percent (`crate::bell_volume`). The
/// starting bell is Timer-only, so one key.
pub const STARTING_BELL_VOLUME_KEY: &str = "starting_bell_volume";

/// The Starting Bell's switch, sound, pattern and type (Timer only).
pub const STARTING_BELL_ACTIVE_KEY: &str = "starting_bell_active";
pub const STARTING_BELL_SOUND_KEY: &str = "starting_bell_sound";
pub const STARTING_BELL_PATTERN_KEY: &str = "starting_bell_pattern";
pub const STARTING_BELL_SIGNAL_MODE_KEY: &str = "starting_bell_signal_mode";

/// The Timer's interval-bell master switch.
pub const INTERVAL_BELLS_ACTIVE_KEY: &str = "interval_bells_active";

/// Box Breath's phase-cue master switch.
pub const BOXBREATH_CUES_ACTIVE_KEY: &str = "boxbreath_cues_active";

/// Per-mode End Bell type (sound / vibration / both).
pub fn end_bell_signal_mode_key_for_mode(mode: SessionMode) -> &'static str {
    match mode {
        SessionMode::Timer => "timer_end_bell_signal_mode",
        SessionMode::Guided => "guided_end_bell_signal_mode",
        SessionMode::BoxBreath => "boxbreath_end_bell_signal_mode",
    }
}

/// Per-mode stopwatch-active toggle. Each mode has its own stopwatch
/// concept (Timer counts up; Box Breath runs without a target;
/// Guided plays without an auto-end-bell at file EOS), so they don't
/// share a flag.
pub fn stopwatch_key_for_mode(mode: SessionMode) -> &'static str {
    match mode {
        SessionMode::Timer => "timer_stopwatch_active",
        SessionMode::Guided => "guided_stopwatch_active",
        SessionMode::BoxBreath => "boxbreath_stopwatch_active",
    }
}

/// `mode`'s Stopwatch Mode switch; off when never set or unreadable.
pub fn stopwatch_from_db(db: &Database, mode: SessionMode) -> bool {
    read_bool(db, stopwatch_key_for_mode(mode), false)
}

/// Per-mode "label expander on/off" toggle.
pub fn label_active_key_for_mode(mode: SessionMode) -> &'static str {
    match mode {
        SessionMode::Timer => "label_active_timer",
        SessionMode::BoxBreath => "label_active_breathing",
        SessionMode::Guided => "label_active_guided",
    }
}

/// Per-mode persisted-label-choice key. Stores the UUID of the label
/// the user last picked in this mode.
pub fn label_uuid_key_for_mode(mode: SessionMode) -> &'static str {
    match mode {
        SessionMode::Timer => "default_label_uuid_timer",
        SessionMode::BoxBreath => "default_label_uuid_breathing",
        SessionMode::Guided => "default_label_uuid_guided",
    }
}

/// Default-label UUID for each mode — the seeded row a freshly opened
/// app falls back to when no per-mode choice has been persisted yet.
/// Resolves through the bundled UUIDs in `crate::seeds`.
pub fn default_label_uuid_for_mode(mode: SessionMode) -> &'static str {
    use crate::seeds::{
        DEFAULT_BREATHING_LABEL_UUID, DEFAULT_GUIDED_LABEL_UUID, DEFAULT_TIMER_LABEL_UUID,
    };
    match mode {
        SessionMode::Timer => DEFAULT_TIMER_LABEL_UUID,
        SessionMode::BoxBreath => DEFAULT_BREATHING_LABEL_UUID,
        SessionMode::Guided => DEFAULT_GUIDED_LABEL_UUID,
    }
}

/// Settings-row boolean parse. Every boolean-valued settings row is
/// stored as the literal string "true" or "false" (see the wider
/// project convention; the `settings` table has no type info). Anything
/// other than "true" reads as false — matches the existing per-call
/// `db.get_setting(k, "false") == "true"` idiom.
pub fn parse_bool(s: &str) -> bool {
    s == "true"
}

/// Settings-row boolean render. Inverse of `parse_bool`; the literal
/// strings the `settings` table stores.
pub fn format_bool(b: bool) -> &'static str {
    if b { "true" } else { "false" }
}

/// Read a boolean settings row, falling back to `default` when the
/// row is missing OR the stored value doesn't parse as `"true"`.
/// Collapses the inline `db.get_setting(k, …) → ok → parse_bool →
/// unwrap_or(default)` chain that recurs in every shell on every
/// per-mode toggle, master-feature toggle, and screen-awake flag.
/// The `default`-as-fallback-string handling stays inside the helper
/// so callers only express their domain default.
pub fn read_bool(db: &Database, key: &str, default: bool) -> bool {
    try_read_bool(db, key, default).unwrap_or(default)
}

/// `read_bool` that passes a failed read on.
pub fn try_read_bool(db: &Database, key: &str, default: bool) -> crate::db::Result<bool> {
    db.get_setting(key, format_bool(default)).map(|v| parse_bool(&v))
}

/// Read a string settings row, falling back to `default` when the
/// row is missing. Sibling of `read_bool` for `String`-shaped values
/// (sound UUIDs, vibration-pattern UUIDs, etc.).
pub fn read_str(db: &Database, key: &str, default: &str) -> String {
    db.get_setting(key, default).unwrap_or_else(|_| default.to_string())
}

/// Read a `SignalMode` settings row, falling back to `default` when
/// the row is missing or carries a string that doesn't parse as one
/// of the known variants. The `default.as_db_str()` is passed as the
/// `get_setting` fallback so a fresh DB doesn't perturb the
/// canonical default value at the get_setting level either.
pub fn read_signal_mode(db: &Database, key: &str, default: SignalMode) -> SignalMode {
    try_read_signal_mode(db, key, default).unwrap_or(default)
}

/// `read_signal_mode` that passes a failed read on.
pub fn try_read_signal_mode(db: &Database, key: &str, default: SignalMode) -> crate::db::Result<SignalMode> {
    Ok(SignalMode::from_db_str(&db.get_setting(key, default.as_db_str())?).unwrap_or(default))
}

/// Read a `u32` settings row, falling back to `default` when the
/// row is missing or the stored value isn't a parseable u32.
pub fn read_u32(db: &Database, key: &str, default: u32) -> u32 {
    try_read_u32(db, key, default).unwrap_or(default)
}

/// `read_u32` that passes a failed read on.
pub fn try_read_u32(db: &Database, key: &str, default: u32) -> crate::db::Result<u32> {
    db.get_setting(key, &default.to_string()).map(|v| v.parse::<u32>().unwrap_or(default))
}

/// Per-mode keep-screen-awake reader. Shell calls this on visit
/// (sync the switch UI) and at session start (decide whether to
/// hold the idle-inhibit cookie). Two callsites in the gtk shell
/// today; Android will have its own pair.
pub fn keep_screen_awake_from_db(db: &Database, mode: SessionMode) -> bool {
    read_bool(db, keep_screen_awake_key_for_mode(mode), false)
}

/// Timer mode's countdown length, kept across launches and synced.
pub fn timer_session_secs_from_db(db: &Database) -> u32 {
    read_u32(db, "timer_session_secs", crate::session::TIMER_DEFAULT_SECS)
}

pub fn set_timer_session_secs(db: &Database, secs: u32) -> crate::db::Result<()> {
    db.set_setting("timer_session_secs", &secs.to_string())
}

/// Box Breath's phase pattern and session length, clamped so a value
/// out of range (from sync or an old version) still loads cleanly.
pub fn breathing_from_db(db: &Database) -> (crate::breath::BreathPattern, u32) {
    try_breathing_from_db(db).unwrap_or_else(|_| {
        (crate::breath::BreathPattern::box_breath(), crate::session::BREATHING_DEFAULT_SECS)
    })
}

/// `breathing_from_db` that passes a failed read on.
pub fn try_breathing_from_db(db: &Database) -> crate::db::Result<(crate::breath::BreathPattern, u32)> {
    let pattern = crate::breath::BreathPattern::clamp_from_raw(
        try_read_u32(db, "breathing_in", 4)?,
        try_read_u32(db, "breathing_hold_in", 4)?,
        try_read_u32(db, "breathing_out", 4)?,
        try_read_u32(db, "breathing_hold_out", 4)?,
    );
    let secs = try_read_u32(db, "breathing_session_secs", crate::session::BREATHING_DEFAULT_SECS)?;
    Ok((pattern, crate::breath::clamp_session_secs(secs)))
}

/// Change Box Breath's pattern or length as `edit` says, on the values
/// as stored now, in one write; nothing is written, and no lock taken,
/// when they stay as they were. The result is kept in range. A failed
/// read writes nothing. Gives what is stored.
pub fn edit_breathing(
    db: &Database,
    edit: impl Fn(&mut crate::breath::BreathPattern, &mut u32),
) -> crate::db::Result<(crate::breath::BreathPattern, u32)> {
    let edited = |(mut p, mut secs): (crate::breath::BreathPattern, u32)| {
        edit(&mut p, &mut secs);
        (crate::breath::BreathPattern::clamp_from_raw(p.in_secs, p.hold_in, p.out_secs, p.hold_out), crate::breath::clamp_session_secs(secs))
    };
    // Nothing to change: a read, no lock (a step at a limit, the same length).
    let stored = try_breathing_from_db(db)?;
    if edited(stored) == stored {
        return Ok(stored);
    }
    // Read again under the lock: a sync may have landed in between.
    let tx = db.tx()?;
    let stored = try_breathing_from_db(db)?;
    let next = edited(stored);
    if next != stored {
        set_breathing(db, next.0, next.1)?;
    }
    tx.commit()?;
    Ok(next)
}

pub fn set_breathing(
    db: &Database,
    pattern: crate::breath::BreathPattern,
    secs: u32,
) -> crate::db::Result<()> {
    // All five or none: a mixed pattern would reach every device.
    let tx = db.tx()?;
    db.set_setting("breathing_in", &pattern.in_secs.to_string())?;
    db.set_setting("breathing_hold_in", &pattern.hold_in.to_string())?;
    db.set_setting("breathing_out", &pattern.out_secs.to_string())?;
    db.set_setting("breathing_hold_out", &pattern.hold_out.to_string())?;
    db.set_setting("breathing_session_secs", &secs.to_string())?;
    tx.commit()
}

/// Android plays every bell as an alarm instead of as media (#10): on
/// the speaker and in headphones at once, which rings on every device.
/// Off until set: as media, only in connected headphones, else on the
/// speaker.
pub const BELLS_AS_ALARM_KEY: &str = "bells_as_alarm";

pub fn bells_as_alarm_from_db(db: &Database) -> bool {
    read_bool(db, BELLS_AS_ALARM_KEY, false)
}

/// Bluetooth wake-up lead-in (Preferences): a soft noise before each
/// bell on a Bluetooth output wakes the device first. Off until set.
pub const BLUETOOTH_WAKE_LEAD_IN_KEY: &str = "bluetooth_wake_lead_in";
/// The lead-in's length in ms, 100 to 5000 in steps of 10; 100 until set.
pub const BLUETOOTH_WAKE_LEAD_IN_MS_KEY: &str = "bluetooth_wake_lead_in_ms";

pub fn bluetooth_wake_lead_in_from_db(db: &Database) -> bool {
    read_bool(db, BLUETOOTH_WAKE_LEAD_IN_KEY, false)
}

pub fn bluetooth_wake_lead_in_ms_from_db(db: &Database) -> u32 {
    lead_in_ms(f64::from(read_u32(db, BLUETOOTH_WAKE_LEAD_IN_MS_KEY, 100)) / 1000.0)
}

/// The lead-in a bell plays: its length in ms while it is on, else none.
pub fn bluetooth_wake_lead_in(db: &Database) -> Option<u32> {
    bluetooth_wake_lead_in_from_db(db).then(|| bluetooth_wake_lead_in_ms_from_db(db))
}

/// Switch the lead-in on or off.
pub fn write_bluetooth_wake_lead_in(db: &Database, on: bool) -> crate::db::Result<()> {
    db.set_setting(BLUETOOTH_WAKE_LEAD_IN_KEY, format_bool(on))
}

/// Store the lead-in's length as typed or stepped, in seconds
/// (`lead_in_ms` clamps and rounds it).
pub fn write_bluetooth_wake_lead_in_secs(db: &Database, secs: f64) -> crate::db::Result<()> {
    db.set_setting(BLUETOOTH_WAKE_LEAD_IN_MS_KEY, &lead_in_ms(secs).to_string())
}

/// Void-Controls (Android, Experimental, #17): turning the phone over
/// pauses and resumes, shaking it saves. Off until set.
pub const VOID_CONTROLS_KEY: &str = "void_controls";

pub fn void_controls_from_db(db: &Database) -> bool {
    read_bool(db, VOID_CONTROLS_KEY, false)
}

/// The stored length for `secs` as typed or stepped: clamped to 0.10 to
/// 5.00 s and rounded half up to 10 ms.
pub fn lead_in_ms(secs: f64) -> u32 {
    // A NaN from a bad field would pass `clamp` and cast to 0.
    let ms = if secs.is_nan() { 100 } else { (secs * 1000.0).round().clamp(f64::from(crate::lead_in::MIN_MS), f64::from(crate::lead_in::MAX_MS)) as u32 };
    (ms + 5) / 10 * 10
}

/// The mode open last, per device (`sync_state`, never synced): the app
/// opens in it at the next start. Timer until set.
const LAST_MODE_KEY: &str = "last_mode";

pub fn last_mode_from_db(db: &Database) -> SessionMode {
    db.get_sync_state(LAST_MODE_KEY, "")
        .ok()
        .and_then(|s| SessionMode::from_db_str(&s))
        .unwrap_or(SessionMode::Timer)
}

pub fn set_last_mode(db: &Database, mode: SessionMode) -> crate::db::Result<()> {
    // Called on every mode switch; only a change writes.
    if db.get_sync_state(LAST_MODE_KEY, "")? == mode.as_db_str() {
        return Ok(());
    }
    db.set_sync_state(LAST_MODE_KEY, mode.as_db_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setting_events(db: &Database) -> usize {
        db.pending_events().unwrap().into_iter().filter(|(_, e)| e.kind == "setting_changed").count()
    }

    #[test]
    fn the_last_mode_comes_back_after_a_restart() {
        let db = Database::open_in_memory().unwrap();
        set_last_mode(&db, SessionMode::BoxBreath).unwrap();
        assert_eq!(last_mode_from_db(&db), SessionMode::BoxBreath);
        set_last_mode(&db, SessionMode::Guided).unwrap();
        assert_eq!(last_mode_from_db(&db), SessionMode::Guided);
    }

    #[test]
    fn the_last_mode_stays_on_its_device() {
        let db = Database::open_in_memory().unwrap();
        let before = setting_events(&db);
        set_last_mode(&db, SessionMode::Guided).unwrap();
        assert_eq!(setting_events(&db), before, "nothing to sync");
        assert_eq!(db.get_setting("last_mode", "none").unwrap(), "none");
    }

    #[test]
    fn the_app_opens_in_timer_with_nothing_remembered() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(last_mode_from_db(&db), SessionMode::Timer);
        db.set_sync_state("last_mode", "nonsense").unwrap();
        assert_eq!(last_mode_from_db(&db), SessionMode::Timer);
    }

    #[test]
    fn void_controls_are_off_until_set() {
        let db = Database::open_in_memory().unwrap();
        assert!(!void_controls_from_db(&db));
        db.set_setting("void_controls", "true").unwrap();
        assert!(void_controls_from_db(&db));
    }

    #[test]
    fn the_lead_in_is_off_and_a_tenth_of_a_second_until_set() {
        let db = Database::open_in_memory().unwrap();
        assert!(!bluetooth_wake_lead_in_from_db(&db));
        assert_eq!(bluetooth_wake_lead_in_ms_from_db(&db), 100);
        assert_eq!(bluetooth_wake_lead_in(&db), None, "what a bell plays: nothing while off");
        write_bluetooth_wake_lead_in(&db, true).unwrap();
        assert_eq!(db.get_setting("bluetooth_wake_lead_in", "").unwrap(), "true");
        assert!(bluetooth_wake_lead_in_from_db(&db));
        assert_eq!(bluetooth_wake_lead_in(&db), Some(100));
        // Both apps write the length as typed or stepped, in seconds.
        write_bluetooth_wake_lead_in_secs(&db, 1.235).unwrap();
        assert_eq!(db.get_setting("bluetooth_wake_lead_in_ms", "").unwrap(), "1240");
        write_bluetooth_wake_lead_in_secs(&db, 7.0).unwrap();
        assert_eq!(db.get_setting("bluetooth_wake_lead_in_ms", "").unwrap(), "5000");
        assert_eq!(lead_in_ms(1.234), 1230);
        assert_eq!(lead_in_ms(1.235), 1240);
        assert_eq!(lead_in_ms(0.05), 100);
        assert_eq!(lead_in_ms(7.0), 5000);
        assert_eq!(lead_in_ms(f64::NAN), 100);
        db.set_setting("bluetooth_wake_lead_in_ms", "1230").unwrap();
        assert_eq!(bluetooth_wake_lead_in_ms_from_db(&db), 1230);
        db.set_setting("bluetooth_wake_lead_in_ms", "9000").unwrap();
        assert_eq!(bluetooth_wake_lead_in_ms_from_db(&db), 5000, "a synced value out of range");
        db.set_setting("bluetooth_wake_lead_in_ms", "abc").unwrap();
        assert_eq!(bluetooth_wake_lead_in_ms_from_db(&db), 100);
        // The first attempt's key, maybe still in synced data, is not read.
        let fresh = Database::open_in_memory().unwrap();
        fresh.set_setting("bluetooth_lead_in", "true").unwrap();
        assert!(!bluetooth_wake_lead_in_from_db(&fresh));
    }

    #[test]
    fn bells_play_as_an_alarm_once_turned_on() {
        let db = Database::open_in_memory().unwrap();
        assert!(!bells_as_alarm_from_db(&db), "media until set");
        db.set_setting("bells_as_alarm", "true").unwrap();
        assert!(bells_as_alarm_from_db(&db));
        db.set_setting("bells_as_alarm", "yes please").unwrap();
        assert!(!bells_as_alarm_from_db(&db), "text that isn't a bool is media");
        db.set_setting("bells_as_alarm", "false").unwrap();
        assert!(!bells_as_alarm_from_db(&db));
    }

    /// The whole point of these dispatchers is that no two modes
    /// share a key — otherwise the per-mode toggles would leak into
    /// each other (e.g. a stopwatch flip in Timer would also flip the
    /// Guided stopwatch).
    fn assert_three_distinct(keys: [&str; 3]) {
        assert_ne!(keys[0], keys[1], "Timer and the second mode share key");
        assert_ne!(keys[0], keys[2], "Timer and the third mode share key");
        assert_ne!(keys[1], keys[2], "second and third modes share key");
    }

    #[test]
    fn signal_mode_keys_are_distinct_per_mode() {
        assert_three_distinct([
            signal_mode_key_for_mode(SessionMode::Timer),
            signal_mode_key_for_mode(SessionMode::Guided),
            signal_mode_key_for_mode(SessionMode::BoxBreath),
        ]);
    }

    #[test]
    fn end_bell_keys_are_distinct_per_mode_and_per_field() {
        // 15 keys total (5 fields × 3 modes) — all must be unique,
        // and none may collide with the dead flat `end_bell_*`
        // keys (which would silently resurrect the shared-config
        // bug for one mode).
        let keys: Vec<&str> = [SessionMode::Timer, SessionMode::Guided, SessionMode::BoxBreath]
            .into_iter()
            .flat_map(|m| {
                [
                    end_bell_active_key_for_mode(m),
                    end_bell_sound_key_for_mode(m),
                    end_bell_pattern_key_for_mode(m),
                    end_bell_signal_mode_key_for_mode(m),
                    end_bell_volume_key_for_mode(m),
                ]
            })
            .collect();
        let unique: std::collections::HashSet<&&str> = keys.iter().collect();
        assert_eq!(unique.len(), 15, "every mode+field key must be unique");
        assert!(!keys.contains(&STARTING_BELL_VOLUME_KEY));
        for dead in ["end_bell_active", "end_bell_sound", "end_bell_pattern", "end_bell_signal_mode"] {
            assert!(!keys.contains(&dead), "must not reuse dead flat key {dead}");
        }
    }

    #[test]
    fn keep_screen_awake_keys_are_distinct_per_mode() {
        assert_three_distinct([
            keep_screen_awake_key_for_mode(SessionMode::Timer),
            keep_screen_awake_key_for_mode(SessionMode::Guided),
            keep_screen_awake_key_for_mode(SessionMode::BoxBreath),
        ]);
    }

    #[test]
    fn auto_finish_is_remembered_per_mode() {
        let db = Database::open_in_memory().unwrap();
        assert!(!auto_finish_from_db(&db, SessionMode::Timer), "off by default");
        db.set_setting("timer_auto_finish", "true").unwrap();
        assert!(auto_finish_from_db(&db, SessionMode::Timer));
        assert!(!auto_finish_from_db(&db, SessionMode::Guided));
        assert!(!auto_finish_from_db(&db, SessionMode::BoxBreath));
        let shape = crate::session::SessionShape::TimerCountdown { target_secs: 600 };
        assert!(crate::session::SessionSettings::from_db(&db, shape).auto_finish, "a session starts with it");
    }

    #[test]
    fn stopwatch_keys_are_distinct_per_mode() {
        assert_three_distinct([
            stopwatch_key_for_mode(SessionMode::Timer),
            stopwatch_key_for_mode(SessionMode::Guided),
            stopwatch_key_for_mode(SessionMode::BoxBreath),
        ]);
    }

    #[test]
    fn label_active_keys_are_distinct_per_mode() {
        assert_three_distinct([
            label_active_key_for_mode(SessionMode::Timer),
            label_active_key_for_mode(SessionMode::Guided),
            label_active_key_for_mode(SessionMode::BoxBreath),
        ]);
    }

    #[test]
    fn parse_bool_only_true_returns_true() {
        assert!(parse_bool("true"));
        assert!(!parse_bool("false"));
        assert!(!parse_bool(""));
        assert!(!parse_bool("True"));
        assert!(!parse_bool("1"));
    }

    #[test]
    fn format_bool_round_trips_through_parse_bool() {
        assert!(parse_bool(format_bool(true)));
        assert!(!parse_bool(format_bool(false)));
    }

    #[test]
    fn stopwatch_from_db_reads_each_mode() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("guided_stopwatch_active", "true").unwrap();
        assert!(!stopwatch_from_db(&db, SessionMode::Timer), "never set: off");
        assert!(stopwatch_from_db(&db, SessionMode::Guided));
        assert!(!stopwatch_from_db(&db, SessionMode::BoxBreath));
    }

    #[test]
    fn read_bool_returns_default_when_key_missing() {
        let db = Database::open_in_memory().unwrap();
        assert!(read_bool(&db, "absent", true));
        assert!(!read_bool(&db, "absent", false));
    }

    #[test]
    fn read_bool_reads_persisted_value() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("flag", "true").unwrap();
        assert!(read_bool(&db, "flag", false));
        db.set_setting("flag", "false").unwrap();
        assert!(!read_bool(&db, "flag", true));
    }

    #[test]
    fn read_str_returns_default_when_key_missing() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(read_str(&db, "absent", "fallback"), "fallback");
    }

    #[test]
    fn read_str_reads_persisted_value() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("k", "stored").unwrap();
        assert_eq!(read_str(&db, "k", "default"), "stored");
    }

    #[test]
    fn read_signal_mode_returns_default_when_key_missing() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(read_signal_mode(&db, "absent", SignalMode::Both), SignalMode::Both);
    }

    #[test]
    fn read_signal_mode_returns_default_on_unrecognised_value() {
        // Defensive: a corrupted row or a string from a future build
        // that adds variants should fall back, not panic.
        let db = Database::open_in_memory().unwrap();
        db.set_setting("k", "future_variant").unwrap();
        assert_eq!(read_signal_mode(&db, "k", SignalMode::Sound), SignalMode::Sound);
    }

    #[test]
    fn read_signal_mode_reads_every_known_variant() {
        let db = Database::open_in_memory().unwrap();
        for variant in [SignalMode::Sound, SignalMode::Vibration, SignalMode::Both] {
            db.set_setting("k", variant.as_db_str()).unwrap();
            assert_eq!(read_signal_mode(&db, "k", SignalMode::Both), variant);
        }
    }

    #[test]
    fn read_u32_returns_default_when_key_missing() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(read_u32(&db, "absent", 600), 600);
    }

    #[test]
    fn read_u32_returns_default_on_unparseable_value() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("k", "not_a_number").unwrap();
        assert_eq!(read_u32(&db, "k", 42), 42);
        // Negative input doesn't parse as u32 either.
        db.set_setting("k", "-7").unwrap();
        assert_eq!(read_u32(&db, "k", 42), 42);
    }

    #[test]
    fn read_u32_reads_persisted_value() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("k", "1234").unwrap();
        assert_eq!(read_u32(&db, "k", 0), 1234);
    }

    #[test]
    fn session_timing_defaults_when_nothing_is_stored() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(timer_session_secs_from_db(&db), crate::session::TIMER_DEFAULT_SECS);
        assert_eq!(
            breathing_from_db(&db),
            (crate::breath::BreathPattern::box_breath(), crate::session::BREATHING_DEFAULT_SECS),
        );
    }

    #[test]
    fn session_timing_round_trips_under_the_synced_keys() {
        let db = Database::open_in_memory().unwrap();
        set_timer_session_secs(&db, 1500).unwrap();
        let p = crate::breath::BreathPattern::clamp_from_raw(5, 2, 7, 0);
        set_breathing(&db, p, 900).unwrap();
        assert_eq!(timer_session_secs_from_db(&db), 1500);
        assert_eq!(breathing_from_db(&db), (p, 900));
        // Peers on 26.10.1 read these exact keys.
        for (k, v) in [("timer_session_secs", "1500"), ("breathing_in", "5"), ("breathing_hold_in", "2"),
            ("breathing_out", "7"), ("breathing_hold_out", "0"), ("breathing_session_secs", "900")] {
            assert_eq!(db.get_setting(k, "").unwrap(), v, "{k}");
        }
    }

    #[test]
    fn stored_breathing_values_out_of_range_are_clamped() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("breathing_session_secs", "5").unwrap();
        db.set_setting("breathing_in", "99").unwrap();
        let (p, secs) = breathing_from_db(&db);
        assert_eq!(secs, crate::breath::SESSION_MIN_SECS);
        assert_eq!(p, crate::breath::BreathPattern::clamp_from_raw(99, 4, 4, 4));
    }

    #[test]
    fn keep_screen_awake_from_db_defaults_off_for_every_mode() {
        let db = Database::open_in_memory().unwrap();
        assert!(!keep_screen_awake_from_db(&db, SessionMode::Timer));
        assert!(!keep_screen_awake_from_db(&db, SessionMode::Guided));
        assert!(!keep_screen_awake_from_db(&db, SessionMode::BoxBreath));
    }

    #[test]
    fn keep_screen_awake_from_db_reflects_per_mode_persistence() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting(keep_screen_awake_key_for_mode(SessionMode::Timer), "true").unwrap();
        assert!(keep_screen_awake_from_db(&db, SessionMode::Timer));
        assert!(!keep_screen_awake_from_db(&db, SessionMode::Guided));
    }

    #[test]
    fn label_uuid_keys_are_distinct_per_mode() {
        assert_three_distinct([
            label_uuid_key_for_mode(SessionMode::Timer),
            label_uuid_key_for_mode(SessionMode::Guided),
            label_uuid_key_for_mode(SessionMode::BoxBreath),
        ]);
    }

    /// Different knobs must NOT share a key family — e.g. the
    /// stopwatch and signal-mode keys for Timer must not be the same
    /// string. Defends against a copy-paste bug that would have one
    /// toggle silently shadow another.
    #[test]
    fn knob_families_do_not_collide_within_a_mode() {
        let signal = signal_mode_key_for_mode(SessionMode::Timer);
        let awake = keep_screen_awake_key_for_mode(SessionMode::Timer);
        let stopwatch = stopwatch_key_for_mode(SessionMode::Timer);
        let label_active = label_active_key_for_mode(SessionMode::Timer);
        let label_uuid = label_uuid_key_for_mode(SessionMode::Timer);
        let all = [signal, awake, stopwatch, label_active, label_uuid];
        for i in 0..all.len() {
            for j in (i + 1)..all.len() {
                assert_ne!(all[i], all[j], "key collision within Timer mode");
            }
        }
    }

    #[test]
    fn default_label_uuid_for_mode_picks_per_mode_seed() {
        use crate::seeds::{
            DEFAULT_BREATHING_LABEL_UUID, DEFAULT_GUIDED_LABEL_UUID, DEFAULT_TIMER_LABEL_UUID,
        };
        assert_eq!(
            default_label_uuid_for_mode(SessionMode::Timer),
            DEFAULT_TIMER_LABEL_UUID
        );
        assert_eq!(
            default_label_uuid_for_mode(SessionMode::BoxBreath),
            DEFAULT_BREATHING_LABEL_UUID
        );
        assert_eq!(
            default_label_uuid_for_mode(SessionMode::Guided),
            DEFAULT_GUIDED_LABEL_UUID
        );
    }
    #[test]
    fn a_breath_edit_starts_from_the_stored_pattern() {
        use crate::breath::{BreathPattern, Phase};
        let db = Database::open_in_memory().unwrap();
        set_breathing(&db, BreathPattern::clamp_from_raw(5, 7, 8, 0), 600).unwrap();
        let before = crate::db::test_helpers::sent(&db);
        let stored = edit_breathing(&db, |p, _| *p = p.adjusted(Phase::In, 1).unwrap()).unwrap();
        assert_eq!(stored, (BreathPattern { in_secs: 6, hold_in: 7, out_secs: 8, hold_out: 0 }, 600));
        assert_eq!(db.get_setting("breathing_in", "").unwrap(), "6");
        assert_eq!(db.get_setting("breathing_hold_in", "").unwrap(), "7");
        assert_eq!(crate::db::test_helpers::sent(&db), before + 1, "only the inhale goes out");
        // The same length again writes nothing.
        edit_breathing(&db, |_, secs| *secs = 600).unwrap();
        assert_eq!(crate::db::test_helpers::sent(&db), before + 1);
        // A length below the minimum is stored as the minimum.
        assert_eq!(edit_breathing(&db, |_, secs| *secs = 0).unwrap().1, 60);
        assert_eq!(db.get_setting("breathing_session_secs", "").unwrap(), "60");
        // A phase below its minimum is stored as the minimum.
        assert_eq!(edit_breathing(&db, |p, _| p.in_secs = 0).unwrap().0.in_secs, 1);
    }

    #[test]
    fn a_breath_step_at_a_limit_takes_no_lock() {
        // + on a 20 s phase while a sync writes must neither wait nor
        // say "Save failed".
        use crate::breath::{BreathPattern, Phase};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("breath.db");
        let app = Database::open(&path).unwrap();
        set_breathing(&app, BreathPattern::clamp_from_raw(20, 4, 4, 4), 600).unwrap();
        let sync = Database::open(&path).unwrap();
        crate::db::test_helpers::sql(&sync, "BEGIN IMMEDIATE; INSERT INTO sync_state (key, value) VALUES ('busy', '1');");
        app.set_busy_timeout(std::time::Duration::ZERO).unwrap();
        edit_breathing(&app, |p, _| if let Some(n) = p.adjusted(Phase::In, 1) { *p = n; }).expect("nothing to write takes no lock");
        edit_breathing(&app, |_, secs| *secs = 600).expect("the same length takes no lock");
        crate::db::test_helpers::sql(&sync, "COMMIT;");
    }

    #[test]
    fn a_breath_edit_that_cannot_read_writes_nothing() {
        let db = Database::open_in_memory().unwrap();
        set_breathing(&db, crate::breath::BreathPattern::clamp_from_raw(5, 7, 8, 0), 600).unwrap();
        let before = crate::db::test_helpers::sent(&db);
        crate::db::test_helpers::sql(&db, "ALTER TABLE settings RENAME TO gone");
        assert!(edit_breathing(&db, |p, secs| { p.in_secs = 9; *secs = 900; }).is_err());
        crate::db::test_helpers::sql(&db, "ALTER TABLE gone RENAME TO settings");
        assert_eq!(db.get_setting("breathing_in", "").unwrap(), "5");
        assert_eq!(db.get_setting("breathing_session_secs", "").unwrap(), "600");
        assert_eq!(crate::db::test_helpers::sent(&db), before, "nothing goes to other devices");
    }

    #[test]
    fn a_breath_pattern_that_fails_halfway_stores_nothing() {
        let db = Database::open_in_memory().unwrap();
        set_breathing(&db, crate::breath::BreathPattern::clamp_from_raw(4, 4, 4, 4), 300).unwrap();
        let before = crate::db::test_helpers::sent(&db);
        crate::db::test_helpers::sql(&db,
            "CREATE TEMP TRIGGER full BEFORE UPDATE ON settings WHEN NEW.key = 'breathing_hold_out'
             BEGIN SELECT RAISE(ABORT, 'disk full'); END;");
        let pattern = crate::breath::BreathPattern::clamp_from_raw(5, 7, 8, 2);
        assert!(set_breathing(&db, pattern, 600).is_err());
        for (key, old) in [("breathing_in", "4"), ("breathing_hold_in", "4"), ("breathing_out", "4"), ("breathing_hold_out", "4"), ("breathing_session_secs", "300")] {
            assert_eq!(db.get_setting(key, "unset").unwrap(), old, "{key}");
        }
        assert_eq!(crate::db::test_helpers::sent(&db), before, "nothing goes to other devices");
    }
    #[test]
    fn an_unreadable_breath_pattern_is_an_error_not_the_default() {
        // "Save current setup" in Box Breath must not store 4-4-4-4
        // in place of a pattern it couldn't read (#291).
        let db = Database::open_in_memory().unwrap();
        crate::db::test_helpers::sql(&db, "ALTER TABLE settings RENAME TO gone");
        assert!(try_breathing_from_db(&db).is_err());
    }
}
