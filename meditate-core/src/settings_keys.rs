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

/// `mode`'s key out of a `[timer, guided, boxbreath]` triple.
fn by_mode(mode: SessionMode, [timer, guided, boxbreath]: [&'static str; 3]) -> &'static str {
    match mode {
        SessionMode::Timer => timer,
        SessionMode::Guided => guided,
        SessionMode::BoxBreath => boxbreath,
    }
}

/// Signal-mode override: which channels (sound / vibration / both /
/// neither) are allowed to fire for each mode. Per-bell signal_mode
/// AND-combines with this to decide whether a particular bell rings.
pub fn signal_mode_key_for_mode(mode: SessionMode) -> &'static str {
    by_mode(mode, ["timer_signal_mode", "guided_signal_mode", "boxbreath_signal_mode"])
}

/// Per-mode keep-screen-awake toggle. Each mode persists independently
/// because their session pacing differs (Timer counts down, Box Breath
/// runs at the user's chosen pace, Guided plays a file).
pub fn keep_screen_awake_key_for_mode(mode: SessionMode) -> &'static str {
    by_mode(mode, ["timer_keep_screen_awake", "guided_keep_screen_awake", "boxbreath_keep_screen_awake"])
}

/// Per-mode Do Not Disturb (phone only): the session turns the phone's on.
pub fn do_not_disturb_key_for_mode(mode: SessionMode) -> &'static str {
    by_mode(mode, ["timer_do_not_disturb", "guided_do_not_disturb", "boxbreath_do_not_disturb"])
}

pub fn do_not_disturb_from_db(db: &Database, mode: SessionMode) -> crate::db::Result<bool> {
    read_bool(db, do_not_disturb_key_for_mode(mode), false)
}

/// Per-mode Auto-Finish: a countdown saves itself at its end.
pub fn auto_finish_key_for_mode(mode: SessionMode) -> &'static str {
    by_mode(mode, ["timer_auto_finish", "guided_auto_finish", "boxbreath_auto_finish"])
}

pub fn auto_finish_from_db(db: &Database, mode: SessionMode) -> crate::db::Result<bool> {
    read_bool(db, auto_finish_key_for_mode(mode), false)
}

/// Per-mode End Bell config (2026-07-17, was one flat key set
/// shared across modes in both shells — a design bug: a guided
/// track and a Timer session should be able to want different end
/// chimes). Four keys per mode; no fallback to the dead flat
/// `end_bell_*` keys (pre-publication no-compat policy — reconfigure
/// once per mode).
pub fn end_bell_active_key_for_mode(mode: SessionMode) -> &'static str {
    by_mode(mode, ["timer_end_bell_active", "guided_end_bell_active", "boxbreath_end_bell_active"])
}

/// Per-mode End Bell sound uuid (see `end_bell_active_key_for_mode`).
pub fn end_bell_sound_key_for_mode(mode: SessionMode) -> &'static str {
    by_mode(mode, ["timer_end_bell_sound", "guided_end_bell_sound", "boxbreath_end_bell_sound"])
}

/// Per-mode End Bell vibration-pattern uuid.
pub fn end_bell_pattern_key_for_mode(mode: SessionMode) -> &'static str {
    by_mode(mode, ["timer_end_bell_pattern", "guided_end_bell_pattern", "boxbreath_end_bell_pattern"])
}

/// Per-mode End Bell volume, in percent (`crate::bell_volume`).
pub fn end_bell_volume_key_for_mode(mode: SessionMode) -> &'static str {
    by_mode(mode, ["timer_end_bell_volume", "guided_end_bell_volume", "boxbreath_end_bell_volume"])
}

/// Starting Bell volume, in percent (`crate::bell_volume`). The
/// starting bell is Timer-only, so one key.
pub const STARTING_BELL_VOLUME_KEY: &str = "starting_bell_volume";

/// The Starting Bell's switch, sound, pattern and type (Timer only).
pub const STARTING_BELL_ACTIVE_KEY: &str = "starting_bell_active";
pub const STARTING_BELL_SOUND_KEY: &str = "starting_bell_sound";
pub const STARTING_BELL_PATTERN_KEY: &str = "starting_bell_pattern";
pub const STARTING_BELL_SIGNAL_MODE_KEY: &str = "starting_bell_signal_mode";

/// The Timer's preparation silence: its switch and length in seconds.
pub const PREPARATION_TIME_ACTIVE_KEY: &str = "preparation_time_active";
pub const PREPARATION_TIME_SECS_KEY: &str = "preparation_time_secs";

/// The Android app's accent colour choice (`""`: the system's).
pub const ANDROID_ACCENT_KEY: &str = "android_accent";

/// The Timer's interval-bell master switch.
pub const INTERVAL_BELLS_ACTIVE_KEY: &str = "interval_bells_active";

/// Box Breath's phase-cue master switch.
pub const BOXBREATH_CUES_ACTIVE_KEY: &str = "boxbreath_cues_active";

/// Per-mode End Bell type (sound / vibration / both).
pub fn end_bell_signal_mode_key_for_mode(mode: SessionMode) -> &'static str {
    by_mode(mode, ["timer_end_bell_signal_mode", "guided_end_bell_signal_mode", "boxbreath_end_bell_signal_mode"])
}

/// Per-mode stopwatch-active toggle. Each mode has its own stopwatch
/// concept (Timer counts up; Box Breath runs without a target;
/// Guided plays without an auto-end-bell at file EOS), so they don't
/// share a flag.
pub fn stopwatch_key_for_mode(mode: SessionMode) -> &'static str {
    by_mode(mode, ["timer_stopwatch_active", "guided_stopwatch_active", "boxbreath_stopwatch_active"])
}

/// `mode`'s Stopwatch Mode switch; off when never set.
pub fn stopwatch_from_db(db: &Database, mode: SessionMode) -> crate::db::Result<bool> {
    read_bool(db, stopwatch_key_for_mode(mode), false)
}

/// Per-mode "label expander on/off" toggle.
pub fn label_active_key_for_mode(mode: SessionMode) -> &'static str {
    by_mode(mode, ["label_active_timer", "label_active_guided", "label_active_breathing"])
}

/// Per-mode persisted-label-choice key. Stores the UUID of the label
/// the user last picked in this mode.
pub fn label_uuid_key_for_mode(mode: SessionMode) -> &'static str {
    by_mode(mode, ["default_label_uuid_timer", "default_label_uuid_guided", "default_label_uuid_breathing"])
}

/// Default-label UUID for each mode — the seeded row a freshly opened
/// app falls back to when no per-mode choice has been persisted yet.
/// Resolves through the bundled UUIDs in `crate::seeds`.
pub fn default_label_uuid_for_mode(mode: SessionMode) -> &'static str {
    use crate::seeds::{DEFAULT_BREATHING_LABEL_UUID, DEFAULT_GUIDED_LABEL_UUID, DEFAULT_TIMER_LABEL_UUID};
    by_mode(mode, [DEFAULT_TIMER_LABEL_UUID, DEFAULT_GUIDED_LABEL_UUID, DEFAULT_BREATHING_LABEL_UUID])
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

/// Read a boolean settings row, `default` when the row is missing; a
/// failed read is an error (callers that want the default anyway say
/// so with `unwrap_or`).
pub fn read_bool(db: &Database, key: &str, default: bool) -> crate::db::Result<bool> {
    db.get_setting(key, format_bool(default)).map(|v| parse_bool(&v))
}

/// Read a `SignalMode` settings row, `default` when the row is missing
/// or carries a string that isn't one of the known variants.
pub fn read_signal_mode(db: &Database, key: &str, default: SignalMode) -> crate::db::Result<SignalMode> {
    Ok(SignalMode::from_db_str(&db.get_setting(key, default.as_db_str())?).unwrap_or(default))
}

/// Read a `u32` settings row, `default` when the row is missing or the
/// stored value isn't a parseable u32.
pub fn read_u32(db: &Database, key: &str, default: u32) -> crate::db::Result<u32> {
    db.get_setting(key, &default.to_string()).map(|v| v.parse::<u32>().unwrap_or(default))
}

/// Per-mode keep-screen-awake reader. Shell calls this on visit
/// (sync the switch UI) and at session start (decide whether to
/// hold the idle-inhibit cookie). Two callsites in the gtk shell
/// today; Android will have its own pair.
pub fn keep_screen_awake_from_db(db: &Database, mode: SessionMode) -> crate::db::Result<bool> {
    read_bool(db, keep_screen_awake_key_for_mode(mode), false)
}

/// Timer mode's countdown length, kept across launches and synced.
pub const TIMER_SESSION_SECS_KEY: &str = "timer_session_secs";
/// Box Breath's four phases and its session length.
pub const BREATHING_KEYS: [&str; 5] = ["breathing_in", "breathing_hold_in", "breathing_out", "breathing_hold_out", "breathing_session_secs"];

pub fn timer_session_secs_from_db(db: &Database) -> crate::db::Result<u32> {
    read_u32(db, TIMER_SESSION_SECS_KEY, crate::session::TIMER_DEFAULT_SECS)
}

/// The stored length `mode` counts down: Box Breath's own, the Timer's
/// for the others (Guided's comes from its file).
pub fn length_secs_from_db(db: &Database, mode: SessionMode) -> crate::db::Result<u32> {
    match mode {
        SessionMode::BoxBreath => breathing_from_db(db).map(|(_, secs)| secs),
        SessionMode::Timer | SessionMode::Guided => timer_session_secs_from_db(db),
    }
}

pub fn set_timer_session_secs(db: &Database, secs: u32) -> crate::db::Result<()> {
    db.set_setting(TIMER_SESSION_SECS_KEY, &secs.to_string())
}

/// Box Breath's phase pattern and session length, clamped so a value
/// out of range (from sync or an old version) still loads cleanly.
pub fn breathing_from_db(db: &Database) -> crate::db::Result<(crate::breath::BreathPattern, u32)> {
    let [in_key, hold_in_key, out_key, hold_out_key, secs_key] = BREATHING_KEYS;
    let pattern = crate::breath::BreathPattern::clamp_from_raw(
        read_u32(db, in_key, 4)?,
        read_u32(db, hold_in_key, 4)?,
        read_u32(db, out_key, 4)?,
        read_u32(db, hold_out_key, 4)?,
    );
    let secs = read_u32(db, secs_key, crate::session::BREATHING_DEFAULT_SECS)?;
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
    let stored = breathing_from_db(db)?;
    if edited(stored) == stored {
        return Ok(stored);
    }
    // Read again under the lock: a sync may have landed in between.
    let tx = db.tx()?;
    let stored = breathing_from_db(db)?;
    let next = edited(stored);
    if next != stored {
        set_breathing(db, next.0, next.1)?;
    }
    tx.commit()?;
    Ok(next)
}

pub(crate) fn set_breathing(
    db: &Database,
    pattern: crate::breath::BreathPattern,
    secs: u32,
) -> crate::db::Result<()> {
    // All five or none: a mixed pattern would reach every device.
    db.set_settings(&breathing_settings(pattern, secs))
}

/// Box Breath's pattern and session length as the settings they are
/// stored in.
pub(crate) fn breathing_settings(pattern: crate::breath::BreathPattern, secs: u32) -> [(&'static str, String); 5] {
    let values = [pattern.in_secs, pattern.hold_in, pattern.out_secs, pattern.hold_out, secs];
    std::array::from_fn(|i| (BREATHING_KEYS[i], values[i].to_string()))
}

/// Android plays every bell as an alarm instead of as media (#10): on
/// the speaker and in headphones at once, which rings on every device.
/// Off until set: as media, only in connected headphones, else on the
/// speaker.
pub const BELLS_AS_ALARM_KEY: &str = "bells_as_alarm";

pub fn bells_as_alarm_from_db(db: &Database) -> crate::db::Result<bool> {
    read_bool(db, BELLS_AS_ALARM_KEY, false)
}

/// Bluetooth wake-up lead-in (Preferences): a soft noise before each
/// bell on a Bluetooth output wakes the device first. Off until set.
pub const BLUETOOTH_WAKE_LEAD_IN_KEY: &str = "bluetooth_wake_lead_in";
/// The lead-in's length in ms, 100 to 5000 in steps of 10; 100 until set.
pub const BLUETOOTH_WAKE_LEAD_IN_MS_KEY: &str = "bluetooth_wake_lead_in_ms";

pub fn bluetooth_wake_lead_in_from_db(db: &Database) -> crate::db::Result<bool> {
    read_bool(db, BLUETOOTH_WAKE_LEAD_IN_KEY, false)
}

pub fn bluetooth_wake_lead_in_ms_from_db(db: &Database) -> crate::db::Result<u32> {
    // Every writer stores whole 10 ms; the clamp guards what sync brings.
    Ok(read_u32(db, BLUETOOTH_WAKE_LEAD_IN_MS_KEY, crate::lead_in::MIN_MS)?.clamp(crate::lead_in::MIN_MS, crate::lead_in::MAX_MS))
}

/// The lead-in a bell plays: its length in ms while it is on, else none.
pub fn bluetooth_wake_lead_in(db: &Database) -> crate::db::Result<Option<u32>> {
    Ok(if bluetooth_wake_lead_in_from_db(db)? { Some(bluetooth_wake_lead_in_ms_from_db(db)?) } else { None })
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

pub fn void_controls_from_db(db: &Database) -> crate::db::Result<bool> {
    read_bool(db, VOID_CONTROLS_KEY, false)
}

/// The session screen is black whatever the theme (#15); off, it
/// follows the light or dark theme (#27). On until set.
pub const BLACK_SESSION_SCREEN_KEY: &str = "black_session_screen";

pub fn black_session_screen_from_db(db: &Database) -> crate::db::Result<bool> {
    read_bool(db, BLACK_SESSION_SCREEN_KEY, true)
}

/// The stored length for `secs` as typed or stepped: clamped to 0.10 to
/// 5.00 s and rounded half up to 10 ms.
pub fn lead_in_ms(secs: f64) -> u32 {
    use crate::lead_in::{MAX_MS, MIN_MS};
    // A NaN from a bad field would pass `clamp` and cast to 0; the 1e-9
    // keeps a typed 1.005 (1.00499… as a float) rounding up.
    if secs.is_nan() { return MIN_MS }
    ((secs * 100.0 + 1e-9).round() * 10.0).clamp(f64::from(MIN_MS), f64::from(MAX_MS)) as u32
}

/// The mode open last, per device (`sync_state`, never synced): the app
/// opens in it at the next start. Timer until set.
const LAST_MODE_KEY: &str = "last_mode";

pub fn last_mode_from_db(db: &Database) -> crate::db::Result<SessionMode> {
    Ok(SessionMode::from_db_str(&db.get_sync_state(LAST_MODE_KEY, "")?).unwrap_or(SessionMode::Timer))
}

pub fn set_last_mode(db: &Database, mode: SessionMode) -> crate::db::Result<()> {
    db.set_sync_state(LAST_MODE_KEY, mode.as_db_str())
}

/// The app's language, per device (`sync_state`, never synced): a
/// catalog name from `LANGUAGES`, or System ("") to follow the system.
pub(crate) const LANGUAGE_KEY: &str = "language";

/// Every language the apps can show, by catalog name, each named in
/// itself. English is the source text.
pub const LANGUAGES: [(&str, &str); 10] = [
    ("en", "English"),
    ("de", "Deutsch"),
    ("es", "Español"),
    ("fr", "Français"),
    ("it", "Italiano"),
    ("nl", "Nederlands"),
    ("pl", "Polski"),
    ("pt_BR", "Português (Brasil)"),
    ("ru", "Русский"),
    ("zh_CN", "中文（简体）"),
];

/// The picked language's catalog name; `None` for System, also for a
/// name no app bundles any more.
pub fn language_from_db(db: &Database) -> crate::db::Result<Option<&'static str>> {
    Ok(known_language(&db.get_sync_state(LANGUAGE_KEY, "")?))
}

/// The Language row showing `code`: 0 is System, then `LANGUAGES` in order.
pub fn language_row(code: Option<&str>) -> usize {
    code.and_then(|code| LANGUAGES.iter().position(|(c, _)| *c == code)).map_or(0, |i| i + 1)
}

/// The language at Language row `row`; `None` for System.
pub fn language_at(row: usize) -> Option<&'static str> {
    LANGUAGES.get(row.checked_sub(1)?).map(|(c, _)| *c)
}

/// Whether to offer a restart: the stored pick isn't the language the
/// app started in. Picking that one again takes the offer away.
pub fn restart_needed(stored: Option<&str>, started: Option<&str>) -> bool {
    stored != started
}

/// `code` as one of `LANGUAGES`; `None` for System or an unknown name.
pub(crate) fn known_language(code: &str) -> Option<&'static str> {
    language_at(language_row(Some(code)))
}

/// Pick a language by catalog name; `None` follows the system.
pub fn set_language(db: &Database, code: Option<&str>) -> crate::db::Result<()> {
    db.set_sync_state(LANGUAGE_KEY, code.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use crate::db::test_helpers::events_of;

    #[test]
    fn each_mode_counts_down_its_own_stored_length() {
        let db = Database::open_in_memory().unwrap();
        set_timer_session_secs(&db, 1500).unwrap();
        set_breathing(&db, crate::breath::BreathPattern::clamp_from_raw(4, 4, 4, 4), 900).unwrap();
        assert_eq!(length_secs_from_db(&db, SessionMode::Timer).unwrap(), 1500);
        assert_eq!(length_secs_from_db(&db, SessionMode::BoxBreath).unwrap(), 900);
    }

    use super::*;

    fn setting_events(db: &Database) -> usize {
        events_of(db).into_iter().filter(|e| e.kind == "setting_changed").count()
    }

    #[test]
    fn the_last_mode_comes_back_after_a_restart() {
        let db = Database::open_in_memory().unwrap();
        set_last_mode(&db, SessionMode::BoxBreath).unwrap();
        assert_eq!(last_mode_from_db(&db).unwrap(), SessionMode::BoxBreath);
        set_last_mode(&db, SessionMode::Guided).unwrap();
        assert_eq!(last_mode_from_db(&db).unwrap(), SessionMode::Guided);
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
    fn a_restart_is_needed_only_for_another_language() {
        assert!(super::restart_needed(Some("de"), None), "German picked, runs in System");
        assert!(super::restart_needed(None, Some("de")), "System picked, runs in German");
        assert!(!super::restart_needed(Some("de"), Some("de")));
        assert!(!super::restart_needed(None, None));
    }

    #[test]
    fn a_language_choice_stays_on_this_device() {
        let db = Database::open_in_memory().unwrap();
        let before = events_of(&db).len();
        assert_eq!(language_from_db(&db).unwrap(), None);
        set_language(&db, Some("de")).unwrap();
        assert_eq!(language_from_db(&db).unwrap(), Some("de"));
        set_language(&db, None).unwrap();
        assert_eq!(language_from_db(&db).unwrap(), None);
        db.set_sync_state("language", "tlh").unwrap();
        assert_eq!(language_from_db(&db).unwrap(), None, "a catalog no app has reads as System");
        assert_eq!(events_of(&db).len(), before, "nothing to sync");
    }

    #[test]
    fn the_app_opens_in_timer_with_nothing_remembered() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(last_mode_from_db(&db).unwrap(), SessionMode::Timer);
        db.set_sync_state("last_mode", "nonsense").unwrap();
        assert_eq!(last_mode_from_db(&db).unwrap(), SessionMode::Timer);
    }

    #[test]
    fn void_controls_are_off_until_set() {
        let db = Database::open_in_memory().unwrap();
        assert!(!void_controls_from_db(&db).unwrap());
        db.set_setting("void_controls", "true").unwrap();
        assert!(void_controls_from_db(&db).unwrap());
    }

    #[test]
    fn the_session_screen_is_black_until_set() {
        let db = Database::open_in_memory().unwrap();
        assert!(black_session_screen_from_db(&db).unwrap());
        db.set_setting("black_session_screen", "false").unwrap();
        assert!(!black_session_screen_from_db(&db).unwrap());
    }

    /// #309: 0.1049 went to 105 ms, then up to 110.
    #[test]
    fn a_typed_lead_in_length_is_rounded_once() {
        assert_eq!(lead_in_ms(0.1049), 100);
        assert_eq!(lead_in_ms(0.105), 110);
        assert_eq!(lead_in_ms(1.005), 1010, "1.00499… as a float");
    }

    #[test]
    fn the_lead_in_is_off_and_a_tenth_of_a_second_until_set() {
        let db = Database::open_in_memory().unwrap();
        assert!(!bluetooth_wake_lead_in_from_db(&db).unwrap());
        assert_eq!(bluetooth_wake_lead_in_ms_from_db(&db).unwrap(), 100);
        assert_eq!(bluetooth_wake_lead_in(&db).unwrap(), None, "what a bell plays: nothing while off");
        write_bluetooth_wake_lead_in(&db, true).unwrap();
        assert_eq!(db.get_setting("bluetooth_wake_lead_in", "").unwrap(), "true");
        assert!(bluetooth_wake_lead_in_from_db(&db).unwrap());
        assert_eq!(bluetooth_wake_lead_in(&db).unwrap(), Some(100));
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
        assert_eq!(bluetooth_wake_lead_in_ms_from_db(&db).unwrap(), 1230);
        db.set_setting("bluetooth_wake_lead_in_ms", "9000").unwrap();
        assert_eq!(bluetooth_wake_lead_in_ms_from_db(&db).unwrap(), 5000, "a synced value out of range");
        db.set_setting("bluetooth_wake_lead_in_ms", "abc").unwrap();
        assert_eq!(bluetooth_wake_lead_in_ms_from_db(&db).unwrap(), 100);
        // The first attempt's key, maybe still in synced data, is not read.
        let fresh = Database::open_in_memory().unwrap();
        fresh.set_setting("bluetooth_lead_in", "true").unwrap();
        assert!(!bluetooth_wake_lead_in_from_db(&fresh).unwrap());
    }

    #[test]
    fn bells_play_as_an_alarm_once_turned_on() {
        let db = Database::open_in_memory().unwrap();
        assert!(!bells_as_alarm_from_db(&db).unwrap(), "media until set");
        db.set_setting("bells_as_alarm", "true").unwrap();
        assert!(bells_as_alarm_from_db(&db).unwrap());
        db.set_setting("bells_as_alarm", "yes please").unwrap();
        assert!(!bells_as_alarm_from_db(&db).unwrap(), "text that isn't a bool is media");
        db.set_setting("bells_as_alarm", "false").unwrap();
        assert!(!bells_as_alarm_from_db(&db).unwrap());
    }

    #[test]
    fn every_setting_key_is_its_own() {
        // A key two settings share would make one switch flip the other
        // (a Timer stopwatch flipping Guided's, the end bell of one mode
        // ringing in all); the dead flat `end_bell_*` keys stay unused.
        let per_mode: [fn(SessionMode) -> &'static str; 11] = [
            signal_mode_key_for_mode,
            keep_screen_awake_key_for_mode,
            do_not_disturb_key_for_mode,
            auto_finish_key_for_mode,
            end_bell_active_key_for_mode,
            end_bell_sound_key_for_mode,
            end_bell_pattern_key_for_mode,
            end_bell_volume_key_for_mode,
            end_bell_signal_mode_key_for_mode,
            stopwatch_key_for_mode,
            label_active_key_for_mode,
        ];
        let mut keys: Vec<&str> = [SessionMode::Timer, SessionMode::Guided, SessionMode::BoxBreath]
            .into_iter()
            .flat_map(|m| per_mode.iter().map(move |f| f(m)).chain([label_uuid_key_for_mode(m)]))
            .collect();
        keys.extend([
            STARTING_BELL_VOLUME_KEY, STARTING_BELL_ACTIVE_KEY, STARTING_BELL_SOUND_KEY, STARTING_BELL_PATTERN_KEY,
            STARTING_BELL_SIGNAL_MODE_KEY, PREPARATION_TIME_ACTIVE_KEY, PREPARATION_TIME_SECS_KEY, ANDROID_ACCENT_KEY,
            INTERVAL_BELLS_ACTIVE_KEY, BOXBREATH_CUES_ACTIVE_KEY, BELLS_AS_ALARM_KEY, BLUETOOTH_WAKE_LEAD_IN_KEY,
            BLUETOOTH_WAKE_LEAD_IN_MS_KEY, VOID_CONTROLS_KEY, BLACK_SESSION_SCREEN_KEY, crate::goal::DAILY_GOAL_KEY, TIMER_SESSION_SECS_KEY,
            crate::local_folder::LIST_VIEW_KEY, crate::local_folder::LIST_SORT_KEY,
            crate::seeds::LABELS_SEEDED_KEY, crate::seeds::BELLS_SEEDED_KEY, crate::seeds::PRESETS_SEEDED_KEY, crate::seeds::VIBRATION_PATTERNS_SEEDED_KEY, crate::seeds::BREATH_SOUNDS_SEEDED_KEY,
            "end_bell_active", "end_bell_sound", "end_bell_pattern", "end_bell_signal_mode",
        ]);
        keys.extend(BREATHING_KEYS);
        let unique: std::collections::HashSet<&str> = keys.iter().copied().collect();
        assert_eq!(unique.len(), keys.len(), "{keys:?}");
    }

    #[test]
    fn auto_finish_is_remembered_per_mode() {
        let db = Database::open_in_memory().unwrap();
        assert!(!auto_finish_from_db(&db, SessionMode::Timer).unwrap(), "off by default");
        db.set_setting("timer_auto_finish", "true").unwrap();
        assert!(auto_finish_from_db(&db, SessionMode::Timer).unwrap());
        assert!(!auto_finish_from_db(&db, SessionMode::Guided).unwrap());
        assert!(!auto_finish_from_db(&db, SessionMode::BoxBreath).unwrap());
        let shape = crate::session::SessionShape::TimerCountdown { target_secs: 600 };
        assert!(crate::session::SessionSettings::from_db(&db, shape).unwrap().auto_finish, "a session starts with it");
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
        assert!(!stopwatch_from_db(&db, SessionMode::Timer).unwrap(), "never set: off");
        assert!(stopwatch_from_db(&db, SessionMode::Guided).unwrap());
        assert!(!stopwatch_from_db(&db, SessionMode::BoxBreath).unwrap());
    }

    #[test]
    fn read_bool_returns_default_when_key_missing() {
        let db = Database::open_in_memory().unwrap();
        assert!(read_bool(&db, "absent", true).unwrap());
        assert!(!read_bool(&db, "absent", false).unwrap());
    }

    #[test]
    fn read_bool_reads_persisted_value() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("flag", "true").unwrap();
        assert!(read_bool(&db, "flag", false).unwrap());
        db.set_setting("flag", "false").unwrap();
        assert!(!read_bool(&db, "flag", true).unwrap());
    }



    #[test]
    fn read_signal_mode_returns_default_when_key_missing() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(read_signal_mode(&db, "absent", SignalMode::Both).unwrap(), SignalMode::Both);
    }

    #[test]
    fn read_signal_mode_returns_default_on_unrecognised_value() {
        // Defensive: a corrupted row or a string from a future build
        // that adds variants should fall back, not panic.
        let db = Database::open_in_memory().unwrap();
        db.set_setting("k", "future_variant").unwrap();
        assert_eq!(read_signal_mode(&db, "k", SignalMode::Sound).unwrap(), SignalMode::Sound);
    }

    #[test]
    fn read_signal_mode_reads_every_known_variant() {
        let db = Database::open_in_memory().unwrap();
        for variant in [SignalMode::Sound, SignalMode::Vibration, SignalMode::Both] {
            db.set_setting("k", variant.as_db_str()).unwrap();
            assert_eq!(read_signal_mode(&db, "k", SignalMode::Both).unwrap(), variant);
        }
    }

    #[test]
    fn read_u32_returns_default_when_key_missing() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(read_u32(&db, "absent", 600).unwrap(), 600);
    }

    #[test]
    fn read_u32_returns_default_on_unparseable_value() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("k", "not_a_number").unwrap();
        assert_eq!(read_u32(&db, "k", 42).unwrap(), 42);
        // Negative input doesn't parse as u32 either.
        db.set_setting("k", "-7").unwrap();
        assert_eq!(read_u32(&db, "k", 42).unwrap(), 42);
    }

    #[test]
    fn read_u32_reads_persisted_value() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("k", "1234").unwrap();
        assert_eq!(read_u32(&db, "k", 0).unwrap(), 1234);
    }

    #[test]
    fn session_timing_defaults_when_nothing_is_stored() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(timer_session_secs_from_db(&db).unwrap(), crate::session::TIMER_DEFAULT_SECS);
        assert_eq!(
            breathing_from_db(&db).unwrap(),
            (crate::breath::BreathPattern::box_breath(), crate::session::BREATHING_DEFAULT_SECS),
        );
    }

    #[test]
    fn session_timing_round_trips_under_the_synced_keys() {
        let db = Database::open_in_memory().unwrap();
        set_timer_session_secs(&db, 1500).unwrap();
        let p = crate::breath::BreathPattern::clamp_from_raw(5, 2, 7, 0);
        set_breathing(&db, p, 900).unwrap();
        assert_eq!(timer_session_secs_from_db(&db).unwrap(), 1500);
        assert_eq!(breathing_from_db(&db).unwrap(), (p, 900));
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
        let (p, secs) = breathing_from_db(&db).unwrap();
        assert_eq!(secs, crate::breath::SESSION_MIN_SECS);
        assert_eq!(p, crate::breath::BreathPattern::clamp_from_raw(99, 4, 4, 4));
    }

    #[test]
    fn keep_screen_awake_from_db_defaults_off_for_every_mode() {
        let db = Database::open_in_memory().unwrap();
        assert!(!keep_screen_awake_from_db(&db, SessionMode::Timer).unwrap());
        assert!(!keep_screen_awake_from_db(&db, SessionMode::Guided).unwrap());
        assert!(!keep_screen_awake_from_db(&db, SessionMode::BoxBreath).unwrap());
    }

    #[test]
    fn keep_screen_awake_from_db_reflects_per_mode_persistence() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting(keep_screen_awake_key_for_mode(SessionMode::Timer), "true").unwrap();
        assert!(keep_screen_awake_from_db(&db, SessionMode::Timer).unwrap());
        assert!(!keep_screen_awake_from_db(&db, SessionMode::Guided).unwrap());
    }

    #[test]
    fn do_not_disturb_is_remembered_per_mode() {
        let db = Database::open_in_memory().unwrap();
        for mode in [SessionMode::Timer, SessionMode::Guided, SessionMode::BoxBreath] {
            assert!(!do_not_disturb_from_db(&db, mode).unwrap(), "off by default");
        }
        db.set_setting("timer_do_not_disturb", "true").unwrap();
        assert!(do_not_disturb_from_db(&db, SessionMode::Timer).unwrap());
        assert!(!do_not_disturb_from_db(&db, SessionMode::Guided).unwrap());
        assert!(!do_not_disturb_from_db(&db, SessionMode::BoxBreath).unwrap());
        // What Setup shows reads the same.
        let setup = |m| crate::preset_config::SetupValues::from_db(&db, m).unwrap().do_not_disturb;
        assert!(setup(SessionMode::Timer) && !setup(SessionMode::Guided));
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
        let before = crate::db::test_helpers::unsent(&db);
        let stored = edit_breathing(&db, |p, _| *p = p.adjusted(Phase::In, 1).unwrap()).unwrap();
        assert_eq!(stored, (BreathPattern { in_secs: 6, hold_in: 7, out_secs: 8, hold_out: 0 }, 600));
        assert_eq!(db.get_setting("breathing_in", "").unwrap(), "6");
        assert_eq!(db.get_setting("breathing_hold_in", "").unwrap(), "7");
        assert_eq!(crate::db::test_helpers::unsent(&db), before + 1, "only the inhale goes out");
        // The same length again writes nothing.
        edit_breathing(&db, |_, secs| *secs = 600).unwrap();
        assert_eq!(crate::db::test_helpers::unsent(&db), before + 1);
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
        let before = crate::db::test_helpers::unsent(&db);
        crate::db::test_helpers::sql(&db, "ALTER TABLE settings RENAME TO gone");
        assert!(edit_breathing(&db, |p, secs| { p.in_secs = 9; *secs = 900; }).is_err());
        crate::db::test_helpers::sql(&db, "ALTER TABLE gone RENAME TO settings");
        assert_eq!(db.get_setting("breathing_in", "").unwrap(), "5");
        assert_eq!(db.get_setting("breathing_session_secs", "").unwrap(), "600");
        assert_eq!(crate::db::test_helpers::unsent(&db), before, "nothing goes to other devices");
    }

    #[test]
    fn a_breath_pattern_that_fails_halfway_stores_nothing() {
        let db = Database::open_in_memory().unwrap();
        set_breathing(&db, crate::breath::BreathPattern::clamp_from_raw(4, 4, 4, 4), 300).unwrap();
        let before = crate::db::test_helpers::unsent(&db);
        crate::db::test_helpers::sql(&db,
            "CREATE TEMP TRIGGER full BEFORE UPDATE ON settings WHEN NEW.key = 'breathing_hold_out'
             BEGIN SELECT RAISE(ABORT, 'disk full'); END;");
        let pattern = crate::breath::BreathPattern::clamp_from_raw(5, 7, 8, 2);
        assert!(set_breathing(&db, pattern, 600).is_err());
        for (key, old) in [("breathing_in", "4"), ("breathing_hold_in", "4"), ("breathing_out", "4"), ("breathing_hold_out", "4"), ("breathing_session_secs", "300")] {
            assert_eq!(db.get_setting(key, "unset").unwrap(), old, "{key}");
        }
        assert_eq!(crate::db::test_helpers::unsent(&db), before, "nothing goes to other devices");
    }
    #[test]
    fn an_unreadable_breath_pattern_is_an_error_not_the_default() {
        // "Save current setup" in Box Breath must not store 4-4-4-4
        // in place of a pattern it couldn't read (#291).
        let db = Database::open_in_memory().unwrap();
        crate::db::test_helpers::sql(&db, "ALTER TABLE settings RENAME TO gone");
        assert!(breathing_from_db(&db).is_err());
    }
}
