// Pure Rust adapter sitting between meditate-core's Session state
// machine and the Slint UI's properties / callbacks. Lifted out of
// ui.rs so it's unit-testable without a Slint runtime.
//
// `AppState` holds the running page's session (live, or ended until
// Save or Discard, as on Linux) and what its Start fixed; every
// transition goes to core's `Session`, which owns the phases, pause,
// overtime and the end.

use meditate_core::format::{format_time, ClockFormat, MarkerAt};
use meditate_core::session::{Effect, RingKey, RingPixels, Session, SessionSettings, UiState};
use std::cell::Cell;
use std::time::Duration;

/// Typed seconds ("1,25" or "1.25") in hundredths, for the lead-in
/// stepper; `None` when it isn't a number.
pub fn parse_hundredths(text: &str) -> Option<i32> {
    let secs: f64 = text.trim().replace(',', ".").parse().ok()?;
    secs.is_finite().then(|| (secs * 100.0).round() as i32)
}

/// A running-page button: core's row, and Discard under it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunButton {
    Pause,
    Resume,
    Save,
    Add,
    Discard,
}

impl RunButton {
    /// The code the media control's line carries to Kotlin.
    pub fn code(self) -> i32 {
        chip_index(&TAPS, SessionTap::Button(self))
    }
}

impl From<meditate_core::session::EndButton> for RunButton {
    fn from(button: meditate_core::session::EndButton) -> Self {
        use meditate_core::session::EndButton as B;
        match button {
            B::Pause => Self::Pause,
            B::Resume => Self::Resume,
            B::Save => Self::Save,
            B::Add => Self::Add,
        }
    }
}

/// What the session service writes in its `tap` file: a media-control
/// button, the headphones' play/pause, or a Void-Controls gesture (#17).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionTap {
    Button(RunButton),
    Headphones,
    FaceDown,
    FaceUp,
    Shake,
    /// The audio left the headphones for the loudspeaker (#33).
    HeadphonesGone,
    /// Media plays on headphones again.
    HeadphonesBack,
}

/// The taps in the order of their codes (`MeditateSessionService.kt`,
/// `MEDIA_*` and `VOID_*`).
const TAPS: [SessionTap; 11] = [
    SessionTap::Button(RunButton::Pause),
    SessionTap::Button(RunButton::Resume),
    SessionTap::Button(RunButton::Save),
    SessionTap::Button(RunButton::Add),
    SessionTap::Button(RunButton::Discard),
    SessionTap::Headphones,
    SessionTap::FaceDown,
    SessionTap::FaceUp,
    SessionTap::Shake,
    SessionTap::HeadphonesGone,
    SessionTap::HeadphonesBack,
];

impl SessionTap {
    /// The tap Kotlin's code stands for; `None` for an unknown code.
    pub fn from_code(code: i32) -> Option<Self> {
        chip(&TAPS, code)
    }

    /// Kotlin's code for this tap.
    pub fn code(self) -> i32 {
        chip_index(&TAPS, self)
    }
}

/// The media control's buttons: the running page's row, then Discard
/// while no note is written. None without a live session.
pub fn media_buttons(state: &AppState, note_empty: bool) -> Vec<RunButton> {
    if !state.is_active() {
        return vec![];
    }
    let row = state.end_buttons().row().into_iter().flatten().map(RunButton::from);
    row.chain(note_empty.then_some(RunButton::Discard)).collect()
}

/// A tap from the service's file: the running page's button it stands
/// for, and whether it is a gesture to confirm with a pulse. `None` when
/// the session doesn't offer that button now (a stale tap). The
/// headphones toggle the pause; a shake saves, in overtime of more than
/// a minute with the overtime (Add).
pub fn session_tap(state: &AppState, note_empty: bool, now: Duration, tap: SessionTap) -> Option<(RunButton, bool)> {
    use meditate_core::session::{MediaLine, ToggleAction};
    use RunButton as B;
    let over_a_minute = || state.media_status(now).is_some_and(|m| matches!(m.line, MediaLine::Overtime(s) if s > 60));
    let (wanted, pulse): (&[B], bool) = match tap {
        SessionTap::Headphones => {
            return match state.toggle_action() {
                ToggleAction::Pause => Some((B::Pause, false)),
                ToggleAction::Resume => Some((B::Resume, false)),
                ToggleAction::Start | ToggleAction::NoOp => None,
            };
        }
        SessionTap::Button(ref button) => (std::slice::from_ref(button), false),
        SessionTap::FaceDown => (&[B::Pause], true),
        SessionTap::FaceUp => (&[B::Resume], true),
        // The pause the headphones make is theirs until anything resumes.
        SessionTap::HeadphonesGone => {
            let live = state.0.as_ref().filter(|_| state.toggle_action() == ToggleAction::Pause)?;
            live.unplugged.set(true);
            return Some((B::Pause, false));
        }
        SessionTap::HeadphonesBack => {
            let unplugged = state.0.as_ref().is_some_and(|live| live.unplugged.get());
            return (unplugged && state.toggle_action() == ToggleAction::Resume).then_some((B::Resume, false));
        }
        SessionTap::Shake if over_a_minute() => (&[B::Add, B::Save], true),
        SessionTap::Shake => (&[B::Save], true),
    };
    let offered = media_buttons(state, note_empty);
    wanted.iter().copied().find(|b| offered.contains(b)).map(|b| (b, pulse))
}

/// The phone's media line in whole minutes, so the line (which Android
/// animates on every change) changes once a minute: time left rounded
/// up like the countdown, time so far and overtime rounded down.
/// Preparation says no number.
pub fn media_minutes(line: meditate_core::session::MediaLine) -> u64 {
    use meditate_core::session::MediaLine as L;
    match line {
        L::Left(s) => s.div_ceil(60),
        L::SoFar(s) | L::Overtime(s) => s / 60,
        L::Preparing(_) => 0,
    }
}

/// The media control's header line for `MeditateSessionService`:
/// `title<TAB>line<TAB>total_secs<TAB>bar`, where `bar` is a moving
/// bar's start on the boot clock in ms, `p<elapsed_ms>` for a standing
/// one, and empty without a bar (`total_secs` is then 0). Tabs and
/// newlines in the title become spaces.
pub fn media_header(title: &str, line: &str, status: meditate_core::session::MediaStatus, now: Duration) -> String {
    let title: String = title.chars().map(|c| if c == '\t' || c == '\n' { ' ' } else { c }).collect();
    let (total, bar) = match status.bar.zip(status.anchor(now)) {
        Some((b, at)) if !status.standing => (b.total_secs, at.as_millis().to_string()),
        Some((b, at)) => (b.total_secs, format!("p{}", at.as_millis())),
        None => (0, String::new()),
    };
    format!("{title}\t{line}\t{total}\t{bar}")
}

/// What the media control shows, with the line in whole minutes: its
/// payload is built (and translated) again only when this changes.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaKey {
    accent: u32,
    title: String,
    line: (std::mem::Discriminant<meditate_core::session::MediaLine>, u64),
    standing: bool,
    /// The bar's length and its start (moving) or position (standing),
    /// as `media_header` sends them.
    bar: Option<(u64, Duration)>,
    buttons: Vec<RunButton>,
    add_label: String,
}

pub fn media_key(title: &str, status: meditate_core::session::MediaStatus, now: Duration, buttons: &[RunButton], add_label: &str, accent: u32) -> MediaKey {
    MediaKey {
        accent,
        title: title.to_string(),
        line: (std::mem::discriminant(&status.line), media_minutes(status.line)),
        standing: status.standing,
        bar: status.bar.zip(status.anchor(now)).map(|(b, at)| (b.total_secs, at)),
        buttons: buttons.to_vec(),
        add_label: add_label.to_string(),
    }
}

/// Length for the "Meditation complete" notification, or None when
/// none is due: core says when a session reached its end by itself;
/// the phone posts it only while the app is in the background,
/// mirroring GTK's unfocused-window notification.
pub fn completion_notice_secs(effects: &[Effect], in_foreground: bool) -> Option<u64> {
    if in_foreground {
        return None;
    }
    Effect::completed_secs(effects)
}

/// A Log day section's header: core's Today / Yesterday, else the
/// date, with the year for an earlier year (the shell writes it the
/// phone's way).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DayHeader {
    Today,
    Yesterday,
    Date { date: chrono::NaiveDate, with_year: bool },
}

/// The local calendar day of a unix time.
pub fn local_date(unix_secs: i64) -> chrono::NaiveDate {
    meditate_core::time::local_dt(unix_secs).map(|t| t.date_naive()).unwrap_or_default()
}

pub fn day_header(unix_secs: i64, now_unix: i64) -> DayHeader {
    use meditate_core::format::{date_group_kind, DateGroupKey};
    let date = local_date(unix_secs);
    match date_group_kind(unix_secs, now_unix) {
        DateGroupKey::Today => DayHeader::Today,
        DateGroupKey::Yesterday => DayHeader::Yesterday,
        DateGroupKey::SameYearOther => DayHeader::Date { date, with_year: false },
        DateGroupKey::EarlierYearOther => DayHeader::Date { date, with_year: true },
    }
}

/// Days in a month; out-of-range input falls back to 30 so the
/// calendar grid still renders.
pub fn month_day_count(month: i32, year: i32) -> i32 {
    use chrono::Datelike;
    u32::try_from(month)
        .ok()
        .and_then(|m| chrono::NaiveDate::from_ymd_opt(year, m, 1))
        .map_or(30, |d| i32::from(d.num_days_in_month()))
}

/// The date picker's years: this year back to 2000, newest first.
pub fn picker_years(today_year: i32) -> Vec<i32> {
    (2000..=today_year).rev().collect()
}

/// The interval editor's number and unit switch (0 s, 1 min) as a
/// bell time, clamped to core's range for that unit.
pub fn bell_time_from_editor(
    field: meditate_core::bells::BellTimeField,
    value: i32,
    unit_index: i32,
) -> meditate_core::bells::BellTime {
    use meditate_core::bells::TimeUnit;
    let unit = if unit_index == 1 { TimeUnit::Min } else { TimeUnit::Sec };
    meditate_core::bells::clamp_bell_time(field, u32::try_from(value).unwrap_or(0), unit)
}

/// The number and unit switch a stored bell time opens with.
pub fn bell_time_to_editor(time: meditate_core::bells::BellTime) -> (i32, i32) {
    let unit = i32::from(time.unit == meditate_core::bells::TimeUnit::Min);
    (time.number() as i32, unit)
}

/// Player slot in `MeditateAudio.kt` for a bell on core's channel.
/// The numbers are the Kotlin `CHANNEL_*` constants.
pub fn bell_channel_slot(channel: meditate_core::session::FireChannel) -> i32 {
    use meditate_core::session::FireChannel;
    match channel {
        FireChannel::Starting => 0,
        FireChannel::End => 1,
        FireChannel::Interval => 2,
    }
}

/// What a picked audio file is imported as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportKind {
    Guided,
    Bell,
}

impl ImportKind {
    /// The diagnostics scope its import logs under.
    pub fn log_tag(self) -> &'static str {
        match self {
            Self::Guided => "guided",
            Self::Bell => "sound.import",
        }
    }
}

/// The drop file of a guided pick (Open File, Manage Files' create):
/// the copy's path, the display name, whole seconds and an optional
/// no-audio marker, parsed by `meditate_core::sound::parse_pick`.
pub const GUIDED_PICK: &str = "guided_pick";
/// The same for a bell-sound pick, apart so the two import flows can't
/// take each other's picks.
pub const SOUND_PICK: &str = "sound_pick";
/// The picker's drop files, each with the folder its copy lands in.
const PICKS: [(&str, &str); 2] = [(GUIDED_PICK, "guided"), (SOUND_PICK, "sounds")];
/// A copy changed this close to now may still be written: Android can
/// start the screen under the translucent picker while it copies, and
/// Back leaves a copy running when the next pick lands. Either way,
/// since a clock set back makes a copy look written ahead.
const FRESH: Duration = Duration::from_secs(600);

/// At the process start: drop the copies earlier picks left in app
/// storage, except in a folder whose pick still waits.
pub fn remove_old_picked_copies(meditate_dir: &std::path::Path) {
    for (drop_file, folder) in PICKS {
        if !meditate_dir.join(drop_file).exists() {
            remove_picked_copies(&meditate_dir.join(folder), None);
        }
    }
}

/// An accepted pick: drop the older copies in its folder.
pub fn remove_other_picked_copies(pick: &std::path::Path) {
    if let Some(folder) = pick.parent() {
        remove_picked_copies(folder, Some(pick));
    }
}

/// The picker names each copy `transient.<n>.<ext>`; older versions
/// wrote `transient.<ext>` or a bare `transient`.
fn remove_picked_copies(folder: &std::path::Path, keep: Option<&std::path::Path>) {
    let fresh = |path: &std::path::Path| {
        let distance = |t: std::time::SystemTime| t.elapsed().unwrap_or_else(|ahead| ahead.duration());
        std::fs::metadata(path).and_then(|m| m.modified()).is_ok_and(|t| distance(t) < FRESH)
    };
    meditate_core::audio_files::remove_starting_with(folder, "transient", |path| keep == Some(path) || fresh(path));
}

/// Where an imported file goes under the app's `meditate` folder.
pub fn import_dest(meditate_dir: &std::path::Path, kind: ImportKind, uuid: &str, src: &std::path::Path) -> std::path::PathBuf {
    use meditate_core::audio_files::{custom_sound_path, guided_file_path};
    match kind {
        ImportKind::Guided => guided_file_path(&meditate_dir.join("guided"), uuid),
        ImportKind::Bell => custom_sound_path(&meditate_dir.join("sounds"), uuid, meditate_core::sound::import_target(src).0),
    }
}


/// Who opened the bell-sound or pattern chooser, so a pick (and a
/// sound preview's volume) goes back to that bell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChooserTarget {
    /// A Setup bell, written through core's slot writer.
    Bell(meditate_core::bell_volume::BellSlot),
    /// Staged into the interval-bell editor; saved with the bell.
    IntervalEditor,
}

impl ChooserTarget {
    /// The category a sound imported from its bell chooser goes in.
    pub fn category(self) -> meditate_core::db::BellSoundCategory {
        meditate_core::bell_volume::BellSlot::category(self.sound_slot())
    }

    /// The slot whose sounds its bell chooser lists (`None`: the
    /// interval-bell editor).
    pub fn sound_slot(self) -> Option<meditate_core::bell_volume::BellSlot> {
        match self {
            Self::Bell(slot) => Some(slot),
            Self::IntervalEditor => None,
        }
    }
}

/// The bell chooser's rows for `sounds`, `current` ticked; a breath
/// sound notes that it lasts as long as the phase.
pub fn bell_choices(sounds: Vec<meditate_core::db::BellSound>, current: &str) -> Vec<crate::SoundChoice> {
    sounds
        .into_iter()
        .map(|b| crate::SoundChoice {
            selected: b.uuid == current,
            note: b.lasts_its_phase(),
            uuid: b.uuid.to_string().into(),
            name: b.name.into(),
            deletable: !b.is_bundled,
        })
        .collect()
}

impl Default for ChooserTarget {
    fn default() -> Self {
        Self::Bell(meditate_core::bell_volume::BellSlot::Starting)
    }
}

/// The Setup mode chips' order, as GTK's toggles.
pub const MODE_CHIPS: [meditate_core::SessionMode; 3] =
    [meditate_core::SessionMode::Timer, meditate_core::SessionMode::Guided, meditate_core::SessionMode::BoxBreath];
/// The cue chips' order, as GTK's toggles.
pub const SIGNAL_CHIPS: [meditate_core::SignalMode; 3] =
    [meditate_core::SignalMode::Sound, meditate_core::SignalMode::Vibration, meditate_core::SignalMode::Both];

/// The Setup mode chip at `idx`; Timer out of range.
pub fn mode_chip(idx: i32) -> meditate_core::SessionMode {
    chip(&MODE_CHIPS, idx).unwrap_or(meditate_core::SessionMode::Timer)
}

/// The cue chip at `idx`; Both (every channel on) out of range.
pub fn signal_chip(idx: i32) -> meditate_core::SignalMode {
    chip(&SIGNAL_CHIPS, idx).unwrap_or(meditate_core::SignalMode::Both)
}

/// The chip at `idx` in a chip group's order; `None` out of range.
pub fn chip<T: Copy>(order: &[T], idx: i32) -> Option<T> {
    usize::try_from(idx).ok().and_then(|i| order.get(i).copied())
}

/// A value's index in its chip group's order.
pub fn chip_index<T: PartialEq>(order: &[T], value: T) -> i32 {
    order.iter().position(|v| *v == value).map_or(0, |i| i as i32)
}

/// The phone's clock convention from `MeditateAbout.timeFormat`
/// ("24" or "12|AM|PM|<12-hour pattern>"); anything else is 24-hour.
pub fn parse_clock_format(raw: &str) -> ClockFormat {
    let mut it = raw.split('|');
    match (it.next(), it.next(), it.next()) {
        (Some("12"), Some(am), Some(pm)) => {
            ClockFormat::twelve_hour(am, pm, MarkerAt::from_pattern(it.next().unwrap_or_default(), "a"))
        }
        _ => ClockFormat::H24,
    }
}

pub use meditate_core::session::Started;

/// The running page's session: none on Setup; live, or ended and
/// waiting for Save or Discard, as on Linux. Every transition goes to
/// core and returns its effects for the shell to carry out.
#[derive(Debug, Default)]
pub struct AppState(Option<Box<Live>>);

/// A session, what its Start fixed, and the ring check its page last saw.
#[derive(Debug)]
struct Live {
    session: Session,
    started: Started,
    ring_seen: Cell<Option<RingKey>>,
    /// The pause is the headphones' (#33), untouched by the user since.
    unplugged: Cell<bool>,
}

impl AppState {
    pub fn session(&self) -> Option<&Session> {
        self.0.as_ref().map(|b| &b.session)
    }

    /// Run `f` on the session; nothing without one.
    fn with(&mut self, f: impl FnOnce(&mut Session) -> Vec<Effect>) -> Vec<Effect> {
        self.0.as_mut().map(|b| f(&mut b.session)).unwrap_or_default()
    }

    fn ui_state(&self) -> UiState {
        self.session().map_or(UiState::Idle, Session::ui_state)
    }

    /// What Start fixed; `None` on Setup.
    pub fn started(&self) -> Option<&Started> {
        self.0.as_ref().map(|b| &b.started)
    }

    pub fn mode(&self) -> Option<meditate_core::SessionMode> {
        self.session().map(Session::mode)
    }

    pub fn is_idle(&self) -> bool {
        self.0.is_none()
    }
    pub fn is_running(&self) -> bool {
        self.ui_state() == UiState::Running
    }
    pub fn is_paused(&self) -> bool {
        self.ui_state() == UiState::Paused
    }
    pub fn is_overtime(&self) -> bool {
        self.ui_state() == UiState::Overtime
    }
    /// Ended, not saved or discarded yet.
    pub fn is_finished(&self) -> bool {
        self.ui_state() == UiState::Done
    }
    /// A live session (preparing, running, paused or in overtime): the
    /// foreground service stays up across a pause.
    pub fn is_active(&self) -> bool {
        !matches!(self.ui_state(), UiState::Idle | UiState::Done)
    }

    /// How far into overtime the session is; `None` outside it.
    pub fn overtime(&self, now: Duration) -> Option<Duration> {
        self.session().and_then(|s| s.overtime(now))
    }

    /// The media control's line and bar; `None` without a live session.
    pub fn media_status(&self, now: Duration) -> Option<meditate_core::session::MediaStatus> {
        self.session().and_then(|s| s.media_status(now))
    }

    /// Meditation time so far, for the recovery heartbeat.
    pub fn saved_secs(&self, now: Duration) -> u64 {
        self.session().map_or(0, |s| s.saved_secs(now))
    }

    /// Start from DB-built settings (the shell builds them like GTK's
    /// `on_start`); core opens in preparation when `prep_secs` is set.
    pub fn start_session(&mut self, settings: SessionSettings, started: Started, now: Duration) -> Vec<Effect> {
        let (session, effects) = Session::start(settings, now);
        self.0 = Some(Box::new(Live { session, started, ring_seen: Cell::new(None), unplugged: Cell::new(false) }));
        effects
    }

    /// Core's play-key decision; Start on Setup.
    pub fn toggle_action(&self) -> meditate_core::session::ToggleAction {
        self.session().map_or(meditate_core::session::ToggleAction::Start, Session::toggle_action)
    }

    /// The play key: pause or resume as core's `toggle_action` says;
    /// nothing in overtime or once ended.
    pub fn pause_or_resume(&mut self, now: Duration) -> Vec<Effect> {
        use meditate_core::session::ToggleAction;
        if let Some(live) = self.0.as_ref().filter(|_| self.toggle_action() == ToggleAction::Resume) {
            live.unplugged.set(false);
        }
        self.with(|s| match s.toggle_action() {
            ToggleAction::Pause => s.pause(now),
            ToggleAction::Resume => {
                s.resume(now);
                Vec::new()
            }
            ToggleAction::Start | ToggleAction::NoOp => Vec::new(),
        })
    }

    /// Stop: silent, saves the time so far.
    pub fn stop(&mut self, now: Duration) -> Vec<Effect> {
        self.with(|s| s.stop(now))
    }

    /// Save or Discard done: back to Setup. A live session stays.
    pub fn dismiss(&mut self) -> Vec<Effect> {
        if self.is_finished() {
            self.0 = None;
        }
        Vec::new()
    }

    /// The ended session waiting for Save, with what its Start fixed.
    pub fn ended(&self) -> Option<(&Started, &Session)> {
        self.0.as_deref().filter(|b| b.session.ui_state() == UiState::Done).map(|b| (&b.started, &b.session))
    }

    pub fn tick(&mut self, now: Duration) -> Vec<Effect> {
        self.with(|s| s.tick(now))
    }

    /// Overtime's Save: the planned length.
    pub fn finish_overtime(&mut self) -> Vec<Effect> {
        self.with(Session::finish_overtime)
    }

    /// Overtime's Add: the planned length plus the overtime.
    pub fn add_overtime(&mut self, now: Duration) -> Vec<Effect> {
        self.with(|s| s.add_overtime_and_finish(now))
    }

    /// The guided track ended: overtime now rather than at the probed
    /// length; core keeps it for Resume while paused.
    pub fn enter_overtime(&mut self, now: Duration) -> Vec<Effect> {
        self.with(|s| s.enter_overtime(now))
    }

    /// The running page's buttons: core's set; without a session the
    /// ended set (the page is hidden then).
    pub fn end_buttons(&self) -> meditate_core::session::EndButtons {
        self.session().map_or(meditate_core::session::EndButtons::ENDED, Session::end_buttons)
    }

    /// Save tap: core's `save_end`.
    pub fn save_end(&mut self, now: Duration) -> Vec<Effect> {
        self.with(|s| s.save_end(now))
    }

    /// The bell ring and counters when they changed since the last look,
    /// and how long until the ring's next pixel. The last look is kept
    /// with the session, so a new one starts fresh.
    pub fn look_at_ring(&self, now: Duration, px: RingPixels) -> (Option<meditate_core::session::BellRing>, Option<Duration>) {
        match self.0.as_deref() {
            Some(live) => live.session.look_at_ring(now, px, &live.ring_seen),
            None => (Some(Default::default()), None),
        }
    }

    /// The big time: Setup shows the set length (`total`) as core's
    /// idle hero, a session core's `display_secs` (the saved length
    /// once ended).
    pub fn hero_label(&self, total: Duration, now: Duration, stopwatch_on: bool) -> String {
        match self.session() {
            None => meditate_core::format::idle_hero_label(
                meditate_core::bells::DisplayMode::from_stopwatch_flag(stopwatch_on),
                u32::try_from(total.as_secs()).unwrap_or(u32::MAX),
            ),
            Some(s) => format_time(Duration::from_secs(s.display_secs(now))),
        }
    }
}

/// A landed CSV import pick, as the picker activity drops it: the
/// copied file's path and its kind ("meditate" | "insight" |
/// "meditation-assistant") on two
/// lines, or "err:<message>" on the first line when the copy failed.
/// `None` for an empty or unreadable drop.
pub fn parse_csv_pick(raw: &str) -> Option<Result<(String, String), String>> {
    let mut lines = raw.lines();
    let first = lines.next()?.trim();
    if let Some(msg) = first.strip_prefix("err:") {
        return Some(Err(msg.trim().to_string()));
    }
    if first.is_empty() {
        return None;
    }
    let kind = lines.next().unwrap_or("meditate").trim().to_string();
    Some(Ok((first.to_string(), kind)))
}

/// The Local Folder walk as `MeditateLocalFolder.scan` drops it: "ok"
/// then one `rel_path\tsize\tmtime\tdoc_id` line per file and one
/// `\tfolder/` line per subfolder it couldn't read, or "err" when the
/// folder can't be read.
pub fn parse_local_scan(raw: &str) -> meditate_core::db::FolderScan {
    use meditate_core::db::{FolderScan, ScannedFile};
    let mut lines = raw.lines();
    if lines.next().map(str::trim) != Some("ok") {
        return FolderScan::Unreachable;
    }
    let (skipped, files): (Vec<&str>, Vec<&str>) = lines.partition(|line| line.starts_with('\t'));
    // "\tsub/" a folder it couldn't read, "\tname" a file it couldn't look at.
    let (folders, unseen): (Vec<String>, Vec<String>) = skipped.into_iter().map(|line| line[1..].to_string()).partition(|p| p.ends_with('/'));
    FolderScan::Found(
        files
            .into_iter()
            .filter_map(|line| {
                let mut parts = line.split('\t');
                let rel_path = parts.next()?.to_string();
                let size = parts.next()?.trim().parse().ok()?;
                let mtime = parts.next()?.trim().parse().ok()?;
                let doc_id = parts.next().filter(|d| !d.is_empty())?.to_string();
                Some(ScannedFile { rel_path, size, mtime, doc_id: Some(doc_id) })
            })
            .collect(),
        folders,
        unseen,
    )
}

/// Why a guided track didn't open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenFailure {
    Failed,
    /// It didn't open within the wait.
    Slow,
    /// A Local Folder file isn't where the last walk found it.
    Missing,
}

/// One signal from the Kotlin side, taken from the in-memory queue
/// once per tick (`MeditateEvents.take`). A playback's events carry
/// its number, so an older playback's are told apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Opened(u64),
    OpenFailed(u64, OpenFailure),
    Ended(u64),
    Failed(u64),
    FocusLoss(u64),
    SessionTap(SessionTap),
    ImportResult(String, String),
    Scan(String),
    Length(i64, Option<u32>),
    /// Kotlin wrote a drop file (`MeditateDropFile.write`).
    Drop,
}

/// The queue's text: events split by U+001E, each `kind\tdata`.
pub fn parse_events(raw: &str) -> Vec<Event> {
    raw.split('\u{1e}')
        .filter_map(|event| {
            let (kind, data) = event.split_once('\t')?;
            let num = || data.trim().parse().ok();
            Some(match kind {
                "opened" => Event::Opened(num()?),
                "open_failed" => {
                    let (n, why) = data.split_once('\t')?;
                    let why = match why.trim() {
                        "1" => OpenFailure::Slow,
                        "2" => OpenFailure::Missing,
                        _ => OpenFailure::Failed,
                    };
                    Event::OpenFailed(n.parse().ok()?, why)
                }
                "ended" => Event::Ended(num()?),
                "failed" => Event::Failed(num()?),
                "focus" => Event::FocusLoss(num()?),
                "tap" => Event::SessionTap(SessionTap::from_code(data.trim().parse().ok()?)?),
                "import" => {
                    let (uuid, result) = data.split_once('\t')?;
                    Event::ImportResult(uuid.into(), result.into())
                }
                "scan" => Event::Scan(data.into()),
                "drop" => Event::Drop,
                "length" => {
                    let (id, secs) = data.split_once('\t')?;
                    // 0, negative or past u32: the read failed.
                    let secs: i64 = secs.trim().parse().ok()?;
                    Event::Length(id.trim().parse().ok()?, u32::try_from(secs).ok().filter(|s| *s > 0))
                }
                _ => return None,
            })
        })
        .collect()
}

/// What the tick does with a guided playback's event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerAction {
    /// The track plays: the waiting session starts now.
    StartSession,
    /// It didn't open: say why, and a preview's row shows Play again.
    OpenFailed { why: OpenFailure, session: bool },
    /// The track ended: a session enters Overtime, a preview's row
    /// shows Play.
    Ended { session: bool },
    /// It broke while playing: a session pauses and says so.
    Failed { session: bool },
    /// Another app took the audio: a session pauses.
    FocusLoss,
    /// Another app took the audio while a session's track opened (the
    /// open is off, and Start says it couldn't play), or while a
    /// preview played or opened (it stops).
    Cancel { session: bool },
    Ignore,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum PlayerState {
    #[default]
    Idle,
    Opening { session: bool },
    Playing { session: bool },
}

/// The one guided player: the number of the current playback and
/// whether it is still opening.
#[derive(Debug, Default)]
pub struct GuidedPlayer {
    n: u64,
    state: PlayerState,
    /// The file the current playback plays.
    path: String,
}

impl GuidedPlayer {
    /// A new playback of `path` (a session's track or a preview); its number.
    pub fn open(&mut self, session: bool, path: &str) -> u64 {
        self.n += 1;
        self.state = PlayerState::Opening { session };
        self.path = path.to_string();
        self.n
    }

    /// Stopped or cancelled: nothing of it counts any more.
    pub fn stop(&mut self) {
        self.state = PlayerState::Idle;
    }

    /// The file a waiting session start opens.
    pub fn opening_session(&self) -> Option<&str> {
        (self.state == PlayerState::Opening { session: true }).then_some(self.path.as_str())
    }

    pub fn on_event(&mut self, event: &Event) -> PlayerAction {
        use PlayerState::{Idle, Opening, Playing};
        let (n, state) = (self.n, self.state);
        let current = |m: &u64| *m == n;
        let (next, action) = match (event, state) {
            (Event::Opened(m), Opening { session }) if current(m) => {
                (Playing { session }, if session { PlayerAction::StartSession } else { PlayerAction::Ignore })
            }
            (Event::OpenFailed(m, why), Opening { session }) if current(m) => {
                (Idle, PlayerAction::OpenFailed { why: *why, session })
            }
            (Event::Ended(m), Playing { session }) if current(m) => (Idle, PlayerAction::Ended { session }),
            (Event::Failed(m), Playing { session }) if current(m) => (Idle, PlayerAction::Failed { session }),
            (Event::FocusLoss(m), Playing { session: true }) if current(m) => (state, PlayerAction::FocusLoss),
            (Event::FocusLoss(m), Opening { session } | Playing { session: session @ false }) if current(m) => {
                (Idle, PlayerAction::Cancel { session })
            }
            _ => (state, PlayerAction::Ignore),
        };
        self.state = next;
        action
    }
}

/// What the snackbar's Undo reverts.
#[derive(Debug, Clone, PartialEq)]
pub enum PendingUndo {
    /// Hidden Log cards; the rows wait in the feed's pending deletes.
    LogDeletes,
    /// A saved session's uuid (crash-recovered or auto-finished), and
    /// the local file it counted a play on.
    Recovery(String, Option<i64>),
    /// The pre-apply snapshot. A mode switch closes the snackbar, so
    /// it always belongs to the mode shown.
    PresetApply(meditate_core::preset_config::PresetConfig),
    /// A deleted preset, restored whole on Undo.
    PresetDelete(meditate_core::db::Preset),
    /// An overridden preset: uuid, prior config JSON.
    Override(String, String),
    /// A deleted guided file, its path the local copy, which is
    /// removed only on commit.
    GuidedDelete(meditate_core::db::GuidedFile),
    /// A deleted vibration pattern, restored whole on Undo.
    PatternDelete(meditate_core::db::VibrationPattern),
}

/// The snackbar shows one notice at a time, so at most one Undo is
/// pending.
#[derive(Default)]
pub struct Notice(Option<PendingUndo>);

impl Notice {
    /// Show a notice with `undo` (`None`: a plain message). Returns the
    /// pending Undo it replaces, for the caller to commit; a further
    /// Log delete joins the pending ones instead.
    pub fn show(&mut self, undo: Option<PendingUndo>) -> Option<PendingUndo> {
        if undo == Some(PendingUndo::LogDeletes) && self.0 == undo {
            return None;
        }
        std::mem::replace(&mut self.0, undo)
    }

    /// Undo was tapped, or the notice timed out.
    pub fn take(&mut self) -> Option<PendingUndo> {
        self.0.take()
    }
}

/// A line through `points` and its area closed down to `baseline`, as
/// SVG path commands. Empty when there are no points.
pub fn polyline_paths(points: impl IntoIterator<Item = (f64, f64)>, baseline: f64) -> (String, String) {
    use std::fmt::Write;
    let (mut line, mut area, mut last_x) = (String::new(), String::new(), None);
    for (x, y) in points {
        if last_x.is_none() {
            let _ = write!(line, "M {x:.2} {y:.2}");
            let _ = write!(area, "M {x:.2} {baseline:.2} L {x:.2} {y:.2}");
        } else {
            let _ = write!(line, " L {x:.2} {y:.2}");
            let _ = write!(area, " L {x:.2} {y:.2}");
        }
        last_x = Some(x);
    }
    if let Some(x) = last_x {
        let _ = write!(area, " L {x:.2} {baseline:.2} Z");
    }
    (line, area)
}

/// The chart's line and area in a 1000 x 100 viewbox, which the Path
/// stretches over the plot: each point at its bar slot's centre.
pub fn chart_paths(bars: &[f32]) -> (String, String) {
    let n = bars.len() as f64;
    polyline_paths(bars.iter().enumerate().map(|(i, r)| ((i as f64 + 0.5) / n * 1000.0, 100.0 - f64::from(r.clamp(0.0, 1.0)) * 100.0)), 100.0)
}

pub struct LogCardItemData {
    pub id: i32,
    pub minutes: i32,
    pub time_of_day: String,
    pub label_name: String,
    pub guided_name: String,
    pub note: String,
    pub color_index: i32,
}

/// The open slide-in pages, in the order they opened; the last is on
/// top. Back closes the top one, a widget start closes them all.
pub struct PageStack<P>(Vec<P>);

impl<P> Default for PageStack<P> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<P: Copy + PartialEq> PageStack<P> {
    pub fn open(&mut self, page: P) {
        if !self.0.contains(&page) {
            self.0.push(page);
        }
    }
    pub fn close(&mut self, page: P) {
        self.0.retain(|p| *p != page);
    }
    pub fn top(&self) -> Option<P> {
        self.0.last().copied()
    }
}

/// Changes a model's rows in place, so a repeater keeps its items:
/// the shared rows updated, the rest added or removed at the end; a
/// new model only when the property holds no `VecModel` yet.
pub fn put_rows<T: Clone + PartialEq + 'static>(model: slint::ModelRc<T>, rows: Vec<T>, set: impl FnOnce(slint::ModelRc<T>)) {
    use slint::Model;
    let Some(vec) = model.as_any().downcast_ref::<slint::VecModel<T>>() else {
        set(slint::ModelRc::new(slint::VecModel::from(rows)));
        return;
    };
    let keep = rows.len();
    let mut rows = rows.into_iter();
    for (i, row) in rows.by_ref().take(vec.row_count()).enumerate() {
        if vec.row_data(i).as_ref() != Some(&row) {
            vec.set_row_data(i, row);
        }
    }
    vec.extend(rows);
    while vec.row_count() > keep {
        vec.remove(vec.row_count() - 1);
    }
}

pub struct LogDaySectionData {
    /// When the section's first session started; its header is
    /// rendered from this (core's Today / Yesterday / date).
    pub start_unix: i64,
    pub count: i64,
    pub total_secs: i64,
    pub items: Vec<LogCardItemData>,
}

/// What the Log's cards look up: label names and colour places by
/// id, guided-file names by uuid. Read when the Log reloads.
#[derive(Default)]
pub struct LogNames {
    pub labels: std::collections::HashMap<i64, String>,
    pub places: std::collections::HashMap<i64, usize>,
    pub guided: std::collections::HashMap<String, String>,
}

impl LogNames {
    /// Take each read that worked; a failed one keeps the last names.
    pub fn update(
        &mut self,
        labels: meditate_core::db::Result<Vec<meditate_core::db::Label>>,
        places: meditate_core::db::Result<std::collections::HashMap<i64, usize>>,
        guided: meditate_core::db::Result<std::collections::HashMap<String, String>>,
    ) {
        fn keep<T>(slot: &mut T, read: meditate_core::db::Result<T>, key: &str) {
            match read {
                Ok(value) => *slot = value,
                Err(e) => meditate_core::log(key, &format!("{e:?}")),
            }
        }
        keep(&mut self.labels, labels.map(|l| l.into_iter().map(|l| (l.id, l.name)).collect()), "log.labels");
        keep(&mut self.places, places, "log.label_places");
        keep(&mut self.guided, guided, "log.guided_names");
    }
}

/// Group newest-first sessions into day sections by core's
/// `log_days`; `hidden_ids` (waiting for Undo) leave their day.
pub fn group_log_sessions(
    rows: &[(i64, meditate_core::db::Session)],
    names: &LogNames,
    hidden_ids: &std::collections::HashSet<i64>,
    clock: &ClockFormat,
) -> Vec<LogDaySectionData> {
    // Each start parsed once, for its day and its card.
    let starts: Vec<i64> = rows.iter().map(|(_, s)| s.start_unix()).collect();
    let card = |(rowid, s): &(i64, meditate_core::db::Session), start_unix: i64| {
        let label_name = s
            .label_id
            .and_then(|id| names.labels.get(&id).cloned())
            .unwrap_or_default();
        let color_index = s
            .label_id
            .filter(|_| !label_name.is_empty())
            .and_then(|id| names.places.get(&id))
            .map_or(-1, |p| *p as i32);
        LogCardItemData {
            id: *rowid as i32,
            minutes: meditate_core::format::log_card_minutes(s.duration_secs.into()) as i32,
            time_of_day: meditate_core::format::time_of_day_text(start_unix, clock),
            label_name,
            guided_name: meditate_core::db::guided_file_name_for(
                s.guided_file_uuid.as_ref().map(|u| u.as_str()),
                s.guided_file_name.as_deref(),
                &names.guided,
            )
            .unwrap_or_default()
            .to_string(),
            note: s.notes.clone().unwrap_or_default(),
            color_index,
        }
    };
    // Day, header and card time all come from the start instant in the
    // device's current zone, as in GTK.
    meditate_core::format::log_days(
        rows.iter().zip(&starts).map(|((id, s), &start)| (start, s.duration_secs.into(), hidden_ids.contains(id))),
    )
    .into_iter()
    .map(|day| LogDaySectionData {
        start_unix: day.start_unix,
        count: day.rows.len() as i64,
        total_secs: day.total_secs,
        items: day.rows.iter().map(|&i| card(&rows[i], starts[i])).collect(),
    })
    .collect()
}

/// Position on a rounded-rect perimeter for the given phase +
/// intra-phase progress `t ∈ [0, 1]`. `pad` is the inset, `side`
/// the square's side length, `radius` the corner radius.
///
/// Each phase covers one full edge (the straight middle) plus
/// the quarter-arc at its trailing corner, so consecutive phases
/// connect tangentially and the dot follows the visible rounded
/// outline instead of cutting through the corner with a sharp
/// 90° pivot (which is what core's `Phase::perimeter_point` does
/// — that one is a pure axis-aligned path, used by the GTK shell
/// as-is).
///
/// Path per phase, all clockwise from the bottom-left corner:
/// * `In`      — left edge bottom→top + top-left arc
/// * `HoldIn`  — top edge left→right  + top-right arc
/// * `Out`     — right edge top→bottom + bottom-right arc
/// * `HoldOut` — bottom edge right→left + bottom-left arc
pub fn rounded_perimeter_point(
    phase: meditate_core::breath::Phase,
    t: f64,
    pad: f64,
    side: f64,
    radius: f64,
) -> (f64, f64) {
    use meditate_core::breath::Phase;
    use std::f64::consts::FRAC_PI_2;
    let t = t.clamp(0.0, 1.0);
    let straight_len = (side - 2.0 * radius).max(0.0);
    let arc_len = FRAC_PI_2 * radius;
    let total = straight_len + arc_len;
    let s = t * total;
    if s < straight_len {
        // Straight portion of this phase's edge.
        match phase {
            Phase::In => (pad, pad + side - radius - s),
            Phase::HoldIn => (pad + radius + s, pad),
            Phase::Out => (pad + side, pad + radius + s),
            Phase::HoldOut => (pad + side - radius - s, pad + side),
        }
    } else {
        let arc_t = ((s - straight_len) / arc_len).clamp(0.0, 1.0);
        // The trailing corner's centre and start angle; the arc sweeps
        // FRAC_PI_2 clockwise from there.
        let (cx, cy, start_angle) = match phase {
            // Top-left corner: angle sweeps π → 3π/2.
            Phase::In => (pad + radius, pad + radius, std::f64::consts::PI),
            // Top-right corner: 3π/2 → 2π.
            Phase::HoldIn => (pad + side - radius, pad + radius, 3.0 * FRAC_PI_2),
            // Bottom-right corner: 0 → π/2.
            Phase::Out => (pad + side - radius, pad + side - radius, 0.0),
            // Bottom-left corner: π/2 → π.
            Phase::HoldOut => (pad + radius, pad + side - radius, FRAC_PI_2),
        };
        let angle = start_angle + arc_t * FRAC_PI_2;
        (cx + radius * angle.cos(), cy + radius * angle.sin())
    }
}

#[cfg(test)]
mod log_feed_tests {
    use super::*;
    use meditate_core::db::{Session, SessionMode, SessionUuid};
    use std::collections::{HashMap, HashSet};

    fn session(start_iso: &str, secs: u32) -> Session {
        Session {
            start_iso: start_iso.into(),
            duration_secs: secs,
            label_id: None,
            notes: None,
            mode: SessionMode::Timer,
            uuid: SessionUuid::new(""),
            guided_file_uuid: None,
            guided_file_name: None,
        }
    }

    fn group(rows: &[(i64, Session)], hidden: &[i64], clock: &ClockFormat) -> Vec<LogDaySectionData> {
        let hidden: HashSet<i64> = hidden.iter().copied().collect();
        group_log_sessions(rows, &LogNames::default(), &hidden, clock)
    }

    #[test]
    fn put_rows_changes_a_list_in_place() {
        use slint::Model;
        let model: slint::ModelRc<i32> = std::rc::Rc::new(slint::VecModel::from(vec![1, 2, 3])).into();
        put_rows(model.clone(), vec![1, 5, 3, 4], |_| panic!("grown in place"));
        assert_eq!(model.iter().collect::<Vec<_>>(), [1, 5, 3, 4]);
        put_rows(model.clone(), vec![1], |_| panic!("shrunk in place"));
        assert_eq!(model.iter().collect::<Vec<_>>(), [1]);
        // A property that holds no VecModel yet gets a new one.
        let set = std::cell::RefCell::new(Vec::new());
        put_rows(slint::ModelRc::default(), vec![7], |m| *set.borrow_mut() = m.iter().collect());
        assert_eq!(*set.borrow(), [7]);
    }

    #[test]
    fn log_names_keep_the_last_on_a_failed_read() {
        use meditate_core::db::{DbError, Label, LabelUuid};
        let label = |id, name: &str| Label { id, name: name.into(), uuid: LabelUuid::new("") };
        let mut names = LogNames::default();
        names.update(Ok(vec![label(7, "Zen")]), Ok(HashMap::from([(7, 2)])), Ok(HashMap::from([("g".into(), "Scan".into())])));
        assert_eq!((names.labels[&7].as_str(), names.places[&7], names.guided["g"].as_str()), ("Zen", 2, "Scan"));
        // A rename lands; the places and the guided names fail to read.
        names.update(Ok(vec![label(7, "Morning")]), Err(DbError::EmptyName), Err(DbError::EmptyName));
        assert_eq!((names.labels[&7].as_str(), names.places[&7], names.guided["g"].as_str()), ("Morning", 2, "Scan"));
        names.update(Err(DbError::EmptyName), Ok(HashMap::new()), Ok(HashMap::new()));
        assert_eq!(names.labels[&7], "Morning");
        assert!(names.places.is_empty() && names.guided.is_empty());
    }

    #[test]
    fn log_groups_sessions_by_start_day() {
        let rows = [
            (3, session("2026-03-11T12:00:00", 20 * 60)),
            (2, session("2026-03-11T12:00:00", 10 * 60 + 20)),
            (1, session("2026-03-10T12:00:00", 5 * 60)),
        ];
        // The total sums what the cards show: 10:20 counts as 10 minutes.
        let days = group(&rows, &[], &ClockFormat::H24);
        let summary: Vec<(String, i64, i64, Vec<i32>)> = days
            .iter()
            .map(|d| (local_date(d.start_unix).to_string(), d.count, d.total_secs, d.items.iter().map(|c| c.id).collect()))
            .collect();
        assert_eq!(summary, [("2026-03-11".into(), 2, 30 * 60, vec![3, 2]), ("2026-03-10".into(), 1, 5 * 60, vec![1])]);
        assert_eq!(days[0].items[1].minutes, 10);
        assert!(group(&[], &[], &ClockFormat::H24).is_empty());
    }

    #[test]
    fn log_card_time_follows_the_clock_format() {
        let rows = [(2, session("2026-03-11T21:05:00", 600)), (1, session("2026-03-11T09:05:00", 600))];
        let h12 = ClockFormat::H12 { am: "AM".into(), pm: "PM".into(), marker: MarkerAt::After };
        let times = |clock: &ClockFormat| -> Vec<String> {
            group(&rows, &[], clock)[0]
                .items
                .iter()
                .map(|c| c.time_of_day.clone())
                .collect()
        };
        assert_eq!(times(&ClockFormat::H24), ["21:05", "09:05"]);
        assert_eq!(times(&h12), ["9:05 PM", "9:05 AM"]);
    }

    #[test]
    fn log_hides_a_session_waiting_for_undo() {
        let rows = [
            (2, session("2026-03-11T12:00:00", 10 * 60)),
            (1, session("2026-03-11T12:00:00", 5 * 60)),
            (0, session("2026-03-10T12:00:00", 7 * 60)),
        ];
        // A day whose only session waits for Undo shows no header.
        let days = group(&rows, &[2, 0], &ClockFormat::H24);
        assert_eq!(days.len(), 1);
        assert_eq!((days[0].count, days[0].total_secs), (1, 5 * 60));
        assert_eq!(days[0].items.iter().map(|c| c.id).collect::<Vec<_>>(), [1]);
        // Undo brings both days back.
        let back: Vec<(i64, i64)> = group(&rows, &[], &ClockFormat::H24).iter().map(|d| (d.count, d.total_secs)).collect();
        assert_eq!(back, [(2, 15 * 60), (1, 7 * 60)]);
    }

    #[test]
    fn the_log_is_one_virtualized_row_list() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        assert!(slint.contains("export enum LogRowKind { header, card, more }"));
        assert!(slint.contains("in property <[LogRow]> log-rows: [];"));
        assert!(!slint.contains("LogDaySection") && !slint.contains("log-sections"));
        // A ListView builds only the rows on screen; it takes one `for`.
        let open = "if root.log-shows-list : ListView {";
        let list = slint.find(open).expect("the feed is a ListView") + open.len();
        let rows = list + slint[list..].find("for row[idx] in root.log-rows : ").unwrap();
        assert!(!slint[list..rows].contains('{'), "nothing but the rows in the ListView");
        // As wide as the page, or a long header pans the feed sideways.
        assert!(slint[list..rows].contains("content-width: self.width;"));
        // The compiler's test (i-slint-compiler object_tree.rs): a ListView
        // with content-* (Flickable's) and visible-* lengths.
        assert!(slint.contains("component ListView inherits Flickable {\n    out property <length> visible-width: self.width;\n    out property <length> visible-height: self.height;\n}"));
        assert!(!slint.contains("ListView,\n} from \"@material\""), "Material's ListView adds a scroll bar");
        // One empty state; the filter picks its texts.
        assert_eq!(slint.matches("if !root.log-shows-list").count(), 1);
        assert!(slint.contains("root.filter-has-active ? @tr(\"No Matching Sessions\") : @tr(\"No Sessions Yet\")"));
        assert!(slint.contains("root.filter-has-active ? @tr(\"Try changing your filters.\") : @tr(\"Start meditating to see your sessions here.\")"));
        // Rows change in place.
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let at = lib.find("fn render_log_feed(").unwrap();
        assert!(lib[at..at + lib[at..].find("\n}\n").unwrap()].contains("app::put_rows(ui.get_log_rows(), rows, |m| ui.set_log_rows(m));"));
    }

    #[test]
    fn the_log_reads_its_names_on_reload_only() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let fn_body = |sig: &str| { let at = lib.find(sig).unwrap(); &lib[at..at + lib[at..].find("\n}\n").unwrap()] };
        let render = fn_body("fn render_log_feed(");
        assert!(!render.contains("lock_db") && !render.contains("_from_db"), "a render reads no database");
        assert!(render.contains("LOG_NAMES.with_borrow("));
        let reload = fn_body("fn reload_log_feed(");
        assert!(reload.find("reload_log_names();").unwrap() < reload.find("render_log_feed(").unwrap());
        // A failed read keeps the last names, logged.
        // All three, through `LogNames::update` (log_names_keep_the_last_on_a_failed_read).
        let names = fn_body("fn reload_log_names(");
        for read in ["list_labels_from_db(&db)", "label_color_places_from_db(&db)", "guided_file_names_from_db(&db)"] {
            assert!(names.contains(read), "{read}");
        }
        assert!(names.contains(".update("));
        // A guided rename or delete, here or by sync, reaches the names.
        assert!(fn_body("fn guided_files_changed(").contains("reload_log_names();"));
        // Every label change reloads the Log: rename, delete, merge, a sync.
        let changes: Vec<usize> = lib.match_indices("refresh_after_label_change(&ui, mode);").map(|(i, _)| i).collect();
        assert_eq!(changes.len(), 3);
        for at in changes {
            assert!(lib[at..at + 200].contains("reset_log_feed(&ui);"));
        }
        assert!(fn_body("fn refresh_after_pull(").contains("if refresh.log {\n        reset_log_feed(ui);"));
    }

    #[test]
    fn the_log_keeps_load_more_while_older_sessions_remain() {
        // Every loaded card deleted with older sessions left: the list
        // with Load more, not "No sessions yet", as on the laptop.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        assert!(slint.contains("property <bool> log-shows-list: root.log-rows.length > 0;"));
        // A delete's commit leaves Load more alone, as on the laptop.
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let fn_body = |sig: &str| { let at = lib.find(sig).unwrap(); &lib[at..at + lib[at..].find("\n}\n").unwrap()] };
        // The Load more row follows what the readers set.
        assert!(fn_body("fn render_log_feed(").contains("if LOG_MORE.get() {"));
        assert!(!fn_body("fn commit_pending_deletes(").contains("LOG_MORE"));
        // Load more as core says, also after a save's re-read of every
        // loaded row.
        assert!(fn_body("fn load_log_page(").contains("meditate_core::db::log_page_from_db(db, &filter, limit)"));
        for sig in ["fn reload_log_feed(", "fn extend_log_feed("] {
            assert!(fn_body(sig).contains("let Some((rows, more)) = load_log_page("), "{sig}");
            assert!(fn_body(sig).contains("LOG_MORE.set(more);"), "{sig}");
        }
        // A failed read keeps what is shown (rare; #545), also under a new filter.
        assert!(fn_body("fn reload_log_feed(").contains("load_log_page(ui, 0, rows, filter) else { return };\n    LOG_LOADED.set(rows);"));
    }

    #[test]
    fn log_card_shows_label_colour_and_guided_name() {
        let mut labelled = session("2026-03-11T12:00:00", 600);
        labelled.label_id = Some(7);
        labelled.guided_file_uuid = Some("g-1".into());
        labelled.guided_file_name = Some("Old name".into());
        let mut orphan = session("2026-03-11T12:00:00", 600);
        orphan.label_id = Some(9); // label deleted since
        let rows = [(2, labelled), (1, orphan)];
        let days = group_log_sessions(
            &rows,
            &LogNames {
                labels: HashMap::from([(7, "Walking".to_string())]),
                places: HashMap::from([(7, 3), (9, 4)]),
                guided: HashMap::from([("g-1".to_string(), "Body scan".to_string())]),
            },
            &HashSet::new(),
            &ClockFormat::H24,
        );
        let cards = &days[0].items;
        assert_eq!((cards[0].label_name.as_str(), cards[0].color_index), ("Walking", 3));
        assert_eq!(cards[0].guided_name, "Body scan");
        assert_eq!((cards[1].label_name.as_str(), cards[1].color_index), ("", -1));
        assert_eq!(cards[1].guided_name, "");
    }

    fn close(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9
    }

    #[test]
    fn breath_dot_path_has_no_jumps() {
        use meditate_core::breath::Phase;
        let at = |phase, t| rounded_perimeter_point(phase, t, 10.0, 100.0, 20.0);
        let order = [Phase::In, Phase::HoldIn, Phase::Out, Phase::HoldOut];
        let ends = [(30.0, 10.0), (110.0, 30.0), (90.0, 110.0), (10.0, 90.0)];
        assert!(close(at(Phase::In, 0.0), (10.0, 90.0)));
        for (i, phase) in order.into_iter().enumerate() {
            assert!(close(at(phase, 1.0), ends[i]), "{phase:?} ends at {:?}", at(phase, 1.0));
            let next = order[(i + 1) % 4];
            assert!(close(at(next, 0.0), ends[i]), "{next:?} starts where {phase:?} ended");
        }
        // Straight 60 + quarter arc 10π; the arc's middle lies on the
        // circle of radius 20 around the top-left corner's centre.
        let mid = at(Phase::In, (60.0 + 5.0 * std::f64::consts::PI) / (60.0 + 10.0 * std::f64::consts::PI));
        let r = ((mid.0 - 30.0).powi(2) + (mid.1 - 30.0).powi(2)).sqrt();
        assert!((r - 20.0).abs() < 1e-9 && mid.0 < 30.0 && mid.1 < 30.0, "{mid:?}");
    }
}

#[cfg(test)]
mod guided_event_tests {
    use super::*;

    #[test]
    fn the_event_queue_text_parses_each_kind() {
        let raw = "ended\t3\u{1e}focus\t3\u{1e}tap\t2\u{1e}import\tu1\terr:no-audio-track\u{1e}scan\tok\na.ogg\t1\t2\n\u{1e}length\t7\t0\u{1e}length\t8\t95\u{1e}opened\t4\u{1e}open_failed\t5\t1\u{1e}failed\t6\u{1e}bogus\tx";
        assert_eq!(
            parse_events(raw),
            vec![
                Event::Ended(3),
                Event::FocusLoss(3),
                Event::SessionTap(SessionTap::Button(RunButton::Save)),
                Event::ImportResult("u1".into(), "err:no-audio-track".into()),
                Event::Scan("ok\na.ogg\t1\t2\n".into()),
                Event::Length(7, None),
                Event::Length(8, Some(95)),
                Event::Opened(4),
                Event::OpenFailed(5, OpenFailure::Slow),
                Event::Failed(6),
            ],
            "in order, an unknown kind skipped"
        );
        assert_eq!(parse_events(""), vec![]);
    }

    #[test]
    fn a_drop_event_is_parsed() {
        assert_eq!(parse_events("drop\twidget_launch\u{1e}drop\tcsv_pick"), vec![Event::Drop, Event::Drop]);
    }

    #[test]
    fn an_end_from_an_older_playback_is_ignored() {
        let mut player = GuidedPlayer::default();
        let preview = player.open(false, "/p");
        let track = player.open(true, "/p");
        assert_eq!(player.on_event(&Event::Ended(preview)), PlayerAction::Ignore, "the preview's late end");
        assert_eq!(player.on_event(&Event::Opened(track)), PlayerAction::StartSession);
        assert_eq!(player.on_event(&Event::FocusLoss(preview)), PlayerAction::Ignore);
        assert_eq!(player.on_event(&Event::Ended(track)), PlayerAction::Ended { session: true });
        assert_eq!(player.on_event(&Event::Failed(track)), PlayerAction::Ignore, "an end and an error act once");
    }

    #[test]
    fn a_track_error_pauses_the_session_and_says_so() {
        let mut player = GuidedPlayer::default();
        let track = player.open(true, "/p");
        player.on_event(&Event::Opened(track));
        assert_eq!(player.on_event(&Event::FocusLoss(track)), PlayerAction::FocusLoss);
        assert_eq!(player.on_event(&Event::Failed(track)), PlayerAction::Failed { session: true }, "not an end");


    }

    #[test]
    fn a_call_stops_a_preview() {
        let mut player = GuidedPlayer::default();
        let preview = player.open(false, "/p");
        player.on_event(&Event::Opened(preview));
        assert_eq!(player.on_event(&Event::FocusLoss(preview)), PlayerAction::Cancel { session: false });
        assert_eq!(player.on_event(&Event::Ended(preview)), PlayerAction::Ignore, "stopped");
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let ui = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let arm = &ui[ui.find("PlayerAction::Cancel { session } => {").unwrap()..];
        let arm = &arm[..arm.find("PlayerAction::Ignore").unwrap()];
        let preview = &arm[arm.find("} else {").expect("a branch for the preview")..];
        assert!(preview.contains("ui.set_guided_manage_preview_uuid(\"\".into());"), "its row shows Play");
    }

    #[test]
    fn a_session_starts_when_its_track_plays() {
        let mut player = GuidedPlayer::default();
        let track = player.open(true, "/p");
        assert!(player.opening_session().is_some());
        assert_eq!(player.on_event(&Event::Opened(track)), PlayerAction::StartSession);
        assert!(player.opening_session().is_none());
        assert_eq!(player.on_event(&Event::Opened(track)), PlayerAction::Ignore, "once");
        let preview = player.open(false, "/p");
        assert!(player.opening_session().is_none());
        assert_eq!(player.on_event(&Event::Opened(preview)), PlayerAction::Ignore, "a preview starts no session");
    }

    #[test]
    fn a_track_that_cant_open_starts_no_session() {
        let mut player = GuidedPlayer::default();
        let track = player.open(true, "/p");
        assert_eq!(
            player.on_event(&Event::OpenFailed(track, OpenFailure::Slow)),
            PlayerAction::OpenFailed { why: OpenFailure::Slow, session: true }
        );
        assert!(player.opening_session().is_none());
        assert_eq!(player.on_event(&Event::Opened(track)), PlayerAction::Ignore, "a late open after the timeout");
        let preview = player.open(false, "/p");
        assert_eq!(
            player.on_event(&Event::OpenFailed(preview, OpenFailure::Failed)),
            PlayerAction::OpenFailed { why: OpenFailure::Failed, session: false }
        );
    }

    #[test]
    fn a_file_gone_at_the_start_says_it_is_missing() {
        let mut player = GuidedPlayer::default();
        let track = player.open(true, "doc");
        let events = parse_events(&format!("open_failed\t{track}\t2"));
        assert_eq!(events, vec![Event::OpenFailed(track, OpenFailure::Missing)]);
        assert_eq!(player.on_event(&events[0]), PlayerAction::OpenFailed { why: OpenFailure::Missing, session: true });
        assert!(player.opening_session().is_none(), "no session starts");
    }

    #[test]
    fn changing_the_setup_while_opening_cancels_it() {
        let mut player = GuidedPlayer::default();
        let track = player.open(true, "/p");
        player.stop();
        assert!(player.opening_session().is_none());
        assert_eq!(player.on_event(&Event::Opened(track)), PlayerAction::Ignore);
        let track = player.open(true, "/p");
        let preview = player.open(false, "/p");
        assert!(player.opening_session().is_none(), "a preview takes the one player");
        assert_eq!(player.on_event(&Event::Opened(track)), PlayerAction::Ignore);
        assert_eq!(player.on_event(&Event::Opened(preview)), PlayerAction::Ignore);
        assert_eq!(player.on_event(&Event::Ended(preview)), PlayerAction::Ended { session: false });
        // A call while the track still opens: no session plays over it.
        let track = player.open(true, "/p");
        assert_eq!(player.on_event(&Event::FocusLoss(track)), PlayerAction::Cancel { session: true });
        assert!(player.opening_session().is_none());
        assert_eq!(player.on_event(&Event::Opened(track)), PlayerAction::Ignore);

        // ui.rs is Android-only: the shell cancels on each setup change.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let ui = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let body = |sig: &str| {
            let at = ui.find(sig).unwrap_or_else(|| panic!("{sig}"));
            ui[at..at + 1200].to_string()
        };
        assert!(body("ui.on_mode_changed(move |idx| {").contains("cancel_opening();"), "a mode change");
        let shown = body("fn show_guided_sel(");
        assert!(shown.contains("guided::opening_session().is_some_and(|path| Some(path.as_str()) != sel.map(|s| s.path.as_str()))") && shown.contains("cancel_opening();"), "another file");
        assert!(body("PollEvent::Main(MainEvent::Pause) => {").contains("cancel_opening();"), "the app leaving the screen");
        let cancel = body("PlayerAction::Cancel { session } => {");
        assert!(cancel.contains("guided::stop(app);") && cancel.contains("invoke_playback_failed()"), "a call: stopped, and Start says so");
    }
}

#[cfg(test)]
mod local_folder_tests {
    use super::*;
    use meditate_core::db::{FolderScan, ScannedFile};

    #[test]
    fn a_scan_drop_becomes_the_folder_files() {
        let scan = parse_local_scan("ok\nSleep/Body scan.ogg\t1200\t1700000000\td1\nb.mp3\t5\t7\td2\nbroken line\n");
        let at = |rel: &str, size, mtime, doc: &str| ScannedFile { rel_path: rel.into(), size, mtime, doc_id: Some(doc.into()) };
        assert_eq!(scan, FolderScan::Found(vec![at("Sleep/Body scan.ogg", 1200, 1_700_000_000, "d1"), at("b.mp3", 5, 7, "d2")], vec![], vec![]));
        assert_eq!(parse_local_scan("ok\n"), FolderScan::Found(vec![], vec![], vec![]));
        assert_eq!(parse_local_scan("err"), FolderScan::Unreachable);
        assert_eq!(parse_local_scan(""), FolderScan::Unreachable);
    }

    #[test]
    fn a_scan_drop_names_the_folders_it_skipped() {
        let scan = parse_local_scan("ok\na.ogg\t1\t2\td1\n\tSleep/\n\tTalks/Old/\n");
        let FolderScan::Found(files, skipped, unseen) = scan else { panic!("found") };
        assert_eq!(files.len(), 1);
        assert_eq!(skipped, vec!["Sleep/".to_string(), "Talks/Old/".to_string()]);
        assert!(unseen.is_empty());
    }

    /// A row the provider lists without a document id is named like an
    /// unreadable folder, so core keeps the file as it was (#551).
    #[test]
    fn a_scan_drop_names_a_file_without_a_document() {
        let scan = parse_local_scan("ok\na.ogg\t1\t2\td1\n\tSleep/b.ogg\n\tTalks/\n");
        let FolderScan::Found(files, skipped, unseen) = scan else { panic!("found") };
        assert_eq!(files.len(), 1);
        assert_eq!((skipped, unseen), (vec!["Talks/".to_string()], vec!["Sleep/b.ogg".to_string()]));
        let kt = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("kotlin/MeditateLocalFolder.kt")).unwrap();
        assert!(kt.contains("out.append('\\t').append(if (dir) \"$rel/\" else rel).append('\\n')"), "it is named, a folder with its slash");
    }

    #[test]
    fn the_walk_event_carries_each_files_document_id() {
        let scan = parse_local_scan("ok\na.ogg\t1\t2\tprimary:Music/a.ogg\nno id.ogg\t1\t2\n");
        let FolderScan::Found(files, ..) = scan else { panic!("found") };
        assert_eq!(files.len(), 1, "a line without its id is not a file of this walk");
        assert_eq!(files[0].doc_id.as_deref(), Some("primary:Music/a.ogg"));
    }

    #[test]
    fn a_lengths_drop_gives_each_files_length() {
        // A broken header's length still answers the read, as a failure.
        assert_eq!(
            parse_events("length\t5\t-9223372036854\u{1e}length\t6\t99999999999"),
            vec![Event::Length(5, None), Event::Length(6, None)]
        );
    }
}

/// The bundled translations to try for an Android language tag, best
/// first: language and region, then the language alone, then English
/// (the source text), so a screen rebuilt in this process never keeps
/// a language picked earlier.
pub fn translation_candidates(tag: &str) -> Vec<String> {
    let mut parts = tag.split('-');
    let lang = parts.next().unwrap_or_default();
    // A script subtag ("Hans") sits between language and region.
    let region = parts.find(|p| is_region(p));
    let mut out: Vec<String> = region.map(|r| format!("{lang}_{r}")).into_iter().collect();
    out.push(lang.to_string());
    if lang != "en" {
        out.push("en".to_string());
    }
    out
}

/// The phone's language tag with only its language swapped for the one
/// picked in Preferences (`None`: System). A pick with its own region
/// (pt_BR) brings it, else the phone's region stays; the phone's
/// regional preferences (`-u-fw-mon`, ...) always stay.
pub fn chosen_tag(choice: Option<&str>, system: &str) -> String {
    let Some(choice) = choice else { return system.to_string() };
    let (lang, pick_region) = choice.split_once('_').map_or((choice, None), |(l, r)| (l, Some(r)));
    let subtags: Vec<&str> = system.split('-').collect();
    // From the first one-letter subtag on come the regional preferences.
    let ext = subtags.iter().position(|p| p.len() == 1).unwrap_or(subtags.len());
    let phone_region = subtags.get(1..ext).unwrap_or_default().iter().copied().find(|p| is_region(p));
    let mut out = vec![lang];
    out.extend(pick_region.or(phone_region));
    out.extend(&subtags[ext..]);
    out.join("-")
}

/// A region subtag: two letters ("BR") or three digits ("419").
fn is_region(p: &str) -> bool {
    (p.len() == 2 && p.chars().all(|c| c.is_ascii_alphabetic())) || (p.len() == 3 && p.chars().all(|c| c.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum P { Edit, Labels }

    /// Edit Session, then the label chooser from it: Back closes the
    /// chooser first, then Edit Session.
    #[test]
    fn back_closes_the_page_opened_last() {
        let mut s = super::PageStack::default();
        s.open(P::Edit);
        s.open(P::Labels);
        s.open(P::Labels); // a second tap during the slide
        assert_eq!(s.top(), Some(P::Labels));
        s.close(P::Labels);
        assert_eq!(s.top(), Some(P::Edit), "opened once, closed once");
        // A page closed from under another leaves the one above on top.
        s.open(P::Labels);
        s.close(P::Edit);
        assert_eq!(s.top(), Some(P::Labels));
        s.close(P::Labels);
        assert_eq!(s.top(), None);
    }

    /// Bells, Interval Bells and the editor open, then the widget starts
    /// a session: each closes through its own close, top first, so
    /// nothing is left over the session and nothing typed survives.
    #[test]
    fn a_widget_start_closes_every_open_page() {
        let code = ui_code();
        assert!(ui_fn(&code, "fn close_transient_overlays(").contains("close_all_pages(ui);"));
        let all = ui_fn(&code, "fn close_all_pages(");
        assert!(all.contains("while let Some(page) = PAGES.with_borrow(app::PageStack::top) {\n        back_page(ui, page);\n        close_page(ui, page);"));
        assert!(all.contains("LOCAL_DIR.with_borrow_mut(String::clear);"), "Local Folder closes instead of going up");
        // And a start bar's session, once the running screen has slid over.
        assert!(handler(&code, "close_pages").contains("close_all_pages(&ui);"));
        let slint = slint_code();
        assert!(slint.contains("running: root.running-page && (root.session-page || root.bells-page || root.interval-bells-page);\n        triggered => { root.close-pages(); }"));
    }
    use super::RunButton as R;

    #[test]
    fn the_material_text_field_keeps_our_edits() {
        // Slint can't run on the host; a Material refresh must re-apply these.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let field = std::fs::read_to_string(root.join("material-1.0/ui/components/text_field.slint")).unwrap();
        assert!(field.contains("in property <string> font_family <=> input.font_family;"), "the password field's mask-dot font");
        assert!(field.contains("accessible-placeholder-text: root.text == \"\" ? placeholder_text : \"\";"), "the placeholder only while empty");
    }

    #[test]
    fn picking_a_year_keeps_the_day_and_month_and_every_year_is_reachable() {
        // Slint can't run on the host. Material's picker jumped to 1 January
        // and truncated its row count, so 28 years in 3 columns hid 2000.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("material-1.0/ui/components/date_picker.slint")).unwrap();
        assert!(slint.contains("property <int> row_count: ceil(root.model.length / root.column_count);"));
        assert!(slint.contains(
            "    function select_year(year: int) {\n        root.current_date = {\n            day: min(root.current_date.day, DatePickerAdapter.month_day_count(root.current_date.month, year)),\n            month: root.current_date.month,\n            year: year,\n        };\n        root.display_date = root.current_date;"
        ));
    }

    #[test]
    fn a_month_has_its_calendar_length() {
        assert_eq!(super::month_day_count(2, 2023), 28);
        assert_eq!(super::month_day_count(2, 2024), 29);
        assert_eq!(super::month_day_count(6, 2019), 30);
        assert_eq!(super::month_day_count(12, 2025), 31);
        assert_eq!(super::month_day_count(13, 2025), 30);
    }

    #[test]
    fn the_year_list_runs_from_this_year_back_to_2000() {
        let years = super::picker_years(2026);
        assert_eq!(years.len(), 27);
        assert_eq!(years.first(), Some(&2026));
        assert_eq!(years.last(), Some(&2000));
        assert!(years.windows(2).all(|w| w[1] == w[0] - 1), "{years:?}");
    }

    use super::{Notice, PendingUndo};

    fn apply() -> PendingUndo {
        PendingUndo::PresetApply(Default::default())
    }

    #[test]
    fn a_new_notice_hands_back_the_one_it_replaces() {
        let mut n = Notice::default();
        assert_eq!(n.show(Some(PendingUndo::Recovery("u".into(), None))), None);
        assert_eq!(n.show(Some(apply())), Some(PendingUndo::Recovery("u".into(), None)));
        assert_eq!(n.show(None), Some(apply()), "a plain message replaces it too");
        assert_eq!(n.take(), None);
    }

    #[test]
    fn another_log_delete_joins_the_pending_ones() {
        let mut n = Notice::default();
        n.show(Some(PendingUndo::LogDeletes));
        assert_eq!(n.show(Some(PendingUndo::LogDeletes)), None);
        assert_eq!(n.take(), Some(PendingUndo::LogDeletes));
        assert_eq!(n.take(), None, "Undo and the timer take it once");
    }

    #[test]
    fn start_and_a_mode_switch_close_every_snackbar() {
        // An Undo left up changed the running session's settings, or
        // did nothing after a mode switch. Every start (button, widget,
        // starred preset) goes through the Start tap's start branch.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let at = lib.find("fn begin_session(").unwrap();
        let start = &lib[at..at + lib[at..].find("s.start_session(").unwrap()];
        assert!(start.contains("\n    finish_notice(ui);\n"), "unconditionally");
        assert_eq!(lib.matches("begin_session(&ui, &state, settings,").count(), 2, "the Start tap and a track that plays");
        let at = lib.find("ui.on_mode_changed(move |idx| {").unwrap();
        let switch = &lib[at..at + lib[at..].find("\n        });").unwrap()];
        assert!(switch.contains("finish_notice(&ui);"));
    }

    #[test]
    fn back_keeps_working_after_a_text_field() {
        // A text field that let go of focus (confirmed, cleared, or its
        // dialog closed) left nothing focused, so Back reached no
        // handler and Android sent the app to the background.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        assert!(slint.contains("property <bool> text-focused: TextInputInterface.text-input-focused;"));
        assert!(slint.contains("changed text-focused => {\n        if !self.text-focused {\n            root-focus.focus();"));
    }

    #[test]
    fn editing_a_pattern_loads_its_stored_points_and_kind() {
        // #139: on a phone without amplitude control, Edit rounded the
        // stored points to off/full and forced Bar, and Save synced that.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let at = lib.find("ui.on_pattern_edit(move |uuid| {").unwrap();
        let edit = &lib[at..at + lib[at..].find("\n        });").unwrap()];
        assert!(edit.contains("ui.set_ve_chart_kind(ve_kind_index(p.chart_kind));"));
        assert!(edit.contains("ve_model.set_vec(start.intensities);"), "core's points, unrounded");
        assert!(!edit.contains("ve_maybe_binarize"), "stored points load unrounded");
    }

    #[test]
    fn vibration_save_applies_typed_duration_and_points_first() {
        // #142: the `changed` handlers run after the click, so Save read
        // the old curve. Duration first: it clamps Points synchronously.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        // A commit that changes a value calls its `edited` at once (#454).
        assert!(slint.contains(
            "ve-duration-stepper.commit();\n                    ve-points-stepper.commit();\n                    root.vibration-editor-save();"
        ));
    }

    /// `main.slint` and its `VolumeSlider` component, for the source checks below.
    fn volume_slider_source() -> (String, String) {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        let at = slint.find("component VolumeSlider inherits Rectangle {").unwrap();
        let slider = slint[at..at + slint[at..].find("\n}\n").unwrap()].to_string();
        (slint, slider)
    }

    /// The body of the slider's `if event.kind == PointerEventKind.<kind>` branch.
    fn pointer_branch<'a>(slider: &'a str, kind: &str) -> &'a str {
        let b = &slider[slider.find(&format!("PointerEventKind.{kind} {{")).unwrap() + kind.len() + 19..];
        b[..b.find('}').unwrap()].trim()
    }

    /// #11: the keyboard covered half a dialog and Enter did nothing.
    /// Every modal card centers above the keyboard (below the status
    /// bar), Enter confirms a single-field dialog while its button is
    /// enabled, Enter in a number field takes the number and closes the
    /// keyboard, and the keyboard closes with every dialog.
    #[test]
    fn dialogs_center_above_the_keyboard() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        assert!(slint.contains("export global KeyboardArea {"));
        // The window feeds it: its height less the keyboard's (the
        // position is in screen coordinates in split screen).
        assert!(slint.contains("KeyboardArea.bottom = root.height - root.virtual-keyboard-size.height;"));
        assert!(slint.contains("KeyboardArea.top = root.status-bar-inset + 16px;"));
        for watch in ["changed height =>", "changed virtual-keyboard-size =>", "changed status-bar-inset =>"] {
            assert!(slint.contains(watch), "{watch}");
        }
        // Centered above the keyboard, below the status bar; a card too tall
        // keeps its buttons above the keyboard first.
        assert!(slint.contains("return max(0px, min(root.top, root.bottom - h), (root.bottom - h) / 2);"));
        assert_eq!(slint.matches("y: KeyboardArea.card-y(self.height);").count(), 1, "DialogFrame, every modal card");
        assert_eq!(slint.matches("y: (parent.height - self.height) / 2;").count(), 3, "only the volume slider's bars and thumb");
        // Enter confirms, while the button would.
        assert!(slint.contains("function accept() {\n            if (root.name-dialog-valid && !root.name-dialog-busy) {\n                root.name-dialog-confirm();"));
        assert_eq!(slint.matches(".accept(); }").count(), 1, "the one name dialog");
        assert!(slint.contains("accepted => { name-dialog.accept(); }"));
        // The field is disabled while converting, as the button is gone then.
        assert!(slint.contains("enabled: !root.name-dialog-busy;"));
        // The name field takes the focus as its dialog opens, its text
        // selected before the focus, so typing replaces it (as GTK) and
        // the keyboard gets both in one message.
        let line = "init => { self.select-all(); self.focus(); }";
        assert!(slint.contains(&format!("accepted => {{ name-dialog.accept(); }}\n                {line}")));
        assert_eq!(slint.matches(line).count(), 1, "only the name dialog");
        // Number fields: take the number, close the keyboard.
        assert_eq!(slint.matches("accepted => { self.clear-focus(); KeyboardArea.hide(); }").count(), 2, "spin box and stepper row");
        assert!(slint.contains("changed modal => {\n        if (root.modal == Modal.none) {\n            KeyboardArea.hide();"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        assert!(lib.contains("ui.global::<KeyboardArea>().on_hide(hide_soft_keyboard);"));
    }

    /// The suggested export name is core's, as on Linux.
    #[test]
    fn the_export_takes_its_name_from_core() {
        let ui = ui_code();
        let kotlin = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("kotlin/MeditateFilePickerActivity.kt")).unwrap();
        assert!(ui.contains("data_io::export_file_name(meditate_core::time::now_local_naive())"));
        assert!(!ui.contains("meditate-sessions") && !kotlin.contains("meditate-sessions"));
    }

    /// The Sound page has a Bluetooth group right after Bells: the
    /// explanation, the lead-in switch, its length in hundredths of a
    /// second revealed by the switch, and Test as a Play/Stop pill.
    #[test]
    fn the_bluetooth_group_holds_the_lead_in() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        let page = prefs_page(&slint, "sound");
        let bt = page.find("SectionHeading { text: @tr(\"Bluetooth\"); }").unwrap();
        assert!(page.find("title: @tr(\"Play Bells as Alarm\");").unwrap() < bt, "right after Bells");
        let group = &page[bt..];
        assert!(group.contains("@tr(\"Bluetooth devices fall asleep after 30 to 60 seconds of silence."));
        assert!(group.contains("title: @tr(\"Wake-up Lead-in for Bluetooth\");"));
        assert!(group.contains("checked <=> root.prefs-lead-in-on;"));
        assert!(group.contains("toggled(value) => { root.lead-in-toggled(value); }"));
        assert!(group.contains("shown: root.prefs-lead-in-on && root.prefs-lead-in-readable;"));
        assert!(group.contains("enabled: root.prefs-lead-in-readable;"));
        assert!(group.contains("label: @tr(\"Length (Seconds)\");"));
        assert!(group.contains("value <=> root.prefs-lead-in-hundredths;"));
        assert!(group.contains("min-value: root.lead-in-min-hundredths;") && group.contains("max-value: root.lead-in-max-hundredths;"));
        assert!(group.contains("hundredths: true;"));
        assert!(group.contains("edited => { root.lead-in-length-changed(root.prefs-lead-in-hundredths); }"));
        assert!(group.contains("text: @tr(\"Test\");"));
        assert!(group.contains("playing: root.volume-previewing == VolumeSlot.lead-in-test;"));
        assert!(group.contains("clicked => { root.lead-in-test(); }"));
        // The stepper shows and takes "1,00" (the catalogue's decimal sign).
        assert!(slint.contains("input-type: root.hundredths ? InputType.decimal : InputType.number;"));
        assert!(slint.contains("let typed = Hundredths.parse(input.text);"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let load = &lib[lib.find("fn load_lead_in(ui: &MainWindow) {").unwrap()..];
        let load = &load[..load.find("\n}\n").unwrap()];
        assert!(load.contains("ui.set_prefs_lead_in_on(") && load.contains("ui.set_prefs_lead_in_hundredths("));
        assert!(prefs_load(&lib).contains("load_lead_in(ui);"));
        assert!(lib.contains("meditate_core::settings_keys::write_bluetooth_wake_lead_in(&db, v)"));
        assert!(lib.contains("meditate_core::settings_keys::write_bluetooth_wake_lead_in_secs(&db, f64::from(hundredths) / 100.0)"));
        assert!(lib.contains("play_volume_preview(&ui, VolumeSlot::LeadInTest, meditate_core::seeds::BUNDLED_WOODBLOCK_UUID, meditate_core::bell_volume::BellVolume::default());"));
        assert!(lib.contains("ui.global::<Hundredths>().on_parse(|text| super::app::parse_hundredths(&text).unwrap_or(-1));"));
    }

    #[test]
    fn typed_seconds_become_hundredths() {
        assert_eq!(super::parse_hundredths("1,25"), Some(125));
        assert_eq!(super::parse_hundredths(" 1.5 "), Some(150));
        assert_eq!(super::parse_hundredths("2"), Some(200));
        assert_eq!(super::parse_hundredths("0,125"), Some(13));
        assert_eq!(super::parse_hundredths("x"), None);
        assert_eq!(super::parse_hundredths(""), None);
        assert_eq!(super::parse_hundredths("inf"), None);
    }

    /// #10: the Sound page starts with a Bells group with the
    /// explanation under its heading and the switch, which loads the
    /// saved value on open and saves a tap through the synced settings.
    #[test]
    fn the_bells_group_holds_the_alarm_switch() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        let page = prefs_page(&slint, "sound");
        let bells = page.find("SectionHeading { text: @tr(\"Bells\"); }").unwrap();
        assert_eq!(page[..bells].matches("SectionHeading {").count(), 0, "first on the page");
        let group = &page[bells..page.find("SectionHeading { text: @tr(\"Bluetooth\"); }").unwrap()];
        assert!(group.contains("@tr(\"If you have trouble with bells not playing or vibrating, you can turn this option on. Bells then play and vibrate on the alarm channel"));
        assert!(group.contains("title: @tr(\"Play Bells as Alarm\");"));
        assert!(group.contains("checked <=> root.prefs-bells-as-alarm;"));
        assert!(group.contains("toggled(value) => { root.bells-as-alarm-toggled(value); }"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        assert!(lib.contains("ui.set_prefs_bells_as_alarm(bells_as_alarm());"));
        assert!(lib.contains("ui.on_bells_as_alarm_toggled("));
        // A failed save shows the stored value again, like the accent.
        assert!(prefs_load(&lib).contains("ui.set_prefs_bells_as_alarm("));
        assert!(lib.contains("save_switch(&ui, meditate_core::settings_keys::BELLS_AS_ALARM_KEY, v, MainWindow::set_prefs_bells_as_alarm);"));
    }

    #[test]
    fn a_touched_volume_slider_holds_the_page_still() {
        // #199: a drag that drifted up or down let the page take the
        // touch and the slider snapped back. The touch handover only
        // happens on the phone, so this checks the wiring.
        let (slint, slider) = volume_slider_source();
        // Held before anything else on down. Up and cancel free it only
        // once Slint has finished that event: the lift also sends a move
        // the page would read as a swipe from where the finger landed.
        assert!(pointer_branch(&slider, "down").starts_with("SliderTouch.held = true;\n                free-page.stop();"), "down holds the page, and an earlier lift's pending free can't free it");
        let up = pointer_branch(&slider, "up");
        assert!(up.starts_with("root.released(root.value);"), "up saves the value");
        assert!(up.ends_with("free-page.start();"), "up frees it after the event");
        assert!(pointer_branch(&slider, "cancel").ends_with("free-page.start();"), "cancel frees it after the event");
        assert!(slider.contains(
            "free-page := Timer {\n        interval: 0ms;\n        running: false;\n        triggered => {\n            self.stop();\n            SliderTouch.held = false;"
        ));
        assert_eq!(slider.matches("SliderTouch.held = false;").count(), 1);
        // The setup page and the interval bell editor, the only pages with a volume slider.
        for page in ["setup-stack.preferred-height;", "max(self.height, ie-scroll.preferred-height);"] {
            assert!(slint.contains(&format!("content-height: {page}\n            interactive: !SliderTouch.held;")), "{page}");
        }
    }

    #[test]
    fn a_cancelled_volume_drag_puts_the_slider_back() {
        // #144: when the page takes over a drag, the slider got a cancel
        // it ignored and kept showing a value that was never saved.
        let (_, slider) = volume_slider_source();
        assert!(slider.contains("root.pressed-value = root.value;"), "down remembers the value");
        assert!(pointer_branch(&slider, "cancel").starts_with("root.value = root.pressed-value;\n                root.value-changed(root.value);"));
        assert!(!pointer_branch(&slider, "cancel").contains("released"), "a cancel saves nothing");
    }

    /// The Session and Bells rows exist once for all three modes, so
    /// a fix to one can no longer miss the other two (they drifted
    /// before, 01d8b61). Mode-only rows say which mode shows them.
    #[test]
    fn setup_rows_are_shared_by_every_mode() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let whole = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        // The setup only: Preferences has a Bells group of its own (#10).
        let slint = &whole[..whole.find("// ── Running screen").unwrap()];
        for once in [
            "title: @tr(\"Session\");\n                    subtitle: root.session-summary;",
            "title: @tr(\"Bells\");\n                    subtitle: root.bells-summary;",
            "@tr(\"Stopwatch Mode\")",
            "@tr(\"Keep Screen Awake\")",
            "active <=> root.label-active;",
            "value-text: root.duration-text;",
            "current-index <=> root.cues-mode;",
            "active <=> root.end-bell-active;",
        ] {
            assert_eq!(slint.matches(once).count(), 1, "{once} once for all modes");
        }
        let guarded = |row: &str, guard: &str| {
            let at = slint.find(row).expect(row);
            let before = &slint[..at];
            let open = before.rfind(" : ").unwrap();
            assert!(before[..open].ends_with(guard), "{row} is shown {guard}");
        };
        guarded("CuesRow {\n                    title: @tr(\"Cues\");", "if !root.breath-mode");
        // Duration in every mode, set where the time is: not for a stopwatch,
        // nor in Guided without a file or while Start opens it.
        assert!(whole.contains("property <bool> time-tappable: !root.stopwatch-on && (!root.guided-mode || (root.guided-duration-secs > 0 && !root.guided-opening));"));
        assert!(slint.contains("value-text: root.duration-text;\n                    enabled: root.time-tappable;"));
        guarded("ExpanderGroup {\n                    title: @tr(\"Starting Bell\");", "if root.timer-mode");
    }

    #[test]
    fn every_dialog_is_one_modal() {
        // Dialogs were 20 booleans listed by hand in the Back chain and
        // in close-all; a widget start left four of them open over the
        // session. One `modal` property can't forget one.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        assert!(slint.contains("export enum Modal {"));
        assert!(slint.contains("in-out property <Modal> modal;"));
        assert!(!slint.contains("-dialog-open") && !slint.contains("recovery-wipe-confirm-open"));
        assert!(!lib.contains("_dialog_open(") && !lib.contains("wipe_confirm_open("));

        let body = |name: &str| {
            let at = lib.find(name).unwrap();
            lib[at..at + lib[at..].find("\n}\n").unwrap()].to_string()
        };
        // Back closes the open dialog before any page, and a session
        // start closes it too, except a guided import still transcoding.
        let back = &lib[lib.find("ui.on_back_pressed(").unwrap()..];
        let first = back.find("if ").unwrap();
        let dialog = &back[first..first + back[first..].find("\n            }\n").unwrap()];
        assert!(dialog.starts_with("if ui.get_modal() != Modal::None {") && dialog.ends_with("dismiss_modal(&ui);\n                return;"));
        assert!(body("fn close_transient_overlays(").contains("dismiss_modal(ui);"));
        let dismiss = body("fn dismiss_modal(");
        assert!(dismiss.contains("if ui.get_name_dialog_busy() {\n            return;"));
        // A sync-raised conflict waits until no dialog is open.
        assert!(body("fn check_label_conflicts(").contains("if ui.get_modal() != Modal::None {\n        return;"));
    }

    /// Tapping Save does not blur a number field, so the vibration
    /// editor saved the value from before the typing (#13); and a
    /// field left focused kept its keyboard or popup over the next
    /// page. Same pattern as the interval editor.
    #[test]
    fn the_vibration_editor_commits_and_releases_its_numbers() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        assert!(slint.contains("ve-duration-stepper := StepperRow {"));
        assert!(slint.contains("ve-points-stepper := StepperRow {"));
        let save = slint.find("clicked => { root.vibration-editor-save(); }");
        assert!(save.is_none(), "Save commits before it saves");
        let at = slint.find("root.vibration-editor-save();").unwrap();
        let before = &slint[at - 300..at];
        assert!(before.contains("ve-duration-stepper.commit();") && before.contains("ve-points-stepper.commit();"));
        // Closing lets go through the page stack (`every_page_close_lets_go_of_focus`).
        assert!(slint.contains("clicked => { root.let-go(); }"), "a background tap releases");
    }

    /// A write that failed closed its page or dialog as if it had
    /// saved, and Undo dropped its error (#4): every one now says so,
    /// and the pages stay open with what was typed.
    #[test]
    fn failed_writes_are_reported() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let body = |sig: &str| {
            let at = lib.find(sig).unwrap_or_else(|| panic!("{sig}"));
            &lib[at..at + lib[at..].find("\n        });\n").unwrap()]
        };
        let save = body("ui.on_edit_save_tap(");
        assert!(save.contains("show_failure(&ui, ui.global::<Tr>().invoke_save_failed());"), "edit save reports");
        assert!(!save.contains("editing_session.borrow_mut().take()"), "the edit survives a failure");
        let bell = body("ui.on_interval_editor_save(");
        assert!(bell.contains("write_ok("), "interval bell save reports");
        assert!(bell.contains("let original = editing_ib.borrow().clone();"), "the bell edit survives a failure");
        assert!(body("ui.on_delete_label_confirm(").contains("delete_ok("), "label delete reports");
        // Label create and rename report in the name dialog (#410).
        let name = body("ui.on_name_dialog_confirm(");
        for target in ["NameTarget::LabelCreate => {", "NameTarget::LabelRename(id) => {"] {
            let arm = &name[name.find(target).expect(target)..];
            assert!(arm[..arm.find("\n                }\n").unwrap()].contains("name_saved(&ui, \"labels."), "{target} reports");
        }
        let undo = body("ui.on_snackbar_action_tap(");
        // The guided one reports by offering its Undo again.
        assert_eq!(undo.matches("write_ok(").count() + undo.matches("delete_ok(").count(), 4, "every Undo write reports");
        assert!(!undo.contains("let _ = db."));
    }

    /// Editing a session of 24 h or more cut it to 23 h (#5); a
    /// label renamed or deleted from the chooser left stale cards,
    /// the open editor's dead label failed its Save (#6), and the
    /// Log filter kept the old name (#34).
    #[test]
    fn log_edits_keep_long_sessions_and_follow_label_changes() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        // Core's limit, from the session's stored length (as Linux), so a
        // lowered 30 h can be set back.
        assert!(slint.contains("max-value: root.dialog-hours-max;"));
        assert!(lib.contains("let max = meditate_core::format::duration_hours_max(edit_original(ui.get_edit_original_secs()));"));
        assert!(lib.contains("meditate_core::format::duration_hours_max(None)"), "Setup");
        let body = |sig: &str| {
            let at = lib.find(sig).unwrap();
            &lib[at..at + lib[at..].find("\n        });\n").unwrap()]
        };
        let rename = body("ui.on_name_dialog_confirm(");
        let rename = &rename[rename.find("NameTarget::LabelRename(id) => {").unwrap()..];
        let rename = &rename[..rename.find("\n                }\n").unwrap()];
        assert!(rename.contains("reset_log_feed(") && rename.contains("refresh_after_label_change("), "the editor's name through refresh_label_users");
        let delete = body("ui.on_delete_label_confirm(");
        assert!(delete.contains("reset_log_feed(") && !delete.contains("if ui.get_filter_label_id() != filtered"));
        assert!(delete.contains("refresh_after_label_change("), "an editor on the label lets it go through refresh_label_users");
        let menu = std::fs::read_to_string(root.join("material-1.0/ui/components/drop_down_menu.slint")).unwrap();
        assert!(menu.contains("changed items => {\n        root.update_text(root.current_index);"));
    }

    /// Month and weekday names were English in US order (#29), the
    /// week always began on Monday (#25), Edit Session ignored the
    /// 12-hour clock (#26), and the pickers were English (#30).
    #[test]
    fn dates_follow_the_phone_locale() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        let kt = std::fs::read_to_string(root.join("kotlin/MeditateAbout.kt")).unwrap();
        for chrono_name in ["format(\"%a", "format(\"%b", "format(\"%B", "d.format(format.as_str())"] {
            assert!(!lib.contains(chrono_name), "{chrono_name} is English");
        }
        assert!(lib.matches("locale_date(").count() >= 7, "every date name goes through the locale");
        assert!(kt.contains("getBestDateTimePattern(") && kt.contains("firstDayOfWeek"));
        assert!(slint.contains("use_24_hour_format: root.clock-24h;"));
        assert!(slint.contains("root.render-time(root.edit-start-time.hour, root.edit-start-time.minute)"));
        assert!(lib.contains("ui.on_render_time("));

        let mut ids: Vec<String> = ["Select time", "Ok", "Hour", "Minute", "Enter date", "{} Hours or minutes of {}"]
            .iter()
            .map(|m| format!("msgid \"{m}\"\nmsgstr \""))
            .collect();
        for day in ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"] {
            ids.push(format!("msgctxt \"One-letter abbrev for {day}\"\nmsgid \""));
        }
        for lang in LANGS {
            let po = po(lang);
            for id in &ids {
                let at = po.find(id.as_str()).unwrap_or_else(|| panic!("{lang}: {id}"));
                let rest = &po[at + id.len()..];
                let msgstr = &rest[rest.find("msgstr \"").unwrap() + 8..];
                assert!(!msgstr.starts_with('"'), "{lang}: {id} translated");
            }
        }
    }

    /// Stats inputs come from core (#18), the day caption sums the
    /// cards (#35), and the Timer's streak line is filled (#22).
    #[test]
    fn stats_come_from_core_and_the_streak_line_is_set() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        assert!(lib.contains("meditate_core::insights::stats_page_from_db(db, now, "));
        assert!(!lib.contains("total_secs_since_from_db"));
        assert!(lib.contains("ui.set_streak_text("));
        // The trend compares rolling 30-day windows, and says so.
        assert!(slint.contains("@tr(\"{}% vs the 30 days before ({} vs {})\""));
        assert!(!slint.contains("vs last month"));
        for lang in LANGS {
            let po = po(lang);
            let id = "msgid \"{}% vs the 30 days before ({} vs {})\"\nmsgstr \"";
            let at = po.find(id).unwrap_or_else(|| panic!("{lang}: trend"));
            assert!(!po[at + id.len()..].starts_with('"'), "{lang}: trend translated");
        }
        // "3 Monate" pushed Material's padded segments past the card.
        let period = slint.find("current-index <=> root.stat-chart-period;").unwrap();
        let toggle = block(&slint, slint[..period].rfind("ModeToggle {").unwrap());
        assert!(toggle.contains("current-index <=> root.stat-chart-period;") && !toggle.contains("equal-width: false;"), "the period toggle fits the card");
        assert!(slint.contains("@tr(\"Start your streak today\")"));
        assert!(slint.contains("@tr(\"1 day streak\" | \"{n} day streak\" % n)"));
        for lang in LANGS {
            let po = po(lang);
            for id in ["msgid \"Start your streak today\"\nmsgstr \"", "msgid \"1 day streak\"\nmsgid_plural \"{n} day streak\"\nmsgstr[0] \""] {
                let at = po.find(id).unwrap_or_else(|| panic!("{lang}: {id}"));
                assert!(!po[at + id.len()..].starts_with('"'), "{lang}: {id} translated");
            }
        }
    }

    /// HE-AAC imported at half speed: the decoder's real rate and
    /// channels arrive as a format change that was ignored (#21).
    /// A failed setup leaked the codecs and extractor (#38).
    #[test]
    fn the_importer_follows_the_decoder_and_releases_on_failure() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let kt = std::fs::read_to_string(root.join("kotlin/MeditateGuidedImport.kt")).unwrap();
        let drain = kt.find("val outIx = decoder.dequeueOutputBuffer(info, timeoutUs)").unwrap();
        let after = &kt[drain..drain + 600];
        assert!(after.contains("MediaCodec.INFO_OUTPUT_FORMAT_CHANGED"), "the decoder's format change is read");
        assert!(after.contains("decoder.outputFormat"));
        assert!(kt.contains("private class Resampler(\n        inRate: Int,\n        private val outRate: Int,\n        private val inChannels: Int,\n        private val outChannels: Int,"));
        let fun = kt.find("private fun transcodeToOpusOgg(").unwrap();
        let body = &kt[fun..];
        let try_at = body.find("try {").unwrap();
        for setup in ["MediaCodec.createDecoderByType(", "MediaCodec.createEncoderByType(", "MediaMuxer(dest", "extractor.setDataSource(src)"] {
            assert!(body.find(setup).unwrap() > try_at, "{setup} sits inside the try");
        }
        let probe = &kt[kt.find("fun probeWith(").unwrap()..];
        assert!(probe[..probe.find("\n    }\n").unwrap()].contains("finally { ex.release() }"));
    }

    /// Every bell core seeds is compiled into the phone app, so none is
    /// seeded with no file to extract.
    #[test]
    fn every_bundled_bell_is_compiled_in() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let sounds = std::fs::read_to_string(root.join("src/sounds.rs")).unwrap();
        for (.., file) in meditate_core::seeds::BUNDLED_BELL_SOUNDS {
            assert!(sounds.contains(&format!("(\"{file}\", include_bytes!(\"../assets/sounds/{file}\")),")), "{file}");
        }
    }

    /// Deleting a custom bell left its audio on disk.
    #[test]
    fn a_deleted_bell_takes_its_file() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let at = lib.find("ui.on_bell_delete_confirm(").unwrap();
        let body = &lib[at..at + lib[at..].find("\n        });\n").unwrap()];
        assert!(body.contains("db.delete_bell_sound_with_files(&uuid, &dir.join(\"sounds\"))"), "the row, then its file");
        // Its preview stops first, also when the delete then fails.
        // Every preview of it, also a Volume row ringing it.
        let stop = body.find("stop_previews_of(&ui, &uuid);").expect("stops its preview");
        assert!(ui_fn(&lib, "fn stop_previews_of(").contains("for kind in PreviewKind::all() {\n        stop_preview(ui, kind, Some(id));"));
        assert!(stop < body.find("delete_bell_sound_with_files(").unwrap());
    }

    /// The recovery buttons ran off their card and the interval Kind
    /// toggle clipped its third option (#23); Russian Discard read as
    /// Cancel (#11); German mixed "Label" and "Kategorie" (#32).
    #[test]
    fn layouts_fit_and_wording_is_consistent() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        let push = slint.find("text: @tr(\"Push My Data\");").unwrap();
        assert!(slint[push - 300..push].contains("VerticalLayout {"), "recovery buttons stack");
        let wipe = slint.find("text: @tr(\"Wipe Local\");").unwrap();
        assert!(push < wipe, "the primary action comes first");
        let kind = slint.find("current-index <=> root.ie-kind;").unwrap();
        assert!(slint[kind - 500..kind].contains("DropDownMenu {\n                        label: @tr(\"Kind\");"), "Kind is a dropdown, like GTK");
        let ru = po("ru");
        assert!(ru.contains("msgid \"Discard\"\nmsgstr \"Удалить\""));
        assert!(ru.contains("msgid \"Discard Session?\"\nmsgstr \"Удалить сессию?\""));
        assert!(!po("de").contains("Kategorie"), "one German term");
    }

    /// A session's settings come from core, as in GTK (R3).
    #[test]
    fn session_settings_come_from_core() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        assert!(lib.contains("meditate_core::session::SessionSettings::start_from_db(&db, mode, guided)"));
        assert!(!lib.contains("fn build_session_settings("));
    }

    /// Nothing showed which preset Setup currently matches. The
    /// matching one is tinted, its text in the matching on-colour, and
    /// every local change re-checks it.
    #[test]
    fn the_active_preset_is_highlighted() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        let item = &slint[slint.find("export struct PresetItem {").unwrap()..];
        assert!(item[..item.find('}').unwrap()].contains("    selected: bool,"));
        assert!(slint.contains("fill: item.selected ? MaterialPalette.secondary-container : transparent;"));
        assert!(slint.contains("color: item.selected ? MaterialPalette.on-secondary-container : MaterialPalette.on-surface;"));
        assert!(slint.contains("checkable: true;\n                            selected: item.selected;"));
        let starred = &lib[lib.find("fn preset_items(").unwrap()..];
        assert!(starred[..starred.find("\n}\n").unwrap()].contains("PresetList::Setup => meditate_core::preset_config::active_presets(db, mode, &presets, service::dnd_supported())?,"));
        let watch = lib.find("if local_watch.as_mut().is_some_and(|w| w.take_new()) {").unwrap();
        assert!(lib[watch..watch + 300].contains("refresh_preset_list(&ui, current_mode.get());"));
    }

    /// Units and sentences come from the translations: Rust wrote
    /// English "1h 4m" and "3 sessions" (#27, #28), and a sentence
    /// glued around a name couldn't be translated whole (#31).
    #[test]
    fn ui_text_is_translated_whole() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        // No sentence glued from translated pieces.
        for (i, _) in slint.match_indices("@tr(") {
            let mut depth = 0;
            let end = slint[i..].char_indices().find_map(|(k, c)| {
                match c { '(' => depth += 1, ')' => { depth -= 1; if depth == 0 { return Some(i + k + 1); } } _ => {} }
                None
            }).unwrap();
            assert!(!slint[end..].trim_start().starts_with('+'), "glued after: {}", &slint[i..end]);
            assert!(!slint[..i].trim_end().ends_with('+'), "glued before: {}", &slint[i..end]);
        }
        assert!(!slint.contains("+ \"s\"") && !slint.contains("+ \"m\""), "units come from Tr");

        let at = lib.find("fn render_hm(").unwrap();
        let hm = &lib[at..at + lib[at..].find("\n}\n").unwrap()];
        assert!(hm.contains("invoke_n_hours(") && hm.contains("invoke_n_mins("));
        assert!(!lib.contains("format!(\"{dur} · {n} sessions\")"), "By label uses the day caption");
        assert!(!lib.contains("format!(\"{:.1}s\""), "chart seconds come from Tr");
        // "2 Std 10 Min" was cut off in a fixed 44 px axis column.
        assert!(slint.contains("width: max(44px, ymax-text.preferred-width, ymid-text.preferred-width);"));

        let ids = [
            "msgid \"{} of {}\"\nmsgstr \"",
            "msgid \"{n}h\"\nmsgid_plural \"{n}h\"\nmsgstr[0] \"",
            "msgid \"{n}m\"\nmsgid_plural \"{n}m\"\nmsgstr[0] \"",
            "msgid \"{}s\"\nmsgstr \"",
            "msgid \"Replace '{}'s saved configuration with the current settings?\"\nmsgstr \"",
            "msgid \"'{}' will be removed from this device and any synced peers.\"\nmsgstr \"",
            // An interval bell's title, one sentence per case.
            "msgid \"{0} +/-{1}\"\nmsgstr \"",
            "msgid \"{0}, +{1}\"\nmsgstr \"",
            "msgid \"{0} +/-{1}, +{2}\"\nmsgstr \"",
            // Startup: the notices, the damage dialog, the open-failure page.
            "msgid \"Some defaults couldn't be created. Free up storage; Meditate tries again at the next start.\"\nmsgstr \"",
            "msgid \"The session from before the crash couldn't be saved. Meditate tries again at the next start; if this repeats, free up storage.\"\nmsgstr \"",
            "msgid \"Database damaged\"\nmsgstr \"",
            "msgid \"Meditate found damage in its database file. Export your sessions now as a backup.\"\nmsgstr \"",
            "msgid \"Export\"\nmsgstr \"",
            "msgid \"Database is newer than this app\"\nmsgstr \"",
            "msgid \"Your data was saved by a newer version of Meditate (database version {}, this app reads up to {}). Install the newest Meditate; your data stays as it is.\"\nmsgstr \"",
            "msgid \"Couldn't open database\"\nmsgstr \"",
            "msgid \"Check that this device has free storage, then restart Meditate. If it still fails, report it and attach the diagnostics.\"\nmsgstr \"",
            "msgid \"Quit\"\nmsgstr \"",
        ];
        for lang in LANGS {
            let po = po(lang);
            for id in ids {
                let at = po.find(id).unwrap_or_else(|| panic!("{lang}: {id}"));
                assert!(!po[at + id.len()..].starts_with('"'), "{lang}: {id} translated");
            }
        }
    }

    /// The Session and Bells rows sum up their pages (GitHub #20).
    #[test]
    fn setup_summaries_are_translated() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        for tr in ["@tr(\"No bells\")", "@tr(\"{n} interval bell\" | \"{n} interval bells\" % "] {
            assert!(slint.contains(tr), "main.slint: {tr}");
        }
        let ids = ["msgid \"No bells\"\nmsgstr \"", "msgid \"{n} interval bell\"\nmsgid_plural \"{n} interval bells\"\nmsgstr[0] \""];
        for lang in LANGS {
            let po = po(lang);
            for id in ids {
                let at = po.find(id).unwrap_or_else(|| panic!("{lang}: {id}"));
                assert!(!po[at + id.len()..].starts_with('"'), "{lang}: {id} translated");
            }
        }
    }

    /// "Server URL" didn't say the app needs the WebDAV address and an
    /// app password (GitHub #18).
    #[test]
    fn nextcloud_help_is_translated() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let texts = ["WebDAV URL", "Use the WebDAV address from Files > Files settings, and an app password from Personal settings > Security."];
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        for text in texts {
            assert!(slint.contains(&format!("@tr(\"{text}\")")), "main.slint: {text}");
        }
        let ids = texts.map(|t| format!("msgid \"{t}\"\nmsgstr \""));
        for lang in LANGS {
            let po = po(lang);
            for id in &ids {
                let at = po.find(id.as_str()).unwrap_or_else(|| panic!("{lang}: {id}"));
                assert!(!po[at + id.len()..].starts_with('"'), "{lang}: {id} translated");
            }
        }
    }

    /// Page headers drifted (the editors' text Cancel pushed Save off
    /// screen in German, #23); one header keeps them alike. The sync
    /// icon had no label for TalkBack (#39).
    #[test]
    fn pages_share_one_header() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        let at = slint.find("component PageHeader inherits HorizontalLayout {").unwrap();
        let header = &slint[at..at + slint[at..].find("\n}\n").unwrap()];
        assert_eq!(slint.matches("Icons.arrow-back").count(), 1, "only inside PageHeader");
        assert!(header.contains("icon: root.action-text == \"\" ? Icons.arrow-back : Icons.close;"));
        assert!(header.contains("tooltip: root.action-text == \"\" ? @tr(\"Back\") : @tr(\"Cancel\");"), "TalkBack says Back or Cancel");
        // "Muster bearbeiten" pushed Save off the screen.
        assert!(header.contains("WrapText {"), "a long title can't push Save away");
        for back in ["labels-back", "interval-bells-back", "bell-chooser-back", "pattern-chooser-back",
            "preset-chooser-back", "guided-manage-back", "preferences-back", "prefs-section-back", "diag-back", "local-back"] {
            assert!(slint.contains(&format!("back => {{ root.{back}(); }}")), "{back}");
        }
        for cancel in ["edit-cancel-tap", "interval-editor-cancel", "vibration-editor-cancel"] {
            assert!(slint.contains(&format!("back => {{ root.{cancel}(); }}")), "{cancel}");
        }
        assert_eq!(slint.matches("PageHeader {").count(), 16);
        assert!(slint.contains("accessible-label: root.sync-indicator-tooltip;"));
    }

    /// Android hands the app the whole bottom-edge swipe (to the last
    /// app) as a touch. The bar's colour doesn't block input, so the
    /// log card behind it took the release as a tap and opened Edit.
    #[test]
    fn the_bottom_bar_swallows_touches() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        let bar = slint.find("height: root.nav-bar-height + root.bottom-bar-inset;").unwrap();
        let nav = bar + slint[bar..].find("NavigationBar {").unwrap();
        assert!(slint[bar..nav].contains("TouchArea {}"), "behind the NavigationBar, over the page");
    }

    /// Eight dialogs drew their scrim and card by hand and drifted
    /// apart: three widths, six titles cut instead of wrapped (#465,
    /// #474). Every dialog now sits in one frame.
    #[test]
    fn every_dialog_has_one_frame() {
        let slint = slint_code();
        let frame = component(&slint, "DialogFrame");
        assert!(frame.contains("ScrimArea {\n        tapped => { root.cancel(); }"), "a tap outside cancels");
        assert!(frame.contains("width: min(340px, root.width - 32px);"));
        assert!(frame.contains("WrapText {"), "the title wraps");
        assert!(frame.contains("@children"));
        // One scrim, one card, one width in the whole layout.
        assert_eq!(slint.matches("background: MaterialPalette.scrim.with-alpha(0.32);").count(), 1);
        assert_eq!(slint.matches("y: KeyboardArea.card-y(self.height);").count(), 1);
        assert!(!slint.contains("min(320px") && !slint.contains("min(280px"));
        assert_eq!(slint.matches("min(340px").count(), 1);

        let confirm = component(&slint, "ConfirmDialog");
        assert!(confirm.contains("DialogFrame {"));
        assert!(confirm.contains("@children"), "Delete Sound adds its name");
        assert!(confirm.contains("enabled: root.confirm-enabled;"), "Import the Rest gates its button");
        assert_eq!(confirm.matches("horizontal-alignment: center;").count(), 2, "subtitle and body centred (the title is the frame's)");

        let by_hand: Vec<&str> = slint
            .match_indices("if root.modal == Modal.")
            .filter_map(|(i, _)| {
                let line = &slint[i..i + slint[i..].find('\n').unwrap()];
                line.ends_with(" Rectangle {").then(|| &line["if root.modal == Modal.".len()..line.find(" :").unwrap()])
            })
            .collect();
        assert!(by_hand.is_empty(), "{by_hand:?}");
        for own in ["name : name-dialog := DialogFrame {", "recovery : DialogFrame {", "sync-status : DialogFrame {", "label-conflict : DialogFrame {"] {
            assert!(slint.contains(&format!("if root.modal == Modal.{own}")), "{own}");
        }
        // The filter sheet stays alive while closed: its DropDownMenu
        // shows no text when rebuilt.
        assert!(slint.contains("DialogFrame {\n        visible: root.filter-sheet-open;"));
        // Name dialogs (#415), and Custom Time, Preparation Time and Daily Goal.
        // And the damaged-database dialog.
        assert_eq!(slint.matches(" ConfirmDialog {").count(), 14);
    }

    /// Custom Time closed silently at 0:00 (#475); Daily Goal was a
    /// free text field checked in the layout; Preparation Time stepped
    /// by 1 where Linux steps by 5.
    #[test]
    fn the_time_dialogs_are_number_fields() {
        let slint = slint_code();
        let spin = component(&slint, "VerticalSpinBox");
        // − / + snap to the next multiple of the step: 13 gives 15 and 10.
        assert!(spin.contains("in property <int> step: 1;"));
        assert!(spin.contains("root.value = Math.min(root.max-value, (Math.floor(root.value / root.step) + 1) * root.step);"));
        assert!(spin.contains("root.value = Math.max(root.min-value, (Math.ceil(root.value / root.step) - 1) * root.step);"));
        // The value follows the typing, so Set knows it at once.
        assert!(spin.contains("edited => { root.take-typed(); }"));
        // A field typed into and emptied again goes back to its number,
        // not to the half-typed one: Prep at 30, "4" typed and deleted.
        assert!(spin.contains("            : root.shown;"));
        assert!(spin.contains("root.shown = root.value;\n                        self.text = \"\";"));

        let dialog = |modal: &str| {
            let at = slint.find(&format!("if root.modal == Modal.{modal} : ConfirmDialog {{")).unwrap_or_else(|| panic!("{modal}"));
            &slint[at..at + slint[at..].find("\n    }\n").unwrap()]
        };
        // A screen reader's tap on the grey Set did set 0:00: the
        // button's accessible action ignored `enabled`.
        assert!(component(&slint, "ConfirmButton").contains("accessible-action-default => { if (root.enabled) { base.clicked(); } }"));
        let custom = dialog("duration");
        assert!(custom.contains("confirm-enabled: root.dialog-hours > 0 || root.dialog-minutes > 0;"));
        assert_eq!(component(&slint, "ConfirmDialog").matches("clicked => { if (root.confirm-enabled) { root.confirm(); } }").count(), 2, "a grey Set never confirms");
        assert!(custom.contains("confirm-text: @tr(\"Set\");"));
        let prep = dialog("prep");
        assert!(prep.contains("step: 5;") && prep.contains("min-value: root.prep-min-secs;") && prep.contains("max-value: root.prep-max-secs;"));
        let goal = dialog("goal");
        assert!(goal.contains("value <=> root.goal-dialog-mins;"));
        // TalkBack named the old Goal field; the number keeps a name.
        assert!(spin.contains("accessible-label: root.name;"));
        assert!(goal.contains("name: @tr(\"Minutes per day\");") && prep.contains("name: @tr(\"Seconds\");"));
        // One place formats the number.
        assert_eq!(spin.matches("\"0\" + ").count(), 1);
        assert!(spin.contains("input.text = root.padded(root.value);") && spin.contains("text: root.padded(root.shown);"));
        let pale = component(&slint, "PaleNumber");
        assert!(pale.contains("color: MaterialPalette.on-surface.with-alpha(MaterialPalette.disable-opacity);") && pale.contains("accessible-role: none;"));
        assert!(spin.contains("init => { root.sync-text(); }"), "the number shows as the dialog opens");
        assert!(goal.contains("min-value: root.goal-min-mins;") && goal.contains("max-value: root.goal-max-mins;"));
        assert!(goal.contains("root.prefs-goal-mins = root.goal-dialog-mins;"));
        assert!(!slint.contains("goal-valid") && !slint.contains("set-goal") && !slint.contains("goal-dialog-text"));
        assert!(slint.contains("root.goal-dialog-mins = root.prefs-goal-mins;"), "seeded on tap, so Cancel keeps the goal");
    }

    #[test]
    fn a_partly_unreadable_file_asks_before_importing() {
        // A file is read before anything is written; one with unreadable
        // lines is imported in part only when the user says so, and
        // Cancel writes nothing. Like GTK.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let code = lib.split("#[cfg(test)]\nmod tests").next().unwrap();
        assert!(code.contains("match parsed.question() {\n                None => write_import(ui, &parsed),"));
        assert!(code.contains("ui.set_modal(Modal::ImportUnreadable);"));
        assert_eq!(code.matches("data_io::import_parsed(").count(), 1, "one write");
        let at = code.find("ui.on_import_unreadable_confirm(").unwrap();
        assert!(code[at..at + 400].contains("PENDING_IMPORT.take()"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        assert!(slint.contains("confirm-enabled: root.import-can-write;"));
        // "Den Rest importieren" ran past the card beside "Abbrechen":
        // the buttons stack, one per line.
        let at = slint.find("if root.modal == Modal.import-unreadable : ConfirmDialog {").unwrap();
        assert!(slint[at..at + 400].contains("stacked: true;"));
        assert!(slint.contains("if root.stacked : VerticalLayout {"));
    }

    #[test]
    fn a_guided_import_shrinks_or_refuses_what_sync_cannot_carry() {
        // A WAV guide was kept as-is: past ~10 minutes it imported,
        // synced its row and never its audio, and nothing said why.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let kt = std::fs::read_to_string(root.join("kotlin/MeditateGuidedImport.kt")).unwrap();
        // Rust names the destination (a guided WAV gets `.ogg`, pinned by
        // a_wav_bell_import_keeps_its_wav_name); Kotlin keeps only a same-extension file.
        assert!(kt.contains("if (ext == dest.substringAfterLast('.', \"\") || (ext == \"wav\" && !canConvert)) {"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        assert!(lib.contains("meditate_core::sound::keep_if_syncable(std::path::Path::new(&dest))"));
        assert!(lib.contains("AudioFileError::TooLargeToSync => ui.global::<Tr>().invoke_too_large_to_sync()"));
    }

    #[test]
    fn startup_clears_what_interrupted_imports_left() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let at = lib.find("fn open_database(").unwrap();
        let open = &lib[at..at + lib[at..].find("\n}\n").unwrap()];
        // Core's startup sweeps the leftover files of these folders.
        assert!(open.contains("meditate_core::startup::open_for_app(") && open.contains("&sounds_dir,\n        &dir.join(\"guided\"),"));
        // A screen rebuild finds the database open and only rescues: no
        // sweep under a running sync or import (#424, #435).
        let rebuild = &open[open.find("if let Some(db) = DATABASE.get() {").expect("rebuild branch")..];
        let rebuild = &rebuild[..rebuild.find("\n    }\n").unwrap()];
        assert!(rebuild.contains("meditate_core::startup::rescue(") && rebuild.contains("return Startup {"));
        assert!(open.find("DATABASE.get()") < open.find("open_for_app("));
        // Copies of earlier picks go at the first open only: a rebuild
        // keeps the Open File selection's copy.
        let first = open.find("crate::app::remove_old_picked_copies(&dir)").expect("the first open drops old copies");
        assert!(!rebuild.contains("remove_old_picked_copies") && first < open.find("open_for_app(").unwrap());
    }

    /// Only a pick the app takes drops the older copies: a refused one
    /// leaves the selection and its copy as they were.
    #[test]
    fn only_an_accepted_pick_drops_older_copies() {
        let lib = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui.rs")).unwrap();
        let code = lib.split("#[cfg(test)]\nmod tests").next().unwrap();
        assert_eq!(code.matches("crate::app::remove_other_picked_copies(").count(), 2);
        let guided = &code[code.find("fn try_guided_pick(").unwrap()..];
        let guided = &guided[..guided.find("\n}\n").unwrap()];
        let after_match = guided.find("let (path, name, dur) =").unwrap();
        assert!(guided[after_match..].contains("crate::app::remove_other_picked_copies(std::path::Path::new(&path))"));
        let sound = &code[code.find("guided::take_pending_sound_pick(app)").unwrap()..];
        let sound = &sound[..sound.find("Some(Err(e)) =>").unwrap()];
        let accepted = &sound[..sound.find("} else {").unwrap()];
        assert!(accepted.contains("crate::app::remove_other_picked_copies(std::path::Path::new(&pick.path))"));
    }

    /// A full disk showed as an unreadable server reply (#266).
    #[test]
    fn the_local_file_reason_is_translated() {
        assert_translated("A synced file couldn't be saved on this device. Free up storage, then sync again.");
    }

    #[test]
    fn the_file_lines_are_translated() {
        for text in ["Some files weren't synced", "{}: too large to download. Import it on this device instead.", "{}: can't be read on this device. Import it again.", "{}: couldn't be saved on this device. Free up storage."] {
            assert_translated(text);
        }
    }

    /// `text` is a `@tr` in the layout and has all nine translations.
    fn assert_translated(text: &str) {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        assert!(slint.contains(&format!("@tr(\"{text}\"")), "{text} in main.slint");
        let id = format!("msgid \"{text}\"\nmsgstr \"");
        for lang in LANGS {
            let po = po(lang);
            let at = po.find(&id).unwrap_or_else(|| panic!("{lang}: {text}"));
            assert!(!po[at + id.len()..].starts_with('"'), "{lang}: {text} translated");
        }
    }

    #[test]
    fn refused_uploads_show_by_name_and_retry_sends_them_again() {
        // Like GTK: automatic syncs skip a refused file, the status
        // names it, Sync Now in the status dialog tries it again.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        assert!(lib.contains("SyncIndicatorState::NotSynced(files) => {"));
        let tap = &lib[lib.find("ui.on_sync_status_sync_tap(").unwrap()..];
        let tap = &tap[..tap.find("trigger_sync(\"status dialog (sync now)\");").expect("Sync Now still syncs")];
        assert!(tap.contains("meditate_core::sync::indicator::sync_now(&db)"), "core decides what Sync Now releases");
        assert!(tap.contains("invoke_save_failed()"), "a failed release says so, as on Linux");
    }

    /// A sync that never started for want of a password only reached
    /// the log. Core's runner records it; the status says what to do,
    /// and its status offers only Enter Password (core's buttons).
    #[test]
    fn a_missing_password_shows_in_the_status() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        assert!(lib.contains("SyncIndicatorState::NeedsPassword => (tr.invoke_sync_needs_password()"));
        assert!(slint.contains("@tr(\"No password saved\")"));
        assert!(lib.contains("meditate_core::sync::runner::run_attempt("));
    }

    /// Save kept an empty password field with nothing stored for a
    /// changed URL, and Test sent the password over http. Both run the
    /// same checks now, so every error has its message.
    #[test]
    fn save_and_test_check_the_password_and_https_alike() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        assert!(!lib.contains("does not consult the keychain"));
        assert!(!lib.contains("does not validate URL scheme"));
        let text = &lib[lib.find("fn sync_settings_error_text(").unwrap()..];
        for e in ["E::InsecureUrl => tr.invoke_url_must_be_https()", "E::NoPassword => tr.invoke_enter_a_password()", "E::KeyringFailed | E::NoKeyring => tr.invoke_keystore_read_failed()"] {
            assert!(text.contains(e), "{e}");
        }
        assert_eq!(lib.matches("sync_settings_error_text(&ui, e)").count(), 2, "Save and Test");
    }

    /// Save and Test left the keyboard up over their messages, and the
    /// cursor handle and copy bar stayed after Preferences closed: Slint
    /// drops them only when the field loses focus. Losing it first also
    /// commits a word the keyboard is still composing, before Save reads.
    #[test]
    fn preferences_let_go_of_the_text_fields() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        assert!(slint.contains("clicked => { root.let-go(); root.prefs-save-tap(); }"));
        assert!(slint.contains("clicked => { root.let-go(); root.prefs-test-tap(); }"));
        // Closing lets go through the page stack (`every_page_close_lets_go_of_focus`).
    }

    /// A pick re-read the labels, so one a sync added after the sheet
    /// opened shifted the rows and the Log filtered by another label.
    #[test]
    fn the_filter_maps_a_pick_through_the_labels_it_shows() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let fn_body = |sig: &str| { let at = lib.find(sig).unwrap(); &lib[at..at + lib[at..].find("\n}\n").unwrap()] };
        let build = fn_body("fn refresh_filter_label_items(");
        let read = build.find("else { return; };").expect("a failed read leaves the list as it was");
        assert!(read < build.find("FILTER_LABEL_IDS.with(").unwrap());
        assert!(build.contains("FILTER_LABEL_IDS.with(|shown| *shown.borrow_mut() = ids);"), "remembers what it shows");
        assert!(build.contains("meditate_core::log(\"log.labels\""), "a failed read is logged (#545)");
        let at = lib.find("ui.on_filter_label_selected(").unwrap();
        let pick = &lib[at..at + lib[at..].find("\n        });").unwrap()];
        assert!(pick.contains("FILTER_LABEL_IDS.with(|shown| filter.pick(idx.max(0) as u32, &shown.borrow()))"));
        assert!(!lib.contains("all_labels_ordered"), "no second read");
        let reload = pick.find("reset_log_feed(").expect("a new filter reloads");
        assert!(pick[..reload].contains("if FILTER_LABEL_IDS"), "the same row does not");
        assert!(pick.contains("    }\n            ui.set_filter_sheet_open(false);"), "the sheet closes either way");
        // Active is display state of the two filter properties.
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        assert!(slint.contains("out property <bool> filter-has-active: root.filter-notes-only || root.filter-label-id > 0;"));
        assert!(!lib.contains("set_filter_has_active"));
    }

    /// A merge left an Edit or Done page on the merged-away label, so
    /// Save failed, and a Log filter on it showed nothing. It now gets
    /// Delete's cleanup, with the pick moved to the kept label.
    #[test]
    fn a_merge_cleans_up_like_a_delete() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let at = lib.find("ui.on_conflict_merge_tap(").unwrap();
        let merge = &lib[at..at + lib[at..].find("\n        });").unwrap()];
        let moved = merge.find("ui.set_edit_label_id(base_id as i32);").expect("the editor's pick follows");
        let cleanup = merge.find("refresh_after_label_change(&ui, mode);").expect("Delete's cleanup");
        assert!(moved < cleanup);
        assert!(merge.contains("refresh_filter_label_items(&ui);"));
    }

    /// Undo after a delete put the item at the end of its list: Undo
    /// carries the whole item and core restores its creation time.
    #[test]
    fn undo_puts_a_deleted_item_back_in_its_place() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        assert!(lib.contains("db.restore_preset(&p)"));
        assert!(lib.contains("meditate_core::guided::undo_delete(&db, &f)"));
        assert!(lib.contains("db.restore_vibration_pattern(&p)"));
    }

    /// Both labels of a sync pair carry one name: the dialog says it once.
    #[test]
    fn the_duplicate_label_dialog_names_the_shared_name() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let ui = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        assert!(ui.contains(r#"@tr("Two labels are named '{}'. One was created independently on another device.", name)"#));
        assert!(ui.contains("Tr.conflict-body(root.conflict-base-name)"));
    }

    #[test]
    fn a_failed_merge_says_so() {
        // It closed the dialog and did nothing, with no word.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        assert!(lib.contains("write_ok(&ui, \"label.merge\", lock_db().map(|db| db.merge_labels(duplicate_id, base_id)))"));
    }

    #[test]
    fn a_back_swipe_does_not_tap_a_backdrop() {
        // Android hands the app the whole back swipe (down, moves, up)
        // before the Back key, and a TouchArea clicks on any release
        // inside it: the backdrop closed the dialog, then Back closed
        // the page under it. A backdrop only counts a tap that stayed put.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        let at = slint.find("component ScrimArea inherits TouchArea {").unwrap();
        let def = &slint[at..at + slint[at..].find("\n}\n").unwrap()];
        assert!(def.contains("abs(self.mouse-x - self.pressed-x) < 16px && abs(self.mouse-y - self.pressed-y) < 16px"));
        let scrims: Vec<_> = slint.match_indices("background: MaterialPalette.scrim.with-alpha(0.32);").map(|(i, _)| i).collect();
        assert_eq!(scrims.len(), 1, "DialogFrame holds the scrim of every dialog");
        for at in scrims {
            let next = &slint[at..];
            let area = next.find("TouchArea {").unwrap_or(usize::MAX);
            assert!(next.find("ScrimArea {").unwrap() < area, "{}", &next[..120]);
        }
    }

    #[test]
    fn every_session_end_takes_one_path() {
        // Stop, Finish, Add and the natural end were four copies of
        // the end steps; only the tick's reset the Box Breath state,
        // and none reset the overtime label, so the old square or
        // "Add MM:SS" flashed on the next session.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let code = lib.split("#[cfg(test)]\nmod tests").next().unwrap();
        assert_eq!(code.matches("end_session(").count(), 2, "the helper and apply, which every end goes through");
        let at = code.find("fn end_session(").unwrap();
        let body = &code[at..at + code[at..].find("\n}\n").unwrap()];
        for step in [
            "hold_ended_session_snapshot(",
            "ui.set_bb_running_active(false);",
            "ui.set_overtime_add_label(ui.global::<Tr>().invoke_add_overtime(\"00:00\".into()));",
        ] {
            assert!(body.contains(step), "{step}");
        }
        for end in ["|s| s.stop(meditate_core::time::boot_time_now())", "|s| s.save_end(meditate_core::time::boot_time_now())", "|s| s.add_overtime(meditate_core::time::boot_time_now())"] {
            assert!(code.contains(&format!("apply(&ui, &state, {end})")), "{end} goes through apply");
        }
    }

    #[test]
    fn the_inhale_chooser_notes_the_breath_sounds() {
        use meditate_core::bell_volume::BellSlot;
        use meditate_core::db::{BellSoundCategory, Database, Phase};
        let db = Database::open_in_memory().unwrap();
        db.seed_all_non_audio().unwrap();
        db.import_bell_sound("b-1", "Mine", "/x/mine.ogg", "audio/ogg", BellSoundCategory::BoxBreath).unwrap();
        let air = meditate_core::seeds::BUNDLED_AIR_UUID;
        // (name, note, ticked, deletable)
        let rows: Vec<(String, bool, bool, bool)> = bell_choices(db.list_bell_sounds_for_slot(Some(BellSlot::BoxBreathCue(Phase::In))).unwrap(), air)
            .into_iter().map(|c| (c.name.to_string(), c.note, c.selected, c.deletable)).collect();
        assert_eq!(rows, [
            ("Mine".to_string(), false, false, true),
            ("Air".to_string(), true, true, false),
            ("Ocean".to_string(), true, false, false),
            ("Whisper".to_string(), true, false, false),
            ("Wind".to_string(), true, false, false),
            ("Natural".to_string(), true, false, false),
        ]);
        let slint = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/main.slint")).unwrap();
        let row = block(&slint, slint.find("for item in root.bell-chooser-items : LibraryRow {").unwrap());
        assert!(row.contains("subtitle: item.note ? @tr(\"Lasts as long as the phase\") : \"\";"), "the note shows under the name");
    }

    /// The phase rows on Setup name the sound that plays, as GTK's
    /// (`slot_sound_name`): a phase still on the Singing Bowl reads Air
    /// or Woodblock. The row code runs only on Android.
    #[test]
    fn the_phase_rows_name_the_sound_that_plays() {
        let code = ui_code();
        let rows = ui_fn(&code, "fn refresh_boxbreath_cues(");
        assert!(rows.contains("meditate_core::bells::slot_sound_name(db, BellSlot::BoxBreathCue(r.phase))"), "{rows}");
    }

    /// A made breath sound goes to the app's cache folder (beside
    /// `files/`), which the system may clear, not into the app's data.
    #[test]
    fn a_breath_sound_is_made_in_the_cache() {
        let code = ui_code();
        assert!(ui_fn(&code, "fn bell_sound_path(").contains("cache_dir()"));
        assert!(ui_fn(&code, "fn cache_dir(").contains(".internal_data_path()?.parent()?.join(\"cache\")"));
    }

    /// A preview whose phase length can't be read says only that (the
    /// read's own message), not "playback failed" on top.
    #[test]
    fn a_failed_phase_read_says_it_once() {
        let code = ui_code();
        let play = ui_fn(&code, "fn play(self, ui: &MainWindow");
        assert!(play.contains("meditate_core::breath_sound::preview_phase(db, slot)).ok_or(None)?"), "{play}");
    }

    #[test]
    fn the_interval_editor_chooses_among_the_bells() {
        use meditate_core::bell_volume::BellSlot;
        use meditate_core::db::{BellSoundCategory, Phase};
        assert_eq!(ChooserTarget::IntervalEditor.category(), BellSoundCategory::General);
        assert_eq!(ChooserTarget::Bell(BellSlot::BoxBreathCue(Phase::Out)).category(), BellSoundCategory::BoxBreath);
    }

    #[test]
    fn chooser_targets_are_typed() {
        // The label chooser routed picks by 0/1/2 and the bell and
        // pattern choosers by u8 codes 0-6; three more signal-mode
        // mappings in ui.rs disagreed with app.rs on their fallback.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        assert!(slint.contains("export enum LabelTarget {"));
        assert!(!slint.contains("chooser-target") && !lib.contains("chooser_target("));
        for gone in ["fn signal_mode_index(", "fn signal_mode_db_str(", "fn signal_mode_from_index(", "chooser_target: Rc<Cell<u8>>"] {
            assert!(!lib.contains(gone), "{gone}");
        }
        assert!(lib.contains("ChooserTarget::Bell(slot) =>"), "one pick arm for every Setup bell");
    }

    #[test]
    fn own_patterns_can_be_deleted_with_undo() {
        // The pattern chooser had no delete; GTK has one for patterns
        // you made (bundled ones stay), behind a dialog, with Undo.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        assert!(slint.contains("in property <[SoundChoice]> pattern-chooser-items: [];"));
        assert!(!slint.contains("NameChoice"));
        let row = block(&slint, slint.find("for item in root.pattern-chooser-items : LibraryRow {").unwrap());
        assert!(row.contains("has-delete: item.deletable;"));
        assert!(row.contains("delete => { root.pattern-delete-tap(item.uuid); }"));
        // Without Delete on bundled rows, the buttons must not take width from the name.
        assert!(component(&slint, "LibraryButtons").contains("horizontal-stretch: 0;"));
        let dialog = slint.find("if root.modal == Modal.pattern-delete : ConfirmDialog {").unwrap();
        let dialog = &slint[dialog..dialog + 400];
        assert!(dialog.contains("@tr(\"Delete Pattern?\")"));
        assert!(dialog.contains("@tr(\"Bells and Box Breath phases that reference this pattern will lose their vibration.\")"));

        assert!(lib.contains("deletable: !p.is_bundled,"));
        let at = lib.find("ui.on_pattern_delete_confirm(").unwrap();
        let confirm = &lib[at..at + lib[at..].find("\n        });").unwrap()];
        assert!(confirm.contains("db.delete_vibration_pattern(&uuid)"));
        assert!(confirm.contains("Some(app::PendingUndo::PatternDelete(pattern))"));
        // Only the deleted pattern's own preview stops, as a bell's.
        assert!(confirm.contains("stop_previews_of(&ui, &uuid);"));
        let at = lib.find("U::PatternDelete(p) => {").unwrap();
        assert!(lib[at..at + 500].contains("db.restore_vibration_pattern(&p)"));

        for lang in LANGS {
            let po = po(lang);
            assert!(po.contains("msgid \"Delete Pattern?\""), "{lang}");
        }
    }

    #[test]
    fn each_picked_csv_kind_reads_with_its_own_format() {
        let dir = std::env::temp_dir().join(format!("meditate-picked-kinds-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, text: &str| {
            let p = dir.join(name);
            std::fs::write(&p, text).unwrap();
            p
        };
        let ma = write(
            "ma.csv",
            "\"ID\",\"Length\",\"Started\",\"Completed\",\"Message\"\n\"1\",\"00:05\",\"2026-10-30 18:36\",\"2026-10-30 18:41\",\"\"\n",
        );
        let it = write("it.csv", "Started At,Duration,Type,Activity\n04/21/2026 08:30:00,00:10:00,T,Meditation\n");
        let backup = write("backup.csv", "start_time_unix,duration_secs,mode,label,note\n1712345678,600,timer,,\n");
        let read = |p: &std::path::Path, kind: &str| meditate_core::data_io::CsvFormat::parse(kind).read(p).unwrap();
        let rows = |p: &std::path::Path, kind: &str| read(p, kind).rows.len();
        assert_eq!(rows(&ma, "meditation-assistant"), 1);
        assert_eq!(rows(&ma, "meditate"), 0);
        assert_eq!(rows(&it, "insight"), 1);
        // Insight Timer's local time goes through core's DST-safe conversion.
        let it_start = meditate_core::data_io::insighttimer_started_at("04/21/2026 08:30:00").unwrap();
        assert_eq!(
            read(&it, "insight").rows[0].0.start_iso,
            meditate_core::time::unix_to_local_iso(it_start),
        );
        assert_eq!(rows(&it, "meditation-assistant"), 0);
        assert_eq!(rows(&backup, "meditate"), 1);
        assert_eq!(rows(&backup, "insight"), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_csv_pick_carries_its_path_and_kind() {
        assert_eq!(
            super::parse_csv_pick("/data/x.csv\ninsight"),
            Some(Ok(("/data/x.csv".into(), "insight".into()))),
        );
        assert_eq!(
            super::parse_csv_pick("/data/x.csv"),
            Some(Ok(("/data/x.csv".into(), "meditate".into()))),
        );
    }

    #[test]
    fn a_failed_csv_copy_reports_its_error() {
        // The copy failed: the user must hear about it, not see nothing.
        assert_eq!(
            super::parse_csv_pick("err:openInputStream null\nmeditate"),
            Some(Err("openInputStream null".into())),
        );
        assert_eq!(super::parse_csv_pick(""), None);
    }

    // ── Volume rows ─────────────────────────────────────────────

    #[test]
    fn volume_rows_are_typed_in_slint() {
        let slint = slint_code();
        assert!(slint.contains("export enum VolumeSlot { none, start, end, interval, inhale, hold-in, exhale, hold-out, lead-in-test }"));
        assert!(slint.contains("callback bell-volume-changed(VolumeSlot, float);"));
        assert!(slint.contains("callback bell-volume-released(VolumeSlot, float);"));
        assert!(slint.contains("in-out property <VolumeSlot> volume-previewing;"));
        let row = &slint[slint.find("export struct BbPhaseRow {").unwrap()..];
        assert!(row[..row.find('}').unwrap()].contains("    slot: VolumeSlot,"));
        for gone in ["bell-volume-changed(\"", "bell-volume-released(\"", "volume-previewing == \"", "phase.tag"] {
            assert!(!slint.contains(gone), "{gone}");
        }
        let ui = ui_code();
        assert!(ui.contains("slot: phase_slot(phase),"), "each phase row names its own slot");
        assert!(!ui.contains("\"lead-in-test\""));
    }

    /// Which bells may ring in which mode is decided in
    /// `meditate_core::bells`: the session builder takes the starting
    /// and interval bells from the core helpers, passing the mode,
    /// never from a literal "none" (issue #3: Timer bells rang in
    /// Guided and Box Breath because the mode never reached core).
    #[test]
    fn every_session_takes_its_bells_from_core_with_its_mode() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui.rs");
        let source = std::fs::read_to_string(path).unwrap();
        for literal in ["bells: Vec::new()", "bells: vec![]", "starting_bell: None"] {
            assert!(!source.contains(literal), "found `{literal}`");
        }
        // Core's SessionSettings::start_from_db reads them, with the mode (R3).
        assert_eq!(source.split("#[cfg(test)]\nmod tests").next().unwrap().matches("SessionSettings::start_from_db(").count(), 1);
        assert_eq!(source.matches("session_bells_from_db(").count(), 0);
        assert_eq!(source.matches("starting_bell_cue_from_db(").count(), 0);
    }

    use super::*;

    /// Picked files of three types, an import and an orphan-free name.
    fn picked_dir(test: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("meditate-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let old = std::time::SystemTime::now() - Duration::from_secs(11 * 60);
        for name in ["guided/transient.mp3", "guided/transient.ogg", "guided/transient", "guided/transient.4711.mp4", "guided/u1.ogg", "sounds/transient.wav", "sounds/u2.wav"] {
            let path = dir.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::File::create(&path).unwrap().set_modified(old).unwrap();
        }
        dir
    }

    fn names(dir: &std::path::Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    #[test]
    fn picked_copies_go_at_startup() {
        let dir = picked_dir("picked_copies_go_at_startup");
        remove_old_picked_copies(&dir);
        assert_eq!(names(&dir.join("guided")), ["u1.ogg"]);
        assert_eq!(names(&dir.join("sounds")), ["u2.wav"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_waiting_pick_keeps_its_copy_at_startup() {
        let dir = picked_dir("a_waiting_pick_keeps_its_copy_at_startup");
        std::fs::write(dir.join("sound_pick"), "err:offline").unwrap();
        remove_old_picked_copies(&dir);
        assert_eq!(names(&dir.join("guided")), ["u1.ogg"]);
        assert_eq!(names(&dir.join("sounds")), ["transient.wav", "u2.wav"]);
        // A pick that landed: its folder keeps its copies.
        std::fs::write(dir.join("guided/transient.ogg"), "").unwrap();
        std::fs::File::options().write(true).open(dir.join("guided/transient.ogg")).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(3600)).unwrap();
        std::fs::write(dir.join("guided_pick"), format!("{}\nTalk.ogg\n60\n", dir.join("guided/transient.ogg").display())).unwrap();
        remove_old_picked_copies(&dir);
        assert_eq!(names(&dir.join("guided")), ["transient.ogg", "u1.ogg"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_fresh_copy_stays_at_startup() {
        let dir = picked_dir("a_fresh_copy_stays_at_startup");
        std::fs::write(dir.join("guided/transient.m4a"), "still copying").unwrap();
        // A clock set back a little while copying: the copy looks written
        // in the near future and stays; one far ahead is stale.
        let ahead = |secs| std::time::SystemTime::now() + Duration::from_secs(secs);
        std::fs::File::create(dir.join("sounds/transient.ogg")).unwrap().set_modified(ahead(300)).unwrap();
        std::fs::File::create(dir.join("sounds/transient.mp3")).unwrap().set_modified(ahead(3600)).unwrap();
        remove_old_picked_copies(&dir);
        assert_eq!(names(&dir.join("guided")), ["transient.m4a", "u1.ogg"]);
        assert_eq!(names(&dir.join("sounds")), ["transient.ogg", "u2.wav"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_new_pick_drops_the_older_copies() {
        let dir = picked_dir("a_new_pick_drops_the_older_copies");
        // An earlier pick still copying (Back left its screen while it ran).
        std::fs::write(dir.join("guided/transient.99.flac"), "still copying").unwrap();
        remove_other_picked_copies(&dir.join("guided/transient.ogg"));
        assert_eq!(names(&dir.join("guided")), ["transient.99.flac", "transient.ogg", "u1.ogg"]);
        assert_eq!(names(&dir.join("sounds")), ["transient.wav", "u2.wav"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A bell keeps a WAV or OGG as what it is and converts the rest to
    /// OGG, as on Linux; a guided file is always `<uuid>.ogg`.
    #[test]
    fn a_wav_bell_import_keeps_its_wav_name() {
        let dir = std::path::Path::new("/data/meditate");
        let at = |kind, src: &str| import_dest(dir, kind, "u1", std::path::Path::new(src));
        assert_eq!(at(ImportKind::Bell, "/x/transient.wav"), dir.join("sounds/u1.wav"));
        assert_eq!(at(ImportKind::Bell, "/x/transient.WAV"), dir.join("sounds/u1.wav"));
        assert_eq!(at(ImportKind::Bell, "/x/transient.ogg"), dir.join("sounds/u1.ogg"));
        assert_eq!(at(ImportKind::Bell, "/x/transient.mp3"), dir.join("sounds/u1.ogg"));
        assert_eq!(at(ImportKind::Guided, "/x/transient.wav"), dir.join("guided/u1.ogg"));
        let mime = |p: &str| meditate_core::sound::import_target(&dir.join(p)).1;
        assert_eq!(mime("sounds/u1.wav"), "audio/wav");
        assert_eq!(mime("sounds/u1.ogg"), "audio/ogg");
    }
    use meditate_core::session::SessionShape;

    // ── start_session: what plays at the start ─────────────────

    fn timer_settings_with_starting_bell(prep_secs: Option<u32>) -> SessionSettings {
        SessionSettings {
            shape: SessionShape::TimerCountdown { target_secs: 600 },
            prep_secs,
            starting_bell: Some(meditate_core::bells::BellCue {
                sound_uuid: "start-sound".into(),
                vibration_pattern_uuid: "start-pattern".into(),
                signal_mode: meditate_core::db::SignalMode::Sound,
                volume: Default::default(),
            }),
            ..Default::default()
        }
    }

    fn starting_bells(effects: &[Effect]) -> usize {
        effects.iter().filter(|e| matches!(e, Effect::Fire { channel: meditate_core::session::FireChannel::Starting, .. })).count()
    }

    #[test]
    fn starting_without_prep_rings_the_starting_bell_at_once() {
        let t = start_with(timer_settings_with_starting_bell(None), Duration::from_secs(100));
        assert!(t.is_running());
        assert_eq!(starting_bells(&t.effects), 1, "{:?}", t.effects);
    }

    #[test]
    fn starting_with_prep_rings_the_starting_bell_when_prep_ends() {
        let t0 = Duration::from_secs(100);
        let t = start_with(timer_settings_with_starting_bell(Some(10)), t0);
        assert_eq!(starting_bells(&t.effects), 0, "{:?}", t.effects);
        let mut state = t.state;
        let mut later = Vec::new();
        for secs in 1..=10 {
            later.extend(state.tick(t0 + Duration::from_secs(secs)));
        }
        assert_eq!(starting_bells(&later), 1, "{later:?}");
    }

    #[test]
    fn starting_with_no_starting_bell_plays_nothing() {
        for prep in [None, Some(10)] {
            let settings = SessionSettings {
                starting_bell: None,
                ..timer_settings_with_starting_bell(prep)
            };
            let t = start_with(settings, Duration::from_secs(100));
            assert!(t.effects.is_empty(), "prep {prep:?}: {:?}", t.effects);
        }
    }

    /// The start effects must reach the phone: the shell dispatches
    /// the effects of the transition `start_session` returns.
    #[test]
    fn the_shell_dispatches_the_start_effects() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui.rs");
        let lib = std::fs::read_to_string(path).unwrap();
        assert_eq!(lib.matches(".start_session(").count(), 1);
        assert!(lib.contains("apply(ui, state, |s| s.start_session(settings, started, now));"), "through apply");
        let apply = &lib[lib.find("fn apply(").unwrap()..];
        let apply = &apply[..apply.find("\n}\n").unwrap()];
        assert!(apply.contains("let effects = f(&mut s);\n    dispatch_effects(&effects);"), "apply dispatches what the transition returns");
        let app = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/app.rs"),
        )
        .unwrap();
        let code = app.split("#[cfg(test)]\nmod tests").next().unwrap();
        assert!(!code.contains("start_signals"), "use Session::start");
        assert_eq!(code.matches("Session::start(").count(), 1);
    }

    /// An ended session stays recoverable until Save or Discard: every
    /// end path holds the snapshot with the final duration, and only
    /// the three ways off the Done screen (Save, Discard, Back) clear
    /// it. Clearing at the end lost the session when Android killed
    /// the app on the Done screen.
    /// A sync request that arrives while a sync runs must get one
    /// more pass, not be dropped. Core's `SyncCoordinator` owns that
    /// rule (GTK uses it too); the shell only spawns the worker.
    #[test]
    fn sync_requests_go_through_the_core_coordinator() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui.rs");
        let lib = std::fs::read_to_string(path).unwrap();
        let code = lib.split("#[cfg(test)]\nmod tests").next().unwrap();
        assert!(!code.contains("SYNC_IN_FLIGHT"), "the old drop-if-busy flag is gone");
        assert!(
            code.contains("static SYNC_COORDINATOR: meditate_core::sync::coordinator::SyncCoordinator"),
            "one coordinator for the whole app",
        );
        let trigger = code.find("fn trigger_sync(").expect("trigger_sync");
        let body = &code[trigger..trigger + code[trigger..].find("\n}\n").unwrap()];
        assert!(body.contains("SYNC_COORDINATOR.request()"), "requests go to the coordinator");
        assert!(body.contains("SYNC_COORDINATOR.drain("), "the worker runs core's loop");
        // The spinner reads the same coordinator, so the "done" edge
        // must come after drain has freed the slot, not inside a pass
        // (that left the indicator spinning forever).
        assert!(code.contains("SYNC_COORDINATOR.is_in_flight()"));
        let drain = body.find("SYNC_COORDINATOR.drain(").unwrap();
        let after = &body[drain..];
        let drain_end = after.find("\n        });").expect("drain call closes inside the worker");
        assert!(
            !after[..drain_end].contains("SYNC_UI_DIRTY"),
            "the indicator is flagged inside a pass, while the slot is still taken",
        );
        assert!(after[drain_end..].contains("SYNC_UI_DIRTY.store(true"), "flag the indicator after drain");
    }

    /// When a sync brings in changes from another device, the screens
    /// they touch re-read them, whichever page is open. Core decides
    /// what changed (`Refresh`, also for a failed pass); the shell
    /// re-reads.
    #[test]
    fn screens_re_read_what_a_sync_changed() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui.rs");
        let lib = std::fs::read_to_string(path).unwrap();
        let code = lib.split("#[cfg(test)]\nmod tests").next().unwrap();
        let body_of = |sig: &str| {
            let at = code.find(sig).unwrap_or_else(|| panic!("missing {sig}"));
            &code[at..at + code[at..].find("\n}\n").unwrap()]
        };

        // Every attempt's changes are kept, a failed one's too.
        let trigger = body_of("fn trigger_sync(");
        let drain = &trigger[trigger.find("SYNC_COORDINATOR.drain(").unwrap()..];
        let drain = &drain[..drain.find("\n        });").unwrap()];
        assert!(drain.contains("                    mark_pulled,\n"), "handed to the tick per attempt, so the screens update before a retry's wait");
        // No account, no worker (GTK's should_attempt gate).
        assert!(trigger.contains("if !sync_configured() {"));
        let configured = body_of("fn sync_configured(");
        assert!(configured.contains("meditate_core::sync::should_attempt"));
        assert!(configured.contains("try_lock()"), "callers may hold the DB lock");

        // One re-read list covering every synced surface.
        let refresh = body_of("fn refresh_after_pull(");
        for call in [
            "load_setup_for_mode(",
            "bell_names_changed(ui);",
            "refresh_label_users(",
            "refresh_filter_label_items(",
            "refresh_preset_list(",
            "guided_files_changed(",
            "refresh_widget(",
            "reset_log_feed(",
            "refresh_stats(",
        ] {
            assert!(refresh.contains(call), "refresh_after_pull misses {call}");
        }
        assert!(!refresh.contains("trigger_sync("), "re-reading must not start another sync");

        // The tick takes what the passes changed, once.
        let tick = &code[code.find("let pulled = SYNC_PULLED").expect("the tick takes the changes")..];
        let tick = &tick[..tick.find("// Test-connection outcome").expect("the next tick step")];
        assert!(tick.contains("std::mem::replace(&mut *slot, meditate_core::db::Refresh::NONE)"));
        let call = &tick[tick.find("refresh_after_pull(").expect("re-reads")..];
        assert!(call[..call.find(')').unwrap()].contains("pulled,"), "what the passes changed");

        // Wipe-local re-reads everything now (empty) and again when its
        // sync brings the data back.
        let wipe = &code[code.find("ui.on_recovery_wipe_confirm_tap(").unwrap()..];
        let wipe = &wipe[..wipe.find("\n        });").unwrap()];
        assert!(wipe.contains("mark_pulled(meditate_core::db::Refresh::ALL);"), "wipe-local re-reads every screen through the tick");
    }

    /// Every local change that needs syncing starts a sync: core
    /// counts them where they are recorded, and the tick loop starts
    /// a sync when the count moves. Write paths don't call
    /// trigger_sync themselves, so none can forget it; only triggers
    /// that aren't a synced write stay explicit.
    #[test]
    fn local_changes_start_a_sync_from_one_place() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui.rs");
        let lib = std::fs::read_to_string(path).unwrap();
        let code = lib.split("#[cfg(test)]\nmod tests").next().unwrap();

        assert!(code.contains("fn local_change_watch("), "one watch over core's count");
        let take = code.find(".take_new()").expect("the tick loop asks the watch");
        let after = &code[take..take + 300];
        assert!(after.contains("trigger_sync(\"local change\")"), "and starts a sync");

        let mut reasons: Vec<&str> = code
            .match_indices("trigger_sync(\"")
            .map(|(i, m)| {
                let rest = &code[i + m.len()..];
                &rest[..rest.find('"').unwrap()]
            })
            .collect();
        reasons.sort_unstable();
        assert_eq!(
            reasons,
            [
                "app resume",                // launch and every return to the app
                "local change",              // every synced write
                "prefs save",                // new account; not a synced write
                "recovery push-local",       // re-queues events, records none
                "recovery wipe-local",       // pull everything back
                "status dialog (sync now)",  // Sync Now in the status dialog
            ],
            "write paths must not trigger sync themselves",
        );
    }

    /// Coming back to the app pulls what other devices wrote in the
    /// meantime, like GTK syncing on every activation. Android
    /// reports a resume at launch too, so one trigger covers both.
    #[test]
    fn the_app_syncs_whenever_it_comes_to_the_foreground() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui.rs");
        let lib = std::fs::read_to_string(path).unwrap();
        let code = lib.split("#[cfg(test)]\nmod tests").next().unwrap();

        assert!(!code.contains("slint::android::init(android_app)"), "init must listen to lifecycle events");
        let init = code.find("slint::android::init_with_event_listener(").expect("listener init");
        let listener = &code[init..];
        let resume = &listener[listener.find("MainEvent::Resume").expect("reacts to resume")..];
        let resume = &resume[..resume.find("PollEvent::Main(MainEvent::Pause)").unwrap()];
        assert!(resume.contains("trigger_sync(\"app resume\")"), "a resume starts a sync");
        assert!(!code.contains("trigger_sync(\"app launch\")"), "launch is a resume; no second trigger");
    }

    /// Every drop file is read and removed by one helper, a failed
    /// audio-pick copy reports `err:` like the CSV path (#19), each
    /// import owns its cancel/result/progress files (#9), and an
    /// import that never started stops the spinner.
    #[test]
    fn drop_files_take_one_path_and_report_failures() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
        let guided = read("src/guided.rs");
        let widget = read("src/widget.rs");
        for (src, name) in [(&guided, "guided.rs"), (&widget, "widget.rs")] {
            assert!(!src.contains("remove_file(&path)"), "{name} reads drop files only through drop_file::take");
        }
        assert!(read("src/drop_file.rs").contains("pub fn take(app: &AndroidApp, name: &str) -> Option<String>"));

        let picker = read("kotlin/MeditateFilePickerActivity.kt");
        let at = picker.find("private fun copyAndProbe(").unwrap();
        let copy = &picker[at..at + picker[at..].find("\n    }\n").unwrap()];
        assert!(copy.contains("MeditateDropFile.write(this, dropFile, MeditateDropFile.err(e))"), "a failed guided or bell copy says so");
        assert!(copy.contains("dest.delete()"), "and leaves no partial copy");
        // Each pick gets a name of its own, so it never writes over the
        // selection's copy, and the start-up sweep's list can't hold it
        // when it lands while the app starts.
        assert!(copy.contains("val dest = File(dir, \"transient.\" + System.nanoTime() + extOf(name))"), "a copy of its own");
        assert!(!copy.contains("renameTo") && !copy.contains("File(dir, \"transient\""));
        assert!(copy.contains("if (noAudio) dest.delete()"), "a refused pick keeps no copy");
        // A copy closes only its own pick's screen, also after a rotation (#445).
        assert!(picker.contains("runOnUiThread { finishShown(mine) }") && picker.contains("if (mine != pick) return"));

        let import = read("kotlin/MeditateGuidedImport.kt");
        for name in ["guided_import_cancel", "guided_import_result", "guided_import_progress"] {
            assert!(!import.contains(&format!("\"{name}\"")), "{name} carries the import's id");
        }
        assert!(!guided.contains("fn clear_import_"), "per-import names need no clearing");
        let lib = read("src/ui.rs");
        assert!(!lib.contains("clear_import_"));

        assert!(guided.contains("call::<()>(app, &kotlin::START_IMPORT, &args).is_some()"), "start_import reports a failure");
        let confirm = &lib[lib.find("ui.on_name_dialog_confirm(").unwrap()..];
        let start = &confirm[confirm.find("guided::start_import(").expect("checks the start")..];
        assert!(start[..1200].contains("set_name_dialog_busy(false)"), "no endless spinner");
        assert!(start[..1200].contains("invoke_audio_import_failed()"), "and the user hears why");
    }

    #[test]
    fn a_breath_pattern_that_cannot_be_read_is_never_written_back_as_the_default() {
        // #291 / #306: the snapshot and the two writes that start from
        // the stored pattern read it inside core, with the error passed
        // on, never through the reader that falls back to 4-4-4-4.
        let code = ui_code();
        assert!(ui_fn(&code, "fn snapshot_setup(").contains("preset_config::current_setup(&db, mode)"));
        let write = ui_fn(&code, "fn write_breathing(");
        assert!(write.contains("settings_keys::edit_breathing("));
        assert!(write.contains("setting_saved("), "a failed read or write says so");
        for name in ["bb_adjust", "duration_set"] {
            let at = handler(&code, name);
            assert!(at.contains("write_breathing("), "{name}");
            assert!(!at.contains("get_bb_") && !at.contains("read_breathing("), "{name}: from the stored pattern");
        }
    }

    /// The phase tiles' limits are core's: Slint wrote 20 and the
    /// minima by hand.
    #[test]
    fn the_phase_limits_come_from_core() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        let tile = &slint[slint.find("component PhaseTile").unwrap()..];
        let tile = &tile[..tile.find("\n}\n").unwrap()];
        assert!(!tile.contains("< 20") && tile.contains("root.seconds < root.max-seconds"));
        assert!(!slint.contains("min-seconds: 1;") && !slint.contains("min-seconds: 0;"));
        let ui = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        assert!(ui.contains("ui.set_bb_phase_max(meditate_core::breath::PHASE_MAX_SECS as i32)"));
        assert!(ui.contains("min_seconds: phase.min_secs() as i32"));
    }

    /// Settings sync, so a pull must reload the per-mode Setup values
    /// the same way a mode switch and startup do; it reloaded only the
    /// label switch.
    #[test]
    fn setup_values_load_from_one_place() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let code = lib.split("#[cfg(test)]\nmod tests").next().unwrap();
        let at = code.find("fn load_setup_for_mode(").expect("one loader");
        let loader = &code[at..at + code[at..].find("\n}\n").unwrap()];
        // Core reads them all (`SetupValues`, as GTK); the loader shows them.
        let read = "setup_read(ui, \"setup.load\", |db| meditate_core::preset_config::SetupValues::from_db(db, mode))";
        assert!(loader.contains(read) && code.matches("SetupValues::from_db(").count() == 1, "{loader}");
        let at = code.find("fn refresh_after_pull(").unwrap();
        let pull = &code[at..at + code[at..].find("\n}\n").unwrap()];
        assert!(pull.contains("load_setup_for_mode(ui, mode)"), "a pull reloads Setup");
        assert_eq!(code.matches("load_setup_for_mode(&ui, ").count(), 1, "the mode switch, which startup goes through too (#419)");
        assert_eq!(code.matches("load_setup_for_mode(ui, ").count(), 3, "apply, pull, reload_setup");
        assert!(code.contains("    select_mode(&ui, remembered.unwrap_or(current_mode.get()));"));
    }

    /// A guided session starts only if its track starts: the player
    /// reports failure instead of faking the track's end, the shell
    /// starts the track before the session (like GTK), and a failure
    /// shows "Couldn't start playback. Check the sound output and that the file still plays, then try again." with no session at all.
    #[test]
    fn a_guided_file_that_will_not_play_starts_no_session() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let kotlin = std::fs::read_to_string(root.join("kotlin/MeditateGuided.kt")).unwrap();
        let start = kotlin.find("fun startAudio(").expect("startAudio");
        let start_fn = &kotlin[start..start + kotlin[start..].find("\n    }\n").unwrap()];
        assert!(start_fn.starts_with("fun startAudio(context: Context, path: String, tree: String?, n: Long, session: Boolean): Boolean"),
            "the player reports whether the open started");
        let catch = &start_fn[start_fn.find("catch (e: Exception)").expect("failure branch")..];
        assert!(catch.contains("\"open_failed\"") && !catch.contains("\"ended\""), "a failed open must not pretend the track ended");

        let guided = std::fs::read_to_string(root.join("src/guided.rs")).unwrap();
        assert!(guided.contains("pub fn play(app: &AndroidApp, path: &str, local: Option<(&str, &str)>, session: bool) -> bool"));

        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let code = lib.split("#[cfg(test)]\nmod tests").next().unwrap();
        let tap = &code[code.find("ui.on_action_tap(move || {").unwrap()..];
        let tap = &tap[..tap.find("\n        });").unwrap()];
        let play = tap.find("guided::play(app, &pick.path, local, true)").expect("Start opens the track");
        let gate = &tap[play..];
        let gate = &gate[..gate.find("begin_session(").unwrap()];
        assert!(gate.contains("show_failure(&ui, ui.global::<Tr>().invoke_playback_failed());"), "a failure says so");
        let opens = &tap[..play];
        assert!(opens.contains("find_local_file_from_db(&db, l.id)"), "the document comes from the last walk, not the pick");
        let lookup = &opens[opens.find("find_local_file_from_db(&db, l.id)").unwrap()..];
        assert!(lookup.contains("invoke_playback_failed()") && !lookup.contains("local_save(") && !lookup.contains("write_failed"),
            "a failed read says playback failed, not Save failed");
        assert!(code.contains("OpenFailure::Missing => show_file_missing(&ui),"), "a missing file says so, with Refresh");
        assert!(gate.matches("return;").count() >= 2, "and nothing starts, nor before the track plays");
        assert!(tap.find("stop_all_previews(&ui);") < Some(play), "a preview shares the player: stopped before the track starts");
        assert_eq!(code.matches("s.start_session(").count(), 1, "one way into a session");
        assert_eq!(code.matches("guided::play(app, &pick.path, local, true)").count(), 1, "no second start after the session began");

        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        assert!(slint.contains("public pure function playback-failed() -> string { return @tr(\"Couldn't start playback. Check the sound output and that the file still plays, then try again.\"); }"));
    }

    /// A session killed in its first minute must still be recovered,
    /// and a recovered guided session keeps its file (GTK writes the
    /// snapshot at start and records the file).
    #[test]
    fn the_recovery_snapshot_is_written_at_start_and_names_the_guided_file() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui.rs");
        let lib = std::fs::read_to_string(path).unwrap();
        let code = lib.split("#[cfg(test)]\nmod tests").next().unwrap();

        let builder = code.find("fn session_in_progress_snapshot(").unwrap();
        let builder = &code[builder..builder + code[builder..].find("\n}\n").unwrap()];
        assert!(builder.contains("started.snapshot("), "every snapshot is the session's Start (core `the_save_and_the_backup_come_from_the_start`)");

        // The file is fixed in the state at Start, so the first snapshot,
        // written on apply's start edge, already names it.
        let apply = &code[code.find("fn apply(").unwrap()..];
        let edge = &apply[apply.find("if !was_active && is_active {").expect("start edge")..];
        let heartbeat = edge.find("start_snapshot_heartbeat(").expect("heartbeat");
        assert!(edge[..heartbeat].contains("write_session_in_progress_snapshot("), "first snapshot at start, not after 60 s");
    }

    /// Leaving the Done screen silences a bell or vibration that is
    /// still going (mostly a Box Breath natural end), like GTK's
    /// `stop_active_signals` in on_save / on_discard.
    #[test]
    fn leaving_the_done_screen_stops_ringing_signals() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui.rs");
        let lib = std::fs::read_to_string(path).unwrap();
        let code = lib.split("#[cfg(test)]\nmod tests").next().unwrap();

        let helper = code.find("fn stop_active_signals()").expect("one stop helper");
        let helper = &code[helper..helper + code[helper..].find("\n}\n").unwrap()];
        assert!(helper.contains("Effect::StopActiveSignals"), "the same stop Stop/Finish use");

        // Save and Discard both silence ringing signals.
        for exit in ["ui.on_save_tap(", "let discard = Rc::new(move || {"] {
            let at = code.find(exit).unwrap_or_else(|| panic!("missing {exit}"));
            let body = &code[at..at + 1500];
            assert!(body.contains("stop_active_signals();"), "{exit} must silence ringing signals");
        }
        let back = handler(code, "back_pressed");
        assert!(!back.contains("invoke_discard_tap"), "Back on the running page does nothing");
    }

    /// The guided track stops on core's `StopGuidedAudio`, which
    /// comes before the end bell when the session enters Overtime.
    #[test]
    fn guided_track_stops_on_cores_signal() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui.rs");
        let lib = std::fs::read_to_string(path).unwrap();
        let code = lib.split("#[cfg(test)]\nmod tests").next().unwrap();
        let dispatch = code.find("fn dispatch_effects(").expect("dispatcher");
        let dispatch = &code[dispatch..dispatch + code[dispatch..].find("\n}\n").unwrap()];
        let arm = dispatch.find("Effect::StopGuidedAudio").expect("dispatcher handles it");
        let fire = dispatch.find("Effect::Fire {").unwrap();
        assert!(arm < fire, "handled before the loop moves on to bells");
        assert!(dispatch[arm..fire].contains("guided::stop(app)"), "and stops the track");
    }

    #[test]
    fn each_bell_channel_has_its_own_player_slot() {
        use meditate_core::session::FireChannel;
        let slots = [
            bell_channel_slot(FireChannel::Starting),
            bell_channel_slot(FireChannel::End),
            bell_channel_slot(FireChannel::Interval),
        ];
        assert_eq!(slots, [0, 1, 2]);
    }

    /// Bells no longer cut each other off: each rings on its core
    /// channel's slot (Starting and End replace only themselves,
    /// Interval stacks), like GTK's sound.rs; the alarm volume goes
    /// back only once every slot is quiet.
    #[test]
    fn bells_ring_on_their_own_channels() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let code = lib.split("#[cfg(test)]\nmod tests").next().unwrap();
        let dispatch = code.find("fn dispatch_effects(").unwrap();
        let dispatch = &code[dispatch..dispatch + code[dispatch..].find("\n}\n").unwrap()];
        let sound = &dispatch[dispatch.find("cue.signal_mode.includes_sound()").unwrap()..];
        let sound = &sound[..sound.find("cue.signal_mode.includes_vibration()").unwrap()];
        assert!(!sound.contains("audio::stop("), "a bell must not stop the others");
        assert!(sound.contains("audio::play_bell(app, app::bell_channel_slot(*channel),"));

        let kotlin = std::fs::read_to_string(root.join("kotlin/MeditateAudio.kt")).unwrap();
        for (name, slot) in [("CHANNEL_STARTING", 0), ("CHANNEL_END", 1), ("CHANNEL_INTERVAL", 2)] {
            assert!(kotlin.contains(&format!("const val {name} = {slot}")), "{name} must match bell_channel_slot");
        }
        assert!(kotlin.contains("fun playBell(\n        context: Context, channel: Int, path: String,"));
        assert!(kotlin.contains("if (channel != CHANNEL_INTERVAL) releaseSlotLocked(channel)"), "interval bells stack");
        let preview = kotlin.find("fun play(\n        context: Context, path: String,\n        asMedia: Boolean,").unwrap();
        let preview = &kotlin[preview..preview + kotlin[preview..].find("\n    }\n").unwrap()];
        assert!(preview.contains("releaseSlotLocked(PREVIEW)") && !preview.contains("releaseAllLocked"),
            "a preview replaces only the preview");
        let restore = kotlin.find("private fun settleLocked(").expect("restore only when all quiet");
        // Each stream goes back once none of its own bells rings.
        assert!(kotlin[restore..restore + 300].contains("if (levels.values.none { it.hold === hold }) restoreLocked(context, hold)"));
        // A crash's leftover step is put back only while nothing plays.
        assert!(kotlin.contains("if (slots.isEmpty()) holds.forEach { restoreSaved(context.applicationContext, it) }"));
    }

    /// Every failure also says what to do (maintainer, 2026-12-08): the
    /// new texts in every language, none of the bare old ones left.
    #[test]
    fn the_failure_messages_say_what_to_do() {
        for text in [
            "Couldn't save. Try again in a moment; if it keeps failing, free up storage.",
            "Couldn't delete. Try again in a moment; if it keeps failing, free up storage.",
            "Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate.",
            "The session didn't start: Meditate can't read its data right now. Try again in a moment.",
            "Couldn't save the session. Try saving again in a moment; if it keeps failing, free up storage.",
            "Couldn't save the session. Restart Meditate: the session comes back to be saved.",
            "This preset was made by a newer Meditate. Update Meditate to use it.",
            "This name is already in use. Pick another name.",
            "Check that this device has free storage, then restart Meditate. If it still fails, report it and attach the diagnostics.",
            "Some defaults couldn't be created. Free up storage; Meditate tries again at the next start.",
            "The session from before the crash couldn't be saved. Meditate tries again at the next start; if this repeats, free up storage.",
            "No connection to the server. Check the internet connection, then sync again.",
            "The server refused the login. Check the username and app password in Preferences.",
            "The server had a problem. Sync again later.",
            "The server redirected the address. Check the WebDAV URL in Preferences.",
            "The server's reply can't be read. Check the WebDAV URL in Preferences, or update Meditate.",
            "Not a WebDAV folder. Check the WebDAV URL.",
            "The synced data couldn't be stored on this device. Free up storage, then sync again.",
            "A synced file couldn't be saved on this device. Free up storage, then sync again.",
            "The password couldn't be saved. Try again; if it keeps failing, restart the phone.",
            "The password couldn't be read. Try again; if it keeps failing, restart the phone.",
            "{0}: refused by the server ({1}). Check the folder's permissions on the server.",
            "Couldn't start playback. Check the sound output and that the file still plays, then try again.",
            "This pattern has nothing to play. Edit it, or pick another pattern.",
            "This device can't vibrate, so nothing plays",
            "Guided audio stopped playing. Check the sound output, then start the session again.",
            "This file took too long to open. Copy it to this device and try again.",
            "File not found in the local folder. Refresh to look for it again.",
            "Folder not reachable. Check that it still exists, or choose it again.",
            "Couldn't read the audio files. Meditate tries again at the next refresh.",
            "Couldn't open the file picker. Restart Meditate and try again.",
            "Couldn't export. Choose another place to save it, or free up storage.",
            "Couldn't import this file. Check that it is a sessions export from Meditate, Insight Timer or Meditation Assistant.",
            "Couldn't import this file. Try another audio file.",
            "Nothing in this file can be imported. Check that you picked the right format.",
            "This file has no audio track. Pick an audio file.",
            "Over 100 MB, too large to sync. Pick a smaller file.",
            "This sound is larger than 10 MB. Pick a shorter sound.",
        ] {
            assert_translated(text);
        }
        let slint = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/main.slint")).unwrap();
        for old in [
            "Save failed",
            "Delete failed",
            "Database unavailable",
            "Settings can't be read",
            "Stats can't be read",
            "Sounds and patterns can't be read",
            "Settings can't be read, the session didn't start",
            "Couldn't save session: storage error",
            "Couldn't save session: storage unavailable",
            "This preset can't be read",
            "This name is already in use",
            "Network error",
            "Authentication failed",
            "Server error",
            "Local database error",
            "Keystore write failed",
            "Keystore read failed",
            "Couldn't start playback",
            "Export failed",
            "Import failed, see Diagnostics",
            "Couldn't read audio file",
            "Couldn't open the folder picker",
            "File is larger than 10 MB",
        ] {
            assert!(!slint.contains(&format!("@tr(\"{old}\"")), "{old}");
        }
        // A pattern that plays nothing isn't told to check its sound (as GTK, #556).
        let code = ui_code();
        let play = ui_fn(&code, "fn play(self, ui: &MainWindow, app: &slint::android::AndroidApp, id: &str)");
        assert!(play.contains("return Err(Some(tr.invoke_pattern_plays_nothing()));") && play.contains("0 => Err(Some(tr.invoke_cant_vibrate())),"), "no points, or no motor");
        assert!(play.contains("db_read(ui, \"pattern.preview\""), "a failed read says the read text");
    }

    /// #545, #365, #527: a failed read showed an empty Log ("No sessions
    /// yet"), empty lists, or a chooser with the rows of the one opened
    /// before. Rare: now what is shown stays, and the read says so.
    #[test]
    fn a_failed_read_keeps_what_is_shown() {
        // ui.rs is Android-only: its reads are checked in the source.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let code = ui_code();
        let body = |f: &str| ui_fn(&code, f);
        for f in ["fn load_log_page(", "fn starred_file_items(", "fn refresh_guided_manage(", "fn local_files(", "fn list_labels_with_selection(", "fn populate_bell_chooser(", "fn populate_pattern_chooser("] {
            let b = body(f);
            assert!(b.contains("db_read(ui, "), "{f} says a failed read");
            assert!(!b.contains("lock_db()"), "{f} doesn't turn it into nothing");
        }
        for (f, kept) in [
            ("fn reload_log_feed(", "load_log_page(ui, 0, rows, filter) else { return };"),
            ("fn extend_log_feed(", "log_filter(ui)) else { return };"),
            ("fn refresh_widget(", "widget_rows(ui))"),
            ("fn open_bell_chooser(", "if refill_bell_chooser(ui) {"),
            ("fn open_pattern_chooser(", "if refill_pattern_chooser(ui) {"),
        ] {
            assert!(body(f).contains(kept), "{f}");
        }
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        assert!(slint.contains("if !root.log-shows-list && !root.log-unread : VerticalLayout {"), "a first failed read shows no empty state");
    }

    /// #527: a sync that changed a bell's pattern while its chooser was
    /// open kept the old tick; the chooser refilled from its own rows.
    #[test]
    fn the_pattern_chooser_ticks_the_stored_pattern() {
        let code = ui_code();
        let body = |f: &str| ui_fn(&code, f);
        assert!(code.contains("static PATTERN_CHOOSER_TARGET: Cell<ChooserTarget>"), "one holder, as the bell chooser's");
        assert!(body("fn refill_pattern_chooser(").contains("chooser_cue(ui, PATTERN_CHOOSER_TARGET.get())"), "the target's pattern");
        let cue = body("fn chooser_cue(");
        assert!(cue.contains("setup_slot_bell(ui, slot)?.cue") && cue.contains("ui.get_ie_pattern_uuid()"), "the stored or staged one (#528)");
        let changed = body("fn bell_names_changed(");
        assert!(changed.contains("refill_pattern_chooser(ui);") && !changed.contains("ticked_uuid("), "not its own tick");
        assert!(!code.contains("pattern_chooser_target"), "no second holder");
    }

    /// #559: Save read the label apart from the write and saved the
    /// session without it when that read failed, silently.
    #[test]
    fn a_save_whose_label_cant_be_read_fails() {
        // ui.rs is Android-only; core's `Started::save` holds the rule.
        let code = ui_code();
        let body = |f: &str| ui_fn(&code, f);
        assert!(body("fn finalize_session(").contains("started.save(&db, secs, note)"), "the label is read with the save");
        assert!(!code.contains("fn session_label_id("), "never read apart from it");
        // The crash backup still lands without it: only Save fails.
        assert!(body("fn session_in_progress_snapshot(").contains("session_label(db, started.mode).ok().flatten()"), "the backup is written anyway");
    }

    /// A failed save keeps the session (Done screen, pending pair and
    /// recovery snapshot) and says so, like GTK's "Couldn't save
    /// session" toasts. Before, the snapshot was cleared anyway and
    /// the session was gone without a word.
    #[test]
    fn a_failed_save_keeps_the_session_and_says_so() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let code = lib.split("#[cfg(test)]\nmod tests").next().unwrap();

        let finalize = code.find("fn finalize_session(").unwrap();
        let sig = &code[finalize..finalize + code[finalize..].find('{').unwrap()];
        assert!(sig.contains("-> Result<Option<String>, meditate_core::format::SessionSaveFailureKind>"), "{sig}");
        let body = &code[finalize..finalize + code[finalize..].find("\n}\n").unwrap()];
        assert!(body.contains("session_save_failure_log_message("), "log through core's message");

        let save = code.find("ui.on_save_tap(").unwrap();
        let save = &code[save..save + code[save..].find("\n        });").unwrap()];
        let call = save.find("match finalize_session(").expect("the result is checked");
        let after = &save[call..];
        let ok = after.find("Ok(saved) =>").expect("success branch");
        let err = after.find("Err(kind) =>").expect("failure branch");
        assert!(ok < err);
        let err_arm = &after[err..];
        let err_arm = &err_arm[..err_arm.find("return;").expect("a failed save leaves the Done screen up") + 7];
        assert!(!err_arm.contains("dismiss()") && after[err..].find("return;") < after[err..].find("AppState::dismiss"), "the ended session is kept");
        assert!(err_arm.contains("show_failure(&ui, session_save_failed_text(&ui, kind));"), "and the failure is shown");
        let text = &code[code.find("fn session_save_failed_text(").unwrap()..];
        let text = &text[..text.find("\n}\n").unwrap()];
        assert!(text.contains("invoke_save_failed_storage()") && text.contains("invoke_save_failed_unavailable()"));
        assert!(!err_arm.contains("clear_session_in_progress_snapshot"), "the snapshot survives");
        // Saving clears the snapshot in the same write (core).
        assert!(body.contains("started.save(&db, secs, note)"), "cleared only once saved");
        assert!(!after[ok..err].contains("clear_session_in_progress_snapshot"), "no second clear");

        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        assert!(slint.contains("@tr(\"Couldn't save the session. Try saving again in a moment; if it keeps failing, free up storage.\")"));
        assert!(slint.contains("@tr(\"Couldn't save the session. Restart Meditate: the session comes back to be saved.\")"));
    }

    /// A preset that can't be applied (a failed write) says so instead
    /// of doing nothing — preset row, widget and Undo alike, as they all go
    /// through apply_preset_json. GTK shows the same message.
    #[test]
    fn a_preset_that_cannot_apply_says_so() {
        let code = ui_code();
        // Every failure says so: a bad config, the apply (the length is part of it).
        let parse = ui_fn(&code, "fn apply_preset_json(");
        assert!(parse.contains("show_failure(ui, ui.global::<Tr>().invoke_preset_unreadable());"), "a bad config");
        assert_eq!(parse.matches("return false;").count(), 1, "no failure path stays silent");
        assert!(parse.contains("apply_preset(ui, &cfg, mode)"));
        let apply = ui_fn(&code, "fn apply_preset(");
        assert!(apply.contains("if !setting_saved(ui, \"preset.apply\", outcome)"), "the apply");
        assert_eq!(apply.matches("return false;").count(), 1, "no failure path stays silent");

        // Sync brings rows in order: a missing sound was deleted, and
        // "Wait for sync" never ended.
        let slint = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/main.slint")).unwrap();
        assert!(!slint.contains("Wait for sync"));
    }

    /// A picked bell file over core's 10 MB cap is refused before the
    /// import dialog, like GTK — sync would never upload it. The
    /// transient copy goes too.
    #[test]
    fn an_oversized_bell_file_is_refused() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let code = lib.split("#[cfg(test)]\nmod tests").next().unwrap();
        let pick = code.find("guided::take_pending_sound_pick(app)").unwrap();
        let arm = &code[pick..pick + code[pick..].find("Some(Err(e)) =>").unwrap()];
        let check = arm.find("meditate_core::sound::is_within_size_limit(").expect("size checked");
        let dialog = arm.find("present_guided_import_dialog(").unwrap();
        assert!(check < dialog, "before the import dialog");
        let refused = &arm[arm[check..].find("} else {").unwrap() + check..];
        assert!(refused.contains("std::fs::remove_file(&pick.path)"), "the copy is removed");
        assert!(refused.contains("invoke_file_too_large()"), "and the user is told");
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        assert!(slint.contains("@tr(\"This sound is larger than 10 MB. Pick a shorter sound.\")"));
    }

    /// A sound or pattern whose row is gone shows "Missing" (core's
    /// ResolvedName::Missing), like GTK, instead of a blank name —
    /// on the bell rows, the interval editor and the box-breath cues.
    #[test]
    fn a_deleted_sound_or_pattern_shows_missing() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let code = lib.split("#[cfg(test)]\nmod tests").next().unwrap();
        let text = code.find("fn resolved_name_text(").expect("one mapping");
        let text = &code[text..text + code[text..].find("\n}\n").unwrap()];
        assert!(text.contains("ResolvedName::Missing => ui.global::<Tr>().invoke_missing()"));
        assert!(!code.contains("ResolvedName::Missing => String::new()"), "no blank names left");
        for f in ["fn bell_sound_name(", "fn pattern_name("] {
            let body = code.find(f).unwrap();
            let body = &code[body..body + code[body..].find("\n}\n").unwrap()];
            assert!(body.contains("name_or_unreadable(ui,"), "{f} goes through core's resolver");
            assert!(!body.contains("unwrap_or_default()"), "{f}: no silent blank");
        }
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        assert!(slint.contains("public pure function missing() -> string { return @tr(\"Missing\"); }"));
    }

    /// Whatever changes a bell input ends in the summary refresh,
    /// which also rebuilds an open Manage Bells.
    #[test]
    fn the_summary_refresh_rebuilds_an_open_manage_bells() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let code = lib.split("#[cfg(test)]\nmod tests").next().unwrap();
        let body = |f: &str| {
            let at = code.find(f).unwrap_or_else(|| panic!("{f}"));
            &code[at..at + code[at..].find("\n}\n").unwrap()]
        };
        let refresh = body("fn refresh_setup_summaries(");
        assert!(refresh.contains("if ui.get_interval_bells_page() {\n        populate_interval_bells(ui);"));
        assert!(!body("fn write_timer_session_secs(").contains("populate_interval_bells"), "one place");
    }

    /// The Stopwatch switch drives the End Bell row (off and greyed)
    /// and the Manage Bells count (before-end bells drop out) through
    /// core, like GTK; flipping it refreshes both, and greying the row
    /// never overwrites the stored End Bell choice.
    #[test]
    fn stopwatch_drives_the_end_bell_row_and_the_bell_count() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let code = lib.split("#[cfg(test)]\nmod tests").next().unwrap();
        let body = |f: &str| {
            let at = code.find(f).unwrap_or_else(|| panic!("{f}"));
            &code[at..at + code[at..].find("\n}\n").unwrap()]
        };

        assert!(body("fn end_bell_row(").contains("meditate_core::bells::end_bell_row_state("), "row state from core");
        let rows = body("fn refresh_bell_rows(");
        assert!(rows.contains("end_bell_row(db, eb_mode)?"));
        assert!(rows.contains("set_end_bell_sensitive(row.sensitive)"));
        assert!(rows.contains("set_end_bell_active(row.active)"));

        assert!(rows.contains("interval_bells_count(db)?"), "core's count follows Stopwatch");

        let sw = code.find("ui.on_stopwatch_toggled(").unwrap();
        assert!(code[sw..sw + 600].contains("refresh_bell_rows(&ui)"), "flipping Stopwatch refreshes both");

        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        assert_eq!(slint.matches("enabled: root.end-bell-sensitive;").count(), 1, "the one End Bell row, shared by all modes");
        let group = slint.find("component ExpanderGroup").unwrap();
        let group = &slint[group..group + 3500];
        assert!(group.contains("in property <bool> enabled: true;"));
        assert!(group.contains("enabled: root.enabled;"), "the switch greys out");
    }

    /// Every export failure says "Couldn't export. Choose another place to save it, or free up storage.": writing the temp CSV
    /// and opening the save dialog used to fail with only a log line
    /// (the copy-out step already showed it).
    #[test]
    fn every_export_failure_says_so() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let code = lib.split("#[cfg(test)]\nmod tests").next().unwrap();
        let tap = code.find("ui.on_data_export_tap(").unwrap();
        let tap = &code[tap..tap + code[tap..].find("\n        });").unwrap()];
        assert!(tap.contains("if !started_export(") , "one outcome for the whole flow");
        assert!(tap.contains("show_failure(&ui, ui.global::<Tr>().invoke_export_failed());"), "a failure says so");
        let started = code.find("fn started_export(").expect("helper");
        let started = &code[started..started + code[started..].find("\n}\n").unwrap()];
        assert!(started.contains("guided::open_export(") && started.contains("export_csv("));

        let guided = std::fs::read_to_string(root.join("src/guided.rs")).unwrap();
        assert!(guided.contains("pub fn open_export(app: &AndroidApp, src_path: &str, suggested: &str) -> bool"));
    }

    // ── Interval-bell editor takes core's defaults and limits ───

    #[test]
    fn an_editor_number_and_unit_become_a_bell_time() {
        use meditate_core::bells::{BellTime, BellTimeField::*, TimeUnit::*};
        // Unit switch: 0 is s, 1 is min, as laid out.
        assert_eq!(bell_time_from_editor(Time, 90, 0), BellTime::new(90, Sec));
        assert_eq!(bell_time_from_editor(Time, 90, 1), BellTime::new(90, Min));
        // Clamped to core's range for that unit.
        assert_eq!(bell_time_from_editor(Time, 200, 1), BellTime::new(120, Min));
        assert_eq!(bell_time_from_editor(Time, 2, 0), BellTime::new(5, Sec));
        assert_eq!(bell_time_from_editor(Step, -3, 1), BellTime::new(0, Min));
        assert_eq!(bell_time_from_editor(Jitter, 9000, 0), BellTime::new(3600, Sec));
        // And back: the number and switch a stored time opens with.
        assert_eq!(bell_time_to_editor(BellTime::new(3, Min)), (3, 1));
        assert_eq!(bell_time_to_editor(BellTime::new(45, Sec)), (45, 0));
    }

    /// No defaults or limits are copied by hand: Rust fills the
    /// editor from core's constants, the steppers' ranges included.
    #[test]
    fn the_interval_editor_takes_cores_values() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let code = lib.split("#[cfg(test)]\nmod tests").next().unwrap();
        let create = code.find("ui.on_create_interval_bell_tap(").unwrap();
        let create = &code[create..create + 2000];
        assert!(create.contains("IntervalBell::new_default()"), "a new bell starts from core's defaults");
        for literal in ["set_ie_kind(0)", "set_ie_time(5)", "set_ie_signal_mode(0)"] {
            assert!(!create.contains(literal), "{literal} copies a core default");
        }
        assert!(!code.contains(".min(120)") && !code.contains(".min(50)"), "save clamps through core");
        for read in ["ui.get_ie_time(), ui.get_ie_time_unit()", "ui.get_ie_jitter(), ui.get_ie_jitter_unit()", "ui.get_ie_step(), ui.get_ie_step_unit()"] {
            assert!(code.contains(read), "save reads {read} through core");
        }
        for setter in ["set_ie_time_range(", "set_ie_offset_range("] {
            assert!(code.contains(setter), "{setter} from core");
        }
    }

    // ── Log day headers: Today / Yesterday / numbers ────────────

    /// Unix time of local noon on the given date (noon keeps DST
    /// shifts away from the day boundary).
    fn local_noon(y: i32, m: u32, d: u32) -> i64 {
        use chrono::TimeZone;
        chrono::Local.with_ymd_and_hms(y, m, d, 12, 0, 0).single().unwrap().timestamp()
    }

    #[test]
    fn a_session_today_is_headed_today() {
        let now = local_noon(2026, 10, 4);
        assert_eq!(day_header(now - 3600, now), DayHeader::Today);
    }

    #[test]
    fn a_session_yesterday_is_headed_yesterday() {
        let now = local_noon(2026, 10, 4);
        assert_eq!(day_header(local_noon(2026, 10, 3), now), DayHeader::Yesterday);
    }

    #[test]
    fn an_older_day_this_year_shows_day_and_month() {
        let now = local_noon(2026, 10, 4);
        let date = chrono::NaiveDate::from_ymd_opt(2026, 3, 9).unwrap();
        assert_eq!(day_header(local_noon(2026, 3, 9), now), DayHeader::Date { date, with_year: false });
    }

    #[test]
    fn a_day_in_an_earlier_year_also_shows_the_year() {
        let now = local_noon(2026, 1, 5);
        assert_eq!(
            day_header(local_noon(2025, 12, 31), now),
            DayHeader::Date { date: chrono::NaiveDate::from_ymd_opt(2025, 12, 31).unwrap(), with_year: true },
        );
    }

    #[test]
    fn yesterday_across_new_year_is_still_yesterday() {
        let now = local_noon(2026, 1, 1);
        assert_eq!(day_header(local_noon(2025, 12, 31), now), DayHeader::Yesterday);
    }

    /// The Log's section header and total render through core: Today
    /// / Yesterday / the phone's short date, and the total as
    /// "2h 5m" (core's HmKey) instead of "125 min".
    #[test]
    fn log_day_headers_render_through_core() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let code = lib.split("#[cfg(test)]\nmod tests").next().unwrap();
        assert!(!code.contains("fn format_date_group_display("), "no raw YYYY-MM-DD header");
        let text = code.find("fn day_header_text(").expect("one header renderer");
        let text = &code[text..text + code[text..].find("\n}\n").unwrap()];
        for call in ["invoke_today()", "invoke_yesterday()", "short_date(date, with_year)"] {
            assert!(text.contains(call), "{call}");
        }
        assert!(code.contains("day_header_text(ui, app::day_header(sec.start_unix, now_unix))"));
        assert!(code.contains("locale_date(d, \"yMMMd\", \"%b %-d, %Y\")") && code.contains("locale_date(d, \"MMMd\", \"%b %-d\")"));
        assert!(code.contains("render_hm(ui, meditate_core::format::hm_compact_key("), "total via core");
        assert!(!code.contains("(sec.total_secs / 60).to_string()"));

        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        assert!(slint.contains("@tr(\"{n} session · {0}\" | \"{n} sessions · {0}\" % n, total)"));
        assert!(slint.contains("@tr(\"Today\")") && slint.contains("@tr(\"Yesterday\")"));
        assert!(!slint.contains("day-month"), "no number pattern left to translate");
    }

    /// The snackbar grows with its text (wrapped lines) instead of a
    /// fixed 60 px that cut off a third line.
    #[test]
    fn the_snackbar_grows_with_its_text() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        let bar = slint.find("if root.snackbar-visible : Rectangle {").unwrap();
        let bar = &slint[bar..bar + slint[bar..].find("\n    }\n").unwrap()];
        assert!(!bar.contains("height: 60px;"), "no fixed height");
        assert!(bar.contains("height: max(60px, snackbar-row.preferred-height);"));
        assert!(bar.contains("snackbar-row := HorizontalLayout {"));
        assert!(bar.contains("padding-top: 10px;") && bar.contains("padding-bottom: 10px;"));
        assert!(bar.contains("WrapText {"));
    }

    /// A long user-typed name wraps like GTK's rows instead of pushing
    /// the row's buttons off screen; the row grows to fit.
    #[test]
    fn long_names_wrap_and_rows_grow() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        for list in ["root.label-items", "root.bell-chooser-items", "root.pattern-chooser-items"] {
            let at = slint.find(&format!("for item in {list} : LibraryRow {{")).unwrap_or_else(|| panic!("{list}"));
            assert!(block(&slint, at).contains("title: item.name;"), "{list}");
        }
        let lib = component(&slint, "LibraryRow");
        assert!(wraps(lib, lib.find("text: root.title;").unwrap()), "a library name wraps");
        assert!(lib.contains("ListRow {") && lib.contains("base-height: 56px;"), "and its row grows");
        let text = component(&slint, "RowText");
        assert!(wraps(text, text.find("text: root.title;").unwrap()) && wraps(text, text.find("text: root.subtitle;").unwrap()), "a row's title wraps");
        for list in ["root.presets-list", "root.preset-chooser-items", "root.guided-manage-items", "root.guided-files"] {
            let at = slint.find(&format!("in {list} : VerticalLayout {{")).unwrap_or_else(|| panic!("{list}"));
            let end = slint[at..].find(" in root.").map_or(slint.len(), |e| at + e);
            let row = &slint[at..end];
            let name = row.find("title: item.name;").or_else(|| row.find("text: item.name;")).unwrap_or_else(|| panic!("{list}: name"));
            let holder = row[..element(row, name).0].trim_end();
            assert!(holder.ends_with("WrapText") || holder.ends_with("RowText"), "{list}: the name wraps");
            // A ListRow, or one of the 56 px rows that grow the same way.
            let own = row[..name].rfind(" height: max(").map(|h| row[h..name].contains("preferred-height)"));
            assert!(in_list_row(row, name) || own == Some(true), "{list}: row grows");
        }
        // Manage Imports' subtitle ("Local file · 12:34 · played 3 times") too.
        let manage = slint.find("in root.guided-manage-items : VerticalLayout {").unwrap();
        let sub = manage + slint[manage..].find("subtitle: item.subtitle;").unwrap();
        assert!(slint[..element(&slint, sub).0].trim_end().ends_with("RowText"), "Manage Imports subtitle wraps");
        // The Log card's label name: the card already grows with it.
        let label = slint.find("text: row.card.label-name;").unwrap();
        assert!(wraps(&slint, label), "Log card label wraps");
    }

    #[test]
    fn interval_editor_numbers_are_typeable_and_jitter_is_explained() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        let component = |name: &str| {
            let at = slint.find(&format!("component {name} inherits")).unwrap_or_else(|| panic!("{name}"));
            let end = at + slint[at..].find("\n}\n").unwrap();
            &slint[at..end]
        };

        // The readout between − and + is a numeric TextInput, like the
        // Duration dialog's spinboxes: tap selects, Enter / blur commits
        // clamped into min..max, and outside changes re-sync the text.
        let stepper = component("StepperRow");
        assert!(stepper.contains("in property <string> subtitle;"), "subtitle line");
        assert!(stepper.contains("TextInput {"), "typeable readout");
        assert!(stepper.contains("input-type: root.hundredths ? InputType.decimal : InputType.number;"), "numeric IME");
        assert!(stepper.contains("public function commit()"), "flushable");
        assert!(stepper.contains("self.text = \"\";"), "tap empties the field so typing replaces the number");
        assert!(stepper.contains("Math.max(root.min-value,"), "clamped to min");
        assert!(stepper.contains("Math.min(root.max-value,"), "clamped to max");
        assert!(stepper.contains("changed value =>"), "re-syncs on outside change");
        // The buttons keep their natural size so the layout can measure
        // them: fixed 36 px boxes let them spill over the number and
        // push the row past the card. The row grows with a wrapped subtitle.
        assert!(!stepper.contains("width: 36px;"), "no fixed button boxes");
        assert!(stepper.contains("height: max(") && stepper.contains("row-layout.preferred-height)"));
        assert!(stepper.contains("alignment: end;"), "stepper flush right");
        assert_eq!(stepper.matches("root.commit-text();").count(), 2, "commit() and blur commit typed text");
        assert_eq!(stepper.matches("root.take-text();").count(), 3, "commit-text, `step` (− and +) and the unit switch take it in (`a_stepper_tap_is_one_change`)");

        let reveal = component("RevealStepper");
        assert!(reveal.contains("in property <string> subtitle;"));
        assert!(reveal.contains("subtitle: root.subtitle;"));
        assert!(reveal.contains("public function commit()"));

        // Jitter says what it does, under the title, like GTK's SpinRow.
        let jitter = slint.find("RevealStepper {\n").unwrap();
        let jitter = &slint[jitter..jitter + 400];
        assert!(jitter.contains("label: @tr(\"Jitter\");"));
        assert!(jitter.contains("subtitle: @tr(\"Random shift of each ring\");"));

        // Save flushes typed-but-uncommitted numbers first — tapping a
        // Material button does not blur the input.
        let save = slint.find("root.interval-editor-save(); }").map(|_| ()).is_none();
        assert!(save, "Save must not call the callback inline without flushing");
        let save = slint.find("root.interval-editor-save();").unwrap();
        let before = &slint[save - 200..save];
        assert!(before.contains("time-stepper.commit();"));
        assert!(before.contains("jitter-stepper.commit();"));
        assert!(before.contains("step-stepper.commit();"));

        for lang in LANGS {
            let po = po(lang);
            for id in ["Jitter", "Random shift of each ring"] {
                let at = po.find(&format!("msgid \"{id}\"\nmsgstr \"")).unwrap_or_else(|| panic!("{lang}: {id}"));
                let rest = &po[at..];
                let line = rest.lines().nth(1).unwrap();
                assert!(line != "msgstr \"\"", "{lang}: {id} translated");
            }
        }
    }

    #[test]
    fn interval_editor_numbers_let_go_of_focus() {
        // Slint's Android cut/copy/paste popup only hides when the
        // TextInput loses focus, and a tap on plain background or the
        // system closing the keyboard does not take it away. So the
        // steppers let go explicitly: on − / +, on a tap anywhere else
        // in the editor, and whenever the editor closes.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        let component = |name: &str| {
            let at = slint.find(&format!("component {name} ")).unwrap_or_else(|| panic!("{name}"));
            let end = at + slint[at..].find("\n}\n").unwrap();
            &slint[at..end]
        };
        let stepper = component("StepperRow");
        assert!(stepper.contains("public function release()"));
        assert_eq!(stepper.matches("input.clear-focus();").count(), 2, "release(), and `step` for − and +");
        // A row that slides shut lets go of its own field (shared-rows).
        assert!(component("RevealStepper").contains("changed shown => { if (!root.shown) { stepper.release(); } }"));

        // Selecting the number on tap summons that same popup over the
        // number being edited; empty the field instead (blur restores it).
        for name in ["StepperRow", "VerticalSpinBox"] {
            let c = component(name);
            assert!(!c.contains("select-all()"), "{name}: no selection on tap");
            assert!(c.contains("self.text = \"\";"), "{name}: tap empties the field");
            // The emptied field still shows its old number, pale.
            assert!(c.contains("if input.has-focus && input.text == \"\" : PaleNumber {"), "{name}: pale old number");
        }

        let editor = slint.find("// ── Interval-bell editor (overlay").unwrap();
        let editor = &slint[editor..editor + 1500];
        let tap = editor.find("TouchArea {").expect("background tap target");
        let layout = editor.find("VerticalLayout {").unwrap();
        assert!(tap < layout, "declared behind the form so rows keep their taps");
        assert!(editor[tap..layout].contains("root.let-go();"));
        // Closing the editor lets go through the page stack
        // (`every_page_close_lets_go_of_focus`).
    }

    #[test]
    fn slide_in_pages_swallow_taps() {
        // A background colour does not stop input in Slint: without a
        // TouchArea a tap on a page's empty area lands on whatever it
        // covers (the running screen let Setup's presets be changed).
        // Every full-screen slide-in page catches taps behind its content.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        let pages: Vec<usize> = slint.match_indices("x: parent.width - root.").map(|(i, _)| i).collect();
        assert!(pages.len() >= 13, "found {}", pages.len());
        for at in pages {
            // Up to the next page, however long its properties are.
            let page = &slint[at..slint[at + 1..].find("x: parent.width - root.").map_or(slint.len(), |n| at + 1 + n)];
            let name = page.lines().next().unwrap();
            let content = ["VerticalLayout {", "Flickable {"]
                .iter()
                .filter_map(|c| page.find(c))
                .min()
                .unwrap_or_else(|| panic!("{name}: content"));
            assert!(
                page[..content].contains("TouchArea {"),
                "{name}: needs a tap-catching TouchArea before its content"
            );
        }
    }

    #[test]
    fn log_cards_name_the_guided_file() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();

        let item = slint.find("export struct LogCardItem {").unwrap();
        assert!(slint[item..item + 800].contains("guided-name: string,"));

        // Between the label line and the note, small and muted; no line
        // for sessions without a library file.
        let label = slint.find("text: row.card.label-name;").unwrap();
        let note = label + slint[label..].find(": @tr(\"No note added\");").unwrap();
        let guided = label + slint[label..note].find("if row.card.guided-name != \"\" : WrapText {").expect("guided line after the label");
        let line = &slint[guided..note];
        assert!(line.contains("text: row.card.guided-name;"));
        assert!(line.contains("color: MaterialPalette.on-surface-variant;"));

        // Names come from core, deleted files included.
        assert!(lib.contains("guided_name: it.guided_name.into(),"));
    }

    #[test]
    fn string_defaults_are_translated() {
        // Defaults show until Rust sets the property; they were English.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        for line in slint.lines().filter(|l| l.contains("property <string>")) {
            let Some(value) = line.split(':').nth(1) else { continue };
            let value = value.trim();
            assert!(
                !(value.starts_with('"') && value[1..].starts_with(|c: char| c.is_ascii_alphabetic())),
                "English default: {line}",
            );
        }
        let xml = std::fs::read_to_string(root.join("android/app/src/main/res/values/strings.xml")).unwrap();
        assert!(xml.contains("<string name=\"app_name\" translatable=\"false\">"));
    }

    #[test]
    fn user_visible_text_has_no_long_dash() {
        // House style: no long dash in anything the user reads.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        for (i, line) in slint.lines().enumerate() {
            if let Some(at) = line.find("@tr(") {
                assert!(!line[at..].contains('\u{2014}'), "main.slint:{}: {line}", i + 1);
            }
        }
        for entry in std::fs::read_dir(root.join("lang")).unwrap() {
            let po = entry.unwrap().path().join("LC_MESSAGES/meditate-android.po");
            let text = std::fs::read_to_string(&po).unwrap();
            for line in text.lines().filter(|l| l.starts_with("msg")) {
                assert!(!line.contains('\u{2014}'), "{}: {line}", po.display());
            }
        }
    }

    #[test]
    fn drop_files_the_tick_consumes_are_written_whole() {
        // The tick reads and deletes these; a file created but not yet
        // written read as empty and the pick or widget tap was lost.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let read = |f: &str| std::fs::read_to_string(root.join("kotlin").join(f)).unwrap();
        let helper = read("MeditateDropFile.kt");
        assert!(helper.contains("tmp.renameTo(file)"));
        let picker = read("MeditateFilePickerActivity.kt");
        assert_eq!(picker.matches("MeditateDropFile.write(this, ").count(), 5, "pick, failed pick, export result, csv pick, local folder");
        assert!(!picker.contains(".writeText("));
        assert!(read("MeditateWidgetLaunchReceiver.kt").contains("MeditateDropFile.write(context, \"widget_launch\", uuid)"));
        // What means nothing after the process goes is no file at all.
        for kotlin in ["MeditateGuidedImport.kt", "MeditateLocalFolder.kt", "MeditateGuided.kt", "MeditateSessionService.kt"] {
            let src = read(kotlin);
            assert!(!src.contains("MeditateDropFile") && !src.contains(".writeText("), "{kotlin} posts events");
            assert!(src.contains("MeditateEvents."), "{kotlin}");
        }
    }

    #[test]
    fn a_cancelled_export_leaves_no_copy_of_the_log() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let kt = std::fs::read_to_string(root.join("kotlin/MeditateFilePickerActivity.kt")).unwrap();
        let at = kt.find("if (uri == null) {").unwrap();
        let cancel = &kt[at..at + kt[at..].find("return\n").unwrap()];
        assert!(cancel.contains("intent.getStringExtra(EXTRA_SRC_PATH)?.let { runCatching { File(it).delete() } }"));
    }

    #[test]
    fn deleting_a_guided_file_stops_its_preview() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let at = lib.find("ui.on_guided_manage_delete_tap(").unwrap();
        let body = &lib[at..at + lib[at..].find("\n        });").unwrap()];
        assert!(body.contains("if ui.get_guided_manage_preview_uuid() == uuid {\n                    stop_guided_preview(&ui);"));
        assert!(ui_fn(&lib, "fn stop_guided_preview(").contains("guided::stop(app);"));
    }

    #[test]
    fn deleting_a_preset_keeps_manage_presets_open() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let at = lib.find("ui.on_delete_preset_confirm(").unwrap();
        let body = &lib[at..at + lib[at..].find("\n        });").unwrap()];
        assert!(!body.contains("ui.set_preset_chooser_page(false);"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        let page = slint.find("x: parent.width - root.preset-chooser-offset;").unwrap();
        assert!(page < slint.find("if root.snackbar-visible : Rectangle {").unwrap(), "snackbar above the page");
    }

    #[test]
    fn saving_a_pattern_keeps_the_choosers_tick() {
        // After saving a pattern, the chooser ticked it although the
        // bell still used its old pattern.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let at = lib.find("ui.on_vibration_editor_save(").unwrap();
        let save = &lib[at..at + lib[at..].find("\n        });").unwrap()];
        assert!(save.contains("bell_names_changed(&ui);"));
        assert!(save.contains("ve_with_shape(&ui, |shape| lock_db().map(|db| db.save_vibration_pattern(edit.as_deref(), &name, shape)))"), "one save with GTK (#369)");
        assert!(!save.contains("populate_pattern_chooser(&ui, &uuid);"));
        let names = ui_fn(&lib, "fn bell_names_changed(");
        assert!(names.contains("refill_pattern_chooser(ui);"), "keeps the tick: the stored pattern's");
        assert!(names.contains("ui.set_ie_pattern_name("), "the editor's name follows a rename");
    }

    #[test]
    fn bell_sounds_can_be_renamed_and_custom_ones_deleted() {
        // Mirrors GTK's sound chooser: Rename on every row, Delete
        // only on custom (non-bundled) rows, behind a confirmation.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();

        let choice = slint.find("export struct SoundChoice {").expect("row struct");
        assert!(slint[choice..choice + 300].contains("deletable: bool,"));
        assert!(slint.contains("in property <[SoundChoice]> bell-chooser-items"));

        let row = block(&slint, slint.find("for item in root.bell-chooser-items : LibraryRow {").unwrap());
        assert!(row.contains("edit => { root.bell-rename-tap(item.uuid, item.name); }"), "rename button");
        assert!(row.contains("has-delete: item.deletable;"), "delete only on custom rows");
        assert!(row.contains("delete => { root.bell-delete-tap(item.uuid, item.name); }"));

        // Dialogs, modal over the chooser (declared after it).
        let chooser = slint.find("// ── Bell-sound chooser (overlay").unwrap();
        for d in ["if root.modal == Modal.name : name-dialog := DialogFrame {", "if root.modal == Modal.bell-delete : ConfirmDialog {"] {
            assert!(slint.find(d).expect(d) > chooser, "{d}");
        }
        let del = slint.find("if root.modal == Modal.bell-delete : ConfirmDialog {").unwrap();
        let del = &slint[del..del + 2500];
        assert!(del.contains("@tr(\"Delete Sound?\")"));
        assert!(del.contains("@tr(\"Bells that reference this sound will lose their audio.\")"));
        assert!(del.contains("root.bell-delete-confirm();"));
        let ren = slint.find("if root.modal == Modal.name : name-dialog := DialogFrame {").unwrap();
        let ren = &slint[ren..ren + 7200];
        assert!(ren.contains(": root.name-dialog-kind == NameKind.bell-rename ? @tr(\"Rename Sound\")"));
        assert!(ren.contains("enabled: root.name-dialog-valid;"));

        // Rust: bundled rows are not deletable; rename validates with
        // core's check over both categories (excluding the row itself);
        // both writes go through core and refresh the chooser + Setup rows.
        // Only custom rows deletable: `the_inhale_chooser_notes_the_breath_sounds`.
        assert!(lib.contains("Self::BellRename(uuid) => is_bell_sound_name_taken_from_db(&db, name, uuid),"));
        for (handler, call) in [("NameTarget::BellRename(uuid) => {", "db.rename_bell_sound("),
                                ("ui.on_bell_delete_confirm(", "db.delete_bell_sound_with_files(")] {
            let at = lib.find(handler).unwrap_or_else(|| panic!("{handler}"));
            let body = &lib[at..at + 3000];
            assert!(body.contains(call), "{handler}");
            assert!(body.contains("bell_names_changed(&ui);"), "{handler}");
        }

        for lang in LANGS {
            let po = po(lang);
            for id in ["Rename Sound", "Delete Sound?", "Bells that reference this sound will lose their audio."] {
                let at = po.find(&format!("msgid \"{id}\"\nmsgstr \"")).unwrap_or_else(|| panic!("{lang}: {id}"));
                assert!(po[at..].lines().nth(1).unwrap() != "msgstr \"\"", "{lang}: {id}");
            }
        }
    }

    /// A preview that played to its end kept its focus request, which
    /// later paused the next guided session (#15). Resume played over
    /// other apps without focus, and a notification beep paused the
    /// whole session (#14).
    #[test]
    fn the_guided_player_owns_its_audio_focus() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let kotlin = std::fs::read_to_string(root.join("kotlin/MeditateGuided.kt")).unwrap();
        let body = |name: &str| {
            let at = kotlin.find(&format!("fun {name}(")).expect(name);
            kotlin[at..at + kotlin[at..].find("\n    }\n").unwrap()].to_string()
        };
        assert!(body("releaseLocked").contains("abandonFocus(context)"), "every release drops focus");
        assert_eq!(kotlin.matches("abandonFocus(context)").count(), 1, "one release path");
        let resume = body("resumeAudio");
        let ask = resume.find("requestFocus(context)").expect("resume asks for focus");
        assert!(ask < resume.find("mp.start()").unwrap(), "before it plays");
        assert!(resume.contains("markFocusLoss()"), "a denied resume pauses the session");
        let focus = body("requestFocus");
        let duck = focus.find("AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK ->").expect("a beep ducks");
        assert!(focus[duck..].contains("setVolume("), "instead of pausing");
        assert!(focus.contains("AUDIOFOCUS_GAIN ->"), "and the volume comes back");
        // Android files a request per AudioManager: a resume through the
        // activity or a stop through the service left one behind, which
        // cancelled the next start as a focus loss.
        assert!(!kotlin.contains("getSystemService("), "only through the shared lookup");
        let audio = std::fs::read_to_string(root.join("kotlin/MeditateAudio.kt")).unwrap();
        assert!(audio.contains("context.applicationContext.getSystemService(Context.AUDIO_SERVICE)"), "one AudioManager");
    }

    #[test]
    fn guided_audio_pauses_with_the_timer_on_focus_loss() {
        // A call paused the timer but the guided track played on,
        // reached its end early and forced overtime. Both pause
        // paths (the Pause button and focus loss) share one helper.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        assert!(lib.contains("fn guided_follows_pause(app: &slint::android::AndroidApp, state: &AppState)"));
        // Both go through apply's pause edge, which pauses the player.
        assert_eq!(lib.matches("guided_follows_pause(app, &").count(), 1);
        let at = lib.find("PlayerAction::FocusLoss => {").unwrap();
        let branch = &lib[at..at + 600];
        assert!(branch.contains("apply(&ui, &state, |s| s.pause_or_resume(meditate_core::time::boot_time_now()));"), "focus loss takes the Pause button's path");
        let apply = &lib[lib.find("fn apply(").unwrap()..];
        let edge = &apply[apply.find("was_paused != is_paused").unwrap()..];
        assert!(edge[..400].contains("guided_follows_pause(app, &s);"));
    }

    #[test]
    fn interval_bells_have_an_on_off_switch() {
        // A bell switched off on GTK (via sync) looked like a normal
        // row on Android, never rang, and could not be turned back on.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        let at = slint.find("root.interval-bell-toggled(item.uuid, value);").unwrap();
        let row = &slint[slint[..at].rfind("ib-row := SwitchRow {").expect("the shared switch row")..at];
        assert!(row.contains("checked <=> item.enabled;") && row.contains("enabled: item.sensitive;"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let at = lib.find("fn populate_interval_bells(").unwrap();
        let body = &lib[at..at + lib[at..].find("\n}\n").unwrap()];
        assert!(body.contains("meditate_core::bells::bell_row_switch_state("));
        assert!(body.contains("app::put_rows(") && !body.contains("VecModel"), "a tapped switch stays: rows change in place");
        let at = lib.find("ui.on_interval_bell_toggled(").unwrap();
        let handler = &lib[at..at + lib[at..].find("\n        });").unwrap()];
        assert!(handler.contains("db.set_interval_bell_enabled(uuid.as_str(), on)"));
        assert!(handler.contains("populate_interval_bells(&ui);"));
    }

    #[test]
    fn visible_text_goes_through_translation() {
        // These showed English in every language.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        for w in ["Week", "Month", "3 Months", "Year", "Bars", "Line"] {
            assert!(!slint.contains(&format!("{{ text: \"{w}\" }}")), "{w}");
        }
        for w in ["Best streak", "Total", "Sessions"] {
            assert!(!slint.contains(&format!("caption: \"{w}\"")), "{w}");
        }
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        for literal in ["\"Breathe in\"", "\"Breathe out\"", "\"{} copy\"", "\"Meditate diagnostics log\"", "older entries truncated", "\"{streak}d\""] {
            assert!(!lib.contains(literal), "{literal}");
        }
        let widget = std::fs::read_to_string(root.join("android/app/src/main/res/layout/widget_root.xml")).unwrap();
        assert!(widget.contains("android:text=\"@string/widget_empty\""));
        let picker = std::fs::read_to_string(root.join("kotlin/MeditateFilePickerActivity.kt")).unwrap();
        assert!(picker.contains("getString(R.string.audio_file_fallback)"));
        for dir in std::fs::read_dir(root.join("android/app/src/main/res")).unwrap() {
            let dir = dir.unwrap().path();
            let strings = dir.join("strings.xml");
            if dir.file_name().unwrap().to_str().unwrap().starts_with("values") && strings.exists() {
                let xml = std::fs::read_to_string(&strings).unwrap();
                assert!(xml.contains("name=\"widget_empty\""), "{}", strings.display());
                assert!(xml.contains("name=\"audio_file_fallback\""), "{}", strings.display());
            }
        }
    }

    #[test]
    fn preset_save_failures_are_not_reported_as_success() {
        // A failed override still said "Preset overridden" with Undo;
        // a failed create used up the settings snapshot, so Create
        // did nothing on retry.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let at = lib.find("if !write_ok(&ui, \"preset.override\", written)").unwrap();
        assert!(lib[at..at + 120].contains("return;"));
        assert!(lib.contains("if name_saved(&ui, \"preset.save\", created) {"));
        assert!(!lib.contains("pending_save_snapshot.borrow_mut().take()"), "the snapshot stays for a retry");
    }

    #[test]
    fn delete_all_says_how_it_went() {
        // A failed Delete All closed its dialog with the Log looking
        // unchanged and no word why; GTK toasts both outcomes.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let at = lib.find("ui.on_delete_all_confirm(").unwrap();
        let body = &lib[at..at + lib[at..].find("\n        });").unwrap()];
        assert!(body.contains("invoke_deleted_all_n(n as i32)"));
        assert!(body.contains("invoke_delete_failed()"));
        assert!(body.contains("Err(text) => show_failure(&ui, text),"));
    }

    #[test]
    fn a_failed_csv_copy_reaches_the_user() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let kt = std::fs::read_to_string(root.join("kotlin/MeditateFilePickerActivity.kt")).unwrap();
        let at = kt.find("private fun copyInCsv(").unwrap();
        let body = &kt[at..at + kt[at..].find("\n    }\n").unwrap()];
        assert!(body.contains("MeditateDropFile.err(e)"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        assert!(lib.contains("Err(e) => Err(format!(\"copy FAILED: {e}\")),"));
        assert!(lib.contains("show_failure(ui, tr.invoke_import_failed());"));
    }

    #[test]
    fn import_file_is_only_for_a_new_pick() {
        // Import File stayed enabled for a starred file, so tapping it
        // transcoded a library file again into a duplicate.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        assert!(slint.contains("enabled: root.guided-name != \"\" && !root.guided-pick-in-library;"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        // Every place that changes the pick says whether it's a library row.
        assert_eq!(
            lib.matches("ui.set_guided_name(").count(),
            lib.matches("ui.set_guided_pick_in_library(").count(),
            "every place that changes the pick updates the flag",
        );
    }

    #[test]
    fn a_failed_import_closes_its_dialog_and_says_so() {
        // A failed bell import only logged; a failed guided import's
        // message sat under the dialog backdrop. A failed conversion
        // used up its source, so its dialog closes and says why; a
        // failed store keeps the dialog, the name and the converted
        // file for the next Save (#428), and Cancel removes the file.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let at = lib.find("let tag = kind.log_tag();").unwrap();
        let rest = &lib[at..at + 3000];
        let failed = rest.find("Err(e) => {").unwrap();
        assert!(rest[failed..].starts_with("Err(e) => {\n            meditate_core::log(tag, &format!(\"import failed: {e:?}\"));\n            NAME_DIALOG.set(None);\n            close_modal(ui, Modal::Name);\n            show_failure(ui, audio_file_error_text(ui, &e));"));
        assert!(rest[..failed].contains("if !name_saved(ui, tag, stored) {\n                *converted.borrow_mut() = Some((uuid, dest, secs));"));
        let cancel = &lib[lib.find("ui.on_name_dialog_cancel(").unwrap()..];
        assert!(cancel[..2000].contains("if let Some((_, dest, _)) = guided_import_converted.borrow_mut().take() {\n                let _ = std::fs::remove_file(dest);"));
    }

    #[test]
    fn a_second_guided_delete_finishes_the_first() {
        // Two deletes inside the Undo window overwrote the pending one,
        // and the first file stayed on disk with no library entry.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        // Any notice replacing it commits it (Notice::show), and a
        // committed guided delete removes its file.
        let at = lib.find("fn commit_undo(").unwrap();
        assert!(lib[at..at + 600].contains("app::PendingUndo::GuidedDelete(file) => meditate_core::guided::drop_deleted(&file),"));
    }

    #[test]
    fn undoing_an_override_refreshes_the_visible_mode() {
        // After a mode switch, Undo refreshed the preset list with the
        // override's mode, so Setup listed the other mode's presets.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let at = lib.find("U::Override(u, prior) => {").unwrap();
        let branch = &lib[at..at + lib[at..].find("\n                }").unwrap()];
        assert!(branch.contains("presets_changed(&ui, mode);"));
    }

    #[test]
    fn discarding_a_note_and_deleting_a_bell_ask_first() {
        // A stray Back on Done, or Discard, threw away the session and
        // its note without a word; the trash icon deleted a bell on one
        // tap. Both ask first, like GTK.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        let at = lib.find("ui.on_discard_tap(").unwrap();
        let tap = &lib[at..at + lib[at..].find("\n        });").unwrap()];
        assert!(tap.contains("if !ui.get_note_text().is_empty() {"));
        assert!(tap.contains("ui.set_modal(Modal::Discard);"));
        let back = handler(&lib, "back_pressed");
        assert!(!back.contains("invoke_discard_tap"), "a stray Back never discards");
        assert!(slint.contains("if root.modal == Modal.discard : ConfirmDialog {"));
        assert!(slint.contains("if root.modal == Modal.interval-bell-delete : ConfirmDialog {"));
        assert!(slint.contains("delete => { root.interval-bell-delete-tap(item.uuid); }"), "asks first");
        // Declared after the running page and the bell list they cover.
        let dialogs = slint.find("if root.modal == Modal.discard : ConfirmDialog {").unwrap();
        assert!(slint.find("running-note := NoteField {").unwrap() < dialogs);
        assert!(slint.find("root.interval-bell-delete-tap(item.uuid);").unwrap() < dialogs);
    }

    #[test]
    fn label_changes_reach_the_edit_rows() {
        // Deleting the label the Edit-Session row showed left
        // its id behind and Save failed on the missing row; Create from
        // the edit dialog changed the Setup label; rename/delete moved
        // the chooser's tick to the Setup label; a deleted filter label
        // left the Log filtering on nothing.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let at = lib.find("fn refresh_label_users(").unwrap();
        let helper = &lib[at..at + lib[at..].find("\n}\n").unwrap()];
        assert!(helper.contains("ui.set_edit_label_enabled(false);"));
        assert!(helper.contains("LabelTarget::Edit => picked(ui.get_edit_label_id()),"));
        for handler in ["NameTarget::LabelRename(id) => {", "ui.on_delete_label_confirm("] {
            let at = lib.find(handler).unwrap();
            let body = &lib[at..at + lib[at..].find("\n        });").unwrap()];
            assert!(body.contains("refresh_after_label_change(&ui, mode);"), "{handler}");
            assert!(body.contains("refresh_filter_label_items(&ui);"), "{handler}");
        }
        let at = lib.find("NameTarget::LabelCreate => {").unwrap();
        let create = &lib[at..at + lib[at..].find("\n        });").unwrap()];
        assert!(create.contains("ui.set_edit_label_id(label.id as i32);"));
        let at = lib.find("fn refresh_filter_label_items(").unwrap();
        let filter = &lib[at..at + lib[at..].find("\n}\n").unwrap()];
        assert!(filter.contains("let row = log_filter(ui).row(&ids);"), "selects the active filter");
        let at = lib.find("fn reload_log_feed(").unwrap();
        let reload = &lib[at..at + lib[at..].find("\n}\n").unwrap()];
        let clear = reload.find("FILTER_LABEL_IDS.with(|shown| filter.reconcile(&shown.borrow()));").expect("a deleted label clears the filter");
        assert!(clear < reload.find("load_log_page(ui, 0, rows, filter)").unwrap(), "before the read");
        let at = lib.find("fn refresh_after_pull(").unwrap();
        let pull = &lib[at..at + lib[at..].find("\n}\n").unwrap()];
        assert!(pull.contains("if refresh.setup || refresh.labels {\n        refresh_label_users(ui, mode);"), "a pulled setting can switch the ticked label");
    }

    #[test]
    fn log_edit_duration_comes_from_core() {
        // A note-only edit turned 20m34s into 20m00s, and Add saved a
        // 0-second session. Both go through core's duration rule.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        assert!(lib.contains("meditate_core::format::log_edit_duration_secs("));
        assert!(!lib.contains("(hours * 3600 + mins * 60).max(0)"));
        assert!(lib.contains("let secs = session.map_or(0, |s| s.duration_secs as i64);\n    ui.set_edit_original_secs(secs as i32);"), "0 when adding");
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        assert!(slint.contains("action-enabled: root.edit-can-save(root.edit-original-secs,"), "Save's gate too (#469)");
    }

    #[test]
    fn log_edit_saves_the_session_it_opened() {
        // Save looked the row up again in the paged feed; a sync in
        // between reset the feed to page 1 and an older row's edit
        // was silently dropped. The row is captured on open.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        assert!(lib.contains("*editing_session.borrow_mut() = Some((id, session));"));
        let at = lib.find("ui.on_edit_save_tap(").unwrap();
        let save = &lib[at..at + lib[at..].find("close_page(&ui, Page::EditSession);").unwrap()];
        assert!(save.contains("Some((id, mut session)) => {"));
        assert!(!save.contains("LOG_LOADED"), "no second lookup");
        assert!(!save.contains(".find(|(id_, _)| *id_ == id)"));
    }

    #[test]
    fn every_bridge_calls_java_through_jni_call() {
        // A bridge that attached on its own propagated Java errors
        // with `?` before its exception cleanup, leaving the exception
        // pending for the next JNI call, and leaked local refs on the
        // never-detached UI thread. `jni_call::with_env` does both
        // through jni's attach, which runs the call in its own local
        // frame and clears a thrown exception.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let helper = std::fs::read_to_string(root.join("src/jni_call.rs")).unwrap();
        assert!(helper.contains(concat!("vm.attach", "_current_thread(|env| {")));
        for entry in std::fs::read_dir(root.join("src")).unwrap() {
            let path = entry.unwrap().path();
            if path.file_name().unwrap() == "jni_call.rs" {
                continue;
            }
            let src = std::fs::read_to_string(&path).unwrap();
            assert!(
                !src.contains(concat!("attach", "_current_thread")),
                "{} attaches on its own",
                path.display()
            );
        }
        // Failures go to the diagnostics log; stderr is discarded on Android.
        let service = std::fs::read_to_string(root.join("src/service.rs")).unwrap();
        assert!(!service.contains("eprintln!"));
        let guided = std::fs::read_to_string(root.join("src/guided.rs")).unwrap();
        assert!(!guided.contains("let _ = invoke_player_noarg"));
    }

    #[test]
    fn the_wake_lock_lasts_as_long_as_the_session() {
        // A fixed 4 h lock lapsed in longer sessions (up to 23 h, or
        // an open stopwatch), and bells rang late with the screen off.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let kt = std::fs::read_to_string(root.join("kotlin/MeditateSessionService.kt")).unwrap();
        assert!(!kt.contains("acquire(4 * 60 * 60 * 1000L)"));
        assert!(kt.contains("setReferenceCounted(false)"));
        assert!(kt.contains("wakeLockHandler.postDelayed(this, WAKE_LOCK_RENEW_MS)"));
        let at = kt.find("private fun releaseWakeLock()").unwrap();
        assert!(kt[at..at + 200].contains("wakeLockHandler.removeCallbacks(renewWakeLock)"));
    }

    #[test]
    fn a_paused_session_lets_the_phone_sleep() {
        // The wake lock (and the screen-on hold) stayed through a
        // pause, so a forgotten pause kept the phone awake for hours.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let ui = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let at = ui.find("fn wake_follows_pause(").unwrap();
        let body = &ui[at..at + ui[at..].find("\n}\n").unwrap()];
        assert!(body.contains("service::pause(app)"));
        assert!(body.contains("screen::set_keep_awake(app, false)"));
        assert!(body.contains("service::resume(app)"));
        assert_eq!(ui.matches("wake_follows_pause(app, &").count(), 1, "every pause goes through apply");
        let apply = &ui[ui.find("fn apply(").unwrap()..];
        assert!(apply[..apply.find("\n}\n").unwrap()].contains("wake_follows_pause(app, &s, mode);"));
        let kt = std::fs::read_to_string(root.join("kotlin/MeditateSessionService.kt")).unwrap();
        let rule = kotlin_fn(&kt, "private fun updateWakeLock()");
        assert!(rule.contains("if (started && (!paused || voidOn)) acquireWakeLock() else releaseWakeLock()"), "a pause lets go with Void-Controls off");
    }

    #[test]
    fn only_the_widget_can_start_a_preset() {
        // The exported widget provider wrote the launch file for any
        // app's broadcast; the default preset ids are public.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let manifest = std::fs::read_to_string(root.join("android/app/src/main/AndroidManifest.xml")).unwrap();
        let at = manifest.find("android:name=\".MeditateWidgetLaunchReceiver\"").expect("launch receiver declared");
        let decl = &manifest[at..at + manifest[at..].find('>').unwrap()];
        assert!(decl.contains("android:exported=\"false\""));
        assert!(decl.trim_end().ends_with('/'), "no intent-filter: only an explicit intent reaches it");
        let provider = std::fs::read_to_string(root.join("kotlin/MeditateWidgetProvider.kt")).unwrap();
        assert!(!provider.contains("override fun onReceive"), "the exported provider ignores launches");
        assert!(!provider.contains("writeLaunchFile"));
        assert!(provider.contains("Intent(context, MeditateWidgetLaunchReceiver::class.java)"), "the tap goes to the new receiver");
        let receiver = std::fs::read_to_string(root.join("kotlin/MeditateWidgetLaunchReceiver.kt")).unwrap();
        assert!(receiver.contains("MeditateDropFile.write(context, \"widget_launch\", uuid)"));
        assert!(receiver.contains("MeditateSessionService.appLaunch(context, Intent.FLAG_ACTIVITY_NEW_TASK)?.let { context.startActivity(it) }"));
    }

    #[test]
    fn a_phone_transfer_takes_no_app_data() {
        // allowBackup="false" stops only cloud backup since Android 12;
        // a transfer copied the device id to the new phone.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let manifest = std::fs::read_to_string(root.join("android/app/src/main/AndroidManifest.xml")).unwrap();
        assert!(manifest.contains("android:dataExtractionRules=\"@xml/data_extraction_rules\""));
        let rules = std::fs::read_to_string(root.join("android/app/src/main/res/xml/data_extraction_rules.xml")).unwrap();
        for section in ["device-transfer", "cloud-backup"] {
            let at = rules.find(&format!("<{section}>")).unwrap_or_else(|| panic!("{section} missing"));
            let body = &rules[at..at + rules[at..].find(&format!("</{section}>")).unwrap()];
            assert!(!body.contains("<include"));
            for domain in ["root", "file", "database", "sharedpref", "external"] {
                assert!(body.contains(&format!("<exclude domain=\"{domain}\" path=\".\" />")), "{section} keeps {domain}");
            }
            // Meditate has no device-protected storage, and the pinned
            // AGP's lint rejects the device_* domains in a release build.
            assert!(!body.contains("device_"), "{section} names a device_* domain");
        }
    }

    fn kotlin_fn<'a>(kt: &'a str, sig: &str) -> &'a str {
        let at = kt.find(sig).unwrap_or_else(|| panic!("{sig} missing"));
        // Ends at the brace on the function's own indent (companion functions sit deeper).
        let line = kt[..at].rfind('\n').map_or(0, |n| n + 1);
        let end = format!("\n{}}}\n", &kt[line..line + kt[line..].len() - kt[line..].trim_start().len()]);
        &kt[at..at + kt[at..].find(&end).unwrap()]
    }

    #[test]
    fn a_refused_audio_focus_starts_no_track() {
        // The track played on through a call when focus was refused.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let kt = std::fs::read_to_string(root.join("kotlin/MeditateGuided.kt")).unwrap();
        let body = kotlin_fn(&kt, "fun startAudio(");
        let gate = body.find("if (!requestFocus(app))").expect("focus is checked");
        assert!(gate < body.find("MediaPlayer()").unwrap(), "before a player exists");
        let block = &body[gate..gate + body[gate..].find("\n            }").unwrap()];
        assert!(block.contains("return false"));
    }

    #[test]
    fn the_session_service_hears_headphones_come_and_go() {
        // Only a guided track paused when the earbuds went (#33).
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let kt = std::fs::read_to_string(root.join("kotlin/MeditateSessionService.kt")).unwrap();
        // Android sends "noisy" only while media plays or an app holds
        // the audio, so a silent Timer hears the device list instead.
        let noisy = kt.find("private val noisy = object : BroadcastReceiver()").expect("noisy receiver");
        assert!(kt[noisy..noisy + 200].contains("writeTap(MEDIA_HEADPHONES_GONE)"), "it writes the gone tap");
        let removed = kt.find("override fun onAudioDevicesRemoved(").expect("removal callback");
        let gone = &kt[removed..removed + 300];
        assert!(gone.contains("removed.any(MeditateAudio::isHeadphones)") && gone.contains("!MeditateAudio.anyHeadphones("), "the last headphones went");
        assert!(gone.contains("writeTap(MEDIA_HEADPHONES_GONE)"));
        let added = kt.find("override fun onAudioDevicesAdded(").expect("device callback");
        let back = &kt[added..added + 300];
        assert!(back.contains("added.any(MeditateAudio::isHeadphones)") && back.contains("writeTap(MEDIA_HEADPHONES_BACK)"), "back only for headphones added");
        let create = kotlin_fn(&kt, "override fun onCreate(");
        assert!(create.contains("registerReceiver(noisy, IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY))"));
        assert!(create.contains("registerAudioDeviceCallback(devices,"));
        let destroy = kotlin_fn(&kt, "override fun onDestroy(");
        assert!(destroy.contains("unregisterReceiver(") && destroy.contains("unregisterAudioDeviceCallback("));

        // The guided player's own unplug pause is for a preview only.
        let guided = std::fs::read_to_string(root.join("kotlin/MeditateGuided.kt")).unwrap();
        let start = kotlin_fn(&guided, "fun startAudio(");
        let reg = start.find("app.registerReceiver(").expect("preview receiver");
        assert!(start[..reg].contains("if (!session)"), "not for a session track");
        let at = guided.find("onReceive(").expect("noisy receiver");
        assert!(guided[at..at + 200].contains("markFocusLoss("));
        let release = kotlin_fn(&guided, "private fun releaseLocked(");
        assert!(release.contains("unregisterReceiver("));
    }

    #[test]
    fn a_guided_preview_that_fails_says_so() {
        // Play on a file whose audio hadn't arrived did nothing visible.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let ui = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let at = ui.find("ui.on_guided_manage_preview_tap(").unwrap();
        let body = &ui[at..at + ui[at..].find("\n    }\n").unwrap()];
        let fail = body.find("if !guided::play(app, &path, None, false) {").unwrap();
        let branch = &body[fail..fail + body[fail..].find("return;").unwrap()];
        assert!(branch.contains("invoke_playback_failed()"));
        // The failed start already silenced the row that was playing.
        assert!(branch.contains("ui.set_guided_manage_preview_uuid(\"\".into());"), "no row stays Stop");
    }

    #[test]
    fn a_language_with_a_script_picks_its_region() {
        // zh-Hans-CN became zh_Hans_CN, then zh; the bundle is zh_CN.
        assert_eq!(super::translation_candidates("zh-Hans-CN"), ["zh_CN", "zh", "en"]);
        assert_eq!(super::translation_candidates("sr-Latn"), ["sr", "en"]);
    }

    #[test]
    fn every_android_translation_can_be_picked() {
        let lang = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("lang");
        let mut bundled: Vec<String> =
            std::fs::read_dir(lang).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        bundled.sort();
        let mut offered: Vec<&str> = meditate_core::settings_keys::LANGUAGES.iter().map(|(c, _)| *c).filter(|c| *c != "en").collect();
        offered.sort_unstable();
        assert_eq!(offered, bundled);
    }

    #[test]
    fn a_chosen_language_picks_its_translation() {
        let uk = "en-GB-u-fw-mon";
        assert_eq!(super::chosen_tag(Some("de"), uk), "de-GB-u-fw-mon");
        assert_eq!(super::chosen_tag(Some("pt_BR"), uk), "pt-BR-u-fw-mon");
        assert_eq!(super::chosen_tag(Some("en"), "ru-RU"), "en-RU");
        assert_eq!(super::chosen_tag(Some("zh_CN"), "sr-Latn-RS"), "zh-CN", "the phone's script is not the pick's");
        assert_eq!(super::chosen_tag(None, "ru-RU"), "ru-RU");
        assert_eq!(super::translation_candidates(&super::chosen_tag(Some("pt_BR"), uk)), ["pt_BR", "pt", "en"]);
        assert_eq!(super::translation_candidates(&super::chosen_tag(Some("de"), uk)), ["de_GB", "de", "en"]);
        // Bare "en" is what drops Slint's pick of the phone's Russian.
        assert_eq!(super::translation_candidates(&super::chosen_tag(Some("en"), "ru-RU")), ["en_RU", "en"]);
        // A phone language with no bundle ends in English (the source
        // text), not in a language picked earlier in this process.
        assert_eq!(super::translation_candidates("sv-SE"), ["sv_SE", "sv", "en"]);
    }

    #[test]
    fn a_language_without_a_script_picks_as_before() {
        assert_eq!(super::translation_candidates("pt-BR"), ["pt_BR", "pt", "en"]);
        assert_eq!(super::translation_candidates("es-419"), ["es_419", "es", "en"]);
        assert_eq!(super::translation_candidates("de"), ["de", "en"]);
    }

    #[test]
    fn vibrations_follow_the_alarm_switch() {
        // #32: Android's "Alarm vibration" off silenced every vibration;
        // they go out as media unless "Play Bells as Alarm" is on, on
        // every Android (below 13 through AudioAttributes).
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let kt = std::fs::read_to_string(root.join("kotlin/MeditateHaptics.kt")).unwrap();
        let body = kotlin_fn(&kt, "private fun emit(");
        let split = body.find("} else {").expect("below-33 branch");
        assert!(body[..split].contains(".setUsage(if (asMedia) VibrationAttributes.USAGE_MEDIA else VibrationAttributes.USAGE_ALARM)"));
        assert!(body[split..].contains(".setUsage(if (asMedia) AudioAttributes.USAGE_MEDIA else AudioAttributes.USAGE_ALARM)"));
        // Bells and previews (vibrate_pattern) and the session pulse.
        let code = ui_code();
        let calls: Vec<&str> = code.lines().filter(|l| l.contains("haptics::vibrate_waveform(")).collect();
        assert_eq!(calls.len(), 2);
        assert!(calls.iter().all(|l| l.contains(", !bells_as_alarm())")), "{calls:?}");
    }

    #[test]
    fn configuration_changes_keep_the_session() {
        // These recreated the screen and ended a running session.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let manifest = std::fs::read_to_string(root.join("android/app/src/main/AndroidManifest.xml")).unwrap();
        let at = manifest.find("android:configChanges=\"").unwrap() + "android:configChanges=\"".len();
        let values: Vec<&str> = manifest[at..at + manifest[at..].find('"').unwrap()].split('|').collect();
        for v in ["fontScale", "smallestScreenSize", "keyboard", "navigation",
            "fontWeightAdjustment", "orientation", "keyboardHidden", "screenSize", "screenLayout", "density", "uiMode"] {
            assert!(values.contains(&v), "{v} missing");
        }
        // A language change still recreates the screen: the
        // translation is picked once, at startup.
        assert!(!values.contains(&"locale") && !values.contains(&"layoutDirection"));
    }

    #[test]
    fn startup_stops_what_an_old_screen_left_running() {
        // A recreated screen came back Idle while the service, its
        // notification, the wake lock and a guided track ran on.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let ui = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let main = &ui[ui.find("fn android_main(").unwrap()..];
        let from = main.find("set_android_app(android_app.clone());").unwrap();
        let to = main.find("slint::android::init_with_event_listener(").unwrap();
        let startup = &main[from..to];
        for call in ["service::stop_leftover(app);", "guided::stop(app);", "audio::stop(app);"] {
            assert!(startup.contains(call), "{call} missing at startup");
        }
        // stopService: a cold start must not create the service (and
        // flash its media control) just to stop it.
        let kt = std::fs::read_to_string(root.join("kotlin/MeditateSessionService.kt")).unwrap();
        assert!(kotlin_fn(&kt, "fun stopLeftover(").contains("context.stopService("));
    }

    #[test]
    fn swiping_the_app_away_silences_it() {
        // The service stopped, but the guided track (a process-wide
        // player) played on with nothing left to stop it.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let kt = std::fs::read_to_string(root.join("kotlin/MeditateSessionService.kt")).unwrap();
        let at = kt.find("override fun onTaskRemoved(").unwrap();
        let body = &kt[at..at + kt[at..].find("\n    }\n").unwrap()];
        assert!(body.contains("MeditateGuided.stopAudio(this)"));
        assert!(body.contains("MeditateAudio.stop(this)"));
    }

    /// #35: without Android's Do Not Disturb access the switch can't
    /// work yet, so turning it on stores it and opens the access page;
    /// nothing waits for the way back (every start asks until granted).
    #[test]
    fn turning_do_not_disturb_on_without_access_asks_for_it() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = slint_code();
        let row = &slint[slint.find("title: @tr(\"Do Not Disturb\");").expect("the switch")..];
        assert!(row[..300].contains("subtitle: @tr(\"Silence notifications during a session\");"));
        assert!(row[..300].contains("checked <=> root.dnd-on;"));
        assert!(row[..300].contains("toggled(value) => { root.dnd-toggled(value); }"));
        assert!(slint.contains("return @tr(\"Allow Meditate to use Do Not Disturb\");"));
        let ui = ui_code();
        let toggle = handler(&ui, "dnd_toggled");
        assert!(toggle.contains("if !write_setting(&ui, meditate_core::settings_keys::do_not_disturb_key_for_mode(current_mode.get()), meditate_core::format_bool(value)) {\n                ui.set_dnd_on(!value);"), "stored first; a failed save springs back");
        assert!(toggle.contains("} else if value && !android_app().is_some_and(service::dnd_access) {\n                allow_dnd(&ui);"), "the same way as the start's Allow");
        let kt = std::fs::read_to_string(root.join("kotlin/MeditateSessionService.kt")).unwrap();
        assert!(kotlin_fn(&kt, "fun dndAccess(").contains(".isNotificationPolicyAccessGranted"));
        assert!(kotlin_fn(&kt, "fun askDndAccess(").contains("Settings.ACTION_NOTIFICATION_POLICY_ACCESS_SETTINGS"));
        let manifest = std::fs::read_to_string(root.join("android/app/src/main/AndroidManifest.xml")).unwrap();
        assert!(manifest.contains("<uses-permission android:name=\"android.permission.ACCESS_NOTIFICATION_POLICY\" />"));
    }

    /// #35: some low-memory phones have no access page; the tap must
    /// not just spring back without a word. The switch and the start's
    /// Allow both go through allow_dnd, which says so without the button.
    #[test]
    fn a_missing_access_page_says_so() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        assert!(ui_fn(&ui_code(), "fn allow_dnd(").contains("if !android_app().is_some_and(service::ask_dnd_access) {\n        show_failure(ui, ui.global::<Tr>().invoke_dnd_access());"));
        let kt = std::fs::read_to_string(root.join("kotlin/MeditateSessionService.kt")).unwrap();
        let ask = kotlin_fn(&kt, "fun askDndAccess(");
        assert!(ask.contains("): Boolean"), "says whether the page opened");
        assert!(ask.contains("runCatching {"));
        let service = std::fs::read_to_string(root.join("src/service.rs")).unwrap();
        assert!(service.contains("call::<bool>(app, &kotlin::ASK_DND_ACCESS, &[Arg::Ctx]).unwrap_or(false)"));
        assert!(std::fs::read_to_string(root.join("src/kotlin.rs")).unwrap().contains("ASK_DND_ACCESS = SERVICE \"askDndAccess\" \"(Landroid/content/Context;)Z\";"));
    }

    /// #35: no access is what this phone shows, not what is stored: a
    /// choice synced from a phone with access stays on for that one.
    #[test]
    fn a_session_without_do_not_disturb_access_runs_without_it() {
        let ui = ui_code();
        // Shown as stored, so it can be turned off here (the maintainer, 2026-12-17).
        assert!(ui_fn(&ui, "fn load_setup_for_mode(").contains("ui.set_dnd_on(v.do_not_disturb);"));
        assert!(ui_fn(&ui, "fn on_state_changed(").contains("service::start(app, &running, &channel, &about);\n                session_dnd(ui, app, mode);"));
        let dnd = ui_fn(&ui, "fn session_dnd(");
        assert!(dnd.contains("do_not_disturb_from_db(&db, mode)"));
        assert!(dnd.contains("if service::dnd_access(app) {\n        service::set_dnd(app, true);\n        return;"));
        let refused = &dnd[dnd.find("service::set_dnd(app, true);\n        return;").unwrap() + 40..];
        assert!(!refused.contains("write_setting") && !refused.contains("set_dnd_on"), "the stored choice stays: asked at every start until granted or off");
        assert!(refused.contains("show_failure_with(ui, tr.invoke_dnd_access(), tr.invoke_allow(), allow_dnd);"));
        assert!(!refused.contains("set_dnd("), "the session runs without it");
    }

    /// #35: the start's message carries Allow, which opens the access
    /// page; granted during the session, the rest of it is silenced.
    #[test]
    fn the_do_not_disturb_message_opens_the_access_page() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let ui = ui_code();
        assert!(ui_fn(&ui, "fn session_dnd(").contains("DND_MISSED.set(true);"));
        let with = ui_fn(&ui, "fn show_failure_with(");
        assert!(with.contains("ui.set_snackbar_action(label);") && with.contains("NOTICE_ACTION.set(Some(act));"));
        // Every other notice drops the last one's action.
        assert!(ui_fn(&ui, "fn show_notice(").contains("NOTICE_ACTION.set(None);"));
        let tap = handler(&ui, "snackbar_action_tap");
        assert!(tap.contains("let Some(undo) = NOTICE.with_borrow_mut(app::Notice::take) else {\n                if let Some(act) = NOTICE_ACTION.get() {\n                    act(&ui);"));
        // Back from the page: the resume that reads the drop files looks once.
        assert!(ui.contains("let resumed = DROPS_DUE.swap(false, std::sync::atomic::Ordering::Relaxed);") && ui.contains("if resumed {\n                    dnd_after_resume();"));
        // Only a session that missed it: one the user silenced off by hand stays off.
        assert!(ui_fn(&ui, "fn dnd_after_resume(").contains("if DND_MISSED.get() && let Some(app) = android_app().filter(|app| service::dnd_access(app)) {\n        DND_MISSED.set(false);\n        service::set_dnd(app, true);"));
        let end = ui_fn(&ui, "fn on_state_changed(");
        let end = &end[end.find("} else if was_active && !is_active").unwrap()..];
        assert!(end.contains("DND_MISSED.set(false);"), "a later grant doesn't silence the next hours");
        assert!(slint_code().contains("public pure function allow() -> string { return @tr(\"Allow\"); }"));
        let kt = std::fs::read_to_string(root.join("kotlin/MeditateSessionService.kt")).unwrap();
        assert!(kt.contains("@JvmStatic\n        fun setDnd(context: Context, on: Boolean)"));
        let service = std::fs::read_to_string(root.join("src/service.rs")).unwrap();
        assert!(service.contains("call::<()>(app, &kotlin::SET_DND, &[Arg::Ctx, Arg::Bool(on)]);"));
        assert!(std::fs::read_to_string(root.join("src/kotlin.rs")).unwrap().contains("SET_DND = SERVICE \"setDnd\" \"(Landroid/content/Context;Z)V\";"));
    }

    /// #35: Rust turns Meditate's rule on and off on its own thread,
    /// in order: a late off from the last session's service can't
    /// undo the next one's on. The service keeps only the swipe; the
    /// next app start ends a killed session's.
    #[test]
    fn do_not_disturb_turns_on_and_off_in_order() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let ui = ui_code();
        let end = ui_fn(&ui, "fn on_state_changed(");
        let end = &end[end.find("} else if was_active && !is_active").unwrap()..];
        assert!(end.contains("service::set_dnd(app, false);\n            service::stop(app);"));
        // Per screen like the session: no session survives a new screen,
        // so a grant after one opens can't silence the phone.
        assert!(ui.contains("static DND_MISSED: Cell<bool> = const { Cell::new(false) };"));
        let kt = std::fs::read_to_string(root.join("kotlin/MeditateSessionService.kt")).unwrap();
        let stop = &kt[kt.find("ACTION_STOP_SESSION -> {").unwrap()..];
        assert!(!stop[..stop.find("stopSelf()").unwrap()].contains("setDnd"));
        assert!(!kotlin_fn(&kt, "override fun onDestroy(").contains("setDnd"));
        assert!(kotlin_fn(&kt, "override fun onTaskRemoved(").contains("setDnd(this, false)"));
        assert!(kotlin_fn(&kt, "fun stopLeftover(").contains("setDnd(context, false)"));
        // Found by its condition, not a stored id: cleared app data leaves no second rule.
        let set = kotlin_fn(&kt, "fun setDnd(");
        assert!(set.contains("if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q || !dndAccess(context)) return"));
        assert!(set.contains("nm.automaticZenRules.entries.firstOrNull { it.value.conditionId == DND_CONDITION }?.key"));
    }

    /// #35: a tap on the "Meditate" rule in Android's settings opens the
    /// running app; aimed at NativeActivity it started a second screen,
    /// which ended the running session (seen on the emulator).
    #[test]
    fn the_rule_opens_the_running_app() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let kt = std::fs::read_to_string(root.join("kotlin/MeditateSessionService.kt")).unwrap();
        assert!(kotlin_fn(&kt, "fun setDnd(").contains("ComponentName(context, MeditateDndRuleActivity::class.java)"));
        let rule = std::fs::read_to_string(root.join("kotlin/MeditateDndRuleActivity.kt")).unwrap();
        let create = kotlin_fn(&rule, "override fun onCreate(");
        // As the notification tap: the app's own task comes forward (not
        // Settings' task, where Android 11 started a second screen), its
        // running screen kept.
        assert!(create.contains("MeditateSessionService.appLaunch(this, Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)?.let { startActivity(it) }") && create.contains("finish()"));
        let manifest = std::fs::read_to_string(root.join("android/app/src/main/AndroidManifest.xml")).unwrap();
        assert!(manifest.contains("android:name=\".MeditateDndRuleActivity\"\n            android:exported=\"false\""));
    }

    /// #35: Meditate's rule lets media and alarms through, so its own
    /// bells and recordings sound whatever the user's policy mutes
    /// (the maintainer, 2026-12-17); the rest follows that policy.
    #[test]
    fn do_not_disturb_keeps_the_bells() {
        let kt = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("kotlin/MeditateSessionService.kt")).unwrap();
        assert!(kotlin_fn(&kt, "fun setDnd(").contains("ZenPolicy.Builder().allowMedia(true).allowAlarms(true).build()"));
    }

    /// #35: Meditate's own rule needs Android 10; before it there is
    /// no switch, and a choice synced from a newer phone is ignored.
    #[test]
    fn the_do_not_disturb_switch_needs_android_10() {
        let slint = slint_code();
        let row = &slint[..slint.find("title: @tr(\"Do Not Disturb\");").expect("the switch")];
        assert!(row[row.len() - 200..].contains("if root.dnd-supported : VerticalLayout {"));
        assert!(slint.contains("in property <bool> dnd-supported: false;"));
        let ui = ui_code();
        assert!(ui.contains("ui.set_dnd_supported(service::dnd_supported());"));
        assert!(ui_fn(&ui, "fn session_dnd(").contains("if !service::dnd_supported() || !lock_db()"), "nothing to say where there is no switch");
        let service = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/service.rs")).unwrap();
        assert!(service.contains("AndroidApp::sdk_version() >= 29"));
    }

    #[test]
    fn diagnostics_open_at_the_newest_entry() {
        // The log is oldest-first; opening the page at the top showed
        // weeks-old lines. Opening (or new text) scrolls to the end.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        assert!(slint.contains("diag-flick := Flickable {"));
        assert!(slint.contains(
            "diag-flick.content-y = min(0px, diag-flick.height - diag-flick.content-height);"
        ));
        assert!(slint.contains("changed diag-page => {"));
        assert!(slint.contains("changed diag-text => {"));
    }

    #[test]
    fn diagnostics_tail_comes_from_core() {
        // Slicing the log at a raw byte offset panicked when the cut
        // landed inside a multi-byte character, and the app aborts on
        // panic. The tail now comes from core's char-safe helper.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        assert!(lib.contains("meditate_core::diag::display_tail(&full, TAIL)"));
        assert!(!lib.contains("let cut = full.len() - TAIL;"));
    }

    #[test]
    fn preview_pills_fit_their_label() {
        // A fixed 60 px pill squeezed longer translations ("Abspielen").
        // One shared pill sizes to the longer of Play / Stop (+ side
        // padding) so it fits and doesn't jump when the label flips.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        let at = slint.find("component PreviewPill inherits Rectangle {").expect("shared pill");
        let pill = &slint[at..at + slint[at..].find("\n}\n").unwrap()];
        assert!(pill.contains("width: max(60px, max(play-label.preferred-width, stop-label.preferred-width) + 24px);"));
        assert!(!slint.contains("width: 60px;"), "no fixed-width pill left");
        // The choosers use play/pause icons since #145; only the volume
        // row's Stop and the lead-in's Test are pills.
        assert_eq!(slint.matches("PreviewPill {").count(), 2, "volume row, lead-in Test");
    }

    #[test]
    fn the_shell_holds_an_ended_session_until_save_or_discard() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui.rs");
        let lib = std::fs::read_to_string(path).unwrap();
        let code = lib.split("#[cfg(test)]\nmod tests").next().unwrap();
        // The hold helper itself clears when there is nothing to keep;
        // leave its body out so only call sites are counted.
        let helper = code.find("fn hold_ended_session_snapshot(").expect("hold helper");
        let helper_end = helper + code[helper..].find("\n}\n").unwrap();
        let code = format!("{}{}", &code[..helper], &code[helper_end..]);
        let code = code.as_str();

        // Every end goes through end_session (see
        // `every_session_end_takes_one_path`), which stops the heartbeat
        // and then holds the snapshot.
        assert!(lib.contains("    SNAPSHOT_TIMER.with(slint::Timer::stop);\n    hold_ended_session_snapshot(state, now);"));

        // Only Discard clears it here (Back on the running page does
        // nothing); Save clears it inside its insert, see
        // `a_failed_save_keeps_the_session_and_says_so`.
        let exits = ["let discard = Rc::new(move || {"];
        let clears: Vec<usize> = code
            .match_indices("clear_session_in_progress_snapshot(&state.borrow());")
            .map(|(i, _)| i)
            .collect();
        assert_eq!(clears.len(), exits.len(), "one clear per Done-screen exit");
        for exit in exits {
            let start = code.find(exit).unwrap_or_else(|| panic!("{exit} not found"));
            assert_eq!(code.matches(exit).count(), 1, "{exit} is unique");
            let nearest = clears
                .iter()
                .filter(|&&c| c > start)
                .min()
                .unwrap_or_else(|| panic!("{exit} must clear the snapshot"));
            let between = &code[start..*nearest];
            assert!(
                exits.iter().all(|e| !between[1..].contains(e)),
                "{exit} must clear the snapshot before the next exit handler",
            );
        }
    }

    /// The DB lock is not re-entrant: a second `lock_db()` while one is
    /// held freezes the app (it did, at Stop and at the first heartbeat).
    /// The snapshot is built from the writer's own lock.
    #[test]
    fn snapshot_writers_take_the_db_lock_once() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui.rs");
        let lib = std::fs::read_to_string(path).unwrap();
        let body = |sig: &str| {
            let start = lib.find(sig).unwrap_or_else(|| panic!("{sig} not found"));
            lib[start..start + lib[start..].find("\n}\n").unwrap()].to_string()
        };
        // The builder reads the label from the writer's own lock.
        let builder = body("fn session_in_progress_snapshot(");
        assert!(builder.contains("db: &meditate_core::db::Database") && !builder.contains("lock_db()") && !builder.contains("session_label_id("));
        for writer in ["fn write_session_in_progress_snapshot(", "fn hold_ended_session_snapshot("] {
            let body = body(writer);
            assert_eq!(body.matches("lock_db()").count(), 1, "{writer} locks once");
            assert!(body.find("lock_db()") < body.find("session_in_progress_snapshot(&db, state, now)"), "{writer}");
        }
        // Through core's retry, so a failed write is tried again; a
        // session kept from a crash, saved by the first heartbeat or the
        // hold, shows in a Log and Stats already built.
        assert!(body("fn write_session_in_progress_snapshot(").contains("b.write(&db, snapshot, false, now)"));
        assert!(body("fn hold_ended_session_snapshot(").contains("b.write(&db, snapshot, true, now)"));
        assert!(body("fn backup_written(").contains("mark_pulled(meditate_core::db::Refresh::SESSIONS);"));
        // A hold with no session of its own clears nothing (a session
        // kept from a crash waits to be saved).
        let hold = body("fn hold_ended_session_snapshot(");
        assert!(!hold.contains("clear_session_in_progress"));
    }

    /// A row's stored `file_path` is the path on the device that created
    /// it; sync copies it everywhere (even onto the bundled bells), so
    /// the shell never reads it. Files are found through
    /// `meditate_core::audio_files` instead.
    #[test]
    fn no_shell_code_reads_the_stored_file_path() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut checked = 0;
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let src = std::fs::read_to_string(&path).unwrap();
            let code = src.split("#[cfg(test)]\nmod tests").next().unwrap();
            for line in code.lines().filter(|l| !l.trim_start().starts_with("//")) {
                assert!(
                    !line.contains(".file_path"),
                    "{} reads the stored file_path: {}",
                    path.display(),
                    line.trim(),
                );
            }
            checked += 1;
        }
        assert!(checked > 10, "walked the shell sources");
    }

    /// Picked dates go through core's `local_naive_to_unix` (Insight
    /// Timer rows too, via `CsvFormat::read`): chrono's `.single()` / `.earliest()` return None in a
    /// DST gap, which turned an edited start into "now" and aborted
    /// imports.
    #[test]
    fn local_times_are_converted_by_core() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui.rs");
        let lib = std::fs::read_to_string(path).unwrap();
        let code = lib.split("#[cfg(test)]\nmod tests").next().unwrap();
        for own in ["with_ymd_and_hms(", "from_local_datetime("] {
            assert!(!code.contains(own), "shell converts local time itself: {own}");
        }
        assert_eq!(code.matches("meditate_core::time::local_naive_to_unix").count(), 1, "edit/add save");
    }

    /// Left in memory overnight, Stats and the Log kept yesterday as
    /// today until the tab changed.
    #[test]
    fn the_tick_loop_reloads_both_pages_on_a_new_day() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui.rs");
        let lib = std::fs::read_to_string(path).unwrap();
        let code = lib.split("#[cfg(test)]\nmod tests").next().unwrap();
        let tick = &code[code.find("timer.start(slint::TimerMode::Repeated, TICK,").expect("tick loop")..];
        let ask = tick.find("day_watch.new_day(meditate_core::time::today_local())").expect("the tick asks the day watch");
        let then = &tick[ask..ask + 400];
        assert!(then.contains("refresh_stats(&ui);"));
        // Only the headers changed: keep the loaded pages and the scroll.
        assert!(then.contains("render_log_feed(&ui);"));
        assert!(!then[..then.find("render_log_feed").unwrap()].contains("reset_log_feed"));
    }

    #[test]
    fn chips_map_by_their_order() {
        use meditate_core::{SessionMode, SignalMode};
        // GTK's toggles (`timer_view.blp`, `bell_rows.blp`) in their order.
        for (i, mode) in [SessionMode::Timer, SessionMode::Guided, SessionMode::BoxBreath].into_iter().enumerate() {
            assert_eq!(chip(&MODE_CHIPS, i as i32), Some(mode));
            assert_eq!(chip_index(&MODE_CHIPS, mode), i as i32);
        }
        for (i, m) in [SignalMode::Sound, SignalMode::Vibration, SignalMode::Both].into_iter().enumerate() {
            assert_eq!(chip(&SIGNAL_CHIPS, i as i32), Some(m));
            assert_eq!(chip_index(&SIGNAL_CHIPS, m), i as i32);
        }
        assert_eq!(chip(&MODE_CHIPS, 3), None);
        assert_eq!(chip(&SIGNAL_CHIPS, -1), None);
        // A broken index: Timer, and all channels on.
        assert_eq!((mode_chip(-1), mode_chip(3)), (SessionMode::Timer, SessionMode::Timer));
        assert_eq!((signal_chip(-1), signal_chip(3)), (SignalMode::Both, SignalMode::Both));
    }


    // ── hero_label ──────────────────────────────────────────────

    #[test]
    fn hero_label_idle_renders_target_as_hh_mm() {
        // 10 min target → "00:10" (HH:MM, mirrors the GTK shell's
        // idle hero formatter). This is the case the user's bug
        // report flagged: previously the hero showed total-minutes
        // (MM:SS) so 1h 10m read as "70:00".
        let s = AppState::default();
        assert_eq!(
            s.hero_label(Duration::from_secs(10 * 60), Duration::ZERO, false),
            "00:10",
        );
    }

    #[test]
    fn hero_label_idle_with_hours_pads_zero_minutes() {
        // 1h 10m → "01:10", not "70:00".
        let s = AppState::default();
        assert_eq!(
            s.hero_label(Duration::from_secs(70 * 60), Duration::ZERO, false),
            "01:10",
        );
    }

    #[test]
    fn hero_label_idle_three_hours_renders_as_three_zero_zero() {
        let s = AppState::default();
        assert_eq!(
            s.hero_label(Duration::from_secs(3 * 3600), Duration::ZERO, false),
            "03:00",
        );
    }

    #[test]
    fn hero_label_finished_shows_the_saved_length() {
        let s = start(timer_countdown(ten_minutes()), Duration::ZERO).stop(Duration::from_secs(420));
        assert_eq!(s.hero_label(Duration::from_secs(600), Duration::from_secs(500), false), "07:00");
    }

    #[test]
    fn hero_label_running_renders_mm_ss_under_an_hour() {
        // 10-min session started at t=100, viewed at t=150 → 8:20
        // ceiling-remaining (Session does the ceiling-rounding).
        // format_time picks MM:SS since remaining is under an hour.
        let s = start(
            timer_countdown(Duration::from_secs(10 * 60)),
            Duration::from_secs(100),
        );
        assert_eq!(s.hero_label(Duration::ZERO, Duration::from_secs(200), false), "08:20");
    }

    #[test]
    fn hero_label_idle_with_stopwatch_on_renders_zero() {
        // Stopwatch flips the Idle hero from "configured target" to
        // "00:00" — matches the GTK shell's
        // `refresh_stopwatch_dependent_ui` comment ("stopwatch flips
        // the hero between 00:00 and the mode's target reading").
        let s = AppState::default();
        assert_eq!(
            s.hero_label(Duration::from_secs(10 * 60), Duration::ZERO, true),
            "00:00",
        );
    }

    #[test]
    fn hero_label_in_overtime_stays_at_the_planned_length() {
        // Was 00:00: the countdown clamped at zero.
        let s = start(timer_countdown(Duration::from_secs(60)), Duration::from_secs(100))
            .tick(Duration::from_secs(160));
        assert_eq!(s.hero_label(Duration::ZERO, Duration::from_secs(190), false), "01:00");
    }

    #[test]
    fn hero_label_of_a_guided_stopwatch_counts_on_past_its_track() {
        let shape = SessionShape::Guided { duration_secs: 60, track_secs: 60, stopwatch: true };
        let s = start(shape, Duration::from_secs(100)).tick(Duration::from_secs(160));
        assert_eq!(s.hero_label(Duration::ZERO, Duration::from_secs(190), true), "01:30");
    }

    #[test]
    fn hero_label_running_stopwatch_counts_up() {
        // 50s into a TimerStopwatch session, hero shows "00:50".
        let shape = SessionShape::TimerStopwatch;
        let s = start(shape, Duration::from_secs(100));
        assert_eq!(
            s.hero_label(Duration::ZERO, Duration::from_secs(150), true),
            "00:50",
        );
    }

    #[test]
    fn hero_label_running_switches_to_hh_mm_ss_over_an_hour() {
        // 90-min session at t=0 viewed at t=1 → 1:29:59 remaining,
        // so the hero must use HH:MM:SS format.
        let s = start(
            timer_countdown(Duration::from_secs(90 * 60)),
            Duration::ZERO,
        );
        assert_eq!(s.hero_label(Duration::ZERO, Duration::from_secs(1), false), "01:29:59");
    }

    // (Legacy `format_mmss` tests dropped — the readout now flows
    //  through `meditate_core::format::format_time` / `format_hhmm`,
    //  both unit-tested in core. The hero_label cases above pin the
    //  per-state dispatch.)

    // ── AppState transitions ────────────────────────────────────

    fn ten_minutes() -> Duration {
        Duration::from_secs(600)
    }

    /// Test helper: a Timer-countdown shape with the given target
    /// seconds. Mirrors how the gtk + android shells build settings
    /// before calling `toggle` — extracted so test bodies stay
    /// focused on the state-machine assertion they're making.
    fn timer_countdown(target: Duration) -> SessionShape {
        SessionShape::TimerCountdown { target_secs: target.as_secs() as u32 }
    }

    /// Test chaining over the `&mut` transitions: the state and the
    /// last transition's effects.
    struct Run {
        state: AppState,
        effects: Vec<Effect>,
    }

    impl std::ops::Deref for Run {
        type Target = AppState;
        fn deref(&self) -> &AppState {
            &self.state
        }
    }

    /// A bare session of `shape` (no bells), started at `now`.
    fn start(shape: SessionShape, now: Duration) -> Run {
        start_with(SessionSettings { shape, ..Default::default() }, now)
    }

    fn start_with(settings: SessionSettings, now: Duration) -> Run {
        let mut state = AppState::default();
        let effects = state.start_session(settings, started(), now);
        Run { state, effects }
    }

    /// Setup: no session.
    fn idle() -> Run {
        Run { state: AppState::default(), effects: Vec::new() }
    }

    /// A session stopped at once: ended, nothing to save.
    fn ended() -> Run {
        start(timer_countdown(ten_minutes()), Duration::ZERO).stop(Duration::ZERO)
    }

    impl Run {
        fn then(mut self, f: impl FnOnce(&mut AppState) -> Vec<Effect>) -> Self {
            self.effects = f(&mut self.state);
            self
        }
        fn toggle(self, now: Duration) -> Self {
            self.then(|s| s.pause_or_resume(now))
        }
        fn tick(self, now: Duration) -> Self {
            self.then(|s| s.tick(now))
        }
        fn stop(self, now: Duration) -> Self {
            self.then(|s| s.stop(now))
        }
        fn finish_overtime(self) -> Self {
            self.then(AppState::finish_overtime)
        }
        fn add_overtime(self, now: Duration) -> Self {
            self.then(|s| s.add_overtime(now))
        }
        fn enter_overtime(self, now: Duration) -> Self {
            self.then(|s| s.enter_overtime(now))
        }
        fn save_end(self, now: Duration) -> Self {
            self.then(|s| s.save_end(now))
        }
        fn dismiss(self) -> Self {
            self.then(AppState::dismiss)
        }
    }

    /// A 2 minute countdown with a bell every `secs`.
    fn two_minutes_ringing_every(secs: u32, end: Option<u64>) -> SessionSettings {
        use meditate_core::bells::{ActiveBell, BellCue, BellSchedule};
        let bell = ActiveBell {
            cue: BellCue {
                sound_uuid: "sound".into(),
                vibration_pattern_uuid: "pattern".into(),
                signal_mode: meditate_core::SignalMode::Sound,
                volume: Default::default(),
            },
            schedule: BellSchedule::every(secs, 0, 0, end, 0.5),
        };
        SessionSettings { shape: timer_countdown(Duration::from_secs(120)), bells: vec![bell], ..Default::default() }
    }

    #[test]
    fn an_ended_session_keeps_its_ring() {
        let at = Duration::from_secs;
        let settings = two_minutes_ringing_every(30, None);
        let mut run = start_with(settings, Duration::ZERO);
        for secs in 1..=125 {
            run = run.tick(at(secs));
        }
        assert!(run.is_overtime());
        // Save, and the save fails: the page stays on the ended session.
        let run = run.save_end(at(130));
        assert!(run.is_finished());
        assert_eq!(run.hero_label(Duration::ZERO, at(200), false), "02:00");
        let ring = run.look_at_ring(at(200), RingPixels::of(320.0, 2.0)).0.expect("the first look");
        assert_eq!(ring.ring.map(|r| r.filled), Some(1.0));
        assert_eq!(ring.counters.first().map(|c| c.rung), Some(3), "at 30, 60 and 90 s");
    }

    #[test]
    fn a_new_session_brings_its_own_ring() {
        let settings = |secs| two_minutes_ringing_every(secs, Some(120));
        let t = Duration::from_millis(500);
        let mut state = AppState::default();
        let _ = state.start_session(settings(30), started(), Duration::ZERO);
        let first = state.look_at_ring(t, RingPixels::of(320.0, 2.0)).0.expect("the first look builds the ring");
        assert_eq!(first.ring.map(|r| r.beads.len()), Some(3), "at 30, 60 and 90 s");
        assert_eq!(state.look_at_ring(t, RingPixels::of(320.0, 2.0)).0, None, "unchanged");
        // Discarded within its first second, another starts at the same moment.
        let _ = state.stop(t);
        let _ = state.dismiss();
        let _ = state.start_session(settings(60), started(), Duration::ZERO);
        let second = state.look_at_ring(t, RingPixels::of(320.0, 2.0)).0.expect("its own ring");
        assert_eq!(second.ring.map(|r| r.beads.len()), Some(1), "at 60 s");
        // Without a session the page gets the empty ring, so nothing old stays.
        let _ = state.stop(t);
        let _ = state.dismiss();
        assert_eq!(state.look_at_ring(t, RingPixels::of(320.0, 2.0)).0, Some(meditate_core::session::BellRing::default()));
    }

    #[test]
    fn a_pause_in_overtime_does_nothing() {
        let at = Duration::from_secs;
        let run = start(timer_countdown(at(60)), Duration::ZERO).tick(at(60)).tick(at(70));
        assert!(run.is_overtime());
        assert_eq!(session_tap(&run, true, Duration::ZERO, SessionTap::Headphones).map(|(b, _)| b), None, "the headphones' key");
        // The Pause button's and a call's path.
        let run = run.toggle(at(75));
        assert!(run.is_overtime() && run.effects.is_empty());
        assert_eq!(run.overtime(at(90)), Some(at(30)), "the overtime keeps counting");
        let run = run.save_end(at(90));
        assert_eq!(Effect::ended_secs(&run.effects), Some(60));
    }

    /// A Timer Start with no time or file, for tests that need any.
    fn started() -> Started {
        Started::new(String::new(), meditate_core::SessionMode::Timer, None)
    }

    #[test]
    fn a_session_keeps_the_start_text_of_its_start() {
        // A time zone change mid-session gives the same instant another
        // local text: Save, every snapshot and Discard use Start's.
        let at = Duration::from_secs;
        let started = Started::new("2026-05-13T10:00:00".into(), meditate_core::SessionMode::Guided, None);
        let shape = SessionShape::Guided { duration_secs: 60, track_secs: 60, stopwatch: false };
        let mut state = AppState::default();
        state.start_session(SessionSettings { shape, ..Default::default() }, started, Duration::ZERO);
        state.enter_overtime(at(60));
        state.finish_overtime();
        let (started, session) = state.ended().expect("ended");
        assert_eq!(started.record(session.final_duration_secs().unwrap_or(0), None, None).start_iso, "2026-05-13T10:00:00");
        // ui.rs is Android-only: the snapshot and Discard read the same text.
        let ui = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui.rs")).unwrap();
        let code = ui.split("#[cfg(test)]\nmod tests").next().unwrap();
        assert!(code.contains("app::Started::new(\n        meditate_core::time::unix_to_local_iso(meditate_core::time::unix_now()),"), "made once, at Start");
        assert!(!code.contains("started.unix_start"), "no start time to make it from again");
        assert!(code.contains("started.snapshot("), "the snapshot");
        assert!(code.contains("b.clear(&db, &started.start_iso, "), "Discard");
    }

    #[test]
    fn a_session_keeps_the_file_it_started_with() {
        let at = Duration::from_secs;
        let a = Started {
            start_iso: "2023-11-14T23:13:20".into(),
            mode: meditate_core::SessionMode::Guided,
            guided_file: Some(meditate_core::db::GuidedFileUuid::new("file-a")),
            guided_name: Some("A".into()),
            local_file: Some(7),
        };
        let shape = SessionShape::Guided { duration_secs: 60, track_secs: 60, stopwatch: false };
        let mut state = AppState::default();
        state.start_session(SessionSettings { shape, ..Default::default() }, a.clone(), Duration::ZERO);
        state.pause_or_resume(at(10));
        state.pause_or_resume(at(20));
        state.enter_overtime(at(50));
        state.finish_overtime();
        assert!(state.is_finished());
        // Save reads these, not the Guided tab's selection now.
        assert_eq!(state.started(), Some(&a));
        assert_eq!(state.mode(), Some(meditate_core::SessionMode::Guided));
        let (started, session) = state.ended().expect("ended");
        let row = started.record(session.final_duration_secs().unwrap_or(0), None, None);
        assert_eq!(row.guided_file_uuid.as_ref().map(|u| u.as_str()), Some("file-a"));
        assert_eq!(row.guided_file_name.as_deref(), Some("A"));
        assert_eq!((row.start_iso.as_str(), row.duration_secs, row.mode), ("2023-11-14T23:13:20", 60, meditate_core::SessionMode::Guided));
        // An Open-File pick: its title, no library file.
        let open = Started { guided_file: None, guided_name: Some("pick".into()), ..a };
        let row = open.record(60, None, None);
        assert_eq!((row.guided_file_uuid, row.guided_file_name.as_deref()), (None, Some("pick")));
        // ui.rs is Android-only: Save builds the row from the state alone.
        let ui = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui.rs")).unwrap();
        let save = &ui[ui.find("ui.on_save_tap(").unwrap()..];
        let save = &save[..save.find("\n        });").unwrap()];
        assert!(!save.contains("guided_sel"), "not the selection at Save");
        assert!(save.contains("(started.clone(), session.final_duration_secs().unwrap_or(0), started.local_file)"), "the row and the play are the state's");
        let fin = &ui[ui.find("fn finalize_session(").unwrap()..];
        assert!(fin[..fin.find("\n}\n").unwrap()].contains("started.save(&db, secs, note)"), "A's Local Folder play is counted (core's save takes Start's file)");
    }

    #[test]
    fn an_ended_session_shows_its_length() {
        let t0 = Duration::from_secs(100);
        let at = |secs| t0 + Duration::from_secs(secs);
        let target = Duration::from_secs(45 * 60);
        // Into overtime, then Save: the planned length.
        let t = start(timer_countdown(target), t0).tick(at(2700)).tick(at(2760)).finish_overtime();
        assert!(t.is_finished());
        assert_eq!(t.hero_label(target, at(2800), false), "45:00");
        // Save after 7 minutes.
        let t = start(timer_countdown(target), t0).stop(at(420));
        assert_eq!(t.hero_label(target, at(500), false), "07:00");
    }

    #[test]
    fn fresh_state_is_idle() {
        assert!(AppState::default().is_idle());
    }

    #[test]
    fn toggle_from_running_pauses() {
        let s = start(timer_countdown(ten_minutes()), Duration::from_secs(100))
            .toggle(Duration::from_secs(110));
        assert!(s.is_paused());
    }

    #[test]
    fn toggle_from_paused_resumes() {
        let s = start(timer_countdown(ten_minutes()), Duration::from_secs(100))
            .toggle(Duration::from_secs(110))
            .toggle(Duration::from_secs(150));
        assert!(s.is_running());
    }

    #[test]
    fn stop_from_idle_stays_idle() {
        let t = idle().stop(Duration::from_secs(100));
        assert!(t.is_idle());
        assert!(t.effects.is_empty());
    }

    #[test]
    fn stop_from_running_advances_to_finished() {
        let s = start(timer_countdown(ten_minutes()), Duration::from_secs(100))
            .stop(Duration::from_secs(130));
        assert!(s.is_finished());
    }

    #[test]
    fn stop_from_paused_advances_to_finished() {
        let s = start(timer_countdown(ten_minutes()), Duration::from_secs(100))
            .toggle(Duration::from_secs(110))
            .stop(Duration::from_secs(120));
        assert!(s.is_finished());
    }

    #[test]
    fn stop_from_finished_stays_finished() {
        // Stop button isn't reachable from Finished (Done screen has
        // Save / Discard instead), but defending against a stale
        // callback is cheap.
        let t = ended().stop(Duration::from_secs(100));
        assert!(t.is_finished());
        assert!(t.effects.is_empty());
    }

    // ── The saved duration comes from core ──────────────────────

    #[test]
    fn stop_reports_cores_duration_and_silences_signals() {
        let t = start(timer_countdown(ten_minutes()), Duration::from_secs(100))
            .stop(Duration::from_secs(190));
        assert_eq!(t.effects.first(), Some(&Effect::StopActiveSignals));
        assert_eq!(Effect::ended_secs(&t.effects), Some(90));
        assert!(
            !t.effects.iter().any(|e| matches!(e, Effect::Fire { channel: meditate_core::session::FireChannel::End, .. })),
            "Stop is silent",
        );
    }

    #[test]
    fn stop_leaves_paused_time_out() {
        let shape = || timer_countdown(ten_minutes());
        let t = start(shape(), Duration::from_secs(100))
            .toggle(Duration::from_secs(130)) // pause after 30 s
            .toggle(Duration::from_secs(400)) // resume
            .stop(Duration::from_secs(420));
        assert_eq!(Effect::ended_secs(&t.effects), Some(50));
    }

    #[test]
    fn stop_in_overtime_counts_the_overtime() {
        let t = start(timer_countdown(Duration::from_secs(60)), Duration::from_secs(100))
            .tick(Duration::from_secs(160))
            .tick(Duration::from_secs(175));
        assert!(t.is_active(), "still in Overtime");
        let t = t.stop(Duration::from_secs(180));
        assert_eq!(Effect::ended_secs(&t.effects), Some(80));
    }

    #[test]
    fn a_box_breath_end_reports_cores_cycle_aligned_duration() {
        let shape = SessionShape::BoxBreathCountdown {
            pattern: meditate_core::breath::BreathPattern::box_breath(),
            target_secs: 16,
        };
        let mut t = start(shape, Duration::from_secs(100));
        for secs in 101..=116 {
            t = t.tick(Duration::from_secs(secs));
            if t.is_finished() {
                break;
            }
        }
        assert!(t.is_finished());
        assert_eq!(Effect::ended_secs(&t.effects), Some(16));
    }

    // ── "Meditation complete" notification ─────────────────────

    #[test]
    fn countdown_end_in_the_background_notifies_with_the_planned_length() {
        let t = start(timer_countdown(Duration::from_secs(60)), Duration::from_secs(100))
            .tick(Duration::from_secs(160));
        assert!(t.is_overtime());
        assert_eq!(completion_notice_secs(&t.effects, false), Some(60));
    }

    #[test]
    fn countdown_end_in_the_foreground_does_not_notify() {
        // The in-app overtime screen already says so (GTK: only when
        // the window isn't focused).
        let t = start(timer_countdown(Duration::from_secs(60)), Duration::from_secs(100))
            .tick(Duration::from_secs(160));
        assert_eq!(completion_notice_secs(&t.effects, true), None);
    }

    #[test]
    fn running_and_overtime_ticks_do_not_notify() {
        let running = start(timer_countdown(Duration::from_secs(60)), Duration::from_secs(100));
        let mid = running.tick(Duration::from_secs(130));
        assert_eq!(completion_notice_secs(&mid.effects, false), None);
        let over = mid.tick(Duration::from_secs(160));
        let later = over.tick(Duration::from_secs(175));
        assert_eq!(completion_notice_secs(&later.effects, false), None, "once, at the crossing");
    }

    #[test]
    fn guided_end_of_track_notifies() {
        let t = start(guided(Duration::from_secs(300), false), Duration::from_secs(0))
            .enter_overtime(Duration::ZERO);
        assert_eq!(completion_notice_secs(&t.effects, false), Some(300));
    }

    #[test]
    fn box_breath_end_notifies_with_its_cycle_aligned_length() {
        let shape = SessionShape::BoxBreathCountdown {
            pattern: meditate_core::breath::BreathPattern::box_breath(),
            target_secs: 16,
        };
        let mut t = start(shape, Duration::from_secs(100));
        for secs in 101..=116 {
            t = t.tick(Duration::from_secs(secs));
            if t.is_finished() {
                break;
            }
        }
        assert!(t.is_finished());
        assert_eq!(completion_notice_secs(&t.effects, false), Some(16));
    }

    #[test]
    fn ending_a_session_by_hand_does_not_notify() {
        let over = || {
            start(timer_countdown(Duration::from_secs(60)), Duration::from_secs(100))
                .tick(Duration::from_secs(160))
        };
        let stop = start(timer_countdown(Duration::from_secs(60)), Duration::from_secs(100))
            .stop(Duration::from_secs(120));
        assert_eq!(completion_notice_secs(&stop.effects, false), None);
        let finish = over().finish_overtime();
        assert_eq!(completion_notice_secs(&finish.effects, false), None);
        let add = over().add_overtime(Duration::from_secs(170));
        assert_eq!(completion_notice_secs(&add.effects, false), None);
    }

    #[test]
    fn the_shell_posts_and_clears_the_completion_notice() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let code = lib.split("#[cfg(test)]\nmod tests").next().unwrap();
        // Every transition, so both natural ends (the tick crossing and
        // the guided track's EOS), goes through apply, which posts it.
        assert_eq!(code.matches("notify_if_complete(ui, &").count(), 1);
        assert!(code.contains("    dispatch_effects(&effects);\n    notify_if_complete(ui, &effects);"));
        // Foreground tracking from the activity lifecycle; coming back
        // (or starting the next session) clears a stale notice.
        let listener = code.find("init_with_event_listener").unwrap();
        let listener = &code[listener..listener + 1200];
        assert!(listener.contains("MainEvent::Resume"));
        assert!(listener.contains("MainEvent::Pause"));
        assert!(listener.contains("APP_IN_FOREGROUND.store(true"));
        assert!(listener.contains("APP_IN_FOREGROUND.store(false"));
        assert!(listener.contains("service::clear_complete("));
        let svc = std::fs::read_to_string(root.join("src/service.rs")).unwrap();
        let start = svc.find("pub fn start(").unwrap();
        assert!(svc[start..start + 600].contains("clear_complete"));

        // Kotlin: its own channel (the session one is silent/low and
        // goes away with the service), dismisses on tap, opens the app.
        let kt = std::fs::read_to_string(root.join("kotlin/MeditateSessionService.kt")).unwrap();
        let notify = kt.find("fun notifyComplete(").expect("notifyComplete");
        let body = &kt[notify..notify + 2500];
        assert!(body.contains("COMPLETE_CHANNEL_ID"));
        assert!(body.contains(".setAutoCancel(true)"));
        assert!(body.contains("setContentIntent("));
        assert!(kt.contains("fun clearComplete("));

        // Its texts come translated from Rust (the_notification_texts_are_translated).
        assert!(body.contains("fun notifyComplete(context: Context, channelName: String, title: String, body: String)"));
    }

    #[test]
    fn the_notification_offers_the_session_buttons() {
        let t0 = Duration::from_secs(100);
        let shape = timer_countdown(Duration::from_secs(60));
        let running = start(shape.clone(), t0);
        assert_eq!(media_buttons(&running, true), vec![R::Pause, R::Save, R::Discard], "Pause, Save, Discard");
        let paused = running.toggle(t0 + Duration::from_secs(5));
        assert_eq!(media_buttons(&paused, true), vec![R::Resume, R::Save, R::Discard], "Resume, Save, Discard");
        let prep = start_with(timer_settings_with_starting_bell(Some(10)), t0);
        assert_eq!(media_buttons(&prep, true), vec![R::Pause, R::Discard], "Pause, Discard");
        let prep_paused = prep.toggle(t0 + Duration::from_secs(2));
        assert_eq!(media_buttons(&prep_paused, true), vec![R::Resume, R::Discard], "Resume, Discard");
        let over = start(shape, t0).tick(t0 + Duration::from_secs(90));
        assert_eq!(media_buttons(&over, true), vec![R::Save, R::Add, R::Discard], "Save, Add, Discard");
        assert!(media_buttons(&AppState::default(), true).is_empty());
        assert!(media_buttons(&ended(), true).is_empty(), "the service is gone");
    }

    #[test]
    fn the_media_control_title_names_the_guided_file() {
        use meditate_core::session::media_title;
        assert_eq!(media_title(Some("Morning breath")), "Morning breath");
        assert_eq!(media_title(None), "Meditate");
        // ui.rs is Android-only: the title comes from the name fixed at
        // session start, which is only set for a Guided session.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let ui = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let send = &ui[ui.find("fn send_media_buttons(").unwrap()..];
        let send = &send[..send.find("\n}\n").unwrap()];
        assert!(send.contains("media_title(state.started().and_then(|s| s.guided_name.as_deref()))"), "title from the session's name");
        // A Timer after a Guided session has no name: core's `only_guided_carries_a_guided_file`.
    }

    #[test]
    fn the_phone_line_counts_whole_minutes() {
        use meditate_core::session::MediaLine as L;
        assert_eq!(media_minutes(L::Left(888)), 15, "14:48 left");
        assert_eq!(media_minutes(L::Left(840)), 14, "14:00 left");
        assert_eq!(media_minutes(L::Left(1)), 1, "the last second");
        assert_eq!(media_minutes(L::SoFar(754)), 12, "12:34 so far");
        assert_eq!(media_minutes(L::Overtime(133)), 2, "2:13 over");
        assert_eq!(media_minutes(L::Preparing(5)), 0, "not shown");
    }

    #[test]
    fn the_media_header_carries_the_bar_for_the_service() {
        use meditate_core::session::{MediaBar, MediaLine, MediaStatus};
        let now = Duration::from_micros(1_000_000_700);
        let status = |elapsed, standing| MediaStatus {
            line: MediaLine::Left(0),
            bar: Some(MediaBar { elapsed, total_secs: 1200 }),
            standing,
        };
        // The start is now - elapsed, exact: no rounding jitter between ticks.
        let moving = status(Duration::from_micros(312_400_900), false);
        assert_eq!(media_header("Meditate", "14:48 left", moving, now), "Meditate\t14:48 left\t1200\t687599");
        let standing = status(Duration::from_millis(312_000), true);
        assert_eq!(media_header("A\tB\nC", "x", standing, now), "A B C\tx\t1200\tp312000");
        let no_bar = MediaStatus { line: MediaLine::SoFar(754), bar: None, standing: false };
        assert_eq!(media_header("Meditate", "12:34", no_bar, now), "Meditate\t12:34\t0\t");
    }

    #[test]
    fn the_media_key_changes_once_a_minute() {
        use meditate_core::session::{MediaBar, MediaLine, MediaStatus};
        use RunButton as B;
        let status = |line, standing| MediaStatus { line, bar: Some(MediaBar { elapsed: Duration::from_secs(5), total_secs: 1200 }), standing };
        let key = |line, standing, buttons: &[B], add: &str| media_key("Meditate", status(line, standing), Duration::from_secs(100), buttons, add, 0xff00_00ff);
        let at = |left| key(MediaLine::Left(left), false, &[B::Pause], "");
        assert_eq!(at(600), at(541), "10 min left the whole minute");
        assert_ne!(at(600), at(540), "9 min left");
        assert_ne!(at(600), key(MediaLine::SoFar(600), false, &[B::Pause], ""), "another line");
        assert_ne!(at(600), key(MediaLine::Left(600), true, &[B::Pause], ""), "paused");
        let no_bar = |standing| media_key("Meditate", MediaStatus { line: MediaLine::SoFar(600), bar: None, standing }, Duration::from_secs(100), &[B::Save], "", 1);
        assert_ne!(no_bar(false), no_bar(true), "a paused stopwatch, same buttons");
        assert_ne!(at(600), key(MediaLine::Left(600), false, &[B::Pause, B::Save], ""), "a button more");
        let over = |add| key(MediaLine::Overtime(61), true, &[B::Add], add);
        assert_ne!(over("+ 01:01 and Save"), over("+ 01:02 and Save"), "the Add button counts on");
        assert_ne!(media_key("Meditate", status(MediaLine::Left(600), false), Duration::from_secs(100), &[B::Pause], "", 1), at(600), "the accent");
        assert_ne!(media_key("Body scan", status(MediaLine::Left(600), false), Duration::from_secs(100), &[B::Pause], "", 0xff00_00ff), at(600), "the title");
    }

    #[test]
    fn a_notification_tap_goes_through_the_session_buttons() {
        let t0 = Duration::from_secs(100);
        let shape = timer_countdown(Duration::from_secs(60));
        let running = start(shape.clone(), t0);
        let paused = running.toggle(t0 + Duration::from_secs(5));
        assert_eq!(session_tap(&paused, true, Duration::ZERO, SessionTap::Button(R::Resume)).map(|(b, _)| b), Some(R::Resume), "Resume");
        assert_eq!(session_tap(&paused, true, Duration::ZERO, SessionTap::Button(R::Save)).map(|(b, _)| b), Some(R::Save), "Save");
        assert_eq!(session_tap(&paused, true, Duration::ZERO, SessionTap::Button(R::Pause)).map(|(b, _)| b), None, "a Pause sent while it was running");
        let running = start(shape.clone(), t0);
        assert_eq!(session_tap(&running, true, Duration::ZERO, SessionTap::Button(R::Save)).map(|(b, _)| b), Some(R::Save), "Save while running");
        let over = start(shape, t0).tick(t0 + Duration::from_secs(90));
        assert_eq!(session_tap(&over, true, Duration::ZERO, SessionTap::Button(R::Add)).map(|(b, _)| b), Some(R::Add), "Add");
        assert_eq!(session_tap(&AppState::default(), true, Duration::ZERO, SessionTap::Button(R::Discard)).map(|(b, _)| b), None, "after the session ended");

        // The tick hands the tap to the app's own buttons; a new session
        // never gets a tap left from the last one.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let ui = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let at = ui.find("app::Event::SessionTap(tap) => Some(*tap),").expect("the tick takes taps");
        let body = &ui[at..at + 1400];
        assert!(body.contains("for tap in taps.filter(|_| state.borrow().is_active())"), "only a live session takes taps");
        assert!(body.contains("app::session_tap("));
        assert!(body.contains("ui.invoke_let_go()"), "the note lets go, like the page's buttons");
        assert!(!body.contains("invoke_discard_tap"), "Discard too goes through the page's button tap");
        assert!(body.contains("ui.invoke_end_button_tap(end_kind(button));"));
        assert!(at < ui.find("PlayerAction::StartSession =>").unwrap(), "taps go before a session starts this tick");
    }

    #[test]
    fn discard_from_the_notification_spares_a_note() {
        let t0 = Duration::from_secs(100);
        let shape = timer_countdown(Duration::from_secs(60));
        let paused = start(shape.clone(), t0).toggle(t0 + Duration::from_secs(5));
        assert_eq!(session_tap(&paused, true, Duration::ZERO, SessionTap::Button(R::Discard)).map(|(b, _)| b), Some(R::Discard));
        assert_eq!(media_buttons(&paused, false), vec![R::Resume, R::Save], "no Discard once a note is written");
        assert_eq!(session_tap(&paused, false, Duration::ZERO, SessionTap::Button(R::Discard)).map(|(b, _)| b), None, "a Discard sent before the note");
    }

    #[test]
    fn the_headphone_button_toggles_the_pause() {
        let t0 = Duration::from_secs(100);
        let shape = timer_countdown(Duration::from_secs(60));
        let running = start(shape.clone(), t0);
        assert_eq!(session_tap(&running, true, Duration::ZERO, SessionTap::Headphones).map(|(b, _)| b), Some(R::Pause), "Pause");
        let paused = running.toggle(t0 + Duration::from_secs(5));
        assert_eq!(session_tap(&paused, false, Duration::ZERO, SessionTap::Headphones).map(|(b, _)| b), Some(R::Resume), "Resume");
        let over = start(shape, t0).tick(t0 + Duration::from_secs(90));
        assert_eq!(session_tap(&over, true, Duration::ZERO, SessionTap::Headphones).map(|(b, _)| b), None, "no Pause in overtime");

        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let kt = std::fs::read_to_string(root.join("kotlin/MeditateSessionService.kt")).unwrap();
        let body = kotlin_fn(&kt, "override fun onMediaButtonEvent(");
        assert!(body.contains("KEYCODE_MEDIA_PLAY_PAUSE") && body.contains("KEYCODE_HEADSETHOOK"));
        assert!(body.contains("MEDIA_HEADPHONES"));
    }

    #[test]
    fn each_void_gesture_stands_for_one_session_button() {
        let t0 = Duration::from_secs(100);
        let shape = timer_countdown(Duration::from_secs(60));
        let gestures = |state: &AppState, now| [SessionTap::FaceDown, SessionTap::FaceUp, SessionTap::Shake].map(|g| session_tap(state, true, now, g).map(|(b, _)| b));
        let running = start(shape.clone(), t0);
        assert_eq!(gestures(&running, t0 + Duration::from_secs(1)), [Some(R::Pause), None, Some(R::Save)], "running: Pause, -, Save");
        let paused = running.toggle(t0 + Duration::from_secs(5));
        assert_eq!(gestures(&paused, t0 + Duration::from_secs(6)), [None, Some(R::Resume), Some(R::Save)], "paused: -, Resume, Save");
        let prep = start_with(timer_settings_with_starting_bell(Some(10)), t0);
        assert_eq!(gestures(&prep, t0 + Duration::from_secs(1)), [Some(R::Pause), None, None], "preparing: Pause, -, -");
        let prep_paused = prep.toggle(t0 + Duration::from_secs(2));
        assert_eq!(gestures(&prep_paused, t0 + Duration::from_secs(3)), [None, Some(R::Resume), None], "paused in preparation: -, Resume, -");
        let over_30 = t0 + Duration::from_secs(90);
        let over = start(shape, t0).tick(over_30);
        assert_eq!(gestures(&over, over_30), [None, None, Some(R::Save)], "overtime 30 s: Save");
        assert_eq!(session_tap(&over, true, t0 + Duration::from_secs(120), SessionTap::Shake).map(|(b, _)| b), Some(R::Save), "exactly a minute over: still Save");
        assert_eq!(session_tap(&over, true, t0 + Duration::from_secs(121), SessionTap::Shake).map(|(b, _)| b), Some(R::Add), "over a minute: Add");
        assert_eq!(gestures(&over, t0 + Duration::from_secs(150)), [None, None, Some(R::Add)], "overtime 90 s: Add");
        assert_eq!(gestures(&AppState::default(), t0), [None, None, None], "no session");
    }

    #[test]
    fn a_void_gesture_goes_through_the_session_buttons() {
        let t0 = Duration::from_secs(100);
        let running = start(timer_countdown(Duration::from_secs(60)), t0);
        let now = t0 + Duration::from_secs(1);
        assert_eq!(session_tap(&running, true, now, SessionTap::FaceDown), Some((R::Pause, true)), "Pause, with a pulse");
        assert_eq!(session_tap(&running, true, now, SessionTap::FaceUp), None, "nothing, no pulse");
        assert_eq!(session_tap(&running, true, now, SessionTap::Shake), Some((R::Save, true)), "Save, with a pulse");
        assert_eq!(session_tap(&running, true, now, SessionTap::Button(R::Pause)), Some((R::Pause, false)), "the media control's Pause, no pulse");
        assert_eq!(session_tap(&running, true, now, SessionTap::Headphones), Some((R::Pause, false)));
        // A gesture comes in the media tap's file and takes the same
        // path to the page's buttons; only an accepted one vibrates.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let ui = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let at = ui.find("app::Event::SessionTap(tap) => Some(*tap),").expect("the tick takes taps");
        let body = &ui[at..at + 1400];
        let gesture = body.find("app::session_tap(&state.borrow(), ui.get_note_text().is_empty(), meditate_core::time::boot_time_now(), tap)").expect("every tap goes through session_tap");
        let invoke = body.find("ui.invoke_end_button_tap(end_kind(button))").unwrap();
        assert!(gesture < invoke, "the page's own button");
        // After the button: a Save stops every signal still playing
        // (StopActiveSignals), which cut a pulse sent before it.
        let pulse = body.find("haptics::vibrate_waveform(app, &[(1.0, 60)]").expect("the pulse");
        assert!(body[..pulse].trim_end().ends_with("if pulse {"), "only for a gesture the session takes");
        assert!(invoke < pulse, "the pulse after the button, so a Save doesn't cancel it");
    }

    #[test]
    fn unplugged_headphones_pause_and_replugging_resumes() {
        let t0 = Duration::from_secs(100);
        let running = start(timer_countdown(Duration::from_secs(600)), t0);
        assert_eq!(session_tap(&running, true, Duration::ZERO, SessionTap::HeadphonesGone), Some((R::Pause, false)), "gone pauses");
        let paused = running.toggle(t0 + Duration::from_secs(5));
        assert_eq!(session_tap(&paused, true, Duration::ZERO, SessionTap::HeadphonesBack), Some((R::Resume, false)), "back resumes");

        // The user resumed and paused again in between: their pause stays.
        let theirs = paused.toggle(t0 + Duration::from_secs(6)).toggle(t0 + Duration::from_secs(7));
        assert!(theirs.is_paused());
        assert_eq!(session_tap(&theirs, true, Duration::ZERO, SessionTap::HeadphonesBack), None, "the user's pause");
    }

    #[test]
    fn headphones_coming_and_going_leave_other_states_alone() {
        let t0 = Duration::from_secs(100);
        let shape = timer_countdown(Duration::from_secs(60));
        let running = start(shape.clone(), t0);
        assert_eq!(session_tap(&running, true, Duration::ZERO, SessionTap::HeadphonesBack), None, "back while running");
        let paused = running.toggle(t0 + Duration::from_secs(5));
        assert_eq!(session_tap(&paused, true, Duration::ZERO, SessionTap::HeadphonesGone), None, "gone while paused");
        assert_eq!(session_tap(&paused, true, Duration::ZERO, SessionTap::HeadphonesBack), None, "back to a pause of the user's");
        let over = start(shape, t0).tick(t0 + Duration::from_secs(90));
        assert!(over.is_overtime());
        assert_eq!(session_tap(&over, true, Duration::ZERO, SessionTap::HeadphonesGone), None, "no pause in overtime");
    }

    #[test]
    fn the_service_codes_stay_as_kotlin_knows_them() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let kt = std::fs::read_to_string(root.join("kotlin/MeditateSessionService.kt")).unwrap();
        let codes = [
            ("MEDIA_PAUSE", SessionTap::Button(R::Pause)),
            ("MEDIA_RESUME", SessionTap::Button(R::Resume)),
            ("MEDIA_SAVE", SessionTap::Button(R::Save)),
            ("MEDIA_ADD", SessionTap::Button(R::Add)),
            ("MEDIA_DISCARD", SessionTap::Button(R::Discard)),
            ("MEDIA_HEADPHONES", SessionTap::Headphones),
            ("VOID_FACE_DOWN", SessionTap::FaceDown),
            ("VOID_FACE_UP", SessionTap::FaceUp),
            ("VOID_SHAKE", SessionTap::Shake),
            ("MEDIA_HEADPHONES_GONE", SessionTap::HeadphonesGone),
            ("MEDIA_HEADPHONES_BACK", SessionTap::HeadphonesBack),
        ];
        for (code, (name, tap)) in codes.into_iter().enumerate() {
            // The gestures' codes come from Rust's detector (`code`), not Kotlin.
            if name.starts_with("MEDIA_") {
                assert!(kt.contains(&format!("const val {name} = {code}\n")), "{name} = {code}");
            }
            assert_eq!(SessionTap::from_code(code as i32), Some(tap), "{name}");
            assert_eq!(tap.code(), code as i32, "{name}");
            if let SessionTap::Button(b) = tap {
                assert_eq!(b.code(), code as i32, "the media control's line for {name}");
            }
        }
        assert_eq!(SessionTap::from_code(TAPS.len() as i32), None);
        assert_eq!(SessionTap::from_code(-1), None);
    }

    #[test]
    fn a_void_controls_pause_keeps_the_processor_awake() {
        // A paused session let the phone sleep, so turning it face up
        // never reached the sensor listener.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let kt = std::fs::read_to_string(root.join("kotlin/MeditateSessionService.kt")).unwrap();
        let at = kt.find("ACTION_PAUSE_SESSION, ACTION_RESUME_SESSION -> {").unwrap();
        let pause = &kt[at..at + 150];
        assert!(pause.contains("paused = action == ACTION_PAUSE_SESSION") && pause.contains("updateWakeLock()"));
        let rule = kotlin_fn(&kt, "private fun updateWakeLock()");
        assert!(rule.contains("if (started && (!paused || voidOn)) acquireWakeLock() else releaseWakeLock()"), "awake in a pause while on");
        let set = kotlin_fn(&kt, "private fun setVoidControls(on: Boolean)");
        assert!(set.contains("updateWakeLock()"), "a toggle during a pause");
        // The screen-on hold still goes with the pause (wake_follows_pause).
        let ui = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let at = ui.find("fn wake_follows_pause(").unwrap();
        assert!(ui[at..at + ui[at..].find("\n}\n").unwrap()].contains("screen::set_keep_awake(app, false)"));
    }

    #[test]
    fn void_controls_listen_only_during_a_session() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let kt = std::fs::read_to_string(root.join("kotlin/MeditateSessionService.kt")).unwrap();
        let set = kotlin_fn(&kt, "private fun setVoidControls(on: Boolean)");
        assert!(set.contains("voidOn = on\n"));
        // Shakes from the linear sensor, only with a gyroscope behind it (#31):
        // else a slow vendor filter makes turns movement. Rust learns which.
        assert!(set.contains("val linear = sensors.getDefaultSensor(Sensor.TYPE_GYROSCOPE)\n                ?.let { sensors.getDefaultSensor(Sensor.TYPE_LINEAR_ACCELERATION) }\n            runCatching { voidReset(linear != null) }"));
        assert!(set.contains("for (sensor in listOfNotNull(sensors.getDefaultSensor(Sensor.TYPE_ACCELEROMETER), linear)) {\n                sensors.registerListener(detector, sensor, SensorManager.SENSOR_DELAY_GAME)"));
        assert!(set.contains("sensors.unregisterListener(detector)"));
        assert!(kt.contains("ACTION_VOID_CONTROLS -> setVoidControls("), "the switch reaches the service");
        assert!(kt.contains("if (!started && action != ACTION_START_SESSION && action != ACTION_STOP_SESSION) {\n            stopSelf()"), "no stray service without a session");
        let stop = &kt[kt.find("ACTION_STOP_SESSION -> {").unwrap()..];
        assert!(stop[..400].contains("setVoidControls(false)"), "a session's end stops listening");
        assert!(kotlin_fn(&kt, "override fun onTaskRemoved(").contains("setVoidControls(false)"));
        assert!(kotlin_fn(&kt, "override fun onDestroy(").contains("setVoidControls(false)"));
        // Each reading goes to Rust's detector (void_controls.rs, tested
        // there), which starts afresh with every switch on.
        let detector = &kt[kt.find("private inner class VoidDetector").unwrap()..];
        assert!(detector.contains("val code = runCatching { voidFeed(event.timestamp / 1_000_000, x, y, z, event.sensor.type == Sensor.TYPE_LINEAR_ACCELERATION) }\n                .getOrElse { setVoidControls(false); -1 }\n            if (code >= 0) writeTap(code)"));
        // Rust tells the service at the start, on a toggle and after a
        // failed save, and only while a session is live.
        let svc = std::fs::read_to_string(root.join("src/service.rs")).unwrap();
        let send = &svc[svc.find("pub fn set_void_controls(").unwrap()..];
        let send = &send[..send.find("\n}\n").unwrap()];
        assert!(send.contains("if LIVE.load(Ordering::Relaxed) {\n        call::<()>(app, &kotlin::VOID_CONTROLS, &[Arg::Ctx, Arg::Bool(on)]);"));
        let start = &svc[svc.find("pub fn start(").unwrap()..];
        assert!(start[..start.find("\n}").unwrap()].contains("LIVE.store(true, Ordering::Relaxed)"));
        let stop = &svc[svc.find("pub fn stop(").unwrap()..];
        assert!(stop[..stop.find("\n}").unwrap()].contains("LIVE.store(false, Ordering::Relaxed)"));
        let ui = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        assert!(ui.contains("service::start(app, &running, &channel, &about);\n                session_dnd(ui, app, mode);\n                void_controls_follow();"));
        assert_eq!(ui.matches("void_controls_follow();").count(), 3, "the start, the toggle and reload_setup (a failed save)");
    }

    #[test]
    fn the_appearance_group_holds_the_black_session_switch() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        let group = prefs_page(&slint, "appearance");
        let switch = &group[group.find("SwitchRow {").expect("a switch in Appearance")..];
        assert!(group.find("root.accent-swatches").unwrap() < group.find("SwitchRow {").unwrap(), "below the accent colours");
        assert!(switch.contains("title: @tr(\"Black Session Screen\");"));
        assert!(switch.contains("subtitle: @tr(\"Off: the session screen follows the light or dark theme\");"));
        assert!(switch.contains("checked <=> root.prefs-black-session;"));
        assert!(switch.contains("toggled(value) => { root.black-session-toggled(value); }"));
        let ui = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        // Read on each load and as the session screen opens (a restart, a
        // recovered session or a pulled change count too); a failed read
        // is said and then the switch can't be changed.
        assert!(prefs_load(&ui).contains("load_black_session(ui);"));
        assert!(ui_fn(&ui, "fn refresh(").contains("if !state.is_idle() && !ui.get_running_page() {\n        load_black_session(ui);"));
        let load = ui_fn(&ui, "fn load_black_session(");
        assert!(load.contains("setup_read(ui, \"prefs.black_session\"") && load.contains("ui.set_prefs_black_session_readable(black.is_some());"), "{load}");
        assert!(switch.contains("enabled: root.prefs-black-session-readable;"));
        // A failed save springs back.
        let toggle = &ui[ui.find("ui.on_black_session_toggled(").unwrap()..];
        assert!(toggle[..400].contains("save_switch(&ui, meditate_core::settings_keys::BLACK_SESSION_SCREEN_KEY, v, MainWindow::set_prefs_black_session);"));
        assert!(ui_fn(&ui, "fn save_switch(").contains("set(ui, !on);"));
    }

    #[test]
    fn the_experimental_group_holds_the_void_controls() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        let group = prefs_page(&slint, "experimental");
        assert!(group.contains("@tr(\"Turn the phone face down to pause, face up to continue. Shaking it finishes and saves the session. Each recognised gesture vibrates briefly. Only for meditation sitting or lying down: movement, as in walking meditation, sets it off.\")"));
        assert!(group.contains("title: \"Void-Controls\";"), "a name, never translated");
        assert!(group.contains("checked <=> root.prefs-void-controls;"));
        assert!(group.contains("toggled(value) => { root.void-controls-toggled(value); }"));
        let ui = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        assert!(prefs_load(&ui).contains("ui.set_prefs_void_controls(void_controls());"));
        let toggle = &ui[ui.find("ui.on_void_controls_toggled(").unwrap()..];
        assert!(toggle[..400].contains("save_switch(&ui, meditate_core::settings_keys::VOID_CONTROLS_KEY, v, MainWindow::set_prefs_void_controls);"));
    }

    #[test]
    fn the_running_page_is_the_only_end_screen() {
        use meditate_core::session::{EndButton, EndButtons};
        let t0 = Duration::from_secs(100);
        let running = start(timer_countdown(Duration::from_secs(60)), t0);
        assert!(!running.is_idle());
        assert_eq!((running.end_buttons().first, running.end_buttons().second), (EndButton::Pause, Some(EndButton::Save)));
        let paused = running.toggle(t0 + Duration::from_secs(5));
        assert_eq!((paused.end_buttons().first, paused.end_buttons().second), (EndButton::Resume, Some(EndButton::Save)));
        // Save while paused keeps the time so far; in overtime the planned length.
        let saved = paused.save_end(t0 + Duration::from_secs(9));
        assert_eq!(Effect::ended_secs(&saved.effects), Some(5));
        assert!(saved.is_finished() && !saved.is_idle(), "an ended session stays on the running page");
        assert_eq!(saved.end_buttons(), EndButtons::ENDED);
        let over = start(timer_countdown(Duration::from_secs(60)), t0).tick(t0 + Duration::from_secs(90));
        assert_eq!(Effect::ended_secs(&over.save_end(t0 + Duration::from_secs(95)).effects), Some(60));

        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        for gone in ["done-page", "done-label", "done-note", "elapsed-text"] {
            assert!(!slint.contains(gone), "{gone}");
        }
        assert!(slint.contains("running-note := NoteField {"));
        assert!(slint.contains("root.end-button-tap("));
        let code = ui_code();
        assert!(!code.contains("done_label") && !code.contains("LabelTarget::Done"));
        let tap = handler(&code, "end_button_tap");
        for (button, does) in [
            ("EndKind::Save", "ui.invoke_save_tap()"),
            ("EndKind::Add", "s.add_overtime(meditate_core::time::boot_time_now())"),
        ] {
            let at = tap.find(button).unwrap_or_else(|| panic!("{button}"));
            assert!(tap[at..].contains(does), "{button}");
        }
        let save = handler(&code, "save_tap");
        assert!(!save.contains("resolve_persist_action("), "Setup keeps the label for next time");
        assert!(save.contains("finalize_session(&started, secs, note)"), "the session gets the Setup label (core reads it with the save)");
    }

    #[test]
    fn save_while_running_keeps_the_time_so_far() {
        // Pause at 3, resume at 4, Save without pausing at 8: 7 minutes.
        let t0 = Duration::from_secs(100);
        let min = |m: u64| t0 + Duration::from_secs(m * 60);
        let shape = timer_countdown(Duration::from_secs(20 * 60));
        let running = start(shape.clone(), t0);
        let paused = running.toggle(min(3));
        let resumed = paused.toggle(min(4));
        let saved = resumed.save_end(min(8));
        assert_eq!(Effect::ended_secs(&saved.effects), Some(7 * 60));
        assert!(saved.is_finished());
        // The note typed in the pause is still there, hidden: not behind an `if`.
        let slint = slint_code();
        let at = slint.find("running-note := NoteField {").unwrap();
        assert!(!slint[..at].trim_end().ends_with(':'), "the note field is conditional");
    }

    #[test]
    fn discard_returns_to_idle_without_saving() {
        let t0 = Duration::from_secs(100);
        let ended = start(timer_countdown(Duration::from_secs(60)), t0).stop(t0 + Duration::from_secs(5));
        assert!(ended.dismiss().is_idle());
        let code = ui_code();
        let at = code.find("let discard = Rc::new(move || {").unwrap();
        let discard = &code[at..at + code[at..].find("\n        });").unwrap()];
        let stop = discard.find("apply(&ui, &state, |s| s.stop(meditate_core::time::boot_time_now()));").expect("a running session is ended first");
        assert!(discard[..stop].contains("is_active()"));
        assert!(stop < discard.find("clear_session_in_progress_snapshot(&state.borrow());").unwrap());
        assert!(!discard.contains("finalize_session("), "nothing is saved");
        // A note asks first, and Cancel leaves the session as it was.
        let tap = handler(&code, "discard_tap");
        assert!(tap.find("ui.set_modal(Modal::Discard);").unwrap() < tap.find("discard_now();").unwrap());
    }

    #[test]
    fn an_auto_finished_session_is_saved_with_undo() {
        let t0 = Duration::from_secs(100);
        let settings = SessionSettings { auto_finish: true, ..SessionSettings { shape: timer_countdown(Duration::from_secs(60)), ..Default::default() } };
        let t = start_with(settings, t0).tick(t0 + Duration::from_secs(61));
        assert!(t.is_finished(), "no overtime");
        assert_eq!(Effect::ended_secs(&t.effects), Some(60));
        assert_eq!(completion_notice_secs(&t.effects, false), Some(60), "the notification still comes");
        // A guided file ending first ends the session too.
        let guided = SessionSettings {
            auto_finish: true,
            shape: SessionShape::Guided { duration_secs: 600, track_secs: 600, stopwatch: false },
            ..Default::default()
        };
        assert!(start_with(guided, t0).enter_overtime(Duration::ZERO).is_finished());

        let code = ui_code();
        // The tick and the file's end both go through apply, which
        // saves and releases the service and the track on every end.
        assert!(code.contains("apply(&ui, &state, |s| s.tick(now));") && code.contains("apply(&ui, &state, |s| s.enter_overtime(meditate_core::time::boot_time_now()));"));
        let apply = &code[code.find("fn apply(").unwrap()..];
        let apply = &apply[..apply.find("\n}\n").unwrap()];
        let end = apply.find("if was_active && !is_active {").unwrap();
        assert!(apply[end..].contains("on_auto_finish(ui, &effects);") && apply[end..].contains("on_state_changed(ui, was_active, is_active, mode);"));
        let helper = &code[code.find("fn on_auto_finish(").unwrap()..];
        assert!(helper[..800].contains("AUTO_FINISHED.set(true);") && helper[..800].contains("ui.invoke_save_tap();"));
        let save = handler(&code, "save_tap");
        let ok = save.find("Ok(saved) =>").expect("the saved row comes back");
        let notice = &save[ok..];
        assert!(notice.contains("if auto && "));
        assert!(notice.contains("invoke_session_saved()"));
        assert!(notice.contains("Some(app::PendingUndo::Recovery(uuid, local_file))"), "the play goes with Undo");
        assert!(notice[..notice.find("invoke_session_saved()").unwrap()].contains("APP_IN_FOREGROUND.load("), "no notice left waiting in the background");
        let err = save.find("Err(kind) =>").unwrap();
        assert!(save[err..].find("return;") < save[err..].find("AppState::dismiss"), "a failed auto-save stays on the running page");
        let undo = handler(&code, "snackbar_action_tap");
        assert!(undo.contains("let Some(undo) = NOTICE.with_borrow_mut(app::Notice::take) else {"), "the action without an Undo is the notice's own");
        assert!(ui_fn(&code, "fn show_file_missing(").contains("show_failure_with(ui, tr.invoke_file_not_found(), tr.invoke_refresh(), |ui| ui.invoke_local_refresh());"));
        let rec = &undo[undo.find("U::Recovery(uuid, local_file) =>").unwrap()..];
        assert!(rec[..300].contains("delete_ok(&ui, \"session.recovery.undo\""), "a failed Undo says Delete failed");
        let rec = &rec[..rec[1..].find("U::").unwrap()];
        assert!(rec.contains("refresh_local_page(&ui)") && rec.contains("refresh_guided_files(&ui)"), "the play taken back shows (#324)");
        let slint = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/main.slint")).unwrap();
        assert!(slint.contains("@tr(\"Session saved\")"));
        assert!(slint.contains("title: @tr(\"Auto-Finish\");"));
        assert!(slint.contains("subtitle: @tr(\"Saves the session without asking when the time is up\");"));
        // Greyed out for a stopwatch, like the Duration row, not hidden.
        assert!(!slint.contains("if !root.stopwatch-on : SwitchRow"));
        let row = &slint[slint.find("title: @tr(\"Auto-Finish\");").unwrap()..];
        assert!(row[..300].contains("enabled: !root.stopwatch-on;"));
        assert!(code.contains("auto_finish_key_for_mode(current_mode.get())"));
    }

    fn slint_code() -> String {
        std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/main.slint")).unwrap()
    }

    /// The body of a Slint component, up to the next top-level item.
    fn component<'a>(slint: &'a str, name: &str) -> &'a str {
        let at = slint.find(&format!("component {name} ")).unwrap_or_else(|| panic!("missing {name}"));
        let end = slint[at..].find("\n}\n").map_or(slint.len(), |e| at + e);
        &slint[at..end]
    }

    /// Where the `{ ... }` element that holds the source at `at` opens,
    /// and the element (no nested braces).
    fn element(slint: &str, at: usize) -> (usize, &str) {
        let open = slint[..at].rfind('{').unwrap();
        (open, &slint[open..at + slint[at..].find('}').unwrap()])
    }

    /// Whether the source at `at` sits inside a ListRow, walking out through
    /// its enclosing elements up to its list, group or component.
    fn in_list_row(slint: &str, at: usize) -> bool {
        let mut depth = 0;
        for (i, c) in slint[..at].char_indices().rev() {
            match c {
                '}' => depth += 1,
                '{' if depth > 0 => depth -= 1,
                '{' => {
                    let head = slint[slint[..i].rfind(['{', '}', ';']).map_or(0, |n| n + 1)..i].trim();
                    if head.ends_with("ListRow") || head.ends_with("ReorderRow") {
                        return true;
                    }
                    if head.contains("BoxedList") || head.contains(" in root.") || head.starts_with("component ") {
                        return false;
                    }
                }
                _ => {}
            }
        }
        false
    }

    /// Whether the element that holds the source at `at` is a WrapText.
    fn wraps(slint: &str, at: usize) -> bool {
        slint[..element(slint, at).0].trim_end().ends_with("WrapText")
    }

    /// The phone draws its ring with the sizes core counts its pixels by.
    #[test]
    fn the_ring_counts_its_pixels() {
        use meditate_core::session::{PREP_RADIUS, RING_INSET};
        let slint = slint_code();
        let ring = component(&slint, "BellRingView");
        assert!(ring.contains(&format!("property <length> inset: {RING_INSET}px;")));
        assert!(ring.contains(&format!("property <float> pr: {PREP_RADIUS} * 40 / 38;")), "18 px once the stroke is taken off");
        assert!(ui_code().contains("RingPixels::of(f64::from(ui.get_ring_width()), f64::from(ui.window().scale_factor()))"));
    }

    /// The ring glided in a 200 ms animation after each step, which on
    /// the FP5 redrew every frame; a step is one pixel now, so the ring
    /// wakes at core's next step and draws only then.
    #[test]
    fn the_ring_sleeps_between_its_steps() {
        let slint = slint_code();
        let ring = component(&slint, "BellRingView");
        assert!(!ring.contains("animate"), "no glide");
        assert!(slint.contains("out property <length> ring-width: min(running-canvas.short ? 220px : 320px, running-stack.width - 48px);"), "known before the ring shows");
        assert!(slint.contains("BellRingView {\n                            width: root.ring-width;"));
        let ui = ui_code();
        let arm = &ui[ui.find("fn arm_ring(").expect("one place sets the wake")..];
        let arm = &arm[..arm.find("\n}\n").unwrap()];
        assert!(arm.contains("after < TICK && APP_IN_FOREGROUND.load("), "before the next tick only, and none in the background");
        assert!(arm.contains("slint::TimerMode::SingleShot"));
        assert!(arm.contains("let next = refresh_ring(&ui, &state.borrow(), now);") && arm.contains("arm_ring(&ui, &state, next);"), "only the ring, again while it moves");
        let apply = &ui[ui.find("fn apply(").unwrap()..];
        let apply = &apply[..apply.find("\n}\n").unwrap()];
        assert!(apply.contains("let next = refresh(ui, &s, now);") && apply.contains("arm_ring(ui, state, next);"), "every tick and transition sets it");
    }

    /// Pausing used to move Discard and lift the whole column.
    #[test]
    fn the_session_buttons_keep_their_place() {
        let slint = slint_code();
        let running = &slint[slint.find("// ── Running screen").unwrap()..slint.find("// ── Duration dialog").unwrap()];
        assert!(!slint.contains("end-discard-below") && !ui_code().contains("end_discard_below"));
        // The time and the buttons form one block, centred by padding; the note follows it.
        let at = running.find("running-block := VerticalLayout {").expect("the centred block");
        let mut depth = 0;
        let end = at + running[at..].char_indices().find(|&(_, c)| {
            depth += match c { '{' => 1, '}' => -1, _ => 0 };
            c == '}' && depth == 0
        }).unwrap().0;
        let block = &running[at..end];
        for part in ["root.remaining-text", "root.bb-counter-text", "for kind in root.end-row : EndButtonView {", "kind: EndKind.discard;"] {
            assert!(block.contains(part), "{part} sits in the block");
        }
        assert!(running[end..].contains("running-note := NoteField {"), "the note comes after the block");
        assert!(running.contains("running-block.preferred-height) / 2"), "centred by padding");
        // Discard is always there and goes straight to the discard tap.
        let before = &block[..block.find("kind: EndKind.discard;").unwrap()];
        let holder = before[..before.rfind("EndButtonView {").unwrap()].lines().rev().find(|l| l.contains("HorizontalLayout {")).unwrap();
        assert!(!holder.contains("if "), "Discard is never behind an if: {holder}");
        assert!(block[before.len()..].contains("root.discard-tap();"));
        assert!(ui_code().contains("app::put_rows(ui.get_end_row(), end.row().into_iter().flatten().map(|b| end_kind(b.into())).collect(), |m| ui.set_end_row(m));"), "core's one or two buttons, changed in place");
    }

    #[test]
    fn run_buttons_are_typed_in_slint() {
        let slint = slint_code();
        assert!(slint.contains("export enum EndKind { pause, resume, save, add, discard }"));
        assert!(slint.contains("in property <[EndKind]> end-row;"));
        assert!(slint.contains("callback end-button-tap(EndKind);"));
        assert!(slint.contains("public pure function end-button(kind: EndKind, add-label: string) -> string {"));
        assert!(slint.contains("destructive: root.kind == EndKind.discard;"));
        for gone in ["end-left", "end-right", "kind == 4", "kind: int", "kind: 4"] {
            assert!(!slint.contains(gone), "{gone}");
        }
        let ui = ui_code();
        for gone in ["end_button_code", "end_button_from_code", "MEDIA_DISCARD"] {
            assert!(!ui.contains(gone), "{gone}");
        }
        // The media control's label and line: Slint's name, Kotlin's code.
        assert!(ui.contains("ui.global::<Tr>().invoke_end_button(end_kind(button), add_label.clone())"));
        assert!(ui.contains("format!(\"\\n{}\\t{label}\", button.code())"));
    }

    /// #462: Slint can't run on the host, so the layout is read. A Text
    /// that neither wraps nor grows is cut at 360 px, or ends in "…".
    #[test]
    fn the_guided_rows_and_log_headers_wrap() {
        // The preset rows' subtitle is a RowText, which wraps (`long_names_wrap_and_rows_grow`).
        // Flattened, without `//` comments.
        let code = slint_code().lines().map(|l| l.split("//").next().unwrap()).collect::<Vec<_>>().join("\n");
        let code = code.split_whitespace().collect::<Vec<_>>().join(" ");
        let at = |anchor: &str| code.find(anchor).unwrap_or_else(|| panic!("{anchor}"));
        let block = |anchor: &str| element(&code, at(anchor)).1.to_string();
        for anchor in [
            "? root.guided-name",
            "@tr(\"Tap Open File or pick from list below\");",
            "@tr(\"No starred files\");",
            "@tr(\"Folder\");",
            "@tr(\"Tap Open File then Import File, or star a file in Manage Imports\");",
            "text: row.date-display;",
            "text: row.caption;",
            "@tr(\"No Matching Sessions\") : @tr(\"No Sessions Yet\");",
        ] {
            assert!(wraps(&code, at(anchor)), "{anchor} wraps");
        }
        // When they wrap, the date takes at most half the row, so the
        // caption is never squeezed to a thin column, and both line up.
        let date = block("text: row.date-display;");
        assert!(date.contains("max-width:") && date.contains("vertical-alignment: center;"), "{date}");
        let caption = block("text: row.caption;");
        assert!(caption.contains("horizontal-stretch: 1;") && caption.contains("vertical-alignment: center;"), "{caption}");
        // The current-file, empty-starred and Local Folder rows are ListRows
        // (`every_growing_row_is_a_list_row`). The Log list measures its rows
        // unwrapped, so its card and day header take their height from their
        // layout at their own width too.
        for anchor in ["? root.guided-name", "@tr(\"No starred files\");", "@tr(\"Folder\");"] {
            assert!(in_list_row(&code, at(anchor)), "{anchor}: in a ListRow");
        }
        let card = code.find("card-layout := HorizontalLayout {").unwrap();
        assert!(code[code[..card].rfind(" height: ").unwrap()..card].starts_with(" height: max(84px, card-layout.preferred-height);"));
        assert!(code.contains("LogRowKind.header : HorizontalLayout { height: self.preferred-height;"), "the day header grows");
    }

    /// A list row is 64 px at least and grows with its text. A `min-height`
    /// row stayed 64 px and cut Russian's third line, and a list measures
    /// its rows unwrapped, so the height comes from the row's own layout.
    #[test]
    fn every_growing_row_is_a_list_row() {
        let slint = slint_code();
        let row = component(&slint, "ListRow");
        for part in ["in property <length> base-height: 64px;", "height: max(root.base-height, layout.preferred-height);", "padding-top: 8px;", "padding-bottom: 8px;",
            "padding-left: 16px;", "padding-right: root.end-padding;", "spacing: 12px;", "@children"] {
            assert!(row.contains(part), "{part}");
        }
        assert_eq!(slint.matches("max(64px,").count(), 0, "no row grows by hand");
        assert_eq!(slint.matches("max(56px,").count(), 1, "only ChooserRow, with its own grouped shade");
        assert!(!slint.contains("min-height: 64px;"));
        assert_eq!(slint.matches("ListRow {").count(), 9, "SwitchRow, CreateRow, ReorderRow and LibraryRow are ListRows; the expander headers and interval bells SwitchRows");
        for row in ["component SwitchRow inherits ListRow {", "component CreateRow inherits ListRow {", "    row := ListRow {", "ib-row := SwitchRow {", "lr-row := ListRow {"] {
            assert!(slint.contains(row), "{row}");
        }
    }

    /// A wrapping Text keeps its longest word as its minimum width, so one
    /// word without spaces (a file, folder, label or sound name) widened its
    /// row and pushed the row's buttons out. `min-width: 0px` lets Slint
    /// break inside the word instead: every wrapping Text but the ones that
    /// share a row with equal stretch and show only translated words or
    /// numbers (side-by-side buttons, the Stats tiles), which would then
    /// break mid-word where a space was free.
    #[test]
    fn every_wrapping_text_can_break_a_word() {
        let slint = slint_code();
        let wrap = component(&slint, "WrapText");
        assert!(wrap.contains("wrap: word-wrap;") && wrap.contains("min-width: 0px;"));
        // The WrapButton label (side-by-side buttons) and the Stats tiles.
        let exempt = ["label := Text { text: root.text;", "text: cell.value;", "text: cell.caption;"];
        let (mut skipped, mut kept) = (vec![], vec![0; exempt.len()]);
        for (at, _) in slint.match_indices("wrap: word-wrap;") {
            let (open, text) = element(&slint, at);
            let head = slint[slint[..open].rfind('\n').unwrap()..open].trim().to_string();
            let flat = format!("{head} {}", text.split_whitespace().collect::<Vec<_>>().join(" "));
            assert!(!text.contains("overflow: elide"), "{head}: wraps, not cut");
            if let Some(i) = exempt.iter().position(|e| flat.contains(e)) {
                assert!(!text.contains("min-width: 0px;"), "{head}: keeps its words whole beside its equal neighbours");
                kept[i] += 1;
            } else {
                skipped.push(head);
            }
        }
        // The note's TextInput fills its row; every other wrapping Text is a WrapText.
        assert_eq!(skipped, ["component WrapText inherits Text", "input := TextInput"]);
        assert_eq!(kept, vec![1; exempt.len()], "each exception is one Text");
        let uses = slint.match_indices("WrapText {").map(|(at, w)| element(&slint, at + w.len()).1).collect::<Vec<_>>();
        for text in &uses {
            // The Log note's two lines are a chosen preview (#434, a_log_note_shows_two_lines).
            let elide_ok = text.contains("@tr(\"No note added\")");
            assert!((elide_ok || !text.contains("overflow: elide")) && !text.contains("min-width:") && !text.contains("wrap:"), "{text}");
        }
        assert!(uses.len() > 60, "{}", uses.len());
    }

    #[test]
    fn the_add_button_says_that_it_saves() {
        let slint = slint_code();
        assert!(slint.contains("@tr(\"+ {} and Save\", t)"));
        // The bundled Material buttons clip; the house one wraps.
        let wrap = component(&slint, "WrapButton");
        assert!(wrap.contains("wrap: word-wrap;") && wrap.contains("horizontal-alignment: center;"));
        assert!(wrap.contains("preferred-height"), "it grows with its lines");
        let end = component(&slint, "EndButtonView");
        assert!(end.contains("WrapButton {") && !end.contains("FilledButton") && !end.contains("OutlineButton"));
    }

    #[test]
    fn the_guided_buttons_sit_side_by_side() {
        let slint = slint_code();
        let at = slint.find("text: @tr(\"Manage Imports\");").unwrap();
        let before = &slint[..at];
        let row = before.rfind("HorizontalLayout {").unwrap();
        let block = &slint[row..at + 400];
        assert!(block.contains("text: @tr(\"Local Folder\");"), "both in one row");
        assert!(slint[row..at].contains("WrapButton {"));
        assert_eq!(block.matches("WrapButton {").count(), 2);
    }

    #[test]
    fn an_auto_save_lets_the_end_bell_ring() {
        // #6 review: Save silenced everything, so the end bell that
        // Auto-Finish just rang was cut one event-loop turn later.
        let code = ui_code();
        let save = handler(&code, "save_tap");
        // Read once, so no path can leave it set for the next session.
        let flag = save.find("let auto = AUTO_FINISHED.take();").expect("the flag is read once, first");
        assert_eq!(save.matches("AUTO_FINISHED.").count(), 1);
        let stop = save.find("stop_active_signals();").expect("a tapped Save silences what rings");
        assert!(flag < stop && save[..stop].trim_end().ends_with("if !auto {"), "only a tapped Save");
    }

    #[test]
    fn a_discard_question_closes_when_the_session_saves_itself() {
        // #6 review: the session saved itself behind the question and
        // a later "Discard" did nothing.
        let code = ui_code();
        let helper = &code[code.find("fn on_auto_finish(").unwrap()..];
        assert!(helper[..helper.find("\n}\n").unwrap()].contains("close_modal(ui, Modal::Discard);"));
        // Asking silences nothing: Cancel leaves a ringing bell ringing.
        let tap = handler(&code, "discard_tap");
        assert!(!tap.contains("stop_active_signals"));
    }

    #[test]
    fn finish_and_add_report_cores_duration() {
        let start = || {
            start(timer_countdown(Duration::from_secs(60)), Duration::from_secs(100))
                .tick(Duration::from_secs(160))
        };
        let finish = start().finish_overtime();
        assert_eq!(Effect::ended_secs(&finish.effects), Some(60), "Finish keeps the planned length");
        let add = start().add_overtime(Duration::from_secs(190));
        assert_eq!(Effect::ended_secs(&add.effects), Some(90), "Add keeps the overtime");
    }

    #[test]
    fn no_end_effect_means_no_duration() {
        assert_eq!(Effect::ended_secs(&[]), None);
        assert_eq!(Effect::ended_secs(&[Effect::StopActiveSignals]), None);
    }

    /// Every way a session ends takes its saved duration from core:
    /// the ended session's length, not the shell's own clock arithmetic.
    #[test]
    fn the_shell_saves_cores_duration_on_every_end() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui.rs");
        let lib = std::fs::read_to_string(path).unwrap();
        let code = lib.split("#[cfg(test)]\nmod tests").next().unwrap();
        assert!(!code.contains("fn end_session_duration("), "one helper, in core");
        assert!(!code.contains("pre_elapsed"));
        assert!(!code.contains("session.elapsed(now).as_secs() as i64"), "no shell-side duration");
        let save = &code[code.find("ui.on_save_tap(").unwrap()..];
        assert!(save[..900].contains("state.borrow().ended().map(|(started, session)|"), "only an ended session");
        let app = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/app.rs")).unwrap();
        let record = &app[app.find("pub fn record(").unwrap()..];
        assert!(record[..600].contains("session.final_duration_secs()"), "at the length core keeps");
    }

    // ── dismiss ─────────────────────────────────────────────────

    #[test]
    fn dismiss_from_finished_returns_to_idle() {
        assert!(ended().dismiss().is_idle());
    }

    #[test]
    fn dismiss_from_idle_stays_idle() {
        let mut s = AppState::default();
        s.dismiss();
        assert!(s.is_idle());
    }

    #[test]
    fn dismiss_from_active_stays_active() {
        // dismiss is the Save / Discard tap; a live session stays.
        let s = start(timer_countdown(ten_minutes()), Duration::from_secs(100))
            .dismiss();
        assert!(s.is_running());
    }

    // ── tick ────────────────────────────────────────────────────

    #[test]
    fn tick_running_at_remaining_zero_enters_overtime_not_finished() {
        // Target crossed: stays Active in Overtime (end bell rang,
        // session keeps ticking) — NOT auto-finished. The user
        // ends it via Finish / Add.
        let s = start(timer_countdown(Duration::from_secs(60)), Duration::from_secs(100))
            .tick(Duration::from_secs(160));
        assert!(!s.is_finished());
        assert!(s.is_overtime());
    }

    #[test]
    fn finish_overtime_from_overtime_finishes() {
        let s = start(timer_countdown(Duration::from_secs(60)), Duration::from_secs(100))
            .tick(Duration::from_secs(160))
            .finish_overtime();
        assert!(s.is_finished());
    }

    #[test]
    fn add_overtime_from_overtime_finishes() {
        let s = start(timer_countdown(Duration::from_secs(60)), Duration::from_secs(100))
            .tick(Duration::from_secs(160))
            .add_overtime(Duration::from_secs(175));
        assert!(s.is_finished());
    }

    /// Guided shape helper: a Duration at the file's length.
    fn guided(target: Duration, stopwatch: bool) -> SessionShape {
        let secs = target.as_secs() as u32;
        SessionShape::Guided { duration_secs: secs, track_secs: secs, stopwatch }
    }

    #[test]
    fn a_track_ending_during_a_pause_ends_the_session_after_resume() {
        let t0 = Duration::from_secs(100);
        let shape = || guided(Duration::from_secs(900), false);
        let paused = start(shape(), t0).toggle(t0 + Duration::from_secs(600));
        assert!(paused.is_paused());
        let t = paused.enter_overtime(Duration::ZERO);
        assert!(t.is_paused(), "the end waits for Resume");
        let t = t.toggle(t0 + Duration::from_secs(700)).tick(t0 + Duration::from_secs(701));
        assert!(t.is_overtime(), "the first tick after Resume ends it");
    }

    #[test]
    fn guided_lifecycle_start_overtime_finish() {
        // Guided behaves like a countdown of the file length:
        // before the end it's running; when the file's duration
        // is crossed (audio EOS, or the tick crossing it) it
        // enters Overtime (end bell), stays Active, and Finish
        // ends it — exactly the Timer-countdown contract, just
        // sourced from the file. Mirrors GTK's Guided session.
        let running = start(
            guided(Duration::from_secs(120), false),
            Duration::from_secs(100),
        );
        assert!(running.is_running());
        // 30s in — still playing.
        let mid = running.tick(Duration::from_secs(130));
        assert!(mid.is_running() && !mid.is_overtime());
        // Past the file length → overtime, NOT auto-finished.
        let over = mid.tick(Duration::from_secs(225));
        assert!(over.is_overtime() && !over.is_finished());
        assert!(over.finish_overtime().is_finished());
    }

    #[test]
    fn enter_overtime_from_running_enters_overtime_then_finish() {
        // Guided audio EOS forces overtime early (probe was a
        // beat short): Running → Overtime (stays Active), then
        // Finish ends it.
        let s = start(guided(Duration::from_secs(300), false),
                Duration::from_secs(0))
            .enter_overtime(Duration::ZERO);
        assert!(s.is_overtime() && !s.is_finished());
        assert!(s.finish_overtime().is_finished());
    }

    #[test]
    fn enter_overtime_outside_running_is_a_passthrough() {
        // Idle / already-overtime → no-op (defends a late EOS
        // after the tick already crossed the probed duration).
        assert!(idle().enter_overtime(Duration::ZERO).is_idle());
        let over = start(timer_countdown(Duration::from_secs(60)),
                Duration::from_secs(100))
            .tick(Duration::from_secs(160));
        assert!(over.is_overtime());
        assert!(over.enter_overtime(Duration::ZERO).is_overtime()); // still, no double
    }

    #[test]
    fn a_guided_stopwatch_has_no_end() {
        // Like Timer's: it runs until stopped, past its track.
        let s = start(
                guided(Duration::from_secs(60), true),
                Duration::from_secs(0),
            )
            .enter_overtime(Duration::from_secs(60))
            .tick(Duration::from_secs(120));
        assert!(s.is_running() && !s.is_overtime());
    }

    #[test]
    fn finish_overtime_outside_overtime_is_a_passthrough() {
        // Running (not yet overtime) → Finish is a no-op.
        let s = start(timer_countdown(ten_minutes()), Duration::from_secs(100))
            .finish_overtime();
        assert!(s.is_running());
    }

    #[test]
    fn tick_running_with_time_left_stays_running() {
        let s = start(timer_countdown(ten_minutes()), Duration::from_secs(100))
            .tick(Duration::from_secs(150));
        assert!(s.is_running());
    }

    #[test]
    fn tick_idle_stays_idle() {
        assert!(idle().tick(Duration::from_secs(999)).is_idle());
    }

    #[test]
    fn tick_paused_does_not_auto_finish() {
        // Even if `now` is way past total, a paused countdown's
        // remaining is frozen — it must not auto-advance to Finished.
        let s = start(timer_countdown(Duration::from_secs(60)), Duration::from_secs(100))
            .toggle(Duration::from_secs(110))
            .tick(Duration::from_secs(9999));
        assert!(s.is_paused());
    }

    #[test]
    fn tick_finished_stays_finished() {
        assert!(ended().tick(Duration::from_secs(0)).is_finished());
    }

    #[test]
    fn clock_format_parses_both_conventions() {
        assert_eq!(parse_clock_format("24"), ClockFormat::H24);
        assert_eq!(
            parse_clock_format("12|AM|PM|h:mm a"),
            ClockFormat::H12 { am: "AM".into(), pm: "PM".into(), marker: MarkerAt::After },
        );
        assert_eq!(
            parse_clock_format("12|上午|下午|ah:mm"),
            ClockFormat::H12 { am: "上午".into(), pm: "下午".into(), marker: MarkerAt::BeforeTight },
        );
        // From an app that sent no pattern yet: after the time.
        assert_eq!(
            parse_clock_format("12|AM|PM"),
            ClockFormat::H12 { am: "AM".into(), pm: "PM".into(), marker: MarkerAt::After },
        );
        // Garbage falls back to 24-hour.
        assert_eq!(parse_clock_format(""), ClockFormat::H24);
        assert_eq!(parse_clock_format("12|onlyone"), ClockFormat::H24);
    }

    /// Whether Start can be tapped is core's call (#459): Slint asks
    /// it through a pure callback over the inputs, so every start bar
    /// follows; the mode is read by name, not by its toggle index.
    #[test]
    fn start_is_gated_by_core() {
        let slint = slint_code();
        assert!(slint.contains("property <bool> start-enabled: root.can-start("), "Slint asks core");
        assert!(slint.contains("pure callback can-start("));
        let by_number = slint.matches("setup-mode == ").count() + slint.matches("setup-mode != ").count();
        assert_eq!(by_number, 3, "only the three named modes compare the index");
        let code = ui_code();
        assert!(handler(&code, "can_start").contains("meditate_core::session::SessionShape::can_start(mode_chip("));
    }

    /// Edit Session's Save follows core's edit rule, as Linux (#469).
    #[test]
    fn edit_save_follows_core() {
        let slint = slint_code();
        assert!(slint.contains("action-enabled: root.edit-can-save(root.edit-original-secs, root.edit-duration-hours, root.edit-duration-minutes);"));
        let code = ui_code();
        assert!(handler(&code, "edit_can_save").contains("meditate_core::format::log_edit_duration_secs("));
    }

    /// The Date row is the app's own short date with year, not a
    /// hand-built yyyy-mm-dd (#469); the phone's format comes over JNI.
    #[test]
    fn edit_date_row_uses_the_apps_date() {
        let slint = slint_code();
        assert!(slint.contains("value-text: root.render-date(root.edit-start-date);"));
        assert!(!slint.contains("root.edit-start-date.year + \"-\""));
        let code = ui_code();
        let render = handler(&code, "render_date");
        assert!(render.contains("short_date(d, true)"));
        assert!(!render.contains("unwrap_or_default()"), "an unseeded date shows nothing, not 1970");
    }

    /// Save lets go of the note first, so the word being typed is in
    /// the text Rust reads (#478).
    #[test]
    fn edit_save_lets_go_of_the_note_first() {
        assert!(slint_code().contains("action => { root.let-go(); root.edit-save-tap(); }"));
    }

    /// Back with Edit Session's date or time picker open closes the
    /// picker (#549): the pickers give the focus back to the window
    /// once shown, so Back reaches its handler, which closes an open
    /// picker before anything else. Slint passes Back to a focused
    /// popup only, and nothing there takes it (Android then closed the app).
    #[test]
    fn back_closes_an_open_picker() {
        let slint = slint_code();
        for p in ["date-popup", "time-popup"] {
            // Before too: a popup gives the focus back on close to the
            // field that had it when shown (the note and its keyboard).
            assert!(slint.contains(&format!("root.let-go();\n                        {p}.show();\n                        root.let-go();")), "{p} gives the focus back");
        }
        let at = slint.find("        key-pressed(event) => {").unwrap();
        let keys = &slint[at..at + slint[at..].find("            reject").unwrap()];
        let close = keys.find("if date-popup.is-open || time-popup.is-open {").expect("an open picker first");
        assert!(close < keys.find("root.back-pressed();").unwrap());
        assert!(keys.contains("date-popup.close();") && keys.contains("time-popup.close();"));
    }

    /// Custom Time doesn't know its callers (#469): Set hands the two
    /// numbers to Rust, which writes Setup or Edit Session by who
    /// opened it; the hours' limit comes from the opener too.
    #[test]
    fn custom_time_is_routed_by_rust() {
        let slint = slint_code();
        let at = slint.find("if root.modal == Modal.duration : ConfirmDialog {").unwrap();
        let dialog = &slint[at..at + slint[at..].find("\n    }\n").unwrap()];
        assert!(dialog.contains("confirm => { root.duration-set(root.dialog-hours, root.dialog-minutes); root.modal = Modal.none; }"), "{dialog}");
        assert!(dialog.contains("max-value: root.dialog-hours-max;"));
        assert!(!dialog.contains("edit-session-page") && !dialog.contains("edit-duration"));
        assert!(slint.contains("tapped => { root.let-go(); root.duration-tap(); }"), "Edit Session opens it like Setup");
        // Edit Session covers the app while open, so it is the opener then.
        let code = ui_code();
        assert!(handler(&code, "duration_tap").contains("if ui.get_edit_session_page() {"));
        assert!(handler(&code, "duration_set").contains("if ui.get_edit_session_page() {"));
    }

    /// The editor hears only the user (#454): the two steppers report
    /// through `edited`, so Rust's own writes (open, a clamp) don't echo
    /// back and rebuild the curve again; a clamp resamples itself.
    #[test]
    fn the_vibration_editor_hears_only_the_user() {
        let slint = slint_code();
        assert!(!slint.contains("changed ve-duration-tenths") && !slint.contains("changed ve-points"));
        assert!(slint.contains("edited => { root.ve-duration-changed(root.ve-duration-tenths); }"));
        assert!(slint.contains("edited => { root.ve-points-changed(root.ve-points); }"));
        let code = ui_code();
        assert!(!handler(&code, "ve_points_changed").contains("row_count() != n"));
        assert!(ui_code().contains("fn ve_points_limits(") && code.contains("ve_resample(ui, model, clamped, round);"), "a clamp resamples");
    }

    /// The Duration stepper's limits are core's, as GTK's (#369).
    #[test]
    fn the_duration_limits_come_from_core() {
        let slint = slint_code();
        let at = slint.find("ve-duration-stepper := StepperRow {").unwrap();
        let stepper = &slint[at..at + slint[at..].find("\n                }").unwrap()];
        assert!(stepper.contains("min-value: root.ve-duration-min;") && stepper.contains("max-value: root.ve-duration-max;"), "{stepper}");
        let code = ui_code();
        // A new pattern and a stored one open as core gives them: a
        // stored length never cut (1550 ms: 1.6 s), the field reaching it
        // (Pulse keeps 0.4 s through Save's commit, which clamps to the
        // limits), all set in one place.
        let create = handler(&code, "pattern_create_tap");
        assert!(create.contains("let start = meditate_core::vibration::editor_start_new();\n            ve_open(&ui, &start);"), "{create}");
        let edit = handler(&code, "pattern_edit");
        assert!(edit.contains("let start = meditate_core::vibration::editor_start(p.duration_ms, &p.intensities);\n            ve_open(&ui, &start);"), "{edit}");
        let open = ui_fn(&code, "fn ve_open(");
        assert!(open.contains("ui.set_ve_duration_min((start.min_ms / 100) as i32);"), "{open}");
        assert!(open.contains("ui.set_ve_duration_max((start.max_ms / 100) as i32);"));
        assert!(open.contains("let tenths = start.duration_ms / 100;"));
    }

    /// A tap on - or + with a typed number pending is one change: the
    /// typed number and the step reach the caller in one `edited`, so
    /// the vibration curve resamples once, from the old count to the
    /// final one; the field shows the stepped number at once, so the
    /// later focus-out commit finds nothing to change.
    #[test]
    fn a_stepper_tap_is_one_change() {
        let slint = slint_code();
        let row = component(&slint, "StepperRow");
        assert!(row.contains("clicked => { root.step(-1); }") && row.contains("clicked => { root.step(1); }"));
        let at = row.find("function step(delta: int) {").unwrap();
        let step = &row[at..at + row[at..].find("\n    }\n").unwrap()];
        assert!(step.contains("let before = root.value;") && step.contains("root.take-text();"), "{step}");
        assert_eq!(step.matches("root.edited();").count(), 1, "{step}");
        assert!(step.contains("root.sync-text();\n        if (root.value != before) {\n            root.edited();"), "{step}");
        // The unit switch too: the typed number and the new unit, one `edited`.
        let at = row.find("current-index <=> root.unit;").unwrap();
        let unit = &row[at..at + row[at..].find("\n                    }\n").unwrap()];
        assert!(unit.contains("root.take-text();") && unit.matches("root.edited();").count() == 1, "{unit}");
    }

    /// A pattern stored with more or fewer points than its length
    /// allows (a sync, an import) opens with them, the field reaching
    /// them; a change of Duration or Points brings the editor's own
    /// limits back and clamps, as on Linux (#497).
    #[test]
    fn an_opened_pattern_keeps_its_points() {
        let code = ui_code();
        // Stored points load unrounded on a binary phone (#139); a
        // change the user makes rounds like a drag.
        let edit = handler(&code, "pattern_edit");
        assert!(edit.contains("ve_model.set_vec(start.intensities);"), "{edit}");
        let open = ui_fn(&code, "fn ve_open(");
        assert!(open.contains("ui.set_ve_points(start.intensities.len() as i32);"), "{open}");
        assert!(open.contains("ui.set_ve_points_min(start.points_min as i32);") && open.contains("ui.set_ve_points_max(start.points_max as i32);"), "{open}");
        let duration = handler(&code, "ve_duration_changed");
        assert!(duration.contains("ve_points_limits(&ui, &ve_model, true);"));
        // Duration's own limits come back on a change too.
        assert!(duration.contains("ui.set_ve_duration_min((meditate_core::vibration::EDITOR_DURATION_MIN_MS / 100) as i32);"), "{duration}");
        assert!(handler(&code, "ve_points_changed").contains("if !ve_points_limits(&ui, &ve_model, true) {"));
        let limits = &code[code.find("fn ve_points_limits(").unwrap()..];
        let limits = &limits[..limits.find("\n    }\n").unwrap()];
        assert!(limits.contains("meditate_core::vibration::points_limits(") && limits.contains("ve_resample(ui, model, clamped, round);"), "{limits}");
        assert!(code.contains("model.set_vec(if round { ve_maybe_binarize(ui, next) } else { next });"));
    }

    /// Space, a media key or the widget in Guided without a file start
    /// nothing and say nothing, as on Linux; only a chosen file of 0 s
    /// says it can't play (#459).
    #[test]
    fn a_guided_start_without_a_file_says_nothing() {
        let code = ui_code();
        let tap = handler(&code, "action_tap");
        assert!(tap.contains("if mode == meditate_core::SessionMode::Guided && guided_sel.borrow().pick().is_some() {"), "{tap}");
    }

    /// A drag or a Bar/Line switch redraws the curve only; the x labels
    /// depend on the point count, the duration and the width (#420).
    #[test]
    fn a_drag_rebuilds_only_the_curve() {
        let code = ui_code();
        let both = &code[code.find("    fn ve_rebuild(").unwrap()..];
        let both = &both[..both.find("\n    }\n").unwrap()];
        assert!(both.contains("ve_rebuild_curve(") && both.contains("ve_rebuild_labels("));
        for name in ["ve_drag_begin", "ve_drag_move", "ve_kind_changed"] {
            let body = handler(&code, name);
            assert!(body.contains("ve_rebuild_curve(") && !body.contains("ve_rebuild(") && !body.contains("ve_rebuild_labels("), "{name}");
        }
        for name in ["ve_plot_size", "ve_duration_changed", "ve_points_changed", "pattern_create_tap", "pattern_edit"] {
            assert!(handler(&code, name).contains("ve_rebuild(&ui, &ve_model"), "{name}");
        }
    }

    /// A cancelled touch (a back swipe, the shade) ends a drag (#477).
    #[test]
    fn a_cancelled_touch_ends_the_drag() {
        assert!(slint_code().contains("} else if (e.kind == PointerEventKind.up || e.kind == PointerEventKind.cancel) {\n                                root.ve-drag-end();"));
    }

    /// The plot's inset is Rust's one number (#471): the curve, the hit
    /// test, the dots, the gridlines and the y labels share it, and the
    /// fixed-height plot reports its size on width changes only.
    #[test]
    fn the_vibration_plot_takes_its_inset_from_rust() {
        let slint = slint_code();
        // From the plot's size report (its own frame margins stand above it).
        let at = slint.find("ve-plot := Rectangle {").unwrap();
        let at = at + slint[at..].find("init =>").unwrap();
        let plot = &slint[at..at + slint[at..].find("// X-axis time labels").unwrap()];
        assert!(!plot.contains("changed height"), "the plot's height is fixed");
        assert!(!plot.contains("14px") && !plot.contains("28px"), "{plot}");
        assert!(slint.contains("in property <length> ve-pad;"), "no second 14 in Slint");
        assert!(ui_code().contains("ui.set_ve_pad(VE_PLOT_PAD as f32);"));
    }

    /// Preparation, lead-in and the editor's Points minimum are core's
    /// limits, seeded like the breath limit, not typed in Slint (#471).
    #[test]
    fn editor_limits_come_from_core() {
        let slint = slint_code();
        for typed in ["min-value: 5;\n                max-value: 300;", "min-value: 10;\n                    max-value: 500;", "min-value: 3;"] {
            assert!(!slint.contains(typed), "{typed}");
        }
        let code = ui_code();
        for seed in [
            "ui.set_prep_min_secs(meditate_core::format::PREP_SECS_MIN as i32);",
            "ui.set_prep_max_secs(meditate_core::format::PREP_SECS_MAX as i32);",
            "ui.set_lead_in_min_hundredths((meditate_core::lead_in::MIN_MS / 10) as i32);",
            "ui.set_lead_in_max_hundredths((meditate_core::lead_in::MAX_MS / 10) as i32);",
        ] {
            assert!(code.contains(seed), "{seed}");
        }
    }

    /// Custom Time names its two numbers for screen readers, as
    /// Preparation and Daily Goal do (#517), in all nine languages.
    #[test]
    fn custom_time_fields_are_named() {
        let slint = slint_code();
        let at = slint.find("if root.modal == Modal.duration : ConfirmDialog {").unwrap();
        let dialog = &slint[at..at + slint[at..].find("\n    }\n").unwrap()];
        assert!(dialog.contains("name: @tr(\"Hours\");") && dialog.contains("name: @tr(\"Minutes\");"));
        for lang in ["de", "es", "fr", "it", "nl", "pl", "pt_BR", "ru", "zh_CN"] {
            let po = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("lang/{lang}/LC_MESSAGES/meditate-android.po"))).unwrap();
            for id in ["Hours", "Minutes"] {
                let at = po.find(&format!("\nmsgid \"{id}\"\nmsgstr \"")).unwrap_or_else(|| panic!("{lang}: {id}"));
                assert!(!po[at..].split('\n').nth(2).unwrap().ends_with("\"\""), "{lang}: {id} untranslated");
            }
        }
    }

    /// ui.rs without its tests, and one `ui.on_<name>(` handler of it.
    fn ui_code() -> String {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui.rs");
        let lib = std::fs::read_to_string(path).unwrap();
        lib.split("#[cfg(test)]\nmod tests").next().unwrap().to_string()
    }

    /// The Preferences page, the element after its marker comment.
    fn prefs_list(slint: &str) -> &str {
        block(slint, slint.find("// ── Preferences page").unwrap())
    }

    /// One Preferences section's content on the section page.
    fn prefs_page<'a>(slint: &'a str, section: &str) -> &'a str {
        let page = slint.find("// ── Preferences section page").unwrap();
        let sig = format!("if root.prefs-section == PrefsSection.{section} :");
        block(slint, page + slint[page..].find(&sig).unwrap_or_else(|| panic!("missing {sig}")))
    }

    /// Preferences is a list of seven rows, each opening its page over
    /// the list; the pages hold today's groups, Danger Zone last on Data.
    #[test]
    fn preferences_open_as_a_list_of_pages() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let slint = std::fs::read_to_string(root.join("ui/main.slint")).unwrap();
        let list = prefs_list(&slint);
        let order = ["general", "appearance", "sound", "sync", "data", "experimental", "about"].map(|s| format!("PrefsSection.{s}"));
        assert!(list.contains(&format!("for section[i] in [{},\n                        {}] : VerticalLayout {{", order[..4].join(", "), order[4..].join(", "))), "the seven rows in order");
        assert!(list.contains("label: root.prefs-section-title(section);") && list.contains("tapped => { root.prefs-section-tap(section); }"), "each row opens its page");
        assert_eq!(list.matches("DurationRow {").count(), 1, "only the rows");
        // Each page is titled with its row's name.
        let at = slint.find("pure function prefs-section-title(").unwrap();
        let title = &slint[at..at + slint[at..].find("\n    }").unwrap()];
        for (section, tr) in [("general", r#"@tr("General")"#), ("appearance", r#"@tr("Appearance")"#), ("sound", r#"@tr("preferences page" => "Sound")"#),
            ("sync", r#"@tr("Nextcloud Sync")"#), ("data", r#"@tr("Data")"#), ("experimental", r#"@tr("Experimental")"#)] {
            assert!(title.contains(&format!("PrefsSection.{section} ? {tr}")), "{section} title");
        }
        assert!(title.contains(r#": @tr("About");"#), "about title");
        for setting in ["SwitchRow {", "DropDownMenu {", "SectionHeading {", "LineEdit", "TextField"] {
            assert!(!list.contains(setting), "no setting on the list: {setting}");
        }
        assert!(prefs_page(&slint, "general").contains("label: @tr(\"Language\");") && prefs_page(&slint, "general").contains("SectionHeading { text: @tr(\"Stats\"); }"));
        assert!(prefs_page(&slint, "general").contains("text: @tr(\"Restart Meditate to use the new language\");"));
        assert!(prefs_page(&slint, "appearance").contains("root.accent-swatches"));
        assert!(prefs_page(&slint, "sound").contains("SectionHeading { text: @tr(\"Bells\"); }"));
        assert!(prefs_page(&slint, "sync").contains("root.prefs-save-tap()"));
        let data = prefs_page(&slint, "data");
        assert!(data.contains("root.data-export-tap()") && data.contains("root.data-meditation-assistant-tap()"));
        assert!(data.find("text: @tr(\"Danger Zone\");").unwrap() > data.find("root.data-meditation-assistant-tap()").unwrap(), "Danger Zone last");
        assert_eq!(data.matches("SectionHeading {").count(), 1, "only Danger Zone: the page title names the rest");
        assert!(prefs_page(&slint, "experimental").contains("root.prefs-void-controls"));
        assert!(prefs_page(&slint, "about").contains("root.diag-open-tap()"));
        for one in ["appearance", "sync", "experimental", "about"] {
            assert!(!prefs_page(&slint, one).contains("SectionHeading {"), "{one}: the page title is its heading");
        }
        // Each page opens at its top, not where the last one was scrolled.
        assert!(slint.contains("changed prefs-section-page => {\n        if root.prefs-section-page {\n            section-flick.content-y = 0;"));
        assert!(slint.contains("section-flick := Flickable {"));
        // The database screen and Diagnostics (opened from About) cover the page.
        let page = slint.find("// ── Preferences section page").unwrap();
        assert!(page < slint.find("if root.db-failure != DbFailure.none").unwrap() && page < slint.find("// ── Diagnostics page").unwrap());
        let ui = ui_code();
        let tap = handler(&ui, "prefs_section_tap");
        assert!(tap.contains("ui.set_prefs_section(section);") && tap.contains("open_page(&ui, Page::PrefsSection);"), "{tap}");
        assert!(ui.contains("Page::PrefsSection => ui.set_prefs_section_page(open),"));
        assert!(ui.contains("Page::PrefsSection => ui.invoke_prefs_section_back(),"));
        assert!(handler(&ui, "prefs_section_back").contains("close_page(&ui, Page::PrefsSection);"));
    }

    /// The sync status's Preferences button opens Preferences with the
    /// Nextcloud Sync page on top; Back from it shows the list.
    #[test]
    fn the_sync_status_opens_the_sync_page() {
        let ui = ui_code();
        let tap = handler(&ui, "sync_status_prefs_tap");
        assert!(tap.contains("ui.invoke_preferences_tap();\n            ui.invoke_prefs_section_tap(PrefsSection::Sync);"), "{tap}");
    }

    /// A typed, unsaved password goes when the Sync page is left.
    #[test]
    fn leaving_the_sync_page_drops_a_typed_password() {
        let ui = ui_code();
        let back = handler(&ui, "prefs_section_back");
        assert!(back.contains("ui.set_prefs_password(slint::SharedString::new());"), "{back}");
        assert!(back.find("set_prefs_password").unwrap() < back.find("close_page(").unwrap());
    }

    /// The Sound page's Test stops when the page is left: its Stop
    /// button goes with the page.
    #[test]
    fn leaving_the_sound_page_stops_the_test() {
        let ui = ui_code();
        assert!(handler(&ui, "prefs_section_back").contains("close_page(&ui, Page::PrefsSection);"));
        assert!(ui_fn(&ui, "fn close_page(").contains("stop_all_previews(ui);"), "every page close stops the previews");
    }

    /// `load_prefs`, which fills Preferences on open and again after a
    /// failed save (`reload_setup`).
    fn prefs_load(lib: &str) -> &str {
        assert!(ui_fn(lib, "fn reload_setup(").contains("load_prefs(ui);"));
        assert!(handler(lib, "preferences_tap").contains("load_prefs(&ui);"));
        ui_fn(lib, "fn load_prefs(")
    }

    /// A top-level function's body in `ui.rs`.
    fn ui_fn<'a>(code: &'a str, sig: &str) -> &'a str {
        let at = code.find(sig).unwrap_or_else(|| panic!("missing {sig}"));
        &code[at..at + code[at..].find("\n}\n").unwrap()]
    }

    /// Restart ends the process at once (#25): a pending Undo is final
    /// first, as on Pause, or a delete the user made would come back; a
    /// commit that failed says so first, and the next tap restarts.
    #[test]
    fn a_restart_commits_a_pending_undo() {
        let code = ui_code();
        let at = code.find("ui.on_restart_tap(").unwrap();
        let tap = &code[at..at + code[at..].find("});").unwrap()];
        assert!(tap.contains("if finish_notice(&ui) {\n                about::restart(app);"), "the Undo commits first, and a failed one stays to say so");
        let commit = &code[code.find("fn commit_pending_deletes(").unwrap()..];
        assert!(commit[..commit.find("\n}\n").unwrap()].ends_with("    deleted"), "a failed delete stops the restart");
    }

    /// System restores the app's own locale (#25), which may be one
    /// Android set for it, not the phone's.
    #[test]
    fn system_restores_the_apps_own_locale() {
        let kt = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("kotlin/MeditateAbout.kt")).unwrap();
        assert!(kt.contains("java.util.Locale.setDefault(locale ?: context.resources.configuration.locales.get(0))"));
    }

    /// Each drop file is read in one place, and only when Kotlin
    /// said one was written, or after a resume.
    #[test]
    fn drop_files_are_read_on_their_event() {
        let code = ui_code();
        let body = ui_fn(&code, "fn poll_drop_files(");
        for take in ["try_widget_deep_link(", "try_guided_pick(", "guided::take_folder_pick(", "guided::take_pending_sound_pick(", "guided::take_export_result", "guided::take_csv_pick"] {
            let calls = code.matches(take).count() - code.matches(&format!("fn {take}")).count();
            assert_eq!(calls, 1, "{take} read in one place");
            assert!(body.contains(take), "{take} in poll_drop_files");
        }
        let call = code.find("poll_drop_files(&ui").expect("the tick calls it");
        let guard = &code[code[..call].rfind("if ").unwrap()..call];
        assert!(guard.contains("app::Event::Drop") && guard.contains("resumed ||"), "only on a drop event or after a resume: {guard}");
        assert!(code.contains("let resumed = DROPS_DUE.swap(false, std::sync::atomic::Ordering::Relaxed);"));
        let resume = &code[code.find("PollEvent::Main(MainEvent::Resume").unwrap()..];
        assert!(resume[..resume.find("PollEvent::Main(MainEvent::Pause)").unwrap()].contains("DROPS_DUE.store(true"), "a lost event can't strand a file");
    }

    #[test]
    fn drop_files_announce_themselves() {
        let kt = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("kotlin/MeditateDropFile.kt")).unwrap();
        let write = &kt[kt.find("fun write(context").unwrap()..];
        let write = &write[..write.find("\n    }\n").unwrap()];
        assert!(write.contains("MeditateEvents.post(\"drop\", name)"), "{write}");
    }

    #[test]
    fn the_tick_timer_is_not_leaked() {
        let code = ui_code();
        assert!(code.contains("static TICK_TIMER: slint::Timer"));
    }

    fn handler<'a>(code: &'a str, name: &str) -> &'a str {
        let sig = format!("ui.on_{name}(");
        let at = code.find(&sig).unwrap_or_else(|| panic!("missing {sig}"));
        let end = code[at + 1..].find("ui.on_").map_or(code.len(), |e| at + 1 + e);
        &code[at..end]
    }

    #[test]
    fn chart_paths_fill_a_fixed_viewbox() {
        let (line, area) = chart_paths(&[0.0, 1.0]);
        assert_eq!(line, "M 250.00 100.00 L 750.00 0.00");
        assert_eq!(area, "M 250.00 100.00 L 250.00 100.00 L 750.00 0.00 L 750.00 100.00 Z");
        assert_eq!(chart_paths(&[]), (String::new(), String::new()));
    }

    #[test]
    fn the_chart_redraws_from_what_it_shows() {
        let slint = slint_code();
        for gone in ["chart-kind-changed", "changed stat-chart-kind", "stat-plot-"] {
            assert!(!slint.contains(gone), "{gone}");
        }
        let kind = slint.find("current-index <=> root.stat-chart-kind;").unwrap();
        let toggle = &slint[kind..kind + slint[kind..].find("HorizontalLayout {").expect("the plot after the toggle")];
        assert!(!toggle.contains("index-changed"), "the toggle reaches no Rust: {toggle}");
        // Slint stretches the 1000 x 100 paths over the plot, so a new size
        // needs no Rust.
        for cmd in ["root.stat-chart-area-cmd;", "root.stat-chart-line-cmd;"] {
            let at = slint.find(&format!("commands: {cmd}")).unwrap();
            let path = &slint[slint[..at].rfind(": Path {").unwrap()..at];
            assert!(path.contains("viewbox-width: 1000;") && path.contains("viewbox-height: 100;") && path.contains("fit: fill;"), "{path}");
        }
        // The fit insets a Path by its stroke width: the area gets the
        // line's, so the two meet.
        let area = slint.find("commands: root.stat-chart-area-cmd;").unwrap();
        assert!(slint[area..area + slint[area..].find('}').unwrap()].contains("stroke-width: 2px;"));
        let code = ui_code();
        assert!(!code.contains("on_chart_kind_changed") && !code.contains("stat_plot"));
        assert!(ui_fn(&code, "fn render_chart(").contains("app::chart_paths(&bars)"));
    }

    #[test]
    fn the_heatmap_is_one_list_changed_in_place() {
        let slint = slint_code();
        assert!(slint.contains("in property <[ContribCellData]> stat-contrib-cells: [];"));
        assert!(!slint.contains("ContribCol") && !slint.contains("icon-id"));
        assert_eq!(slint.matches("pure function level-color(level: int) -> color").count(), 1);
        assert_eq!(slint.matches("root.level-color(").count(), 2, "cells and legend");
        assert!(slint.contains("export enum InsightIcon {") && slint.contains("icon: InsightIcon,"));
        let show = ui_fn(&ui_code(), "fn show_stats(").to_string();
        assert!(show.contains("app::put_rows(ui.get_stat_contrib_cells(), cells, |m| ui.set_stat_contrib_cells(m));"));
    }

    #[test]
    fn an_unreadable_preset_says_so() {
        // A preset with an entry this version can't read (a newer
        // version's, over sync) changes nothing and says why.
        let code = ui_code();
        let failed = ui_fn(&code, "fn apply_preset_json(");
        assert!(failed.contains("invoke_preset_unreadable()"), "{failed}");
        assert!(!failed.contains("invoke_save_failed()"), "not a failed save");
        assert!(failed.contains("return false"), "nothing is applied");
    }

    /// #308: a failed Stats read keeps the page and says so, through
    /// the same notice path as the bell names. A source check: `ui.rs`
    /// doesn't run on the host.
    #[test]
    fn a_failed_stats_read_says_so_and_keeps_the_page() {
        let code = ui_code();
        let read = ui_fn(&code, "fn stats_read<");
        assert!(read.contains("say_unreadable(ui);"), "{read}");
        assert!(read.contains("ui.get_nav_page() == 1"), "only while Stats shows");
        let refresh = ui_fn(&code, "fn refresh_stats(");
        assert!(refresh.contains("if let Some(page) = stats_read(ui, |db, now| stats_page(db, now, shown))"), "{refresh}");
        let show = ui_fn(&code, "fn show_stats(");
        assert!(!show.contains("lock_db()") && !show.contains("stats_read("), "no read of its own");
        let chart = ui_fn(&code, "fn refresh_chart(");
        assert!(chart.contains("None => if let Some(shown) = SHOWN_PERIOD.get()"), "the toggle goes back to a period the bars showed");
    }

    #[test]
    fn an_unreadable_sound_library_says_so_once() {
        // #365: a failed read leaves the names empty, never "Missing",
        // and says so once, without taking an Undo offer's place.
        let code = ui_code();
        let say = ui_fn(&code, "fn say_unreadable(");
        assert!(say.contains("ui.get_snackbar_text() == text"), "not again while it shows");
        assert!(say.contains("show_notice_when_free(text, FAILURE_SECS)"), "waits for a free snackbar");
        // One at a time per text: a text already waiting isn't queued again.
        // One at a time per text: a text already waiting isn't queued
        // again. A page whose read failed reads again when it is next shown
        // (the names: Setup marked dirty), as on Linux.
        let queue = ui_fn(&code, "fn show_notice_when_free(");
        assert!(queue.contains("QUEUED_NOTICES.with_borrow(|q| q.contains(&text))"), "{queue}");
        let read = ui_fn(&code, "fn db_read<");
        assert!(read.find("meditate_core::log(tag,").unwrap() < read.find("say_unreadable(ui);").unwrap(), "logged whether or not it shows");
        assert!(ui_fn(&code, "fn name_or_unreadable(").contains("names_read(ui, read)"));
        let names = ui_fn(&code, "fn names_read<");
        assert!(names.contains("SETUP_DIRTY.set(true);"), "Setup reads them again when next shown");
        let starts = names.find("if say_unreadable(ui) {").expect("{names}");
        assert!(names[starts..].contains("meditate_core::log(\"bells.names\""), "#547: logged once, when the notice starts");
        assert_eq!(names.matches("meditate_core::log(").count(), 1, "not per row");
        assert!(say.contains("-> bool"), "says whether it started");
        for f in ["fn refresh_bell_rows(", "fn populate_interval_bells(", "fn refresh_boxbreath_cues(", "fn bell_sound_name(", "fn pattern_name("] {
            let body = ui_fn(&code, f);
            assert!(!body.contains("list_bell_sounds().unwrap_or_default()"), "{f} turns a failed read into Missing");
            assert!(body.contains("name_or_unreadable(") || body.contains("names_read("), "{f}");
        }
    }

    #[test]
    fn a_local_file_read_that_fails_says_so() {
        // #411: a read is no write: no "Couldn't save. Try again in a moment; if it keeps failing, free up storage.", no failed refresh.
        let code = ui_code();
        let select = ui_fn(&code, "fn select_local_file(");
        assert!(!select.contains("local_save(") && !select.contains("write_failed"), "{select}");
        assert!(select.contains("db_read(ui, "), "a read: \"Database unavailable\"");
        let read = ui_fn(&code, "fn db_read<");
        assert!(read.contains("say_unreadable(ui);"), "never over a recovered session's Undo");
        assert!(ui_fn(&code, "fn say_unreadable(").contains("show_notice_when_free("));
    }

    #[test]
    fn a_failed_read_says_so_and_changes_nothing() {
        // A read that fails said nothing: a tapped label, file, bell or
        // pattern did nothing, the interval bells emptied, the edit label
        // was cleared, and a sprung-back goal showed the default.
        let code = ui_code();
        assert!(ui_fn(&code, "fn db_read<").contains("say_unreadable(ui);"));
        assert!(ui_fn(&code, "fn db_read<").contains("meditate_core::log("));
        let select = ui_fn(&code, "fn select_local_file(");
        assert!(select.contains("db_read(ui, \"guided.local\", |db| meditate_core::db::find_local_file_from_db(db, id))"), "{select}");
        let gone = select.find("let Some(pick) = found.and_then(").expect("a row gone since the list");
        assert!(select[gone..gone + 300].contains("invoke_file_not_found()"), "says it is gone");
        assert!(ui_fn(&code, "fn find_label(").contains("db_read(ui, "));
        let users = ui_fn(&code, "fn refresh_label_users(");
        assert!(users.contains("Some(None) => {") && users.contains("None => {}"), "only a label that is gone is cleared: {users}");
        let bells = ui_fn(&code, "fn populate_interval_bells(");
        let listed = bells.find("let Some((bells, limits, sounds, count)) = read else { return; };").expect("an unread list keeps its rows");
        assert!(bells.contains("db_read(ui, \"bells.interval\"") && listed < bells.find("put_rows(").unwrap());
        assert!(handler(&code, "interval_bell_edit").contains("db_read(&ui, \"bells.interval\", |db| db.list_interval_bells())"));
        assert!(handler(&code, "pattern_edit").contains("db_read(&ui, \"vibration.edit\", |db| meditate_core::db::find_vibration_pattern_by_uuid_from_db(db, uuid.as_str()))"));
        let prefs = ui_fn(&code, "fn load_prefs(");
        assert!(prefs.contains("let goal = setup_read(ui, \"goal.read\", meditate_core::goal::daily_goal_mins_from_db);") && prefs.contains("ui.set_prefs_goal_readable(goal.is_some());"), "an unread goal says so, is left as shown and can't be changed");
        let slint = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/main.slint")).unwrap();
        assert!(slint.contains("value-text: Tr.n-mins(root.prefs-goal-mins);\n                            enabled: root.prefs-goal-readable;"));
        assert!(ui_fn(&code, "fn load_lead_in(").contains("ui.set_prefs_lead_in_readable(read.is_some());"), "nor the lead-in");
        assert!(handler(&code, "preferences_tap").contains("db_read(&ui, \"sync.account\", meditate_core::sync::settings::nextcloud_account_from_db)"), "an unread account is no empty account");
        // One notice at a time, logged with it, as the names (#547).
        let read = ui_fn(&code, "fn db_read<");
        assert!(read.contains("say_unreadable(ui);"), "{read}");
        assert!(read.contains("_ => \"no database\".to_string()"), "the log says what failed");
        // Switching an Edit Session label on with an unread list says so.
        assert!(ui_fn(&code, "fn first_label(").contains("db_read(ui, \"labels.first\""));
        assert!(ui_fn(&code, "fn check_label_conflicts(").contains("db_read(ui, \"label.conflict\""));
        // A label gone since the Log loaded opens off, so Save can work.
        let edit = ui_fn(&code, "fn open_edit_session(");
        assert!(edit.contains("Some((id, Some(Some(label)))) => (id, label.name),") && edit.contains("Some((_, Some(None))) | None => (0, String::new()),"), "{edit}");
        // Unread presets keep the rows shown and say so.
        let presets = ui_fn(&code, "fn preset_items(");
        assert!(presets.contains("-> Option<Vec<PresetItem>>") && presets.contains("db_read(ui, \"presets.list\""), "{presets}");
        assert!(ui_fn(&code, "fn refresh_preset_list(").contains("if let Some(rows) = preset_items(ui, mode, PresetList::Setup) {"));
        // A gone file waits for a free snackbar: it must not end an Undo.
        assert!(select.contains("show_notice_when_free(ui.global::<Tr>().invoke_file_not_found()"), "{select}");
        // Renaming a label a sync just deleted opens nothing.
        assert!(handler(&code, "rename_label_tap").contains("let Some(Some(label)) = find_label(&ui, i64::from(id)) else { return; };"));
        // The Local Folder page stays open when nothing was selected.
        let tap = handler(&code, "local_row_tap");
        assert!(tap.contains("&& select_local_file(&ui, &guided_sel, id) {\n                close_page(&ui, Page::Local);"), "{tap}");
        // A failed toggle puts the switch back even when the list can't be read again.
        let toggle = handler(&code, "interval_bell_toggled");
        let back = toggle.find("if !write_ok(&ui, \"interval_bell.toggle\"").expect("{toggle}");
        assert!(toggle[back..].contains("enabled: !on"), "{toggle}");
    }

    #[test]
    fn an_unreadable_setup_keeps_the_page_and_says_so() {
        // #308: a failed read put defaults on the page (10 minutes, off,
        // Both), which "Save current setup" then stored.
        let code = ui_code();
        let read = ui_fn(&code, "fn setup_read<");
        assert!(read.contains("let read = db_read(ui, tag, read);"), "{read}");
        // A failed retry later: the marks too.
        assert!(ui_fn(&code, "fn reload_setup(").contains("refresh_preset_list(ui, setup_session_mode(ui));"));
        // A failed read loads again when the Timer tab shows.
        assert!(read.contains("SETUP_DIRTY.set(true);"));
        assert!(handler(&code, "nav_changed").contains("if idx == 0 && SETUP_DIRTY.replace(false) {\n                // Back on the Timer tab after a failed Setup read.\n                reload_setup(&ui);"));
        // An unreadable bell opens no chooser.
        assert!(ui_fn(&code, "fn open_bell_chooser(").contains("if refill_bell_chooser(ui) {"));
        for f in ["fn load_setup_for_mode(", "fn refresh_bell_rows(", "fn refresh_boxbreath_cues("] {
            let body = ui_fn(&code, f);
            let read = body.find("setup_read(ui, ").unwrap_or_else(|| panic!("{f} reads through setup_read"));
            let set = body.find("ui.set_").unwrap();
            assert!(read < set && body[read..set].contains("else {\n") && body[read..set].contains("return"), "{f}: nothing set before a failed read");
        }
        assert!(!code.contains("slot_bell_or_default") && !code.contains("db.is_some_and(|db| meditate_core::"), "no default from a failed read");
        // The marks: an unreadable active check keeps the rows.
        assert!(ui_fn(&code, "fn preset_items(").contains("PresetList::Setup => setup_read(ui, \"presets.list\", read)?,"));
        // A reload answers every failed read so far, before its own reads.
        let reload = ui_fn(&code, "fn reload_setup(");
        assert!(reload.find("SETUP_DIRTY.set(false);").unwrap() < reload.find("load_setup_for_mode(").unwrap());
        // The chooser's tick is the mode's label whatever its switch, open or redrawn.
        assert!(ui_fn(&code, "fn refresh_label_users(").contains("LabelTarget::Setup => setup_label_tick(mode),") && ui_fn(&code, "fn refresh_label_state(").contains("resolve_label_for_mode(db, mode)"));
        // Every write and choice reads the store; a refusal says why.
        assert!(handler(&code, "prep_time_tap").contains("let Some(secs) = setup_read(&ui, \"setup.prep\", meditate_core::format::prep_secs_from_db) else { return; };"));
        assert!(handler(&code, "label_tap").contains("let Some(label) = setup_read(&ui, \"setup.label\", |db| meditate_core::labels::resolve_label_for_mode(db, mode)) else {") && handler(&code, "label_tap").contains("if refresh_chooser_items(&ui, label.map(|l| l.id)) {"));
        assert!(handler(&code, "duration_tap").contains("let Some(secs) = setup_read(&ui, \"setup.duration\", |db| meditate_core::settings_keys::length_secs_from_db(db, mode)) else {"), "the dialog starts from the stored length");
        assert!(handler(&code, "preset_row_tap").contains("if preset.mode != mode {\n                say_settings_unreadable(&ui);"));
        assert!(handler(&code, "action_tap").contains("} else if mode != meditate_core::SessionMode::Guided {\n                        // A page that offered Start shows what is stored.\n                        reload_setup(&ui);"));
        // Core's rule (a file only once the mode read, only with its folder): `restore_last`.
        assert!(code.contains("guided_sel.borrow_mut().restore_last(&db, local_guided_dir().as_deref()).ok()"));
        // A choice that can't be read back is never overwritten.
        assert!(code.contains("CHOICE_RESTORED.set(restored.is_some_and(|(_, whole)| whole));"));
        assert!(handler(&code, "mode_changed").contains("lock_db().filter(|_| CHOICE_RESTORED.get()).map(|db| meditate_core::settings_keys::set_last_mode(&db, new_mode))"));
        assert!(ui_fn(&code, "fn show_guided_sel(").contains("lock_db().filter(|_| CHOICE_RESTORED.get()).map(|db| choice.remember(&db))"));
    }

    #[test]
    fn a_start_with_unreadable_settings_starts_nothing() {
        let code = ui_code();
        // The shape and settings as stored, in one read, never the page's
        // copy; unreadable, said; a track Kotlin already opened stops.
        let start = ui_fn(&code, "fn session_start(");
        assert!(start.contains("SessionSettings::start_from_db(&db, mode, guided)") && start.contains("invoke_session_not_started()") && !start.contains("ui.get_"), "{start}");
        assert!(handler(&code, "action_tap").contains("Err(()) => return,"));
        assert!(code.contains("                                other => {\n                                    if let Some(app) = android_app() {\n                                        guided::stop(app);"), "the opened track goes on any failure");
        let slint = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/main.slint")).unwrap();
        assert!(slint.contains("@tr(\"The session didn't start: Meditate can't read its data right now. Try again in a moment.\")") && slint.contains("public pure function read-failed()"));
    }

    #[test]
    fn the_delete_body_names_presets_only_when_there_are_some() {
        // One sentence, as on Linux: the presets part only when some use it.
        let code = ui_code();
        let body = ui_fn(&code, "fn delete_label_impact_text(");
        assert!(body.contains("meditate_core::labels::delete_impact(db, id)"), "{body}");
        assert!(body.contains("InUse { sessions, presets: 0 } => tr.invoke_n_sessions_lose_label(")
            && body.contains("InUse { sessions: 0, presets } => tr.invoke_n_presets_lose_label(")
            && body.contains("InUse { sessions, presets } => tr.invoke_n_sessions_and_presets_lose_label(")
            && body.contains("tr.invoke_n_presets("), "{body}");
        let slint = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/main.slint")).unwrap();
        for words in [
            "@tr(\"{n} session will lose the label.\" | \"{n} sessions will lose the label.\" % n)",
            "@tr(\"{n} session and {0} will lose the label.\" | \"{n} sessions and {0} will lose the label.\" % n, presets)",
            "@tr(\"{n} preset will lose the label.\" | \"{n} presets will lose the label.\" % n)",
            "@tr(\"{n} preset\" | \"{n} presets\" % n)",
        ] {
            assert!(slint.contains(words), "{words}");
        }
        assert!(!slint.contains("un-labelled"), "the old sentence is gone");
    }

    #[test]
    fn a_failed_keep_both_says_so() {
        // #426: a failed "Keep both" brought the same dialog straight back.
        let code = ui_code();
        let keep = handler(&code, "conflict_keep_tap");
        assert!(keep.contains("write_ok(&ui, \"label.conflict\", lock_db().map(|db| db.dismiss_label_conflict(&uuid)))"), "{keep}");
        let asked = keep.find("check_label_conflicts(&ui, &slot);").expect("the next duplicate");
        assert!(keep[..asked].contains("if write_ok("), "asked again only after a saved answer");
        assert!(!keep.contains("dismiss FAILED"), "not only logged");
    }

    #[test]
    fn a_failed_goal_save_says_so() {
        // #427: a failed goal write only logged; Preferences kept the new goal.
        let code = ui_code();
        let goal = handler(&code, "goal_committed");
        assert!(goal.contains("setting_saved(&ui, \"goal.write\", lock_db().map(|db| meditate_core::goal::write_daily_goal_mins(&db, mins)))"), "{goal}");
        assert!(ui_fn(&code, "fn reload_setup(").contains("load_prefs(ui);") && ui_fn(&code, "fn load_prefs(").contains("set_prefs_goal_mins("),
            "springs back to the stored goal");
    }

    #[test]
    fn the_name_dialog_import_says_why_it_cannot_start() {
        // The source, the app and its folder missing returned in silence
        // and dropped the picked file.
        let code = ui_code();
        let confirm = handler(&code, "name_dialog_confirm");
        let arm = &confirm[confirm.find("// Kick off the Kotlin transcode worker").unwrap()..];
        assert!(!arm.contains("guided_import_src.borrow_mut().take() else { return; }"), "{arm}");
        let failed = arm.find("invoke_audio_import_failed()").expect("one failure message");
        assert!(arm[..failed].contains("android_app()") && arm[..failed].contains("meditate_dir()"), "each missing piece reaches it");
        let taken = arm.find("guided_import_src.borrow_mut().take();").expect("taken once it started");
        assert!(failed < taken, "kept for another try until then");
        assert!(arm[..failed].contains("meditate_core::log(\"guided.import\""), "Diagnostics says which piece was missing");
    }

    #[test]
    fn a_new_bell_with_a_changed_volume_is_saved_once() {
        // #422: a new bell is one write with its volume, so a failure
        // can't leave a bell behind that a second Save adds again.
        let code = ui_code();
        let save = handler(&code, "interval_editor_save");
        assert_eq!(save.matches("insert_interval_bell(").count(), 1, "one insert");
        let bell = &save[save.find("meditate_core::IntervalBell {").expect("one bell from the editor")..];
        let bell = &bell[..bell.find("..original").unwrap()];
        assert!(bell.contains("volume,"), "the editor's volume goes into it");
        assert!(!save.contains("find_interval_bell_by_id"), "no look-up after it");
        assert!(!save.contains("update_interval_bell("), "no second write");
    }

    #[test]
    fn failed_dialog_writes_say_so_and_close() {
        // #80: a write that fails says so, offers no Undo, and leaves
        // the dialog usable for the next try.
        let code = ui_code();
        for (name, check) in [
            ("override_preset_confirm", "write_ok("),
            ("delete_preset_confirm", "delete_ok("),
            ("guided_manage_delete_tap", "delete_ok("),
            ("bell_delete_confirm", "delete_ok("),
            ("pattern_delete_confirm", "delete_ok("),
            ("guided_manage_star_tap", "write_ok("),
            ("vibration_editor_save", "write_ok("),
            ("interval_bell_toggled", "write_ok("),
            ("interval_bell_delete_confirm", "delete_ok("),
        ] {
            let h = handler(&code, name);
            let gate = h.find(check).unwrap_or_else(|| panic!("{name}: the result decides"));
            assert!(!h.contains(".borrow_mut().take()"), "{name}: the dialog's item stays for the next try");
            assert!(!h.contains("lock_db() else { return; }"), "{name}: no database is a failure too");
            if name == "vibration_editor_save" {
                // It stays open for a retry, under the snackbar.
                let failed = &h[h.find("failed =>").unwrap_or_else(|| panic!("{name}: a failure arm"))..];
                let arm = &failed[..failed.find("\n                    }").unwrap()];
                assert!(!arm.contains("close_modal(") && !arm.contains("_page(false)"), "{name}: stays open on failure");
            } else if let Some(close) = h.find("close_modal(") {
                assert!(close < gate, "{name}: the dialog closes on failure too");
            }
            if let Some(deleted) = h.find("invoke_deleted(") {
                assert!(gate < deleted, "{name}: no 'deleted' with Undo before the delete landed");
            }
        }
        // A preset deleted meanwhile by a sync still closes its dialog.
        let h = handler(&code, "delete_preset_confirm");
        assert!(h.find("close_modal(").unwrap() < h.find("find_preset_by_uuid(").unwrap());
        // Every naming hands its write to the name dialog, which closes
        // on success only and otherwise keeps the name (#428).
        let h = handler(&code, "name_dialog_confirm");
        assert_eq!(h.matches("name_saved(&ui,").count(), 8, "six targets, the import's second store and Create with no setup");
        assert!(!h.contains("close_modal("), "the result decides");
        assert!(!h.contains("lock_db() else { return; }"), "no database is a failure too");
        let saved = ui_fn(&code, "fn name_saved(");
        assert!(saved.contains("if closed {\n        NAME_DIALOG.set(None);\n        close_modal(ui, Modal::Name);"));
        // Creates and imports check the opening name; only renames exempt it.
        let open = ui_fn(&code, "fn open_name_dialog(");
        assert!(open.contains("NameTarget::PresetCreate | NameTarget::LabelCreate | NameTarget::Import(_) => meditate_core::naming::NameField::new("));
        assert!(open.contains("NameTarget::PresetRename(_) | NameTarget::LabelRename(_) | NameTarget::GuidedRename(_) | NameTarget::BellRename(_) => {\n            meditate_core::naming::NameField::renaming("));
        // A Create with no setup to save fails out loud, not silently.
        let h = handler(&code, "name_dialog_confirm");
        assert!(h.contains("// No setup to save: fails like any write.\n                        name_saved(&ui, \"preset.save\", None);"));
        // The pattern editor gates Save, and a name taken meanwhile, through core's field.
        let gate = ui_fn(&code, "fn ve_recompute_save(");
        assert!(gate.contains("NameField::new(") && gate.contains("ve_show_name("));
        let h = handler(&code, "vibration_editor_save");
        assert!(h.contains("e.is_name_taken()") && h.contains(".confirm(\"vibration.editor\", Some(Err(e)))"));
    }

    #[test]
    fn a_failed_log_delete_keeps_its_row() {
        // #80: a session whose delete failed (or found no database)
        // stays in the Log and in Stats, and "Couldn't delete. Try again in a moment; if it keeps failing, free up storage." shows
        // once the snackbar is free, so a newer notice keeps its Undo.
        let code = ui_code();
        let at = code.find("fn commit_pending_deletes(").unwrap();
        let commit = &code[at..at + code[at..].find("\n}\n").unwrap()];
        assert!(!commit.contains("batch stays queued"), "no database counts as a failure");
        assert_eq!(commit.matches("delete_sessions(&ids)").count(), 1, "all in one write (#335)");
        assert!(!commit.contains("delete_sessions(&["), "no delete per row");
        assert!(commit.contains("if deleted {"), "only deleted rows leave the Log");
        assert!(commit.contains("show_notice_when_free(") && commit.contains("invoke_delete_failed()"));
        let when_free = ui_fn(&code, "fn wait_until_free(");
        assert!(when_free.contains("get_snackbar_visible()"), "waits while another notice shows");
    }

    #[test]
    fn saving_or_undoing_a_session_refreshes_the_streak() {
        // #78: the Timer page's streak line (set by refresh_stats)
        // follows a saved, edited or undone session at once.
        let code = ui_code();
        let follows = |part: &str, reset: &str, what: &str| {
            let at = part.find(reset).unwrap_or_else(|| panic!("{what}: no Log reset"));
            assert!(part[at + reset.len()..].trim_start().starts_with("refresh_stats(&ui);"), "{what}");
        };
        let reset = "reset_log_feed(&ui);";
        follows(handler(&code, "save_tap"), reset, "Save");
        // The Log's own dialog keeps the loaded pages (#334).
        let reread = "reload_log_feed(&ui, (loaded as u32).max(meditate_core::db::LOG_PAGE_SIZE));";
        follows(handler(&code, "edit_save_tap"), reread, "Edit");
        let undo = handler(&code, "snackbar_action_tap");
        let recovery = &undo[undo.find("U::Recovery(").unwrap()..];
        follows(&recovery[..recovery[1..].find("U::").unwrap()], reset, "Recovery Undo");
    }

    #[test]
    fn label_and_sound_renames_reach_widget_and_bell_list() {
        // #84: a renamed label shows its new name in the preset list
        // and on the widget; a renamed or deleted sound in the
        // Interval Bells list.
        let code = ui_code();
        let at = code.find("fn refresh_after_label_change(").unwrap();
        let labels = &code[at..at + code[at..].find("\n}\n").unwrap()];
        assert!(labels.contains("presets_changed(ui, mode);"));
        for name in ["name_dialog_confirm", "bell_delete_confirm"] {
            assert!(handler(&code, name).contains("bell_names_changed(&ui);"), "{name}");
        }
        let names = ui_fn(&code, "fn bell_names_changed(");
        for call in ["populate_interval_bells(ui);", "refresh_bell_rows(ui);", "ui.set_ie_sound_name("] {
            assert!(names.contains(call), "{call}");
        }
    }

    #[test]
    fn interval_bell_rows_say_when_a_sound_is_missing() {
        // #408: a gone sound reads "Missing", as every other bell row;
        // the library is read once, not once per bell.
        let code = ui_code();
        let body = ui_fn(&code, "fn populate_interval_bells(");
        assert!(body.contains("resolved_name_text(ui, meditate_core::bells::sound_name("), "names through core");
        assert_eq!(body.matches("list_bell_sounds()").count(), 1, "one library read");
        assert!(!body.find(".map(|b| {").is_some_and(|m| body[m..].contains("list_bell_sounds()")), "not per bell");
    }

    #[test]
    fn interval_bell_rows_name_their_volume() {
        // #28: bells alike but for the volume told apart, "Kansho · 80%".
        let code = ui_code();
        let body = ui_fn(&code, "fn populate_interval_bells(");
        assert!(body.contains("invoke_percent(") && body.contains(r#"format!("{sound} · {}","#), "sound, then the translated volume");
        // A number keeps what follows on one line: "80 %", "+5 Sek.".
        assert!(body.contains("keep_numbers_with_units(&volume)") && body.contains("keep_numbers_with_units(&render_bell_title("), "line and title");
        let slint = slint_code();
        assert!(slint.contains("subtitle: item.subtitle;"), "the row shows the whole line");
    }

    #[test]
    fn preset_subtitles_keep_numbers_with_their_units() {
        // #28: "10 Min." and "3 Glocken" never split; label names stay as written.
        let code = ui_code();
        let body = ui_fn(&code, "fn preset_subtitle(");
        assert!(body.contains("keep_numbers_with_units(&tr.invoke_n_min(") && body.contains("keep_numbers_with_units(&tr.invoke_n_bells("));
        assert!(body.contains("PresetSubtitlePart::Breath(text) | PresetSubtitlePart::Label(text) => text,"));
    }

    #[test]
    fn a_pull_follows_the_guided_file_and_refills_choosers() {
        // #124: after a sync, the selected guided file is renamed or
        // cleared (only on Setup, not under a running page), and an open
        // bell or pattern chooser drops what another device deleted.
        let code = ui_code();
        let tick = &code[code.find("timer.start(slint::TimerMode::Repeated, TICK,").expect("tick loop")..];
        let pull = &tick[tick.find("refresh_after_pull(").unwrap()..];
        let pull = &pull[..pull.find("// Test-connection outcome").unwrap()];
        assert!(pull.contains("guided_follow_due.set(true)") && pull.contains("if guided_follow_due.get() && state.borrow().is_idle()") && pull.contains("follow_guided_sel(&ui, &guided_sel)"), "a pull during a session is followed once idle");
        assert!(ui_fn(&code, "fn refresh_after_pull(").contains("bell_names_changed(ui);"), "the choosers refill");
        let names = ui_fn(&code, "fn bell_names_changed(");
        let refill = ui_fn(&code, "fn refill_bell_chooser(");
        assert!(refill.contains("chooser_cue(ui, target)") && ui_fn(&code, "fn chooser_cue(").contains("ui.get_ie_sound_uuid()") && refill.contains("populate_bell_chooser(ui, &sound, target)"), "keeps its list and ticks the bell's own sound");
        assert!(ui_fn(&code, "fn open_bell_chooser(").contains("if refill_bell_chooser(ui) {"), "opening fills the same way, for the new target");
        assert!(names.contains("refill_bell_chooser(ui);"));
        let import = ui_fn(&code, "fn finish_import(");
        assert!(import.contains("refill_bell_chooser(ui);") && import.contains("import_bell_sound(uuid, name, dest, mime, BELL_CHOOSER_TARGET.get().category())"), "an import lands in the open chooser's list");
        assert!(names.contains("refill_pattern_chooser(ui);"));
        let at = code.find("fn follow_guided_sel(").expect("one rule for rename and delete");
        let follow = &code[at..at + code[at..].find("\n}\n").unwrap()];
        assert!(follow.contains("show_guided_sel(ui"));
        assert!(follow.contains(".follow(&db, &dir)"), "the rule lives in core");
        // Manage Files' own rename and delete use the same rule.
        assert!(handler(&code, "guided_manage_delete_tap").contains("follow_guided_sel(&ui, &guided_sel)"));
        assert!(handler(&code, "name_dialog_confirm").contains("follow_guided_sel(&ui, &guided_sel)"));
    }

    #[test]
    fn undo_of_a_deleted_guided_file_reselects_it() {
        let code = ui_code();
        let undo = handler(&code, "snackbar_action_tap");
        let branch = &undo[undo.find("U::GuidedDelete(").unwrap()..];
        assert!(branch[..branch[1..].find("U::").unwrap()].contains("follow_guided_sel(&ui, &guided_sel)"));
    }

    #[test]
    fn the_box_breath_counter_reads_the_running_session() {
        // #136: Pause and Resume rebuilt the counter's target from
        // Setup, which a sync may have changed mid-session.
        let code = ui_code();
        assert!(!code.contains("bb_target_secs"), "no copy of the target outside the session");
        let at = code.find("session.box_breath_phase_info(now)").unwrap();
        assert!(code[at..at + 600].contains("session.completion_duration_secs()"));
    }

    /// Back copied most pages' close and the copies drifted (#417);
    /// a new page had to be added to Back and to the widget start's
    /// list by hand (#404, bug-audit #9).
    #[test]
    fn back_runs_each_pages_own_close() {
        let code = ui_code();
        let back = handler(&code, "back_pressed");
        assert!(back.contains("if let Some(page) = PAGES.with_borrow(app::PageStack::top) {\n                back_page(&ui, page);"), "Back closes the top page");
        assert!(!back.contains("_page() {"), "no page list in Back");
        let close = ui_fn(&code, "fn back_page(");
        for (page, call) in [
            ("Labels", "ui.invoke_labels_back()"),
            ("EditSession", "ui.invoke_edit_cancel_tap()"),
            ("Diag", "ui.invoke_diag_back()"),
            ("Preferences", "ui.invoke_preferences_back()"),
            ("GuidedManage", "ui.invoke_guided_manage_back()"),
            ("Local", "ui.invoke_local_back()"),
            ("PresetChooser", "ui.invoke_preset_chooser_back()"),
            ("BellChooser", "ui.invoke_bell_chooser_back()"),
            ("PatternChooser", "ui.invoke_pattern_chooser_back()"),
            ("VibrationEditor", "ui.invoke_vibration_editor_cancel()"),
            ("IntervalEditor", "ui.invoke_interval_editor_cancel()"),
            ("IntervalBells", "ui.invoke_interval_bells_back()"),
        ] {
            assert!(close.contains(&format!("Page::{page} => {call},")), "{page}");
        }
        assert!(close.contains("Page::Session | Page::Bells => close_page(ui, page),"));
        // Exhaustive matches: a new page fails to build until it is named.
        let flags = ui_fn(&code, "fn set_page_flag(");
        assert!(!close.contains("_ =>") && !flags.contains("_ =>"));
        // Only the stack sets a page's flag, in Rust and in Slint.
        let outside = code.replace(flags, "");
        assert!(!outside.contains("_page(true)") && !outside.contains("_page(false)"), "pages open and close through the stack");
        let slint = slint_code();
        assert!(!slint.contains("-page = true") && !slint.contains("-page = false"));
        assert!(!slint.contains("in-out property <bool> session-page") && !slint.contains("in-out property <bool> bells-page") && !slint.contains("in-out property <bool> interval-bells-page"));
        // The vibration editor's Cancel stops every preview, as every close does.
        assert!(handler(&code, "vibration_editor_cancel").contains("close_page(&ui, Page::VibrationEditor);"));
        assert!(ui_fn(&code, "fn close_page(").contains("stop_all_previews(ui);"));
    }

    /// A closed page kept its focused field: the cursor handle and
    /// the cut/copy/paste bar floated over the next page, and each
    /// page let go its own way (#460).
    #[test]
    fn every_page_close_lets_go_of_focus() {
        let slint = slint_code();
        assert!(slint.contains("public function let-go() {\n        root-focus.focus();\n    }"));
        assert!(!component(&slint, "NoteField").contains("release()"));
        for gone in ["-note.release()", "release-interval-editor-inputs", "release-vibration-editor-inputs", "changed preferences-page", "release-note()"] {
            assert!(!slint.contains(gone), "{gone}");
        }
        let code = ui_code();
        // Closing all goes through `close_page` (`a_widget_start_closes_every_open_page`).
        for f in ["fn open_page(", "fn close_page("] {
            assert!(ui_fn(&code, f).contains("ui.invoke_let_go();"), "{f}");
        }
        // Popups over Edit Session and the running page's buttons let go first;
        // the pickers right after showing (`back_closes_an_open_picker`).
        assert!(slint.contains("tapped => { root.let-go(); root.duration-tap(); }"));
        assert!(slint.contains("tapped(kind) => { root.let-go(); root.end-button-tap(kind); }"));
        // A tap beside a field takes no focus by itself: Edit Session, the
        // running page, the interval editor and the vibration editor (its
        // form and its plot) let go on a background tap.
        assert_eq!(slint.matches("clicked => { root.let-go(); }").count(), 5);
        let changed = slint.find("changed running-page => {").unwrap();
        assert!(slint[changed..changed + 120].contains("root.let-go();"), "the running page lets go when it closes");
    }

    /// Every closed page was walked on every frame of a session (#464).
    #[test]
    fn closed_pages_are_not_drawn() {
        let slint = slint_code();
        assert_eq!(slint.matches("x: parent.width - root.").count(), 16, "sixteen slide-in pages");
        let mut at = 0;
        while let Some(i) = slint[at..].find("x: parent.width - root.") {
            at += i + 1;
            let off = &slint[at + 22..];
            let off = &off[..off.find(';').unwrap()];
            let el = element(&slint, at).1;
            // Edit Session and the running screen name their drawn state.
            let el = match off {
                "edit-session-offset" if el.contains("visible: root.edit-session-drawn;") => slint.as_str(),
                "screen-offset" if el.contains("visible: root.running-drawn;") => slint.as_str(),
                _ => el,
            };
            assert!(el.contains(&format!("root.{off} > 0px;")), "{off} draws only while open");
        }
    }

    /// The bars vanished at once while Edit Session slid in and painted
    /// over it while it slid out (#472); the running screen did the same.
    #[test]
    fn full_screen_pages_cover_the_bars() {
        let slint = slint_code();
        let app_bar = slint.find("height: root.status-bar-inset + root.header-bar-height;").unwrap();
        let nav = slint.find("height: root.nav-bar-height + root.bottom-bar-inset;").unwrap();
        let edit = slint.find("x: parent.width - root.edit-session-offset;").unwrap();
        let run = slint.find("x: parent.width - root.screen-offset;").unwrap();
        assert!(app_bar < edit && nav < edit && nav < run, "declared under both");
        // Hidden only once a page lies fully over them, never while it slides.
        for bar in [app_bar, nav] {
            let head = &slint[element(&slint, bar).0..bar];
            assert_eq!(head.matches("visible:").count(), 1);
            assert!(head.contains("visible: !root.bars-covered;"));
        }
        assert!(slint.contains("property <bool> bars-covered: (root.edit-session-drawn && root.edit-session-offset >= root.width)\n        || (root.running-drawn && root.screen-offset >= root.width);"));
        // Each page is drawn on its own tab only: a Guided session that
        // starts late on the Log tab must not leave the Log dead.
        assert!(slint.contains("property <bool> edit-session-drawn: root.nav-page == 2 && root.edit-session-offset > 0px;"));
        assert!(slint.contains("property <bool> running-drawn: root.nav-page == 0 && root.screen-offset > 0px;"));
        // While either is drawn, the uncovered part of the bars takes no tap
        // (a tab switch hid the page still opening).
        let block = slint.find("if root.edit-session-drawn : TouchArea {}").expect("the bars are blocked");
        assert!(nav < block && block < edit);
        // The running screen also slides over a start bar's page.
        let block = slint.find("if root.running-drawn : TouchArea {}").expect("start bars are blocked");
        let ib = slint.find("x: parent.width - root.interval-bells-offset;").unwrap();
        assert!(nav < block && ib < block && block < run);
    }

    /// A session bell's vibration waits for its sound: with a lead-in
    /// the bell rings late by the wait the player returns. Every bell
    /// and preview passes the lead-in samples (empty while it is off).
    #[test]
    fn a_bell_vibrates_when_its_sound_starts() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lib = ui_code();
        assert!(lib.contains("let wait = if cue.signal_mode.includes_sound() {"));
        assert!(lib.contains("audio::play_bell(app, app::bell_channel_slot(*channel), &path, &bell_levels(cue.volume), &lead_in())"));
        assert!(lib.contains("slint::Timer::single_shot(Duration::from_millis(wait as u64), move || {"));
        // A Stop meanwhile drops the waiting buzz.
        assert!(lib.contains("if SIGNAL_GEN.get() == generation {\n                    vibrate_pattern(app, p.shape());"));
        assert!(lib.contains("if matches!(effect, Effect::StopActiveSignals) {\n            SIGNAL_GEN.set(SIGNAL_GEN.get().wrapping_add(1));"));
        assert_eq!(lib.matches("audio::play(app, ").count(), lib.matches(", &lead_in())").count() - 1, "every preview passes the lead-in");
        let lead = ui_fn(&lib, "fn lead_in() -> Rc<Vec<i16>> {");
        // The database is free again before the samples are made; the
        // switch and length are read every bell, the samples built once
        // per length (as Linux caches one WAV per length).
        assert!(lead.contains("let ms = lock_db().and_then(|db| meditate_core::settings_keys::bluetooth_wake_lead_in(&db).ok().flatten());"));
        assert!(lead.contains("let Some(ms) = ms else { return Rc::default() };"));
        assert!(lead.contains("if *at != ms {\n            *samples = Rc::new(meditate_core::lead_in::samples(ms, meditate_core::lead_in::RATE));"));
        let kotlin = std::fs::read_to_string(root.join("kotlin/MeditateAudio.kt")).unwrap();
        // Kotlin plays the samples at core's rate (`alarm_volume::native::lead_rate`).
        assert!(kotlin.contains("private val LEAD_RATE by lazy { leadRate() }"));
    }

    /// The player stops a preview when headphones are plugged in or
    /// pulled; its pill must not keep showing Stop until the sound's
    /// length runs out. Both pills ask the player every 250 ms.
    #[test]
    fn a_preview_cut_short_shows_play_again() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let kotlin = std::fs::read_to_string(root.join("kotlin/MeditateAudio.kt")).unwrap();
        assert!(kotlin.contains("fun previewPlaying(): Boolean = synchronized(lock) { PREVIEW in slots.values }"));
        let lib = std::fs::read_to_string(root.join("src/ui.rs")).unwrap();
        let ends = &lib[lib.find("fn when_preview_ends(left_ms: i64, done: impl FnOnce() + 'static) {").unwrap()..];
        let ends = &ends[..ends.find("\n}\n").unwrap()];
        assert!(ends.contains("const POLL_MS: i64 = 250;"));
        // Asked until it stops, also past its length (a late lead-in);
        // the length bounds it only when the player can't be asked.
        assert!(ends.contains("Some(true) => when_preview_ends(left, done),"));
        assert!(ends.contains("None if left > 0 => when_preview_ends(left, done),"));
        // A second release rings again, never the toggle's Stop.
        let volume = ui_fn(&lib, "fn play_volume_preview(");
        assert!(volume.contains("stop_volume_preview(ui);\n    toggle_preview(ui, PreviewKind::Volume(slot, volume), sound);"));
        // The Volume row and the sound chooser ask the player; only a
        // vibration, with no player to ask, waits out its length.
        let when = &lib[lib.find("    fn when_ends(").unwrap()..];
        let when = &when[..when.find("\n    }\n").unwrap()];
        assert!(when.contains("if self.on_motor() {\n            slint::Timer::single_shot(Duration::from_millis(ms as u64), done);\n        } else {\n            when_preview_ends(ms, done);"));
        assert!(lib.contains("matches!(self, Self::Pattern | Self::Editor)"));
    }

    /// A Volume-row bell whose sound can't play (its file hasn't
    /// arrived) left the row on Play without a word.
    #[test]
    fn a_volume_preview_that_cannot_play_says_so() {
        // The Volume row runs the toggles' start, whose failure says so
        // before any Stop shows (`a_preview_that_cannot_play_says_so`).
        let code = ui_code();
        assert!(ui_fn(&code, "fn play_volume_preview(").contains("toggle_preview(ui, PreviewKind::Volume(slot, volume), sound);"));
        assert!(code.contains("Self::Volume(slot, _) => ui.set_volume_previewing(if id.is_empty() { VolumeSlot::None } else { slot }),"));
    }

    /// Previews on one output cut each other: the editor's Preview cut a
    /// chooser row's buzz, and that row kept showing Stop until its
    /// length ran out. The sound chooser and the Volume row share the
    /// speaker the same way.
    #[test]
    fn previews_on_one_output_stop_each_other() {
        let code = ui_code();
        let toggle = ui_fn(&code, "fn toggle_preview(");
        let start = &toggle[toggle.find("PreviewAction::StopAndStart { id, generation } => {").unwrap()..toggle.find("let ms = match kind.play(").unwrap()];
        assert!(start.contains("for other in PreviewKind::all() {\n                if other.on_motor() == kind.on_motor() && std::mem::discriminant(&other) != std::mem::discriminant(&kind) {\n                    stop_preview(ui, other, None);"));
        assert!(code.contains("matches!(self, Self::Pattern | Self::Editor)"));
        assert!(code.contains("[Self::Bell, Self::Pattern, Self::Editor, Self::volume()]"));
    }

    #[test]
    fn a_preview_that_cannot_play_says_so() {
        // #141: a sound whose file hasn't arrived showed "Stop" in silence.
        let code = ui_code();
        for (name, kind) in [("bell_preview_toggle", "Bell"), ("pattern_preview_toggle", "Pattern"), ("vibration_editor_preview_toggle", "Editor")] {
            assert!(handler(&code, name).contains(&format!("toggle_preview(&ui, PreviewKind::{kind}, ")), "{name}");
        }
        let toggle = ui_fn(&code, "fn toggle_preview(");
        let gate = toggle.find("Err(why) => {").expect("checks that it plays");
        let failed = &toggle[gate..toggle.find("kind.show(ui, &id);").unwrap()];
        assert!(failed.contains("stop_preview(ui, kind, None);"));
        assert!(failed.contains("show_failure(ui, why);") && failed.contains("return;"));
        let play = ui_fn(&code, "fn play(self, ui: &MainWindow, app: &slint::android::AndroidApp, id: &str)");
        assert!(play.contains("if ms > 0 { Ok(ms) } else { Err(Some(tr.invoke_playback_failed())) }"), "a sound that doesn't play");
        // A pattern gone (deleted by a sync) plays nothing.
        assert!(play.contains("Some(None) => Err(Some(tr.invoke_pattern_plays_nothing())),"));
        // The editor plays its shape as it stands, no throwaway pattern (#369).
        assert!(play.contains("Self::Editor => ve_with_shape(ui, motor),"));
        // So does one with nothing to buzz (no points, from a sync or an
        // import), and a phone that didn't buzz (no vibrator, #552).
        assert!(ui_fn(&code, "fn vibrate_pattern(").contains("if !haptics::vibrate_waveform(app, &meditate_core::vibration::build_master_envelope(shape, meditate_core::vibration::MotorProfile::Plain), "));
        let haptics = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/haptics.rs")).unwrap();
        assert!(haptics.contains("if segments.is_empty() {\n        return false;\n    }") && haptics.contains(".unwrap_or(false)"));
        let kt = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("kotlin/MeditateHaptics.kt")).unwrap();
        let wave = &kt[kt.find("fun vibrateWaveform(").unwrap()..];
        let wave = &wave[..wave.find("\n    }\n").unwrap()];
        assert!(wave.contains("): Boolean {") && wave.contains("hasVibrator()) {") && wave.matches("return false").count() == 3, "{wave}");
    }

    #[test]
    fn a_failed_setting_says_so_and_springs_back() {
        // #191: a setting that fails to save says "Couldn't save. Try again in a moment; if it keeps failing, free up storage." and the
        // page shows the saved value again, on the next turn.
        let code = ui_code();
        let fn_body = |sig: &str| {
            let at = code.find(sig).unwrap_or_else(|| panic!("missing {sig}"));
            &code[at..at + code[at..].find("\n}\n").unwrap()]
        };
        let saved = fn_body("fn setting_saved<");
        let failed = saved.find("write_ok(ui, tag, res)").expect("the failure message");
        let later = saved.find("Timer::single_shot").expect("reload on the next turn");
        assert!(failed < later && saved[later..].contains("reload_setup("));
        let reload = fn_body("fn reload_setup(");
        for f in ["load_setup_for_mode(", "refresh_bell_rows("] {
            assert!(reload.contains(f), "{f}");
        }
        assert!(fn_body("fn refresh_bell_rows(").contains("refresh_boxbreath_cues(ui);"), "the cues with the bells");
        for helper in [
            "fn write_label_active_for_mode(", "fn write_label_uuid_for_mode(",
            "fn write_signal_mode_for_mode(", "fn write_breathing(",
            "fn write_timer_session_secs(", "fn write_setting(", "fn write_slot(",
        ] {
            let body = fn_body(helper);
            assert!(body.contains("ui: &MainWindow"), "{helper} has the window");
            assert!(body.contains("setting_saved("), "{helper} says so");
        }
        assert!(!code.contains("write FAILED"), "a setting failure only logged");
        for dropped in [
            "let _ = meditate_core::labels::persist_", "let _ = db.update_preset_starred(",
            "let _ = db.set_setting(", "let _ = db.set_box_breath_phase(", "let _ = db.edit_box_breath_phase(",
        ] {
            assert!(!code.contains(dropped), "{dropped}");
        }
        // A volume that didn't save plays no preview.
        let volume = handler(&code, "bell_volume_released");
        let write = volume.find("edit_slot_bell(").unwrap();
        assert!(volume[..write].contains("setting_saved(") || volume[write..].contains("setting_saved("));
        assert!(volume.find("setting_saved(").unwrap() < volume.find("play_volume_preview(").unwrap());
        // The accent springs back without being applied.
        let accent = handler(&code, "accent_picked");
        let saved = accent.find("if !write_setting(&ui, meditate_core::settings_keys::ANDROID_ACCENT_KEY").expect("accent checks the save");
        assert!(saved < accent.find("apply_accent(").unwrap());
    }

    #[test]
    fn the_layout_uses_only_material_roles() {
        // A fixed or darkened colour ignores the accent and the system
        // colours. Exempt: the black running screen, and the white wand
        // on the System circle (which shows the system primary).
        let layout = slint_code();
        let lines: Vec<&str> = layout.lines().collect();
        let running = lines.iter().position(|l| l.contains("// ── Running screen")).unwrap();
        let log_page = lines.iter().position(|l| l.contains("// ── Duration dialog")).unwrap();
        for (n, line) in lines.iter().enumerate() {
            let code = line.split("//").next().unwrap();
            for off_role in [".darker(", ".brighter(", ".transparentize(", "rgb(", "rgba(", "hsv(", "hsl(", "oklch(", "Colors."] {
                assert!(!code.contains(off_role), "main.slint:{} uses {off_role}", n + 1);
            }
            let hex = code.match_indices('#').any(|(i, _)| {
                let digits = code[i + 1..].bytes().take_while(u8::is_ascii_hexdigit).count();
                digits >= 3 && !code[i + 1 + digits..].starts_with(char::is_alphanumeric)
            });
            let value = code.split_once(':').map_or("", |(_, v)| v);
            let named = value
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
                .any(|w| ["white", "black", "gray", "grey", "red", "green", "blue", "yellow", "orange", "pink", "purple"].contains(&w));
            let wand = code.trim() == "colorize: #ffffff;" && lines[n.saturating_sub(3)..n].iter().any(|l| l.contains("auto_fix.svg"));
            assert!(!(hex || named) || (running..log_page).contains(&n) || wand, "main.slint:{} has a fixed colour", n + 1);
        }
    }

    #[test]
    fn the_session_screen_takes_the_dark_roles() {
        // The session screen is black while "Black Session Screen" is on,
        // so the light theme's roles there would be dark on black (#15);
        // off, it takes the current theme (#27). Every colour there goes
        // through that one switch.
        let layout = slint_code();
        let running = &layout[layout.find("// ── Running screen").unwrap()..layout.find("// ── Duration dialog").unwrap()];
        let buttons = component(&layout, "EndButtonView");
        let ring = component(&layout, "BellRingView");
        // A bare WrapButton there would take the current theme's defaults.
        assert!(!running.contains("WrapButton {"), "use EndButtonView on the session screen");
        assert!(running.contains("property <bool> black: root.prefs-black-session;"), "the canvas reads the switch");
        let colour = |l: &str| l.contains("MaterialPalette.") || l.match_indices('#').any(|(at, _)| l[at + 1..].chars().take(6).all(|c| c.is_ascii_hexdigit()) && l[at + 1..].len() >= 6);
        for line in running.lines().filter(|l| colour(l) && !l.contains("property <color> dot-body: #ffffff;")) {
            assert!(line.contains("self.black ?"), "a session-screen colour without the switch: {line}");
        }
        for line in ring.lines().chain(buttons.lines()) {
            assert!(!colour(line), "the ring and the buttons take their colours from the canvas: {line}");
        }
        assert!(ring.contains("in property <color> accent;"), "{ring}");
        assert!(running.contains("accent: running-canvas.accent;"), "the ring gets the canvas accent");
        assert!(buttons.contains("in property <bool> dark;") && buttons.contains("dark: root.dark;"), "EndButtonView passes its dark switch on");
        assert_eq!(running.matches("dark: running-canvas.black;").count(), 3, "both button rows and the note field");
        assert!(!running.contains("dark: true"), "a fixed dark switch on the session screen");
        for name in ["WrapButton", "NoteField"] {
            // Exempt: Discard's red, GTK's mid red on purpose (destructive_buttons_are_red).
            for line in component(&layout, name).lines().filter(|l| l.contains("MaterialPalette.") && !l.contains("state-layer") && !l.contains("property <color> error:")) {
                assert!(line.contains("root.dark ? MaterialPalette.schemes.dark."), "{name} draws without its dark switch: {line}");
            }
        }
    }

    #[test]
    fn destructive_buttons_are_red() {
        // GTK marks these destructive-action / Destructive; they throw data away.
        let layout = slint_code();
        let mut dialogs = 0;
        for (at, _) in layout.match_indices("ConfirmDialog {") {
            let body = &layout[at..at + layout[at..].find("\n    }\n").unwrap()];
            let text = ["Delete", "Delete All", "Discard", "Wipe Local Data"].iter().find(|t| body.contains(&format!("confirm-text: @tr(\"{t}\");")));
            if let Some(text) = text {
                assert!(body.contains("destructive: true;"), "the {text} dialog is not red");
                dialogs += 1;
            }
        }
        assert_eq!(dialogs, 8);
        let dialog = component(&layout, "ConfirmDialog");
        assert_eq!(dialog.matches("destructive: root.destructive;").count(), 2, "both confirm buttons follow the dialog");
        assert!(component(&layout, "ConfirmButton").contains("root.destructive ? MaterialPalette.error : MaterialPalette.primary"));
        let wipe = "ConfirmButton {\n                    text: @tr(\"Wipe Local\");\n                    destructive: true;";
        assert!(layout.contains(wipe), "Wipe Local is not red");
        // Discard on the session screen: the laptop's filled red pill.
        let end = component(&layout, "EndButtonView");
        assert!(end.contains("destructive: root.kind == EndKind.discard;") && !end.contains("outline:"), "{end}");
        let wrap = component(&layout, "WrapButton");
        // GTK's flat destructive pill: red text on a 15 % tint of the same red.
        assert!(wrap.contains("property <color> error: MaterialPalette.schemes.light.error;"), "{wrap}");
        assert!(wrap.contains("root.destructive ? root.error.with-alpha("), "{wrap}");
        assert!(wrap.contains("color: root.destructive ? root.error :"), "{wrap}");
    }

    #[test]
    fn the_window_background_is_the_surface_role() {
        // Without its own background the window shows Slint's fixed
        // #fafafa behind every page that doesn't paint one.
        let layout = slint_code();
        let window = &layout[layout.find("export component MainWindow inherits Window {").unwrap()..];
        let own = &window[..window.find("\n\n").unwrap()];
        // Slint picks the system bar symbols from it: black under the session screen (#15),
        // so the Timer page paints its own surface during the slide.
        assert!(layout.contains("    setup-page := Rectangle {\n        visible: root.nav-page == 0;\n        background: MaterialPalette.surface;"));
        assert!(own.contains("    background: root.screen-offset > root.width / 2 && root.nav-page == 0 ? running-canvas.background : MaterialPalette.surface;"), "{own}");
    }

    fn res(path: &str) -> String {
        std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("android/app/src/main/res").join(path)).unwrap()
    }

    #[test]
    fn the_lotus_parts_its_petals_with_gaps() {
        // A coloured line between the petals shows on every background
        // but its own; the themed icon reads only the shape and loses it.
        let lotus = res("drawable/ic_launcher_foreground.xml");
        assert_eq!(lotus.matches("android:fillColor").count(), 5, "{lotus}");
        // The base arc is the one stroke; any other would be a line on the petals.
        assert_eq!(lotus.matches("android:strokeColor").count(), 1, "{lotus}");
    }

    #[test]
    fn the_complete_notification_shows_the_lotus() {
        let kt = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("kotlin/MeditateSessionService.kt")).unwrap();
        assert_eq!(kt.matches(".setSmallIcon(R.drawable.ic_launcher_foreground)").count(), 2, "running and complete");
        assert!(!kt.contains("android.R."), "a system symbol in the service");
    }

    #[test]
    fn the_media_buttons_show_the_apps_own_symbols() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let kt = std::fs::read_to_string(root.join("kotlin/MeditateSessionService.kt")).unwrap();
        let body = kotlin_fn(&kt, "private fun buttonIcon(");
        assert!(!body.contains("android.R."), "a system symbol: {body}");
        for (code, drawable, svg) in [
            ("MEDIA_PAUSE", "ic_pause", "ui/assets/pause.svg"),
            ("MEDIA_RESUME", "ic_play", "ui/assets/play.svg"),
            ("MEDIA_SAVE", "ic_check", "material-1.0/ui/icons/check.svg"),
            ("MEDIA_ADD", "ic_add", "ui/assets/add.svg"),
            ("MEDIA_DISCARD", "ic_close", "material-1.0/ui/icons/close.svg"),
        ] {
            assert!(body.contains(&format!("{code} -> R.drawable.{drawable}")), "{code}: {body}");
            let svg = std::fs::read_to_string(root.join(svg)).unwrap();
            let glyph = svg.split(" d=\"").nth(1).unwrap().split('"').next().unwrap();
            let xml = res(&format!("drawable/{drawable}.xml"));
            assert!(xml.contains(&format!("android:pathData=\"{glyph}\"")), "{xml}");
            assert_eq!(xml.matches("<path").count(), 1, "{xml}");
            // The source's viewBox: same size, and a shift when it doesn't start at 0.
            let view: Vec<&str> = svg.split("viewBox=\"").nth(1).unwrap().split('"').next().unwrap().split(' ').collect();
            assert!(xml.contains(&format!("android:viewportWidth=\"{}\"", view[2])), "{xml}");
            assert!(xml.contains(&format!("android:viewportHeight=\"{}\"", view[3])), "{xml}");
            if view[1] != "0" {
                assert!(xml.contains(&format!("android:translateY=\"{}\"", view[1].trim_start_matches('-'))), "{xml}");
            }
        }
    }

    #[test]
    fn the_widget_app_image_takes_the_system_accent() {
        let icon = res("drawable/widget_app_icon.xml");
        assert!(icon.contains("android:startColor=\"@color/widget_icon_top\""), "{icon}");
        assert!(icon.contains("android:endColor=\"@color/widget_icon_bottom\""), "{icon}");
        let base = res("values/colors.xml");
        assert!(base.contains("<color name=\"widget_icon_top\">#5BA4E8</color>"), "{base}");
        assert!(base.contains("<color name=\"widget_icon_bottom\">#1A60BB</color>"), "{base}");
        let system = res("values-v31/colors.xml");
        assert!(system.contains("<color name=\"widget_icon_top\">@android:color/system_accent1_400</color>"), "{system}");
        assert!(system.contains("<color name=\"widget_icon_bottom\">@android:color/system_accent1_600</color>"), "{system}");
    }

    #[test]
    fn only_a_pick_writes_the_accent() {
        // A start that stored the accent it shows would sync `system`
        // from every 14+ phone over another device's pick.
        let code = ui_code();
        let picked = handler(&code, "accent_picked");
        let picked_at = code.find(picked).unwrap();
        let uses: Vec<_> = code.match_indices("settings_keys::ANDROID_ACCENT_KEY").collect();
        assert!(uses.len() >= 2, "the read and the pick");
        for (at, _) in uses {
            let in_pick = (picked_at..picked_at + picked.len()).contains(&at);
            assert!(in_pick || code[..at].ends_with("db.get_setting(meditate_core::"), "accent written at byte {at}");
        }
    }

    #[test]
    fn a_failed_preset_apply_is_not_written_twice() {
        // K3 #193: core applies a preset whole or not at all, so a
        // failure leaves the setup from before; writing it again could
        // fail on the same lock and leave half of it.
        let code = ui_code();
        let apply = ui_fn(&code, "fn apply_preset(");
        assert_eq!(apply.matches("apply(&db, ").count(), 1, "one apply");
        assert!(!apply.contains("snapshot_setup"), "nothing to put back");
        assert!(apply.contains("setting_saved("), "a failure says Save failed");
    }

    #[test]
    fn a_failed_guided_undo_is_offered_again() {
        // The audio stays until that offer ends, so the file isn't lost
        // to a sync holding the database.
        let code = ui_code();
        let undo = handler(&code, "snackbar_action_tap");
        let branch = &undo[undo.find("U::GuidedDelete(").unwrap()..];
        let branch = &branch[..branch[1..].find("U::").unwrap()];
        assert!(branch.contains("Some(app::PendingUndo::GuidedDelete(f))"), "the same Undo again");
        assert!(branch.contains("invoke_save_failed()"));
        // A name clash never clears up: no second offer.
        let clash = branch.find("DuplicateGuidedFile(").expect("a clash arm");
        assert!(clash < branch.find("Some(app::PendingUndo::GuidedDelete(f))").unwrap());
    }

    const LANGS: [&str; 9] = ["de", "es", "fr", "it", "nl", "pl", "pt_BR", "ru", "zh_CN"];

    fn po(lang: &str) -> String {
        std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("lang/{lang}/LC_MESSAGES/meditate-android.po"))).unwrap()
    }

    /// The nine catalogues, read once.
    fn pos() -> Vec<(&'static str, String)> {
        LANGS.iter().map(|lang| (*lang, po(lang))).collect()
    }

    /// The languages in which `id` is missing or empty.
    fn untranslated(pos: &[(&'static str, String)], id: &str) -> Vec<&'static str> {
        pos.iter()
            .filter(|(_, po)| !po.find(&format!("msgid \"{id}\"\nmsgstr \"")).is_some_and(|at| po[at..].lines().nth(1).is_some_and(|l| l != "msgstr \"\"")))
            .map(|(lang, _)| *lang)
            .collect()
    }

    /// The element opened by the `{` at or after `at`, braces balanced.
    fn block(slint: &str, at: usize) -> &str {
        let open = at + slint[at..].find('{').unwrap();
        let mut depth = 0;
        for (i, c) in slint[open..].char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return &slint[open..=open + i];
                    }
                }
                _ => {}
            }
        }
        &slint[open..]
    }

    /// One reveal: a header's body, a sound row, a stepper and the
    /// volume all slide open through `Reveal`, which measures what it
    /// holds; the volume's hand-summed height clipped a wrapped title.
    #[test]
    fn every_reveal_is_measured() {
        let slint = slint_code();
        let reveal = component(&slint, "Reveal");
        assert!(reveal.contains("animate reveal"));
        assert_eq!(slint.matches("animate reveal").count(), 1, "only Reveal animates");
        assert!(reveal.contains("preferred-height"), "measured by its content");
        assert!(!slint.contains("full-height"), "no hand-summed height");
        assert!(reveal.contains("visible: root.reveal > 0;"), "closed rows leave the accessibility tree");
        assert!(component(&slint, "RevealVolume").contains("WrapText {"), "the Volume title wraps");
        // A closing stepper lets go of its field: the keyboard went on typing into it.
        assert!(component(&slint, "RevealStepper").contains("changed shown => { if (!root.shown) { stepper.release(); } }"));
        for name in ["ExpanderRow", "ExpanderGroup", "RevealChooser", "RevealStepper", "RevealVolume"] {
            let c = component(&slint, name);
            assert!(c.contains("Reveal {") || c.contains("inherits Reveal"), "{name} uses Reveal");
        }
    }

    /// Material's Switch reports every change of `checked`, the app's own
    /// too: SwitchRow passes on only the tap, so no writer needs a guard
    /// against a reload or a dimmed row writing back.
    #[test]
    fn a_switch_reports_only_the_users_tap() {
        let slint = slint_code();
        let row = component(&slint, "SwitchRow");
        assert!(row.contains("checked <=> root.shown;"), "the Switch moves a private copy");
        let tap = row.find("checked-state-changed(value) => {").expect("the handler");
        let tap = block(row, tap);
        let user = tap.find("if value != root.checked {\n                        if root.enabled {").expect("only a change the app didn't make, on a row that takes taps");
        let set = tap.find("root.checked = value;").unwrap();
        let sent = tap.find("root.toggled(value);").unwrap();
        let back = tap.find("root.shown = root.checked;").expect("a reload inside the handler springs back");
        assert!(user < set && set < sent && sent < back);
        assert!(row.contains("changed checked => { root.shown = root.checked; }"), "the app's value shows");
        let code = ui_code();
        assert!(!code.contains("RELOADING"), "no writer guards against its own reload");
    }

    /// One header with a switch: every Switch sits in SwitchRow, which
    /// dims its title and subtitle when it can't be used; the Switch greys itself.
    #[test]
    fn one_switch_header() {
        let slint = slint_code();
        assert_eq!(slint.matches(" Switch {").count(), 1, "one Switch, in SwitchRow");
        let row = component(&slint, "SwitchRow");
        assert!(row.contains("MaterialPalette.disable-opacity") && row.contains("dim: root.dim;"));
        // Title and subtitle dim; the Switch takes no tap and greys itself
        // (Material's own disabled colours: a second dim nearly hid it).
        assert_eq!(component(&slint, "RowText").matches("opacity: root.dim;").count(), 2, "title and subtitle");
        assert!(!row.contains("opacity:"), "nothing dims the Switch a second time");
        assert!(row.contains("accessible-label: root.title;"), "a switch is named by its row");
        assert!(row.contains("enabled: root.enabled;"), "a greyed switch takes no tap");
        let group = component(&slint, "ExpanderGroup");
        assert!(block(group, group.find("SwitchRow {").unwrap()).contains("enabled: root.enabled;"));
        let end = slint.find("enabled: root.end-bell-sensitive;").expect("the End Bell greys");
        assert!(slint[..end].rfind("ExpanderGroup {").is_some_and(|g| end - g < 300));
        assert!(!slint.contains("0.38"), "no hand-typed disabled alpha");
        assert!(component(&slint, "ExpanderRow").contains("SwitchRow {"));
        let ib = block(&slint, slint.find("ib-row := SwitchRow {").expect("interval bells use SwitchRow"));
        assert!(ib.contains("enabled: item.sensitive;") && ib.contains("root.interval-bell-toggled("));
        assert!(!slint.contains("component CompactToggle"));
        assert!(component(&slint, "ModeToggle").contains("in property <bool> equal-width: true;"));
    }

    /// Every row that creates or imports something is one CreateRow:
    /// normal text, the plus symbol on the right, no "…" the phone's
    /// font lacks.
    #[test]
    fn every_create_row_is_one_row() {
        let slint = slint_code();
        let pos = pos();
        let row = component(&slint, "CreateRow");
        assert!(row.contains("inherits ListRow") && row.contains("tappable: true;") && row.contains("name: root.text;"));
        assert!(row.contains("assets/add.svg"));
        assert!(row.contains("color: MaterialPalette.on-surface;"), "the normal text colour");
        assert!(row.contains("accessible-role: none;"), "a screen reader reads it once");
        assert_eq!(slint.matches("CreateRow {").count(), 6);
        for id in ["Create interval bell", "Create new label", "Create pattern", "Import sound", "Create new preset", "Create new guided file"] {
            assert!(slint.contains(&format!("@tr(\"{id}\")")), "{id}");
            assert_eq!(untranslated(&pos, id), Vec::<&str>::new(), "{id}");
        }
        // No "…" in any text: the phone's font lacks it.
        for (at, _) in slint.match_indices("@tr(\"") {
            let end = at + slint[at..].find("\")").unwrap_or(0);
            assert!(!slint[at..end].contains('…'), "{}", &slint[at..end]);
        }
        for (lang, po) in &pos {
            for line in po.lines().filter(|l| !l.starts_with('#')) {
                assert!(!line.contains('…'), "{lang}: {line}");
            }
        }
        for (at, _) in slint.match_indices("text: \"+\";") {
            assert!(slint[..at].rfind("TonalButton {").is_some_and(|b| at - b < 80), "a \"+\" text outside a stepper");
        }
    }

    /// One row frame: a tappable row shades on hover and, for a screen
    /// reader, is a button named by its title whose action does what a tap
    /// does. The choosers of sounds, patterns and labels share LibraryRow;
    /// every list's Play, Edit and Delete are LibraryButtons.
    #[test]
    fn library_lists_share_one_row() {
        let slint = slint_code();
        let list_row = component(&slint, "ListRow");
        for part in ["if root.tappable : Rectangle {", "accessible-role: button;", "accessible-label: root.name;",
                     "accessible-checked: root.selected;", "accessible-action-default => { root.tapped(); }",
                     "enabled: root.tappable;"] {
            assert!(list_row.contains(part), "{part}");
        }
        assert_eq!(slint.matches("LibraryRow {").count(), 3);
        let lib = component(&slint, "LibraryRow");
        for part in ["tappable: true;", "name: root.title;", "checkable: true;", "selected: root.selected;", "visible: root.selected;"] {
            assert!(lib.contains(part), "{part}");
        }
        assert_eq!(slint.matches("LibraryButtons {").count(), 6, "three choosers, Manage Imports, Manage Presets, interval bells");
        assert!(!slint.contains("if item.selected"), "one fixed check slot");
        // The rows a tap picks outside the choosers.
        for tap in ["root.preset-row-tap(item.uuid)", "root.guided-file-tap(item.uuid)",
                    "root.preset-chooser-override(item.uuid, item.name)", "root.interval-bell-edit(item.uuid)",
                    "root.local-row-tap(row.is-folder, row.key)"] {
            let at = slint.find(&format!("tapped => {{ {tap}; }}")).unwrap_or_else(|| panic!("{tap}"));
            let row = block(&slint, slint[..at].rfind("Row {").unwrap());
            assert!(row.contains("tappable: true;") && row.contains("name: "), "{tap}: a named button");
        }
        assert!(slint.contains("selected: !item.missing && item.uuid == root.guided-selected-key;"), "the selected starred file");
    }

    /// The reorderable lists share one row and one drag pair.
    #[test]
    fn reorderable_lists_share_one_row() {
        let slint = slint_code();
        assert_eq!(slint.matches("ReorderRow {").count(), 4);
        assert_eq!(slint.matches("can-drop(").count(), 1, "only RowDrop decides a drop");
        let row = component(&slint, "ReorderRow");
        assert!(row.contains("moved(data) => { root.moved(Drag.key(data)); }") && row.contains("data: Drag.data(root.key);"));
        assert!(row.contains("opacity: root.drag-index == root.index ? 0.4 : 1.0;"));
        // Save Preset is its own list: no handle, no drop, a tap overrides.
        let save = block(&slint, slint.find("if root.preset-chooser-save-mode : VerticalLayout {").unwrap());
        assert!(!save.contains("ReorderRow") && save.contains("tappable: true;"));
        let drag = block(&slint, slint.find("export global Drag {").unwrap());
        assert!(drag.contains("pure callback data(string) -> data-transfer;") && drag.contains("pure callback key(data-transfer) -> string;"));
        assert!(ui_code().contains("ui.global::<Drag>().on_key("));
    }

    /// Every icon button, star and accent swatch carries a name.
    #[test]
    fn every_icon_button_has_a_name() {
        let slint = slint_code();
        for (at, _) in slint.match_indices("IconButton {") {
            if slint[..at].ends_with("component ") {
                continue;
            }
            assert!(block(&slint, at).contains("tooltip:"), "an unnamed IconButton at byte {at}");
        }
        assert!(!slint.contains("star-touch :="), "stars are IconButtons");
        assert!(component(&slint, "StarButton").contains("tooltip: root.starred ? @tr(\"Unstar\") : @tr(\"Star\");"));
        let names = block(&slint, slint.find("public pure function accent-name(").unwrap());
        for (key, _) in crate::theme::ACCENTS {
            assert!(names.contains(&format!("key == \"{key}\" ? @tr(\"{key}\")")), "{key} has a translated name");
        }
        let at = slint.find("root.accent-picked(i)").unwrap();
        let swatch = &slint[slint[..at].rfind("for c[i]").unwrap()..at];
        assert!(swatch.contains("accessible-role: button;") && swatch.contains("accessible-label: Tr.accent-name(c.key);"));
        let pos = pos();
        for id in ["Back", "Add Session", "Filter Sessions", "Main Menu", "System colours", "Blue", "Green", "Teal", "Purple", "Rose", "Amber"] {
            assert_eq!(untranslated(&pos, id), Vec::<&str>::new(), "{id}");
        }
    }

    /// The Local Folder scan's folder messages are in every catalogue.
    #[test]
    fn the_scan_messages_are_translated() {
        let pos = pos();
        assert_eq!(untranslated(&pos, "{0} and {1} couldn't be read. Check they open in another app, then refresh."), Vec::<&str>::new());
        for (lang, po) in &pos {
            let at = po.find("msgid \"{n} folder couldn't be read. Check Meditate may open it, then refresh.\"\nmsgid_plural").unwrap_or_else(|| panic!("{lang}"));
            assert!(!po[at..].lines().nth(2).unwrap().ends_with("\"\""), "{lang}");
        }
    }

    /// A Log card shows two lines of its note, then "…", like GTK's
    /// `lines: 2; ellipsize: end` (#434); Slint can't run on the host.
    #[test]
    fn a_log_note_shows_two_lines() {
        let slint = slint_code();
        let at = slint.find(": @tr(\"No note added\");").expect("the note");
        let note = &slint[slint[..at].rfind("WrapText {").unwrap()..];
        let note = &note[..note.find('}').unwrap()];
        assert!(note.contains("max-lines: 2;") && note.contains("overflow: elide;"), "{note}");
    }

    #[test]
    fn the_widget_messages_are_translated() {
        assert_eq!(untranslated(&pos(), "This preset no longer exists"), Vec::<&str>::new());
        assert!(slint_code().contains("@tr(\"This preset no longer exists\")"));
    }

    /// A widget tap that can't start says why (#409), decided before
    /// anything on screen changes.
    #[test]
    fn a_widget_tap_that_cannot_start_says_why() {
        use crate::widget::{decide_tap, Tap};
        use meditate_core::local_folder::StarredGuidedId;
        let preset = |mode| meditate_core::db::Preset {
            id: 1,
            uuid: "p1".into(),
            name: "Sitting".into(),
            mode,
            config_json: "{}".into(),
            is_starred: true,
            created_iso: String::new(),
            updated_iso: String::new(),
        };
        let timer = preset(meditate_core::SessionMode::Timer);
        assert_eq!(decide_tap("p1", false, |_| unreachable!()), Some(Tap::ShowSession), "a session runs: only shown");
        assert_eq!(decide_tap("guided:local:7", true, |_| unreachable!()), Some(Tap::Guided(StarredGuidedId::Local(7))));
        assert_eq!(decide_tap("p1", true, |_| Some(None)), Some(Tap::PresetGone));
        assert_eq!(decide_tap("p1", true, |_| None), None, "a failed read says so itself");
        assert_eq!(decide_tap("p1", true, |_| Some(Some(preset(meditate_core::SessionMode::Guided)))), Some(Tap::PresetUnreadable));
        assert_eq!(decide_tap("p1", true, |u| { assert_eq!(u, "p1"); Some(Some(timer.clone())) }), Some(Tap::Start(timer.clone())));
        // The shell: a notice for each, the Timer tab only to show or start.
        let code = ui_code();
        let tap = ui_fn(&code, "fn try_widget_deep_link(");
        assert!(tap.contains("Tap::PresetGone => show_notice(ui, tr.invoke_preset_gone(), None, 4),"));
        assert!(tap.contains("Tap::PresetUnreadable => show_failure(ui, tr.invoke_preset_unreadable()),"));
        assert_eq!(tap.matches("show_timer_tab(ui)").count(), 2, "show the session, or start");
        assert!(tap.contains("if apply_preset_json(ui, &preset.config_json, preset.mode) {\n                show_timer_tab(ui);"), "the tab only after the apply worked");
        // A widget file gone since drawing: said before anything closes.
        let file = ui_fn(&code, "fn start_guided_from_widget(");
        let start = file.find("if ready {\n        show_timer_tab(ui);").expect("the tab only for a start");
        assert_eq!(file.matches("show_timer_tab").count(), 1);
        assert!(file[..start].contains("invoke_file_not_found()") && file[..start].contains("ui.invoke_guided_file_tap("));
    }

    /// The widget lists only files that start (#409); a row that went bad
    /// after the widget was drawn says "File not found".
    #[test]
    fn the_widget_lists_only_files_that_can_start() {
        let code = ui_code();
        let rows = ui_fn(&code, "fn widget_rows(");
        assert!(rows.contains(".filter(|f| !f.missing)"), "{rows}");
        // `missing` is core's `found` (not found, or no length: core's
        // a_starred_file_being_read_again_is_not_offered); Starred Files
        // lists every starred file.
        let items = ui_fn(&code, "fn starred_file_items(");
        assert!(items.contains("missing: !found,") && !items.contains(".filter("), "{items}");
        // The tap selects through the Starred Files tap, which says it.
        assert!(ui_fn(&code, "fn start_guided_from_widget(").contains("ui.invoke_guided_file_tap("));
        let select = ui_fn(&code, "fn select_local_file(");
        let none = &select[select.find("GuidedPick::from_local(").unwrap()..];
        assert!(none[..none.find("return false;").unwrap()].contains("invoke_file_not_found()"));
    }

    /// The notifications speak the app's language: every text comes
    /// from Rust's catalogue, none from Android's resources.
    #[test]
    fn the_notification_texts_are_translated() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let pos = pos();
        for id in ["Session", "Persistent notification while a meditation session is in flight", "Session in progress", "Session complete", "Meditation complete", "Session: {0}"] {
            assert_eq!(untranslated(&pos, id), Vec::<&str>::new(), "{id}");
        }
        let kt = std::fs::read_to_string(root.join("kotlin/MeditateSessionService.kt")).unwrap();
        assert!(!kt.contains("R.string.notification_"), "the service shows only what Rust sends");
        for entry in std::fs::read_dir(root.join("android/app/src/main/res")).unwrap() {
            let strings = entry.unwrap().path().join("strings.xml");
            if let Ok(xml) = std::fs::read_to_string(&strings) {
                assert!(!xml.contains("notification_"), "{}: a second catalogue", strings.display());
            }
        }
    }
}

/// Rust calls Kotlin only through `crate::kotlin`'s table; a renamed
/// or retyped Kotlin method only shows up as a logged NoSuchMethodError
/// on the phone, so each entry is pinned to its `@JvmStatic fun` line.
#[cfg(test)]
mod jni_tests {
    const CTX: &str = "Landroid/content/Context;";
    const ACTIVITY: &str = "Landroid/app/Activity;";

    fn source(rel: &str) -> String {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        std::fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
    }

    fn jni_type(kotlin: &str) -> String {
        match kotlin.trim().trim_end_matches('?') {
            "Context" => CTX.into(),
            "Activity" => ACTIVITY.into(),
            "String" => "Ljava/lang/String;".into(),
            "Int" => "I".into(),
            "Long" => "J".into(),
            "Boolean" => "Z".into(),
            "Float" => "F".into(),
            "FloatArray" => "[F".into(),
            "ShortArray" => "[S".into(),
            "LongArray" => "[J".into(),
            "IntArray" => "[I".into(),
            "Array<String>" => "[Ljava/lang/String;".into(),
            other => panic!("no JNI type for Kotlin `{other}`"),
        }
    }

    /// The JNI signature of `@JvmStatic fun <method>(…)` in `kotlin`.
    fn kotlin_signature(kotlin: &str, method: &str) -> Option<String> {
        let head = format!("fun {method}(");
        let at = kotlin.match_indices(&head).map(|(at, _)| at).find(|&at| {
            // The nearest line above that is not a comment or blank.
            kotlin[..at]
                .lines()
                .rev()
                .skip(1)
                .map(str::trim)
                .find(|l| !l.is_empty() && !l.starts_with("//"))
                .is_some_and(|l| l == "@JvmStatic")
        })?;
        let rest = &kotlin[at + head.len()..];
        let close = rest.find(')')?;
        let params: String = rest[..close]
            .split(',')
            .filter(|p| !p.trim().is_empty())
            .map(|p| jni_type(p.split_once(':').expect("name: Type").1.split('=').next().unwrap()))
            .collect();
        let after = rest[close + 1..].trim_start();
        let ret = match after.strip_prefix(':') {
            Some(r) => jni_type(r.split(['=', '{', '\n']).next().unwrap()),
            None => "V".into(),
        };
        Some(format!("({params}){ret}"))
    }

    #[test]
    fn every_jni_call_matches_its_kotlin_method() {
        for m in crate::kotlin::ALL {
            let class = m.class.strip_prefix("io.github.janekbt.Meditate.").expect(m.class);
            let kotlin = source(&format!("kotlin/{class}.kt"));
            assert!(kotlin.contains("package io.github.janekbt.Meditate\n"), "{class}.kt package");
            assert!(
                kotlin.contains(&format!("\nobject {class} "))
                    || (kotlin.contains(&format!("\nclass {class} ")) && kotlin.contains("companion object {")),
                "{class}.kt declares no static {class}",
            );
            assert_eq!(kotlin_signature(&kotlin, m.name).as_deref(), Some(m.sig), "{class}.{}: Kotlin and Rust disagree", m.name);
        }
    }

    #[test]
    fn rust_calls_kotlin_only_through_the_table() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap();
            if name == "jni_call.rs" || name == "app.rs" {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(!text.contains("call_static_method"), "{name} calls Kotlin by hand");
        }
    }
}
