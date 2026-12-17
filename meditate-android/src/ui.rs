//! Everything that runs on the phone: the Slint UI wiring, the tick
//! loop and `android_main`. Android-only, so nothing in here needs
//! its own `cfg` gate.
#![cfg(target_os = "android")]

use super::*;

use app::{chip_index, import_dest, mode_chip, signal_chip, AppState, ChooserTarget, ImportKind, MODE_CHIPS, SIGNAL_CHIPS};
use meditate_core::bell_volume::BellSlot;
use meditate_core::bells::SlotEdit;
use meditate_core::preview::{PreviewAction, PreviewToggle};
use meditate_core::guided::{GuidedChoice, GuidedPick};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Duration;

// Process-wide handle to the AndroidApp, reachable from the
// AppState transition closures (which don't own it) for the JNI
// bridges.
//
// NOT a write-once OnceLock: android-activity calls `android_main`
// *again* every time the NativeActivity is destroyed and remade
// while the process survives (USB attach/detach, low-memory
// activity kill, back-then-relaunch, a config change we don't
// list in `android:configChanges`). A OnceLock would pin the
// FIRST AndroidApp; after a recreate its `internalDataPath` /
// activity pointer is null, so `internal_data_path()` returns
// None ("after NativeActivity has been destroyed") and every JNI
// call targets a dead activity — the intermittent
// `[widget] publish: no internal_data_path` and silently broken
// service/audio/haptics. So the handle must be *refreshed* each
// android_main.
//
// AndroidApp is `Clone + Send + Sync` and cheap (Arc inside). We
// `Box::leak` the latest clone and publish the `&'static`
// pointer through an `AtomicPtr`, so `android_app()` still hands
// out `Option<&'static AndroidApp>` and the ~16 call sites stay
// borrow-identical. The leak is bounded — one Arc-sized handle
// per activity-recreate, a handful over a process lifetime — and
// deliberate (the old handle's activity is dead anyway); it is
// not a leak we could reclaim safely while `&'static` refs may
// still be in flight on other threads.
static ANDROID_APP: std::sync::atomic::AtomicPtr<slint::android::AndroidApp> =
    std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

/// Publish (or replace) the process-wide AndroidApp handle.
/// Called at the top of every `android_main`.
fn set_android_app(app: slint::android::AndroidApp) {
    let leaked: &'static slint::android::AndroidApp =
        Box::leak(Box::new(app));
    ANDROID_APP.store(
        leaked as *const _ as *mut _,
        std::sync::atomic::Ordering::Release,
    );
}

/// Current AndroidApp handle, or None before the first
/// `android_main`. The `&'static` is sound because the backing
/// box is intentionally leaked (never freed).
fn android_app() -> Option<&'static slint::android::AndroidApp> {
    let p = ANDROID_APP.load(std::sync::atomic::Ordering::Acquire);
    if p.is_null() {
        None
    } else {
        Some(unsafe { &*p })
    }
}

/// Parking slot for the Test-connection worker's outcome (SY-3). The
/// worker thread can't touch Slint state (!Send), so it parks here and
/// the tick loop polls and raises the toast. Core logged the detail.
static TEST_CONNECTION_RESULT: std::sync::Mutex<
    Option<Result<(), meditate_core::sync::indicator::SyncFailureKey>>,
> = std::sync::Mutex::new(None);

/// At most one sync runs at a time; a request made while one runs
/// gets one more pass (SY-4, same core coordinator GTK uses). Also
/// feeds `state_from_db(db, syncing)` so the indicator shows the
/// spinner.
static SYNC_COORDINATOR: meditate_core::sync::coordinator::SyncCoordinator =
    meditate_core::sync::coordinator::SyncCoordinator::new();

/// Write the sessions CSV to a temp file and open the save dialog
/// (CREATE_DOCUMENT), which copies it out and reports via
/// `take_export_result`. `false` when either step failed.
fn started_export() -> bool {
    let (Some(app), Some(dir)) = (android_app(), meditate_dir()) else { return false; };
    let tmp = dir.join("export-transient.csv");
    let written = {
        let Some(db) = lock_db() else { return false; };
        meditate_core::data_io::export_csv(&db, &tmp)
    };
    match written {
        Ok(n) => {
            meditate_core::log("data.export", &format!("wrote {n} sessions to temp"));
            guided::open_export(app, &tmp.to_string_lossy(), &meditate_core::data_io::export_file_name(meditate_core::time::now_local_naive()))
        }
        Err(e) => {
            meditate_core::log("data.export", &format!("export_csv FAILED: {e:?}"));
            false
        }
    }
}

/// The screens sync passes changed with data from another device;
/// the tick loop takes it and re-reads those (`refresh_after_pull`).
static SYNC_PULLED: std::sync::Mutex<meditate_core::db::Refresh> =
    std::sync::Mutex::new(meditate_core::db::Refresh::NONE);

/// Add to what the tick re-reads next (a sync pass, Wipe Local).
fn mark_pulled(changed: meditate_core::db::Refresh) {
    if let Ok(mut slot) = SYNC_PULLED.lock() {
        *slot |= changed;
    }
}
/// Set by `trigger_sync` (start) and the worker (end) so the tick
/// loop refreshes the indicator exactly on the edges instead of
/// re-reading sync_state every frame.
static SYNC_UI_DIRTY: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Whether a Nextcloud account is set up (core's `should_attempt`).
/// When the DB is busy right now, say yes and let the worker find
/// out on its own connection; never block or re-lock here.
fn sync_configured() -> bool {
    // A database that didn't open is never synced.
    let Some(db) = DATABASE.get() else { return false; };
    let Ok(db) = db.try_lock() else { return true; };
    meditate_core::sync::should_attempt(&db)
}

/// Kick off one background sync (SY-4) — the Android analogue of
/// GTK's `app.trigger_sync()`. If one is already running, it runs
/// another pass when it finishes.
/// The worker opens its own DB connection (core's runner),
/// so the UI thread's DATABASE mutex is never held across the
/// network round-trip. Outcome lands in sync_state; the tick loop
/// picks up the dirty flag and refreshes the indicator.
fn trigger_sync(reason: &str) {
    use meditate_core::sync::coordinator::CoordinatorAction;
    use std::sync::atomic::Ordering;
    // No account set up: nothing to do. Without this gate every
    // resume and every edit spawned a worker that failed with
    // "sync isn't set up yet" and filled the diagnostics log. Same
    // gate as GTK's trigger_sync.
    if !sync_configured() {
        return;
    }
    if SYNC_COORDINATOR.request() == CoordinatorAction::AlreadyRunning {
        meditate_core::log(
            "sync.trigger",
            &format!("{reason}: already in flight, queued another pass"),
        );
        return;
    }
    meditate_core::log("sync.trigger", reason);
    SYNC_UI_DIRTY.store(true, Ordering::SeqCst);
    std::thread::spawn(|| {
        SYNC_COORDINATOR.drain(|new_sync| {
            // Core retries a network failure; each try's changes go to
            // the tick at once, so the screens update before the wait.
            let outcome = match (android_app(), meditate_dir()) {
                // A Keystore failure reads as no password (logged in the
                // bridge): the user re-enters it either way.
                (Some(app), Some(dir)) => meditate_core::sync::runner::run_attempt(
                    &dir.join("meditate.db"),
                    dir.join("sounds"),
                    dir.join("guided"),
                    new_sync,
                    |url, username| Ok(keychain::read_password(app, url, username)),
                    mark_pulled,
                ),
                _ => Err(meditate_core::sync::runner::RunError::Unconfigured),
            };
            if let Err(e) = &outcome {
                meditate_core::log("sync.attempt", &format!("failed: {e}"));
            }
        });
        // After drain has freed the slot, so the indicator leaves
        // the spinner.
        SYNC_UI_DIRTY.store(true, Ordering::SeqCst);
    });
}

/// Watch over core's count of local changes that need syncing. The
/// tick loop asks it each tick and starts a sync when it moved, so no
/// write path has to remember it (GTK checks after each `with_db`).
fn local_change_watch() -> Option<meditate_core::db::LocalChangeWatch> {
    let db = lock_db()?;
    Some(meditate_core::db::LocalChangeWatch::new(db.local_changes()))
}

/// Hide the soft keyboard. Slint's `clear-focus()` on a
/// TextInput is supposed to dismiss the IME via the
/// `InputMethodRequest::Disable` path, but on the slint+android-
/// activity stack it was written for (1.16.1 / 0.6.1) tapping a non-input button
/// like Save / Cancel doesn't dispatch a focus-lost event for the
/// already-focused TextInput, so the IME stays parked. Going
/// through `AndroidApp::hide_soft_input` directly side-steps
/// Slint and asks Android to drop the IME unconditionally.
fn hide_soft_keyboard() {
    if let Some(app) = android_app() {
        app.hide_soft_input(false);
    }
}

/// React to an AppState transition's service side. If a live session
/// just started, kick the foreground service. If it just ended, tear it
/// down. Bell / vibration cues are NOT handled here — they flow
/// through `dispatch_effects` off the core `Session` effects, so
/// the "ring on natural completion, stay silent on Stop" decision
/// lives in core (mirrors GTK).
fn on_state_changed(
    ui: &MainWindow,
    was_active: bool,
    is_active: bool,
    mode: meditate_core::SessionMode,
) {
    {
        if !was_active && is_active {
            if let Some(app) = android_app() {
                let tr = ui.global::<Tr>();
                let (running, channel, about) = (tr.invoke_notif_running(), tr.invoke_notif_channel_session(), tr.invoke_notif_channel_session_desc());
                service::start(app, &running, &channel, &about);
                session_dnd(ui, app, mode);
                void_controls_follow();
                MEDIA_SENT.take();
                // Keep the screen awake for the running session
                // iff this mode's per-mode `*_keep_screen_awake`
                // setting is on — the Android analogue of GTK's
                // `gtk_application_inhibit` (which GTK also keys
                // per-mode). Off→on only; the end path below
                // always clears it.
                if read_keep_awake_for_mode(mode) {
                    screen::set_keep_awake(app, true);
                }
            }
        } else if was_active && !is_active
            && let Some(app) = android_app() {
            service::set_dnd(app, false);
            service::stop(app);
            DND_MISSED.set(false);
            // Every session-end path (Stop / Finish / Add /
            // tick-finish) routes through here, so this is
            // the one place that guarantees the guided track
            // is released. No-op for Timer/BoxBreath (no
            // guided player running).
            guided::stop(app);
            // Release the keep-screen-awake inhibitor on
            // every end path, unconditionally (clearing a
            // flag that was never set is harmless) — mirrors
            // GTK releasing the inhibitor on any
            // timer-stopped emission.
            screen::set_keep_awake(app, false);
        }
    }
}

thread_local! {
    /// The `app::media_key` of what the media control was last told.
    static MEDIA_SENT: std::cell::RefCell<Option<app::MediaKey>> = const { std::cell::RefCell::new(None) };
}

/// Slint's name for a running-page button.
fn end_kind(button: app::RunButton) -> EndKind {
    use app::RunButton as B;
    match button {
        B::Pause => EndKind::Pause,
        B::Resume => EndKind::Resume,
        B::Save => EndKind::Save,
        B::Add => EndKind::Add,
        B::Discard => EndKind::Discard,
    }
}

/// Hand the session's title, time, bar, buttons, their labels and the
/// accent to the media control: the accent's ARGB, the header
/// (`app::media_header`), then one "code<TAB>label" line per button.
fn send_media_buttons(app: &slint::android::AndroidApp, ui: &MainWindow, state: &AppState) {
    let now = meditate_core::time::boot_time_now();
    let Some(status) = state.media_status(now) else {
        return;
    };
    let accent = ui.global::<MaterialPalette>().get_schemes().light.primary.as_argb_encoded();
    let title = meditate_core::session::media_title(state.started().and_then(|s| s.guided_name.as_deref()));
    let buttons = app::media_buttons(state, ui.get_note_text().is_empty());
    let add_label = ui.get_overtime_add_label();
    let key = app::media_key(title, status, now, &buttons, &add_label, accent);
    if MEDIA_SENT.with_borrow(|sent| sent.as_ref() == Some(&key)) {
        return;
    }
    let mut payload = format!("{accent}\n{}", app::media_header(title, &media_line_text(ui, status), status, now));
    for button in buttons {
        let label = ui.global::<Tr>().invoke_end_button(end_kind(button), add_label.clone());
        payload += &format!("\n{}\t{label}", button.code());
    }
    service::show_buttons(app, &payload);
    MEDIA_SENT.set(Some(key));
}

/// The media control's line in the app's language, in whole minutes.
fn media_line_text(ui: &MainWindow, status: meditate_core::session::MediaStatus) -> String {
    use meditate_core::session::MediaLine as L;
    let tr = ui.global::<Tr>();
    let n = i32::try_from(app::media_minutes(status.line)).unwrap_or(i32::MAX);
    match status.line {
        L::Left(_) if status.standing => tr.invoke_media_paused_left(n),
        L::Left(_) => tr.invoke_media_left(n),
        L::SoFar(_) if status.standing => tr.invoke_media_paused(n),
        L::SoFar(_) => tr.invoke_n_min(n),
        L::Preparing(_) => tr.invoke_media_preparing(),
        L::Overtime(_) => tr.invoke_media_overtime(n),
    }
    .into()
}

/// Guided audio follows the session across a pause or resume: the
/// track pauses with the timer and picks up where it left off.
fn guided_follows_pause(app: &slint::android::AndroidApp, state: &AppState) {
    if state.is_paused() {
        guided::pause(app);
    } else {
        guided::resume(app);
    }
}

/// A paused session lets the phone sleep, like GTK dropping its
/// suspend block: the wake lock and the screen-on hold go with the
/// pause and come back on resume.
fn wake_follows_pause(app: &slint::android::AndroidApp, state: &AppState, mode: meditate_core::SessionMode) {
    if state.is_paused() {
        service::pause(app);
        screen::set_keep_awake(app, false);
    } else {
        service::resume(app);
        if read_keep_awake_for_mode(mode) {
            screen::set_keep_awake(app, true);
        }
    }
}

/// Silence a bell or vibration still going when the user leaves the
/// Done screen (Save / Discard / back) — the same stop Stop and
/// Finish trigger. Mirrors GTK's `stop_active_signals` in on_save /
/// on_discard.
fn stop_active_signals() {
    dispatch_effects(&[meditate_core::session::Effect::StopActiveSignals]);
}

/// Whether the activity is resumed (in front). Starts true: the
/// first resume arrives right after launch.
static APP_IN_FOREGROUND: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// The tick reads the drop files next (`poll_drop_files`). Starts
/// true, so a pick or tap left by a process that died is read.
static DROPS_DUE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Post "Meditation complete" when a session reached its planned end
/// while the app is in the background (`app::completion_notice_secs`).
fn notify_if_complete(ui: &MainWindow, effects: &[meditate_core::session::Effect]) {
    let in_foreground = APP_IN_FOREGROUND.load(std::sync::atomic::Ordering::Relaxed);
    let Some(secs) = app::completion_notice_secs(effects, in_foreground) else { return; };
    let Some(app) = android_app() else { return; };
    let tr = ui.global::<Tr>();
    let body = tr.invoke_notif_complete_body(meditate_core::format::format_time(Duration::from_secs(secs)).into());
    service::notify_complete(app, &tr.invoke_notif_channel_complete(), &tr.invoke_notif_complete_title(), &body);
}

thread_local! {
    /// Bumped by every StopActiveSignals: a vibration still waiting for
    /// its bell's lead-in is dropped.
    static SIGNAL_GEN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Run portable core `Session` effects through the Android native
/// layer — the direct analogue of GTK's
/// `dispatch_session_effects` / `dispatch_fire`.
///
/// `StopActiveSignals` cuts any in-flight sound + vibration. Each
/// `Fire` effect carries an already-effective `signal_mode` (Session has AND'd per-cue
/// with the per-mode override), so the shell just plays the sound
/// when it `includes_sound()` and the vibration pattern when it
/// `includes_vibration()` — no extra gating. The end and "complete"
/// are taken at the call sites.
///
/// This is why Stop is silent but a natural countdown finish
/// rings: `stop` emits only `StopActiveSignals`, while `tick`
/// emits the end bell at the zero-crossing.
fn dispatch_effects(effects: &[meditate_core::session::Effect]) {
    use meditate_core::session::Effect;
    let Some(app) = android_app() else { return; };
    for effect in effects {
        if matches!(effect, Effect::StopActiveSignals) {
            SIGNAL_GEN.set(SIGNAL_GEN.get().wrapping_add(1));
            audio::stop(app);
            haptics::cancel(app);
        }
        // Guided reached its planned length: stop the track before
        // the end bell in the same batch (mirrors GTK).
        if matches!(effect, Effect::StopGuidedAudio) {
            guided::stop(app);
        }
        let Effect::Fire { channel, breath, cue } = effect else { continue; };
        let wait = if cue.signal_mode.includes_sound() {
            let path = bell_sound_path(cue.sound_uuid.as_str(), *breath);
            // Each bell rings on its core channel's own slot, so it
            // doesn't cut off the others (GTK sound.rs).
            audio::play_bell(app, app::bell_channel_slot(*channel), &path, &bell_levels(cue.volume), &lead_in())
        } else {
            0
        };
        if cue.signal_mode.includes_vibration()
            && let Some(db) = lock_db()
            && let Ok(Some(p)) = meditate_core::db::find_vibration_pattern_by_uuid_from_db(&db, cue.vibration_pattern_uuid.as_str())
        {
            // With a lead-in the sound starts late; the buzz waits for it.
            let generation = SIGNAL_GEN.get();
            slint::Timer::single_shot(Duration::from_millis(wait as u64), move || {
                if SIGNAL_GEN.get() == generation {
                    vibrate_pattern(app, p.shape());
                }
            });
        }
        meditate_core::log(
            channel.log_tag(*breath),
            &format!(
                "signal_mode={} channel={:?}",
                cue.signal_mode.as_db_str(),
                channel,
            ),
        );
    }
}

// Tick interval driving the mm:ss redraw + Running→Finished detection.
// 200ms keeps the seconds digit visually responsive without burning
// CPU on a phone display.
const TICK: Duration = Duration::from_millis(200);

/// Resolve the configured target duration from the Slint steppers.
/// The setup hours / minutes properties drive both the Setup hero
/// readout and the Start tap's shape.
fn configured_duration(ui: &MainWindow) -> Duration {
    // Guided: the chosen file's Duration, at least its length.
    if setup_session_mode(ui) == meditate_core::SessionMode::Guided {
        return Duration::from_secs(
            ui.get_guided_duration_secs().max(0) as u64,
        );
    }
    let hours = ui.get_setup_hours().max(0) as u64;
    let minutes = ui.get_setup_minutes().max(0) as u64;
    Duration::from_secs(hours * 3600 + minutes * 60)
}

/// The running ring's pixels on this screen.
fn ring_pixels_of(ui: &MainWindow) -> meditate_core::session::RingPixels {
    meditate_core::session::RingPixels::of(f64::from(ui.get_ring_width()), f64::from(ui.window().scale_factor()))
}

/// The bell ring and its counters; how long until its next pixel.
fn refresh_ring(ui: &MainWindow, state: &AppState, now: Duration) -> Option<Duration> {
    // Built again only when core's quick check changed: a long ring with
    // many bells would otherwise rebuild hundreds of beads each tick.
    let (changed, next) = state.look_at_ring(now, ring_pixels_of(ui));
    if let Some(bells) = changed {
        ui.set_ring_on(bells.ring.is_some());
        if let Some(ring) = &bells.ring {
            ui.set_ring_filled(ring.filled as f32);
            ui.set_ring_prep(ring.prep.map_or(-1.0, |p| p as f32));
            ui.set_ring_start_filled(ring.start_filled);
            let beads: Vec<RingBead> = ring.beads.iter()
                .map(|b| RingBead { at: b.at as f32, large: b.large, rung: b.rung })
                .collect();
            app::put_rows(ui.get_ring_beads(), beads, |m| ui.set_ring_beads(m));
        }
        let counts: Vec<BellCount> = bells.counters.iter()
            .map(|c| BellCount { rung: c.rung as i32, total: c.total.map_or(-1, |t| t as i32) })
            .collect();
        app::put_rows(ui.get_bell_counts(), counts, |m| ui.set_bell_counts(m));
    }
    next
}

/// Wake the ring when its `next` pixel is due, and again after it while
/// its steps stay shorter than a tick (the tick looks anyway). In the
/// background nobody sees it: the first tick after Resume sets it.
fn arm_ring(ui: &MainWindow, state: &Rc<RefCell<AppState>>, next: Option<Duration>) {
    let next = next.filter(|&after| after < TICK && APP_IN_FOREGROUND.load(std::sync::atomic::Ordering::Relaxed));
    RING_TIMER.with(|timer| match next {
        None => timer.stop(),
        Some(after) => {
            let (weak, state) = (ui.as_weak(), state.clone());
            timer.start(slint::TimerMode::SingleShot, after, move || {
                let Some(ui) = weak.upgrade() else { return };
                let now = meditate_core::time::boot_time_now();
                let next = refresh_ring(&ui, &state.borrow(), now);
                arm_ring(&ui, &state, next);
            });
        }
    });
}

/// The page from the state; how long until the ring's next pixel.
fn refresh(ui: &MainWindow, state: &AppState, now: Duration) -> Option<Duration> {
    let target = configured_duration(ui);
    let stopwatch_on = ui.get_stopwatch_on();
    ui.set_remaining_text(state.hero_label(target, now, stopwatch_on).into());
    let next = refresh_ring(ui, state, now);
    // Duration-row value suffix: always shows the configured target
    // in HH:MM (mirrors the GTK Adw.ActionRow value label). On Setup
    // it matches the hero; while Running the row is hidden, so it's
    // safe for the formats to diverge.
    ui.set_duration_text(
        meditate_core::format::format_hhmm(target.as_secs() as u32).into(),
    );
    let end = state.end_buttons();
    app::put_rows(ui.get_end_row(), end.row().into_iter().flatten().map(|b| end_kind(b.into())).collect(), |m| ui.set_end_row(m));
    ui.set_end_note(end.note);
    // Read as the session screen opens: after a restart or a pulled change too (#27).
    // Read as the session screen opens, a recovered one too.
    if !state.is_idle() && !ui.get_running_page() {
        load_black_session(ui);
    }
    ui.set_running_page(!state.is_idle());
    // The Add button counts the overtime, like GTK's.
    if let Some(over) = state.overtime(now) {
        ui.set_overtime_add_label(ui.global::<Tr>().invoke_add_overtime(meditate_core::format::format_time(over).into()));
    }
    next
}

/// Whether this session silences the phone: the mode's switch, if
/// Android still allows it. Without access it says so (#35).
fn session_dnd(ui: &MainWindow, app: &slint::android::AndroidApp, mode: meditate_core::SessionMode) {
    if !service::dnd_supported() || !lock_db().is_some_and(|db| meditate_core::settings_keys::do_not_disturb_from_db(&db, mode).unwrap_or(false)) {
        return;
    }
    if service::dnd_access(app) {
        service::set_dnd(app, true);
        return;
    }
    // At every start until granted or turned off; a choice synced from
    // a phone with access stays there.
    DND_MISSED.set(true);
    let tr = ui.global::<Tr>();
    show_failure_with(ui, tr.invoke_dnd_access(), tr.invoke_allow(), allow_dnd);
}

/// The access page, or why not: the start message's Allow and the switch.
fn allow_dnd(ui: &MainWindow) {
    if !android_app().is_some_and(service::ask_dnd_access) {
        show_failure(ui, ui.global::<Tr>().invoke_dnd_access());
    }
}

thread_local! {
    /// The running session wanted Do Not Disturb but had no access. Per
    /// screen like the session: no session survives a new screen.
    static DND_MISSED: Cell<bool> = const { Cell::new(false) };
}

/// Back in the app with the access granted: a session that started
/// without it is silenced for the rest (#35).
fn dnd_after_resume() {
    if DND_MISSED.get() && let Some(app) = android_app().filter(|app| service::dnd_access(app)) {
        DND_MISSED.set(false);
        service::set_dnd(app, true);
    }
}

fn read_keep_awake_for_mode(mode: meditate_core::SessionMode) -> bool {
    lock_db().is_some_and(|db| meditate_core::settings_keys::keep_screen_awake_from_db(&db, mode).unwrap_or(false))
}

fn write_label_active_for_mode(ui: &MainWindow, mode: meditate_core::SessionMode, value: bool) {
    setting_saved(ui, "settings.label_active", lock_db().map(|db| meditate_core::labels::set_active_for_mode(&db, mode, value)));
}

// ── Presets: decisions in core (`preset_config`), names through `NameTarget` ──

/// Which preset rows: Setup's starred ones (the active ones selected),
/// the chooser's all, the widget's starred.
#[derive(Clone, Copy)]
enum PresetList { Setup, Chooser, Widget }

/// `mode`'s presets as `list`'s rows; none when the mode has no presets
/// (Guided has its files), `None` when they can't be read.
fn preset_items(ui: &MainWindow, mode: meditate_core::SessionMode, list: PresetList) -> Option<Vec<PresetItem>> {
    if !meditate_core::preset_config::mode_supports_presets(mode) {
        return Some(Vec::new());
    }
    // Unread, the rows stay as shown (said); Setup's list and marks are
    // Setup's settings, loaded again when the Timer tab shows (#308).
    let read = |db: &meditate_core::Database| {
        let presets = match list {
            PresetList::Chooser => meditate_core::db::list_presets_for_mode_from_db(db, mode)?,
            PresetList::Setup | PresetList::Widget => meditate_core::db::list_starred_presets_for_mode_from_db(db, mode)?,
        };
        let active = match list {
            PresetList::Setup => meditate_core::preset_config::active_presets(db, mode, &presets, service::dnd_supported())?,
            PresetList::Chooser | PresetList::Widget => Default::default(),
        };
        Ok::<_, meditate_core::db::DbError>((presets, meditate_core::db::label_names_from_db(db)?, active))
    };
    let (presets, label_names, active) = match list {
        PresetList::Setup => setup_read(ui, "presets.list", read)?,
        PresetList::Chooser | PresetList::Widget => db_read(ui, "presets.list", read)?,
    };
    Some(presets
        .into_iter()
        .map(|p| PresetItem {
            selected: active.contains(p.uuid.as_str()),
            uuid: p.uuid.to_string().into(),
            subtitle: preset_subtitle(ui, &p.config_json, &label_names).into(),
            name: p.name.into(),
            is_starred: p.is_starred,
        })
        .collect())
}

/// A preset row's subtitle: core's parts, translated, joined with " · ".
/// Like GTK's `preset_subtitle`; empty when the preset can't be read.
fn preset_subtitle(
    ui: &MainWindow,
    config_json: &str,
    label_names: &std::collections::HashMap<String, String>,
) -> String {
    use meditate_core::format::PresetSubtitlePart;
    let tr = ui.global::<Tr>();
    let parts = meditate_core::format::preset_subtitle(config_json, label_names).unwrap_or_default();
    let texts: Vec<String> = parts
        .into_iter()
        .map(|part| match part {
            PresetSubtitlePart::Stopwatch => tr.invoke_stopwatch().into(),
            PresetSubtitlePart::Minutes(m) => meditate_core::format::keep_numbers_with_units(&tr.invoke_n_min(m as i32)),
            PresetSubtitlePart::Breath(text) | PresetSubtitlePart::Label(text) => text,
            PresetSubtitlePart::Bells(n) => meditate_core::format::keep_numbers_with_units(&tr.invoke_n_bells(n as i32)),
        })
        .collect();
    texts.join(" · ")
}

/// Push the active mode's starred presets into the Setup
/// `presets-list` (empty for Guided / no-presets → the section
/// hides itself). Mirrors GTK's `rebuild_starred_preset_rows`
/// on mode switch + after preset CRUD.
fn refresh_preset_list(ui: &MainWindow, mode: meditate_core::SessionMode) {
    // `presets-supported` shows the Save/Manage buttons even with
    // zero presets (GTK keeps the button box visible while the
    // section is); the row list hides itself when empty.
    ui.set_presets_supported(meditate_core::preset_config::mode_supports_presets(mode));
    // Unreadable (said): the rows stay; a tap on another mode's is refused.
    if let Some(rows) = preset_items(ui, mode, PresetList::Setup) {
        app::put_rows(ui.get_presets_list(), rows, |m| ui.set_presets_list(m));
    }
}

/// After a preset write: the chooser (while open), Setup's list and
/// the widget.
fn presets_changed(ui: &MainWindow, mode: meditate_core::SessionMode) {
    if ui.get_preset_chooser_page() {
        populate_preset_chooser(ui, mode);
    }
    refresh_preset_list(ui, mode);
    refresh_widget(ui);
}

/// Fill the shared preset-chooser overlay list for `mode`.
fn populate_preset_chooser(
    ui: &MainWindow,
    mode: meditate_core::SessionMode,
) {
    if let Some(rows) = preset_items(ui, mode, PresetList::Chooser) {
        app::put_rows(ui.get_preset_chooser_items(), rows, |m| ui.set_preset_chooser_items(m));
    }
}

/// The widget's rows, Timer, Guided, Box Breath: each mode's starred
/// presets, for Guided the Starred Files rows as Setup shows them.
/// Reuses `preset_subtitle` so a widget row reads like its Setup row.
/// Empty when nothing is starred (the widget shows its empty state);
/// `None` (said) when the starred files can't be read.
fn widget_rows(ui: &MainWindow) -> Option<Vec<widget::WidgetRow>> {
    use meditate_core::SessionMode;
    let files = starred_file_items(ui)?;
    Some(widget::order_rows(|mode| match mode {
        // A starred file that can't start now (not found, no length) waits in Starred Files.
        SessionMode::Guided => files
            .iter()
            .filter(|f| !f.missing)
            .map(|f| widget::WidgetRow {
                launch: widget::launch_value(&widget::Launch::Guided(
                    meditate_core::local_folder::StarredGuidedId::from_key(&f.uuid),
                )),
                name: f.name.to_string(),
                subtitle: f.subtitle.to_string(),
            })
            .collect(),
        &mode => preset_items(ui, mode, PresetList::Widget)
            .unwrap_or_default()
            .into_iter()
            .map(|p| widget::WidgetRow { launch: p.uuid.into(), name: p.name.into(), subtitle: p.subtitle.into() })
            .collect(),
    }))
}

/// Rebuild + push the widget projection. Call after every change
/// that can alter a starred preset or starred file (presets through
/// their own calls, files through `refresh_guided_files`) and once at
/// startup. Cheap enough to call unconditionally: a few indexed
/// queries, and `widget::publish` writes and redraws only when the
/// rows changed. No-op when no widget is installed.
fn refresh_widget(ui: &MainWindow) {
    // Unreadable (said): the widget keeps its rows.
    if let (Some(app), Some(rows)) = (android_app(), widget_rows(ui)) {
        widget::publish(app, rows);
    }
}

/// Close `modal` if it is the open dialog.
fn close_modal(ui: &MainWindow, modal: Modal) {
    if ui.get_modal() == modal {
        ui.set_modal(Modal::None);
    }
}

/// Close the open dialog, as Back and a session start do. An import
/// that is transcoding stays (it shows its progress, even above
/// Running); an idle one is cancelled like its Cancel button.
fn dismiss_modal(ui: &MainWindow) {
    if ui.get_modal() == Modal::Name {
        if ui.get_name_dialog_busy() {
            return;
        }
        ui.invoke_name_dialog_cancel();
    }
    ui.set_modal(Modal::None);
}

/// Close every overlay page + modal dialog (bug-audit #9): the
/// Running view is the lowest overlay layer, so anything left
/// open would cover a session started underneath it. Every
/// preview stops too, so none plays into that session.
fn close_transient_overlays(ui: &MainWindow) {
    stop_all_previews(ui);
    close_all_pages(ui);
    ui.set_filter_sheet_open(false);
    dismiss_modal(ui);
}

thread_local! {
    static PAGES: RefCell<app::PageStack<Page>> = RefCell::default();
}

/// Each page's flag, which slides it in or out; set only from `PAGES`.
fn set_page_flag(ui: &MainWindow, page: Page, open: bool) {
    match page {
        Page::Session => ui.set_session_page(open),
        Page::Bells => ui.set_bells_page(open),
        Page::IntervalBells => ui.set_interval_bells_page(open),
        Page::IntervalEditor => ui.set_interval_editor_page(open),
        Page::BellChooser => ui.set_bell_chooser_page(open),
        Page::PatternChooser => ui.set_pattern_chooser_page(open),
        Page::VibrationEditor => ui.set_vibration_editor_page(open),
        Page::PresetChooser => ui.set_preset_chooser_page(open),
        Page::GuidedManage => ui.set_guided_manage_page(open),
        Page::Local => ui.set_local_page(open),
        Page::Preferences => ui.set_preferences_page(open),
        Page::PrefsSection => ui.set_prefs_section_page(open),
        Page::Diag => ui.set_diag_page(open),
        Page::Labels => ui.set_labels_page(open),
        Page::EditSession => ui.set_edit_session_page(open),
    }
}

/// Opening or closing a page takes the focus from any field, so no
/// cursor or cut/copy/paste bar stays over the next page.
fn open_page(ui: &MainWindow, page: Page) {
    PAGES.with_borrow_mut(|p| p.open(page));
    set_page_flag(ui, page, true);
    ui.invoke_let_go();
}

/// No preview outlives its page: its Stop goes with it.
fn close_page(ui: &MainWindow, page: Page) {
    stop_all_previews(ui);
    PAGES.with_borrow_mut(|p| p.close(page));
    set_page_flag(ui, page, false);
    ui.invoke_let_go();
}

/// Every open page, top first, through its own close, so nothing typed
/// or half-edited outlives it. Local Folder forgets its subfolder first,
/// so its back closes instead of going up.
fn close_all_pages(ui: &MainWindow) {
    LOCAL_DIR.with_borrow_mut(String::clear);
    while let Some(page) = PAGES.with_borrow(app::PageStack::top) {
        back_page(ui, page);
        close_page(ui, page);
    }
}

/// What Back does on a page: the page's own back arrow or Cancel.
fn back_page(ui: &MainWindow, page: Page) {
    match page {
        Page::Labels => ui.invoke_labels_back(),
        Page::EditSession => ui.invoke_edit_cancel_tap(),
        Page::Diag => ui.invoke_diag_back(),
        Page::Preferences => ui.invoke_preferences_back(),
        Page::PrefsSection => ui.invoke_prefs_section_back(),
        Page::GuidedManage => ui.invoke_guided_manage_back(),
        Page::Local => ui.invoke_local_back(),
        Page::PresetChooser => ui.invoke_preset_chooser_back(),
        Page::BellChooser => ui.invoke_bell_chooser_back(),
        Page::PatternChooser => ui.invoke_pattern_chooser_back(),
        Page::VibrationEditor => ui.invoke_vibration_editor_cancel(),
        Page::IntervalEditor => ui.invoke_interval_editor_cancel(),
        Page::IntervalBells => ui.invoke_interval_bells_back(),
        Page::Session | Page::Bells => close_page(ui, page),
    }
}

/// Start what a widget tap asked for: the receiver dropped the row's
/// launch value in `widget_launch` and brought the app forward. It
/// switches mode, applies the preset and starts, through the same
/// `invoke_mode_changed` / `invoke_action_tap` a user's taps run. A
/// tap during a session (or one waiting to be saved) only shows it:
/// pausing a meditation for a stray tap would be worse.
fn try_widget_deep_link(
    ui: &MainWindow,
    state: &std::rc::Rc<std::cell::RefCell<AppState>>,
) {
    use widget::Tap;
    let Some(app) = android_app() else { return };
    let Some(value) = widget::take_pending_launch(app) else { return };
    let idle = state.borrow().is_idle();
    let find = |uuid: &str| db_read(ui, "presets.find", |db| meditate_core::db::find_preset_by_uuid_from_db(db, uuid));
    meditate_core::log("widget", &format!("deep-link {value} idle={idle}"));
    let Some(tap) = widget::decide_tap(&value, idle, find) else { return };
    let tr = ui.global::<Tr>();
    match tap {
        Tap::ShowSession => show_timer_tab(ui),
        Tap::Guided(id) => start_guided_from_widget(ui, &id),
        Tap::PresetGone => show_notice(ui, tr.invoke_preset_gone(), None, 4),
        Tap::PresetUnreadable => show_failure(ui, tr.invoke_preset_unreadable()),
        // Applied first: one that can't be (unreadable, not saved) says
        // why itself and leaves what the user has open.
        Tap::Start(preset) => {
            if apply_preset_json(ui, &preset.config_json, preset.mode) {
                show_timer_tab(ui);
                select_mode(ui, preset.mode);
                ui.invoke_action_tap();
            }
        }
    }
}

/// A widget tap that starts or shows a session: the Running view is
/// the lowest overlay layer and renders only on the Timer tab, so that
/// tab with nothing over it. Never for a tap that starts nothing: it
/// would close a dialog the user was filling in.
fn show_timer_tab(ui: &MainWindow) {
    ui.set_nav_page(0);
    close_transient_overlays(ui);
}

/// Switch Setup to `mode` the way the user's chip tap does.
fn select_mode(ui: &MainWindow, mode: meditate_core::SessionMode) {
    let idx = chip_index(&MODE_CHIPS, mode);
    ui.set_setup_mode(idx);
    ui.invoke_mode_changed(idx);
}

/// A widget tap on a starred file: Guided opens with the file chosen
/// through the Starred Files tap, and starts it. A file that is gone,
/// or being read again, says so and starts nothing.
fn start_guided_from_widget(ui: &MainWindow, id: &meditate_core::local_folder::StarredGuidedId) {
    // Gone since the widget was drawn: said, and what the user has open stays.
    if let meditate_core::local_folder::StarredGuidedId::Library(uuid) = id
        && guided_file_by_uuid(uuid).is_none() {
        show_failure(ui, ui.global::<Tr>().invoke_file_not_found());
        return;
    }
    // The Starred Files tap: it selects the file, or says why it can't
    // (a local file not found or without a length, a failed read).
    let key = id.key();
    ui.invoke_guided_file_tap(key.as_str().into());
    let ready = ui.get_guided_selected_key() == key.as_str() && ui.get_guided_duration_secs() > 0;
    meditate_core::log("widget", &format!("deep-link guided {key} ready={ready}"));
    if ready {
        show_timer_tab(ui);
        select_mode(ui, meditate_core::SessionMode::Guided);
        ui.invoke_action_tap();
    }
}

/// Adopt a pending Guided SAF pick (GM-2), if the picker
/// Activity dropped one. Sets the transient selection + the
/// Setup row name (which also un-gates Start). Single-shot —
/// `take_pending_pick` removes the drop-file. A file with no
/// audio track is refused (selection left as it was) and the
/// snackbar text to raise is returned.
fn try_guided_pick(
    ui: &MainWindow,
    guided_sel: &std::rc::Rc<std::cell::RefCell<GuidedChoice>>,
    create_import: &std::rc::Rc<std::cell::Cell<bool>>,
    guided_import_src: &Slot<(String, u32)>,
) -> Option<slint::SharedString> {
    let app = android_app()?;
    let pick = match guided::take_pending_pick(app)? {
        Ok(pick) => pick,
        Err(e) => {
            meditate_core::log("guided", &format!("pick refused: {e:?}"));
            create_import.set(false);
            return Some(audio_file_error_text(ui, &e));
        }
    };
    let (path, name, dur) =
        (pick.path, pick.display_name, pick.duration_secs);
    crate::app::remove_other_picked_copies(std::path::Path::new(&path));
    meditate_core::log(
        "guided",
        &format!("pick: {name} ({dur}s)"),
    );
    guided_sel.borrow_mut().select(Some(GuidedPick::from_open_file(name.clone(), path.clone(), dur)));
    // Feed the idle hero + countdown target (next refresh tick
    // picks it up via configured_duration).
    show_guided_sel(ui, &guided_sel.borrow());
    // Create-from-Manage: route straight into the import dialog
    // (GTK's create row calls import_picked_file directly).
    if create_import.replace(false) {
        present_guided_import_dialog(
            ui,
            guided_import_src,
            &path,
            &name,
            dur,
            ImportKind::Guided,
        );
    }
    None
}

/// User-facing text for a picked / imported file that can't be
/// used. The specific cause of `Other` stays in Diagnostics.
fn audio_file_error_text(
    ui: &MainWindow,
    e: &meditate_core::sound::AudioFileError,
) -> slint::SharedString {
    match e {
        meditate_core::sound::AudioFileError::NoAudioTrack => {
            ui.global::<Tr>().invoke_no_audio_track()
        }
        meditate_core::sound::AudioFileError::TooLargeToSync => ui.global::<Tr>().invoke_too_large_to_sync(),
        meditate_core::sound::AudioFileError::TooSlow => ui.global::<Tr>().invoke_file_too_slow(),
        meditate_core::sound::AudioFileError::Cancelled | meditate_core::sound::AudioFileError::Other(_) => {
            ui.global::<Tr>().invoke_audio_import_failed()
        }
    }
}

/// What the one name dialog names (#415): every create, rename and
/// import naming. The Slint side only knows its kind.
#[derive(Clone, Debug, PartialEq, Eq)]
enum NameTarget {
    PresetCreate,
    PresetRename(String),
    LabelCreate,
    LabelRename(i64),
    GuidedRename(String),
    BellRename(String),
    Import(ImportKind),
}

impl NameTarget {
    fn kind(&self) -> NameKind {
        match self {
            Self::PresetCreate => NameKind::PresetCreate,
            Self::PresetRename(_) => NameKind::PresetRename,
            Self::LabelCreate => NameKind::LabelCreate,
            Self::LabelRename(_) => NameKind::LabelRename,
            Self::GuidedRename(_) => NameKind::GuidedRename,
            Self::BellRename(_) => NameKind::BellRename,
            Self::Import(ImportKind::Bell) => NameKind::BellImport,
            Self::Import(ImportKind::Guided) => NameKind::GuidedImport,
        }
    }

    /// Whether another item of this kind holds `name`, ignoring case.
    /// A failed read answers "free": the write decides.
    fn taken(&self, name: &str) -> bool {
        use meditate_core::db::{
            is_bell_sound_name_taken_from_db, is_guided_file_name_taken_from_db,
            is_label_name_taken_from_db, is_preset_name_taken_from_db,
        };
        let Some(db) = lock_db() else { return false };
        match self {
            Self::PresetCreate => is_preset_name_taken_from_db(&db, name, ""),
            Self::PresetRename(uuid) => is_preset_name_taken_from_db(&db, name, uuid),
            Self::LabelCreate => is_label_name_taken_from_db(&db, name, 0),
            Self::LabelRename(id) => is_label_name_taken_from_db(&db, name, *id),
            Self::GuidedRename(uuid) => is_guided_file_name_taken_from_db(&db, name, uuid),
            Self::BellRename(uuid) => is_bell_sound_name_taken_from_db(&db, name, uuid),
            Self::Import(ImportKind::Bell) => is_bell_sound_name_taken_from_db(&db, name, ""),
            Self::Import(ImportKind::Guided) => is_guided_file_name_taken_from_db(&db, name, ""),
        }
        .unwrap_or(false)
    }
}

thread_local! {
    /// The open name dialog's target and typed name.
    static NAME_DIALOG: RefCell<Option<(NameTarget, meditate_core::naming::NameField)>> = const { RefCell::new(None) };
}

/// Open the one name dialog on `target` with `text` (empty for a
/// create). `subtitle` is an import's "Importing: <name> (m:ss)".
fn open_name_dialog(ui: &MainWindow, target: NameTarget, text: &str, subtitle: slint::SharedString) {
    let field = match target {
        NameTarget::PresetRename(_) | NameTarget::LabelRename(_) | NameTarget::GuidedRename(_) | NameTarget::BellRename(_) => {
            meditate_core::naming::NameField::renaming(text, |n| target.taken(n))
        }
        NameTarget::PresetCreate | NameTarget::LabelCreate | NameTarget::Import(_) => meditate_core::naming::NameField::new(text, |n| target.taken(n)),
    };
    ui.set_name_dialog_kind(target.kind());
    ui.set_name_dialog_text(text.into());
    ui.set_name_dialog_subtitle(subtitle);
    ui.set_name_dialog_busy(false);
    ui.set_name_dialog_progress(0.0);
    show_name_field(ui, &field);
    NAME_DIALOG.set(Some((target, field)));
    ui.set_modal(Modal::Name);
}

fn show_name_field(ui: &MainWindow, field: &meditate_core::naming::NameField) {
    ui.set_name_dialog_valid(field.can_save());
    ui.set_name_dialog_taken(field.note == meditate_core::naming::NameNote::Taken);
    ui.set_name_dialog_failed(field.note == meditate_core::naming::NameNote::SaveFailed);
}

/// The open dialog's target and trimmed name, while Save is on.
fn name_to_save() -> Option<(NameTarget, String)> {
    NAME_DIALOG.with_borrow(|open| {
        open.as_ref().filter(|(_, field)| field.can_save()).map(|(target, field)| (target.clone(), field.name().to_string()))
    })
}

/// Hand the write's result to the name dialog: it closes on success,
/// and otherwise stays open with the name and says why. `true` when
/// it closed.
fn name_saved(ui: &MainWindow, tag: &str, result: Option<Result<(), meditate_core::db::DbError>>) -> bool {
    let closed = NAME_DIALOG.with_borrow_mut(|open| match open {
        Some((_, field)) => {
            let closed = field.confirm(tag, result);
            show_name_field(ui, field);
            closed
        }
        // No dialog left to keep the name: a failure still says so.
        None => {
            if !matches!(result, Some(Ok(()))) {
                meditate_core::log(tag, &format!("failed with no dialog open: {result:?}"));
                show_failure(ui, ui.global::<Tr>().invoke_save_failed());
            }
            true
        }
    });
    if closed {
        NAME_DIALOG.set(None);
        close_modal(ui, Modal::Name);
    }
    closed
}

/// Store a converted import under `name` and show it where it
/// belongs: the bell chooser's category, or the selected guided file.
fn finish_import(
    ui: &MainWindow,
    kind: ImportKind,
    (uuid, name, dest, secs): (&str, &str, &str, u32),
    guided_sel: &RefCell<GuidedChoice>,
) -> Option<Result<(), meditate_core::db::DbError>> {
    let result = lock_db().map(|db| {
        if kind == ImportKind::Bell {
            // The stored type from the destination's name, a retry too.
            let mime = meditate_core::sound::import_target(std::path::Path::new(dest)).1;
            db.import_bell_sound(uuid, name, dest, mime, BELL_CHOOSER_TARGET.get().category()).map(drop)
        } else {
            db.import_guided_file(uuid, name, dest, secs).map(drop)
        }
    });
    if matches!(result, Some(Ok(()))) {
        if kind == ImportKind::Bell {
            refill_bell_chooser(ui);
            refresh_bell_rows(ui);
        } else {
            // From what was just stored: no second database read to fail.
            guided_sel.borrow_mut().imported(GuidedPick {
                uuid: Some(uuid.to_string()),
                ..GuidedPick::from_open_file(name.trim().to_string(), dest.to_string(), secs)
            });
            // Auto-starred: in both lists now (Manage Files may be
            // open through its Create row).
            guided_files_changed(ui);
            show_guided_sel(ui, &guided_sel.borrow());
        }
    }
    result
}

/// Push the starred `guided_files` rows into the Guided Setup
/// list (GM-F3). Mirrors GTK's `rebuild_starred_guided_list`:
/// query all rows, keep `is_starred`, render name + brief
/// duration. The Slint side shows a dim empty-state row when the
/// model is empty.
fn refresh_guided_files(ui: &MainWindow) {
    // Unreadable (said): the rows stay as shown.
    if let Some(items) = starred_file_items(ui) {
        app::put_rows(ui.get_guided_files(), items, |m| ui.set_guided_files(m));
    }
    // The widget lists the same rows.
    refresh_widget(ui);
}

/// The Starred Files rows, as Setup and the widget show them; `None`
/// (said) when they can't be read.
fn starred_file_items(ui: &MainWindow) -> Option<Vec<GuidedFileItem>> {
    use meditate_core::local_folder::StarredGuided;
    let starred = db_read(ui, "guided.starred", meditate_core::local_folder::starred_guided_from_db)?;
    let tr = ui.global::<Tr>();
    Some(starred
        .into_iter()
        .map(|entry| match entry {
            StarredGuided::Library(f) => guided_file_item(f),
            StarredGuided::Local { file, found } => {
                let detail = if found {
                    // Found means its length is read.
                    meditate_core::format::format_duration_brief(file.duration_secs.unwrap_or_default())
                } else {
                    tr.invoke_not_found().to_string()
                };
                GuidedFileItem {
                    uuid: meditate_core::local_folder::StarredGuidedId::Local(file.id).key().into(),
                    name: meditate_core::local_folder::file_name(&file.rel_path).into(),
                    subtitle: format!("{} · {detail}", tr.invoke_local_file()).into(),
                    is_starred: true,
                    missing: !found,
                }
            }
        })
        .collect())
}

/// Map a core `GuidedFile` row to the Slint list item (shared by
/// the Setup starred list and the Manage Files chooser).
fn guided_file_item(
    f: meditate_core::db::GuidedFile,
) -> GuidedFileItem {
    GuidedFileItem {
        uuid: f.uuid.into_string().into(),
        name: f.name.into(),
        subtitle: meditate_core::format::format_duration_brief(
            f.duration_secs,
        )
        .into(),
        is_starred: f.is_starred,
        missing: false,
    }
}

/// Push EVERY guided file (starred + not) into the Manage Files
/// chooser. Mirrors GTK's `rebuild_chooser_rows`.
fn refresh_guided_manage(ui: &MainWindow) {
    // Unreadable (said): the rows stay as shown.
    let Some(files) = db_read(ui, "guided.list", meditate_core::db::list_guided_files_from_db) else { return; };
    let items: Vec<GuidedFileItem> = files
    .into_iter()
    .map(guided_file_item)
    .collect();
    app::put_rows(ui.get_guided_manage_items(), items, |m| ui.set_guided_manage_items(m));
}

/// After a guided-file write: Manage Files (while open), the Starred
/// list, the widget and the Log's names. The selection follows where
/// the caller says.
fn guided_files_changed(ui: &MainWindow) {
    // The Log's cards name the files; the next render shows the change.
    reload_log_names();
    if ui.get_guided_manage_page() {
        refresh_guided_manage(ui);
    }
    refresh_guided_files(ui);
}

// ── Guided Local Folder (GitHub #4) ────────────────────────────────
// Core decides the rows and runs the refresh
// (meditate_core::local_folder); Kotlin walks the folder and reads
// lengths (MeditateLocalFolder) and hands the results back as events,
// taken in `poll_local_folder`. Mirrors GTK's src/local_folder.rs.

thread_local! {
    /// The open folder level, "" for the chosen folder itself.
    static LOCAL_DIR: RefCell<String> = const { RefCell::new(String::new()) };
    static LOCAL_JOB: RefCell<meditate_core::local_folder::LocalFolderJob> = RefCell::default();
    /// When the pages were last redrawn for lengths, and whether a
    /// redraw is due (at most one a second while lengths come in).
    static LOCAL_REDRAW: Cell<(Duration, bool)> = const { Cell::new((Duration::ZERO, false)) };
}

fn local_root() -> Option<String> {
    let db = lock_db()?;
    meditate_core::db::local_folder_from_db(&db).ok().flatten()
}

fn local_files(ui: &MainWindow, root: &str) -> Option<Vec<meditate_core::db::LocalGuidedFile>> {
    db_read(ui, "local.files", |db| meditate_core::db::list_local_files_from_db(db, root))
}

/// A Local Folder write; a failure says "Save failed" (these write
/// no event, so nothing else would tell the user).
fn local_save<T, E: std::fmt::Debug>(
    ui: &MainWindow,
    what: &str,
    f: impl FnOnce(&meditate_core::Database) -> Result<T, E>,
) -> Option<T> {
    let done = match lock_db() {
        Some(db) => f(&db).map_err(|e| format!("{e:?}")),
        None => Err("db not open".to_string()),
    };
    match done {
        Ok(v) => Some(v),
        Err(e) => {
            meditate_core::log("guided.local", &format!("{what} FAILED: {e}"));
            LOCAL_JOB.with_borrow_mut(|j| j.write_failed());
            // Once no other notice shows: a quiet walk's failure at start
            // must not take a recovered session's Undo away.
            show_notice_when_free(ui.global::<Tr>().invoke_save_failed(), FAILURE_SECS);
            None
        }
    }
}

fn set_local_starred(ui: &MainWindow, id: i64, starred: bool) {
    local_save(ui, "star", |db| db.set_local_file_starred(id, starred));
}

fn local_counts_text(ui: &MainWindow, folders: u32, files: u32) -> String {
    let tr = ui.global::<Tr>();
    let (folders, files) = meditate_core::local_folder::counts(folders, files);
    let folders = folders.map(|n| tr.invoke_n_folders(n as i32).to_string());
    let files = files.map(|n| tr.invoke_n_files(n as i32).to_string());
    folders.into_iter().chain(files).collect::<Vec<_>>().join(", ")
}

/// Walk the chosen folder (a walk running already walks the folder
/// chosen by its end). `tapped`: the user asked, so the end says how
/// it went and files that failed are tried again.
fn local_scan(ui: &MainWindow, tapped: bool) {
    let Some(root) = local_root() else { return };
    let Some(app) = android_app() else { return };
    // The refresh is marked open first ("Save failed": nothing begins).
    let began = local_save(ui, "start walk", |db| LOCAL_JOB.with_borrow_mut(|j| j.start_walk(db, &root, tapped)));
    // A walk that can't start ends as an unreachable folder and says so
    // (the Local Folder page draws it when it is next shown).
    if began == Some(true) && !guided::start_local_scan(app, &root) {
        use meditate_core::db::FolderScan;
        local_save(ui, "walk", |db| LOCAL_JOB.with_borrow_mut(|j| j.walk_finished(db, &FolderScan::Unreachable)));
        report_local_scan(ui);
    }
}

/// Once nothing runs: say how the scan went (core's rule), when no
/// other notice shows, so a scan's end never takes a session's Undo away.
fn report_local_scan(ui: &MainWindow) {
    use meditate_core::local_folder::ScanReport;
    // Nothing to settle while it runs: no lock on the database then.
    if LOCAL_JOB.with_borrow(|j| j.busy()) {
        return;
    }
    let tr = ui.global::<Tr>();
    match lock_db().and_then(|db| LOCAL_JOB.with_borrow_mut(|j| j.settle(&db))) {
        Some(ScanReport::Refreshed) => show_notice_when_free(tr.invoke_folder_refreshed(), 4),
        Some(ScanReport::Unreadable { files, folders }) => show_notice_when_free(tr.invoke_n_unreadable(files as i32, folders as i32), FAILURE_SECS),
        Some(ScanReport::Unreachable) => show_notice_when_free(tr.invoke_folder_not_reachable(), FAILURE_SECS),
        None => return,
    };
}

/// Hand every waiting length to Kotlin. When the reading can't
/// start, the user is told and a later scan asks again.
fn read_local_lengths(ui: &MainWindow) {
    let files = LOCAL_JOB.with_borrow_mut(|j| j.take_all());
    let Some(root) = files.first().map(|f| f.root.clone()) else { return };
    let batch: Vec<_> = files.iter().map(|f| (f.id, f.doc_id.clone().unwrap_or_default())).collect();
    if android_app().is_some_and(|app| guided::read_local_lengths(app, &root, &batch)) {
        return;
    }
    LOCAL_JOB.with_borrow_mut(|j| {
        for f in &files {
            j.length_done(f.id, meditate_core::local_folder::Read::Dropped);
        }
        j.write_failed();
    });
    show_failure(ui, ui.global::<Tr>().invoke_couldnt_read_audio());
}

/// Make Local Folder file `id` the current Guided file; whether it did.
/// One not found (gone, another folder, no length) says so.
fn select_local_file(ui: &MainWindow, guided_sel: &RefCell<GuidedChoice>, id: i64) -> bool {
    // A read, not a write: a running refresh goes on (#411).
    let Some(found) = db_read(ui, "guided.local", |db| meditate_core::db::find_local_file_from_db(db, id)) else { return false; };
    let Some(pick) = found.and_then(|file| GuidedPick::from_local(&file, local_root().as_deref())) else {
        // Never over an Undo offer, as the read failure.
        show_notice_when_free(ui.global::<Tr>().invoke_file_not_found(), FAILURE_SECS);
        return false;
    };
    guided_sel.borrow_mut().select(Some(pick));
    show_guided_sel(ui, &guided_sel.borrow());
    true
}

/// Redraw the Local Folder page for its open level.
fn refresh_local_page(ui: &MainWindow) {
    use meditate_core::local_folder::{self as lf, FolderRow, ListSort};
    // Unreadable (said): the page stays as shown.
    let Some(root) = db_read(ui, "local.root", meditate_core::db::local_folder_from_db) else { return };
    let Some(root) = root else {
        ui.set_local_has_folder(false);
        return;
    };
    let tr = ui.global::<Tr>();
    let dir = LOCAL_DIR.with_borrow(Clone::clone);
    let (unreachable, busy, percent) = LOCAL_JOB.with_borrow(|j| (j.unreachable(), j.busy(), j.percent()));
    let Some(files) = local_files(ui, &root) else { return };
    ui.set_local_has_folder(true);
    ui.set_local_unreachable(unreachable);
    ui.set_local_top(dir.is_empty());
    let folder_name = meditate_core::local_folder::tree_folder_name(&root);
    if dir.is_empty() {
        ui.set_local_title(ui.global::<Tr>().invoke_local_folder_title());
        ui.set_local_path("".into());
    } else {
        let (title, parent) = lf::folder_title(&dir);
        ui.set_local_title(title.into());
        ui.set_local_path(parent.unwrap_or_default().into());
    }
    let count = tr.invoke_n_files(lf::folder_line(&files) as i32);
    ui.set_local_folder_line(format!("{folder_name} · {count}").into());
    ui.set_local_busy(busy);
    ui.set_local_percent(percent.map(|n| tr.invoke_percent(n as i32)).unwrap_or_default());

    let (list_on, sort) = match lock_db() {
        Some(db) => (lf::list_view_on_from_db(&db).unwrap_or(false), lf::list_sort_from_db(&db).unwrap_or(ListSort::Name)),
        None => (false, ListSort::Name),
    };
    ui.set_local_view(i32::from(list_on));
    ui.set_local_sort(ListSort::ORDER.iter().position(|s| *s == sort).unwrap_or(0) as i32);

    let file_row = |f: &meditate_core::db::LocalGuidedFile, with_folder: bool| {
        let lf::FileParts { folder, secs, plays } = lf::file_parts(f, with_folder);
        let plays = match plays {
            0 => tr.invoke_never_played().to_string(),
            n => tr.invoke_played_n(n as i32).to_string(),
        };
        let parts: Vec<String> =
            folder.into_iter().chain([meditate_core::format::format_duration_brief(secs), plays]).collect();
        LocalRow {
            is_folder: false,
            key: f.id.to_string().into(),
            title: lf::file_name(&f.rel_path).into(),
            subtitle: parts.join(" · ").into(),
            starred: f.is_starred,
        }
    };
    let rows: Vec<LocalRow> = if dir.is_empty() && list_on {
        lf::list_view(&files, sort).into_iter().map(|f| file_row(f, true)).collect()
    } else {
        lf::folder_view(&files, &dir)
            .into_iter()
            .map(|row| match row {
                FolderRow::Folder { name, path, folders, files } => LocalRow {
                    is_folder: true,
                    key: path.into(),
                    title: name.into(),
                    subtitle: local_counts_text(ui, folders, files).into(),
                    starred: false,
                },
                FolderRow::File(f) => file_row(f, false),
            })
            .collect()
    };
    app::put_rows(ui.get_local_rows(), rows, |m| ui.set_local_rows(m));
}

/// A guided or bell import's conversion: its progress while it runs,
/// then the result. A converted file is stored under the typed name
/// (the starred `guided_files` row and the selection, or the bell
/// chooser's category, as GTK's import on_done); a failed store keeps
/// the dialog open with the name and the converted file for a retry. A
/// failed conversion closes it: its picked source is used up, so a
/// retry starts from a fresh pick (as GTK).
fn poll_import_result(
    ui: &MainWindow,
    events: &[app::Event],
    finalize: &Slot<GuidedImportFinalize>,
    converted: &Slot<ImportConverted>,
    guided_sel: &Rc<RefCell<GuidedChoice>>,
) {
    let Some(app) = android_app() else { return };
    // A clone, so no borrow is held while the slot is cleared below.
    let Some((kind, uuid, name, dest, secs)) = finalize.borrow().clone() else { return };
    let result = events.iter().find_map(|event| match event {
        app::Event::ImportResult(run, raw) if *run == uuid => Some(meditate_core::sound::parse_import_result(raw)),
        _ => None,
    });
    let Some(res) = result else {
        // Still converting: feed the Converting button's fill.
        if let Some(pct) = guided::import_progress(app, &uuid) {
            ui.set_name_dialog_progress(f32::from(pct) / 100.0);
        }
        return;
    };
    // A guided file sync couldn't carry is refused, and removed, like GTK's.
    let res = if kind == ImportKind::Bell {
        res
    } else {
        res.and_then(|()| meditate_core::sound::keep_if_syncable(std::path::Path::new(&dest)))
    };
    *finalize.borrow_mut() = None;
    ui.set_name_dialog_busy(false);
    let tag = kind.log_tag();
    match res {
        Ok(()) => {
            ui.set_name_dialog_progress(1.0);
            let stored = finish_import(ui, kind, (&uuid, &name, &dest, secs), guided_sel);
            if !name_saved(ui, tag, stored) {
                *converted.borrow_mut() = Some((uuid, dest, secs));
            }
        }
        Err(e) => {
            meditate_core::log(tag, &format!("import failed: {e:?}"));
            NAME_DIALOG.set(None);
            close_modal(ui, Modal::Name);
            show_failure(ui, audio_file_error_text(ui, &e));
        }
    }
}

/// Every drop file (`drop_file`): the widget tap, the Guided, bell and
/// folder picks, the export and the CSV results. Returns the folder
/// pick for `poll_local_folder`.
fn poll_drop_files(
    ui: &MainWindow,
    state: &Rc<RefCell<AppState>>,
    guided_sel: &Rc<RefCell<GuidedChoice>>,
    create_import: &Rc<Cell<bool>>,
    guided_import_src: &Slot<(String, u32)>,
) -> Option<String> {
    let app = android_app()?;
    try_widget_deep_link(ui, state);
    let tr = ui.global::<Tr>();
    let mut pick_error = try_guided_pick(ui, guided_sel, create_import, guided_import_src);
    // A bell-sound pick goes straight into the shared import dialog.
    match guided::take_pending_sound_pick(app) {
        Some(Ok(pick)) => {
            meditate_core::log("sound.import", &format!("pick: {} ({}s)", pick.display_name, pick.duration_secs));
            // Core's 10 MB cap, checked before the name dialog like GTK:
            // sync never uploads a bigger bell sound.
            let size = std::fs::metadata(&pick.path).map_or(0, |m| m.len());
            if meditate_core::sound::is_within_size_limit(size) {
                crate::app::remove_other_picked_copies(std::path::Path::new(&pick.path));
                present_guided_import_dialog(ui, guided_import_src, &pick.path, &pick.display_name, pick.duration_secs, ImportKind::Bell);
            } else {
                meditate_core::log("sound.import", &format!("pick refused: {size} bytes over the cap"));
                let _ = std::fs::remove_file(&pick.path);
                pick_error = Some(tr.invoke_file_too_large());
            }
        }
        Some(Err(e)) => {
            meditate_core::log("sound.import", &format!("pick refused: {e:?}"));
            pick_error = Some(audio_file_error_text(ui, &e));
        }
        None => {}
    }
    if let Some(text) = pick_error {
        show_failure(ui, text);
    }
    if let Some(res) = guided::take_export_result(app) {
        match res {
            Ok(()) => show_notice(ui, tr.invoke_exported(), None, 4),
            Err(e) => {
                meditate_core::log("data.export", &format!("copy failed: {e:?}"));
                show_failure(ui, tr.invoke_export_failed());
            }
        }
    }
    // A CSV import: read it whole, ask when lines can't be read, then
    // write it in one go, like GTK's main-loop import.
    if let Some(pick) = guided::take_csv_pick(app) {
        let read = match pick {
            // The copy into app storage failed: there is no file, but
            // the user still hears about it.
            Err(e) => Err(format!("copy FAILED: {e}")),
            Ok((path, kind)) => {
                let p = std::path::PathBuf::from(&path);
                let parsed = meditate_core::data_io::CsvFormat::parse(&kind).read(&p);
                let _ = std::fs::remove_file(&p);
                parsed.map_err(|e| format!("kind={kind} {e:?}"))
            }
        };
        match read {
            Err(e) => {
                meditate_core::log("data.import", &format!("FAILED: {e}"));
                show_failure(ui, tr.invoke_import_failed());
            }
            Ok(parsed) => match parsed.question() {
                None => write_import(ui, &parsed),
                Some(question) => {
                    ui.set_import_question(import_question_text(ui, &question).into());
                    ui.set_import_can_write(question.can_import);
                    PENDING_IMPORT.set(Some(parsed));
                    ui.set_modal(Modal::ImportUnreadable);
                }
            },
        }
    }
    guided::take_folder_pick(app)
}

/// Each tick: adopt a chosen folder, a finished walk and read
/// lengths, then say how a finished scan went.
fn poll_local_folder(ui: &MainWindow, events: &[app::Event], picked: Option<String>) {
    use meditate_core::local_folder::Read;
    let mut changed = false;
    // A new folder or walk: its rows change, not only lengths.
    let mut rows = false;
    // Not saved ("Save failed"): the old folder stays as it was, as on Linux.
    if picked.is_some_and(|tree| local_save(ui, "set folder", |db| db.set_local_folder(&tree)).is_some()) {
        LOCAL_DIR.with_borrow_mut(String::clear);
        LOCAL_JOB.with_borrow_mut(|j| j.folder_chosen());
        local_scan(ui, false);
        changed = true;
        rows = true;
    }
    for event in events {
        match event {
            app::Event::Scan(raw) => {
                let scan = crate::app::parse_local_scan(raw);
                // A failed save is not an unreachable folder: it says "Save failed".
                let again = local_save(ui, "apply scan", |db| LOCAL_JOB.with_borrow_mut(|j| j.walk_finished(db, &scan)));
                if again == Some(true) {
                    local_scan(ui, false);
                }
                rows = true;
            }
            app::Event::Length(id, secs) => {
                // Core stores it by its rule; a failed save of one that counts says so.
                if local_save(ui, "length", |db| LOCAL_JOB.with_borrow_mut(|j| j.finish_read(db, *id, *secs))).is_none() {
                    LOCAL_JOB.with_borrow_mut(|j| j.length_done(*id, Read::Dropped));
                }
            }
            _ => continue,
        }
        changed = true;
    }
    let now = meditate_core::time::boot_time_now();
    let (last, due) = LOCAL_REDRAW.get();
    let second_gone = now >= last + Duration::from_secs(1);
    if !(changed || due && second_gone) {
        return;
    }
    if changed {
        // A file queued again while its old version was read goes now.
        read_local_lengths(ui);
        report_local_scan(ui);
    }
    // While lengths come in, the pages redraw at most once a second (as on Linux).
    if changed && !rows && !second_gone && LOCAL_JOB.with_borrow(|j| j.busy()) {
        LOCAL_REDRAW.set((last, true));
        return;
    }
    LOCAL_REDRAW.set((now, false));
    if ui.get_local_page() {
        refresh_local_page(ui);
    }
    refresh_guided_files(ui);
}

/// A single-value slot shared between UI callbacks.
type Slot<T> = std::rc::Rc<std::cell::RefCell<Option<T>>>;

/// An import between the name-dialog confirm and the worker's
/// result: (kind, uuid, name, dest, secs).
type GuidedImportFinalize = (ImportKind, String, String, String, u32);

/// A guided or bell import converted, whose insert failed: (uuid,
/// dest, secs). The name dialog stays open; its next Save inserts
/// the converted file again, and Cancel removes it.
type ImportConverted = (String, String, u32);

/// Open the name dialog for a picked source (path, display name,
/// probed secs). Shared by the "Import File" button (current pick),
/// the Manage Files "Create new…" row (fresh pick) and the bell
/// chooser's import (kind 1). Mirrors GTK's `import_picked_file`.
fn present_guided_import_dialog(
    ui: &MainWindow,
    guided_import_src: &Slot<(String, u32)>,
    src_path: &str,
    display_name: &str,
    secs: u32,
    kind: ImportKind,
) {
    meditate_core::log(
        kind.log_tag(),
        &format!("import: {display_name} ({secs}s)"),
    );
    *guided_import_src.borrow_mut() =
        Some((src_path.to_string(), secs));
    let default_name = meditate_core::sound::display_name_from_path(std::path::Path::new(display_name));
    let subtitle = ui.global::<Tr>().invoke_importing(
        display_name.into(),
        meditate_core::format::format_duration_brief(secs).into(),
    );
    open_name_dialog(ui, NameTarget::Import(kind), &default_name, subtitle);
}

/// Resolve a starred-list tap to a `GuidedPick` (carries the uuid
/// for save attribution, unlike a transient Open-File pick).
/// `None` if the row vanished (raced a Manage-Files delete) —
/// the caller bails like GTK's row-activated handler.
fn guided_file_by_uuid(uuid: &str) -> Option<GuidedPick> {
    let db = lock_db()?;
    let row = meditate_core::db::find_guided_file_by_uuid_from_db(&db, uuid).ok().flatten()?;
    Some(GuidedPick::from_library(&row, &local_guided_dir()?))
}

/// The selected library file was renamed or deleted (Manage Files, or
/// a sync): show its new name, or clear it. Undo of that delete
/// selects it again. The caller keeps this off a running session and
/// the Done page, whose Save reads the selection.
fn follow_guided_sel(ui: &MainWindow, guided_sel: &RefCell<GuidedChoice>) {
    let Some(dir) = local_guided_dir() else { return };
    if lock_db().map(|db| guided_sel.borrow_mut().follow(&db, &dir)) == Some(true) {
        show_guided_sel(ui, &guided_sel.borrow());
    }
}

/// Resolve a preset by uuid to the core row (carries the
/// `config_json` Apply needs + the `mode` guard). `None` when
/// the row is gone (raced a peer delete) — caller bails like
/// GTK's `on_preset_row_activated` match.
/// The preset `uuid`; `None` when it is gone or can't be read (said).
fn find_preset_by_uuid(ui: &MainWindow, uuid: &str) -> Option<meditate_core::db::Preset> {
    db_read(ui, "presets.find", |db| meditate_core::db::find_preset_by_uuid_from_db(db, uuid)).flatten()
}

/// Apply a `PresetConfig` JSON blob for `mode` and re-read the
/// whole Setup surface — the Android analogue of GTK's
/// `apply_config`. Used by the row tap and the widget; the snackbar
/// Undo re-applies its snapshot through `apply_preset`, as GTK's Undo
/// calls the same `apply_config(&snapshot)`.
///
/// Returns `false` on parse or a failed write, and then the
/// snackbar says so, like GTK; nothing of the preset was stored.
fn apply_preset_json(
    ui: &MainWindow,
    json: &str,
    mode: meditate_core::SessionMode,
) -> bool {
    // A newer version's entry, over sync: nothing is applied.
    let cfg = match meditate_core::preset_config::PresetConfig::from_json(json) {
        Ok(cfg) => cfg,
        Err(e) => {
            meditate_core::log("preset.apply", &format!("unreadable: {e}"));
            show_failure(ui, ui.global::<Tr>().invoke_preset_unreadable());
            return false;
        }
    };
    apply_preset(ui, &cfg, mode)
}

/// `apply()` does all the DB writes, the length included; the lock
/// is dropped before the UI reloads from the DB (it re-locks).
fn apply_preset(ui: &MainWindow, cfg: &meditate_core::preset_config::PresetConfig, mode: meditate_core::SessionMode) -> bool {
    // Core stores all of it, the length included, or nothing; the
    // reload shows what is stored.
    let outcome = lock_db().map(|db| meditate_core::preset_config::apply(&db, cfg, mode, service::dnd_supported()));
    if !setting_saved(ui, "preset.apply", outcome) {
        return false;
    }
    load_setup_for_mode(ui, mode);
    refresh_bell_rows(ui);
    refresh_preset_list(ui, mode);
    true
}

/// Setup as stored: the pre-apply state the snackbar Undo re-applies
/// and what Save Settings stores (GTK's `snapshot_current_setup`).
/// Never the page's copy.
fn snapshot_setup(ui: &MainWindow, mode: meditate_core::SessionMode) -> Option<meditate_core::preset_config::PresetConfig> {
    // A setup that can't be read is no preset: "Save failed" (#291).
    let outcome = lock_db().map(|db| meditate_core::preset_config::current_setup(&db, mode));
    read_or_say(ui, "preset.snapshot", outcome)
}

/// Push the chooser's `label-items` array (with `selected`
/// flagged on `current_id`'s row) into the Slint window. Used
/// on every chooser open + after a CRUD action so the user
/// sees the post-change state.
/// False (said) when the labels can't be read: the rows stay.
fn refresh_chooser_items(ui: &MainWindow, current_id: Option<i64>) -> bool {
    let Some(labels) = list_labels_with_selection(ui, current_id) else { return false };
    let items: Vec<LabelItem> = labels
        .into_iter()
        .map(|(id, name, selected)| LabelItem {
            id: id as i32,
            name: name.into(),
            selected,
        })
        .collect();
    app::put_rows(ui.get_label_items(), items, |m| ui.set_label_items(m));
    true
}

/// Pull the active mode's resolved label name out of the DB and
/// write it into the Setup ExpanderRow's `label-name` subtitle.
fn refresh_setup_label_name(ui: &MainWindow, mode: meditate_core::SessionMode) {
    // Unreadable: the row keeps its name, said (#308).
    if let Some(label) = setup_read(ui, "setup.label", |db| meditate_core::labels::resolve_label_for_mode(db, mode)) {
        ui.set_label_name(label.map(|l| l.name).unwrap_or_default().into());
    }
}

/// Read the persisted sync state and push it into the
/// sync-indicator Slint properties, like GTK's
/// `refresh_sync_status` (`meditate-gtk/src/window/imp.rs`).
fn refresh_sync_indicator(ui: &MainWindow) {
    use meditate_core::sync::indicator::{state_from_db, status_buttons, StatusButton, SyncIndicatorState};
    let Some(db) = lock_db() else {
        ui.set_sync_tone(SyncTone::Hidden);
        close_modal(ui, Modal::SyncStatus);
        return;
    };
    let syncing = SYNC_COORDINATOR.is_in_flight();
    let tr = ui.global::<Tr>();
    let state = state_from_db(&db, syncing);
    let buttons = status_buttons(&state);
    let (title, body) = match &state {
        SyncIndicatorState::Hidden => (String::new(), String::new()),
        SyncIndicatorState::Syncing => (tr.invoke_syncing().to_string(), String::new()),
        SyncIndicatorState::Error { reason, .. } => (
            tr.invoke_sync_failed().to_string(),
            reason.map(|r| failure_reason_text(ui, r)).unwrap_or_default(),
        ),
        SyncIndicatorState::NotSynced(files) => {
            let lines: Vec<String> = files.iter().map(|f| not_synced_line(ui, f)).collect();
            (tr.invoke_not_synced().to_string(), lines.join("\n"))
        }
        SyncIndicatorState::NeedsPassword => (tr.invoke_sync_needs_password().to_string(), String::new()),
        SyncIndicatorState::OkWithTs(ts) => (sync_ago_text(ui, *ts), String::new()),
        SyncIndicatorState::OkNoTs => (tr.invoke_sync_waiting_first().to_string(), String::new()),
    };
    use meditate_core::sync::indicator::SyncTone as Tone;
    ui.set_sync_tone(match state.tone() {
        Tone::Hidden => SyncTone::Hidden,
        Tone::Busy => SyncTone::Busy,
        Tone::Warning => SyncTone::Warning,
        Tone::Success => SyncTone::Success,
        Tone::Waiting => SyncTone::Waiting,
    });
    ui.set_sync_indicator_tooltip(title.into());
    ui.set_sync_status_body(body.into());
    ui.set_sync_status_prefs(buttons.contains(&StatusButton::Preferences));
    ui.set_sync_status_sync(buttons.contains(&StatusButton::SyncNow));
    ui.set_sync_status_password(buttons.contains(&StatusButton::EnterPassword));
    if buttons.is_empty() {
        close_modal(ui, Modal::SyncStatus);
    }
}

/// Why the last sync failed. Like GTK's.
fn failure_reason_text(ui: &MainWindow, key: meditate_core::sync::indicator::SyncFailureKey) -> String {
    use meditate_core::sync::indicator::SyncFailureKey;
    let tr = ui.global::<Tr>();
    match key {
        SyncFailureKey::Network => tr.invoke_conn_network(),
        SyncFailureKey::Unauthorized => tr.invoke_conn_unauthorized(),
        SyncFailureKey::Server(None) => tr.invoke_conn_server(),
        SyncFailureKey::Server(Some(status)) => tr.invoke_reason_server(i32::from(status)),
        SyncFailureKey::Redirected => tr.invoke_reason_redirected(),
        SyncFailureKey::UnreadableReply => tr.invoke_reason_unreadable(),
        SyncFailureKey::LocalDatabase => tr.invoke_reason_database(),
        SyncFailureKey::LocalFile => tr.invoke_reason_local_file(),
        SyncFailureKey::NotWebDavRoot => tr.invoke_conn_not_webdav(),
        // The Keystore is always there; only Linux can lack a keyring.
        SyncFailureKey::Keyring | SyncFailureKey::NoKeyring => tr.invoke_keystore_read_failed(),
    }
    .to_string()
}

/// One file that wasn't synced, as the status lists it. Like GTK's.
fn not_synced_line(ui: &MainWindow, file: &meditate_core::sync::indicator::NotSynced) -> String {
    use meditate_core::sync::uploads::SyncRefusal;
    let tr = ui.global::<Tr>();
    let name = slint::SharedString::from(file.name.as_str());
    match file.reason {
        SyncRefusal::TooLargeToSync => tr.invoke_file_too_large_to_sync(name),
        SyncRefusal::TooLargeForServer => tr.invoke_file_too_large_for_server(name),
        SyncRefusal::ServerFull => tr.invoke_file_server_full(name),
        SyncRefusal::TooLargeToDownload => tr.invoke_file_too_large_to_download(name),
        SyncRefusal::Unreadable => tr.invoke_file_unreadable(name),
        SyncRefusal::NotSaved => tr.invoke_file_not_saved(name),
        SyncRefusal::Refused(status) => tr.invoke_file_refused(name, i32::from(status)),
    }
    .to_string()
}

/// "Synced N ago": core picks the bucket (`synced_ago_key`), the
/// catalogue the words; GTK's `format_synced_ago`.
fn sync_ago_text(ui: &MainWindow, unix_ts: i64) -> String {
    let tr = ui.global::<Tr>();
    use meditate_core::format::SyncedAgoKey;
    let secs_ago = meditate_core::time::unix_now() - unix_ts;
    match meditate_core::format::synced_ago_key(secs_ago) {
        SyncedAgoKey::JustNow => tr.invoke_synced_just_now().to_string(),
        SyncedAgoKey::Minutes(n) => tr.invoke_synced_min(n as i32).to_string(),
        SyncedAgoKey::Hours(n) => tr.invoke_synced_hours(n as i32).to_string(),
        SyncedAgoKey::Days(n) => tr.invoke_synced_days(n as i32).to_string(),
    }
}

/// Seconds as hours and minutes ("1 h 5 min").
fn hm_text(ui: &MainWindow, secs: i64) -> String {
    render_hm(ui, meditate_core::format::hm_secs_key(secs))
}

/// Android-side renderer for `meditate_core::format::HmKey`
/// ("1h 4m" / "5m" / "–"), through the translated `Tr` units.
/// Mirrors GTK's `render_hm` at `meditate-gtk/src/format.rs:18`.
fn render_hm(ui: &MainWindow, key: meditate_core::format::HmKey) -> String {
    use meditate_core::format::HmKey;
    let tr = ui.global::<Tr>();
    match key {
        HmKey::Empty => "–".to_string(),
        HmKey::MinsOnly(m) => tr.invoke_n_mins(m as i32).to_string(),
        HmKey::HoursOnly(h) => tr.invoke_n_hours(h as i32).to_string(),
        HmKey::HoursMins(h, m) => tr.invoke_hm(h as i32, m as i32).to_string(),
    }
}

/// Refresh the Stats page from one read. A failed read keeps what the
/// page shows and says so while Stats is on screen (#308).
fn refresh_stats(ui: &MainWindow) {
    // Off the Stats tab only the Timer screen's streak line shows;
    // entering it reloads (`nav_changed`).
    if ui.get_nav_page() != 1 {
        if let Some(streak) = stats_read(ui, |db, _| meditate_core::db::get_streak_from_db(db, meditate_core::time::today_local())) {
            show_streak_line(ui, streak);
        }
        return;
    }
    let shown = ui.get_stat_chart_period();
    if let Some(page) = stats_read(ui, |db, now| stats_page(db, now, shown)) {
        show_stats(ui, page, shown);
    }
}

/// The Timer screen's streak line, like GTK's streak chip.
fn show_streak_line(ui: &MainWindow, streak: u32) {
    ui.set_streak_text(match meditate_core::format::streak_key(streak) {
        meditate_core::format::StreakKey::Zero => ui.global::<Tr>().invoke_streak_zero(),
        meditate_core::format::StreakKey::Days(n) => ui.global::<Tr>().invoke_streak_days(n as i32),
    });
}

/// The Stats page with the chart of period index `shown`.
fn stats_page(db: &meditate_core::Database, now: i64, shown: i32) -> meditate_core::db::Result<meditate_core::insights::StatsPage> {
    meditate_core::insights::stats_page_from_db(db, now, week_start_dow(), chart_period_from_index(shown))
}

fn show_stats(ui: &MainWindow, page: meditate_core::insights::StatsPage, shown: i32) {
    let (streak, total, count) = (page.input.best_streak, page.total_secs, page.input.session_count);
    use meditate_core::format::{mini_stat_value, MiniStatValue, NO_DATA};
    ui.set_stat_streak(match mini_stat_value(streak.into()) {
        MiniStatValue::NoData => NO_DATA.into(),
        MiniStatValue::Value(_) => ui.global::<Tr>().invoke_n_days(i32::try_from(streak).unwrap_or(i32::MAX)),
    });
    ui.set_stat_total(
        render_hm(ui, meditate_core::format::hm_compact_key(total))
        .into(),
    );
    ui.set_stat_sessions(
        render_mini_stat(count).into(),
    );

    // Daily-goal hero. Mirrors GTK's `reload_goal_ring`.
    let g = page.goal;
    let mins = |m| render_hm(ui, meditate_core::format::hm_mins_key(m));
    let today_str = mins(g.today_mins);
    let goal_str = mins(g.goal_mins);

    ui.set_stat_goal_pct(g.arc_pct as f32);
    ui.set_stat_goal_pct_label(format!("{}%", g.display_pct).into());
    ui.set_stat_goal_progress(format!("{today_str} / {goal_str}").into());
    let sub = match g.status {
        // GTK appends a "✓" here, but the Android 15 system
        // font has no U+2713 glyph (renders as a tofu box —
        // same coverage gap that bit the labels chooser
        // check-mark). Drop it; the copy reads fine without.
        meditate_core::goal::GoalStatus::Reached => ui
            .global::<Tr>()
            .invoke_goal_reached(today_str.clone().into())
            .to_string(),
        meditate_core::goal::GoalStatus::InProgress => {
            let remaining = mins(g.remaining_mins);
            ui.global::<Tr>()
                .invoke_goal_to_go(remaining.into())
                .to_string()
        }
    };
    ui.set_stat_goal_sub(sub.into());

    show_streak_line(ui, page.input.current_streak);
    let rows: Vec<InsightRow> = page.insights
        .into_iter()
        .map(|k| {
            let accent = k.is_accent();
            let icon = insight_icon(&k);
            let (title, body) = render_insight(ui, &k);
            InsightRow {
                title: title.into(),
                body: body.into(),
                accent,
                icon,
            }
        })
        .collect();
    app::put_rows(ui.get_stat_insights(), rows, |m| ui.set_stat_insights(m));

    // By-label totals (S-4). Empty Vec ⇒ the Slint section
    // hides itself (`stat-label-totals.length > 0` gate),
    // mirroring GTK's `reload_label_totals` visibility logic.
    let label_rows: Vec<LabelTotalRow> =
        page.label_totals
            .into_iter()
            .map(|(name, secs, n)| {
                let dur = hm_text(ui, secs);
                let subtitle = ui.global::<Tr>().invoke_day_caption(n as i32, dur.into());
                LabelTotalRow {
                    name: name.into(),
                    subtitle,
                }
            })
            .collect();
    app::put_rows(ui.get_stat_label_totals(), label_rows, |m| ui.set_stat_label_totals(m));

    // Contribution heatmap (S-6): 91 cells, 13 weeks of 7, column-major
    // from core. Mirrors GTK's `reload_contrib_grid`.
    let cells: Vec<ContribCellData> = page.heatmap
        .iter()
        .map(|c| ContribCellData { level: c.level as i32, future: c.is_future, today: c.is_today })
        .collect();
    // Range caption: oldest-cell month – current month.
    let range = match (page.heatmap.first(), page.heatmap.iter().find(|c| c.is_today)) {
        (Some(first), Some(today)) => format!("{} – {}", locale_date(first.date, "MMM", "%b"), locale_date(today.date, "MMM", "%b")),
        _ => String::new(),
    };
    app::put_rows(ui.get_stat_contrib_cells(), cells, |m| ui.set_stat_contrib_cells(m));
    ui.set_stat_contrib_range(range.into());

    render_chart(ui, &page.chart, shown);
}

/// `read` on the database at the current time. A failure or no database leaves
/// the page as it is and says the read text while Stats shows;
/// entering Stats refreshes, so one off screen is said on arrival.
fn stats_read<T>(ui: &MainWindow, read: impl FnOnce(&meditate_core::Database, i64) -> meditate_core::db::Result<T>) -> Option<T> {
    match lock_db().map(|db| read(&db, meditate_core::time::unix_now())) {
        Some(Ok(value)) => Some(value),
        failed => {
            meditate_core::log("stats.read", &format!("failed: {:?}", failed.map(|r| r.err())));
            if ui.get_nav_page() == 1 {
                // Entering Stats reads again.
                say_unreadable(ui);
            }
            None
        }
    }
}

/// Map the Stats chart SegmentedButton index (0 Week / 1
/// Month / 2 3-Months / 3 Year) to a `ChartPeriod`. Order
/// matches the Slint `items` array.
fn chart_period_from_index(i: i32) -> meditate_core::date_math::ChartPeriod {
    use meditate_core::date_math::ChartPeriod;
    match i {
        1 => ChartPeriod::FourWeeks,
        2 => ChartPeriod::ThreeMonths,
        3 => ChartPeriod::OneYear,
        _ => ChartPeriod::Week,
    }
}

/// A chart label's text in the phone's locale. Mirrors GTK's
/// `x_label_text`.
fn chart_x_label(label: meditate_core::date_math::XLabel) -> String {
    use meditate_core::date_math::XLabelKind;
    match label.kind {
        XLabelKind::Weekday => locale_date(label.date, "EEE", "%a"),
        XLabelKind::MonthShortDay => locale_date(label.date, "MMMd", "%b %-d"),
        XLabelKind::MonthLetter => meditate_core::date_math::month_initial(&locale_date(label.date, "MMMMM", "%b")),
    }
}

thread_local! {
    /// The period index the chart's bars show, for a change whose read
    /// failed; none before the first chart.
    static SHOWN_PERIOD: Cell<Option<i32>> = const { Cell::new(None) };
}

/// The chart alone, on a period change. A failed
/// read puts the period back to the one the bars show.
fn refresh_chart(ui: &MainWindow) {
    let shown = ui.get_stat_chart_period();
    match stats_read(ui, |db, now| meditate_core::insights::chart_from_db(db, now, chart_period_from_index(shown))) {
        Some(chart) => render_chart(ui, &chart, shown),
        None => if let Some(shown) = SHOWN_PERIOD.get() {
            ui.set_stat_chart_period(shown);
        },
    }
}

/// Draw `data`, the bars of period index `shown`: bars, their labels,
/// the line and the axis.
fn render_chart(ui: &MainWindow, data: &[(chrono::NaiveDate, i64)], shown: i32) {
    SHOWN_PERIOD.set(Some(shown));
    let period = chart_period_from_index(shown);
    let series: Vec<i64> = data.iter().map(|(_, d)| *d).collect();
    let ticks = meditate_core::date_math::chart_y_axis_ticks(&series);
    let bars: Vec<f32> = series.iter().map(|v| (*v as f32 / ticks.max as f32).clamp(0.0, 1.0)).collect();
    let labels: Vec<ChartLabel> = meditate_core::date_math::chart_x_labels(data, period)
        .into_iter()
        .map(|l| ChartLabel { text: chart_x_label(l).into(), index: l.index as i32, span: l.span as i32 })
        .collect();
    app::put_rows(ui.get_stat_chart_labels(), labels, |m| ui.set_stat_chart_labels(m));

    // Axis caption tracks the aggregation tier (the
    // decision lives in core; the render goes through Tr).
    use meditate_core::date_math::ChartUnit;
    ui.set_stat_chart_unit(
        match period.unit() {
            ChartUnit::Day => ui.global::<Tr>().invoke_minutes_per_day(),
            ChartUnit::Week => ui.global::<Tr>().invoke_minutes_per_week(),
            ChartUnit::Month => ui.global::<Tr>().invoke_minutes_per_month(),
        },
    );
    ui.set_stat_chart_ymax(hm_text(ui, ticks.max).into());
    ui.set_stat_chart_ymid(hm_text(ui, ticks.mid).into());
    let (line, area) = app::chart_paths(&bars);
    ui.set_stat_chart_line_cmd(line.into());
    ui.set_stat_chart_area_cmd(area.into());
    app::put_rows(ui.get_stat_chart_bars(), bars, |m| ui.set_stat_chart_bars(m));
}

/// An insight row's icon, a bundled SVG in place of GTK's glyph (which
/// tofus on the FP5's font); a trend picks up or down by its sign, as
/// GTK's glyph does.
fn insight_icon(key: &meditate_core::insights::InsightKey) -> InsightIcon {
    use meditate_core::insights::{InsightKey, Trend};
    match key {
        InsightKey::CurrentStreak { .. } => InsightIcon::Streak,
        InsightKey::WeekOverWeek { trend, .. } | InsightKey::ThirtyDayTrend { trend, .. } => match trend {
            Trend::Up => InsightIcon::TrendUp,
            Trend::Down => InsightIcon::TrendDown,
        },
        InsightKey::PreferredTime { .. } => InsightIcon::PreferredTime,
        InsightKey::TypicalSession { .. } => InsightIcon::TypicalSession,
        InsightKey::LongestSession { .. } => InsightIcon::LongestSession,
        InsightKey::NextMilestone { .. } => InsightIcon::Milestone,
        InsightKey::DailyRhythm { .. } => InsightIcon::DailyRhythm,
        InsightKey::NoData => InsightIcon::NoData,
    }
}

/// Map a `meditate_core::insights::InsightKey` to its rendered
/// (title, body) pair, rendered through the Tr catalogue.
/// Mirrors GTK's `render_insight` at
/// `meditate-gtk/src/stats/imp.rs:317`; durations go through
/// `render_hm(hm_secs_key(..))` (the seconds-precision variant
/// GTK uses via `format_hm_secs`). The leading per-variant
/// glyph GTK draws is intentionally dropped — those code
/// points tofu on the FP5 Android-15 font.
fn render_insight(
    ui: &MainWindow,
    key: &meditate_core::insights::InsightKey,
) -> (String, String) {
    use meditate_core::insights::{HourBucket, InsightKey, StreakNote, Trend};
    let tr = ui.global::<Tr>();
    match key {
        InsightKey::CurrentStreak { days, note } => {
            let body = match note {
                StreakNote::Record => tr.invoke_ins_streak_record(*days as i32),
                StreakNote::BestWas(best) => tr.invoke_ins_streak_best(*days as i32, *best as i32),
                StreakNote::KeepGoing => tr.invoke_ins_streak_keep_going(),
            };
            (tr.invoke_ins_streak_title().to_string(), body.to_string())
        }
        InsightKey::WeekOverWeek { trend, pct, this_secs, last_secs } => {
            let (this, last, pct) = (hm_text(ui, *this_secs).into(), hm_text(ui, *last_secs).into(), *pct as i32);
            let body = match trend {
                Trend::Up => tr.invoke_ins_week_up(pct, this, last),
                Trend::Down => tr.invoke_ins_week_down(pct, this, last),
            };
            (tr.invoke_ins_week_title().to_string(), body.to_string())
        }
        InsightKey::ThirtyDayTrend { trend, pct, this_secs, last_secs } => {
            let title = match trend {
                Trend::Up => tr.invoke_ins_trend_more(),
                Trend::Down => tr.invoke_ins_trend_less(),
            };
            (
                title.to_string(),
                tr.invoke_ins_trend_body(format!("{}{pct}", trend.sign()).into(), hm_text(ui, *this_secs).into(), hm_text(ui, *last_secs).into())
                    .to_string(),
            )
        }
        InsightKey::PreferredTime { bucket, pct } => {
            let body = match bucket {
                HourBucket::Morning => {
                    tr.invoke_ins_preferred_morning(*pct)
                }
                HourBucket::Afternoon => {
                    tr.invoke_ins_preferred_afternoon(*pct)
                }
                HourBucket::Evening => {
                    tr.invoke_ins_preferred_evening(*pct)
                }
            };
            (
                tr.invoke_ins_preferred_title().to_string(),
                body.to_string(),
            )
        }
        InsightKey::TypicalSession { duration_secs } => (
            tr.invoke_ins_typical_title().to_string(),
            tr.invoke_ins_typical_body(hm_text(ui, *duration_secs).into())
                .to_string(),
        ),
        InsightKey::LongestSession { duration_secs, start_unix, with_year } => {
            let body = tr
                .invoke_ins_longest_body(
                    hm_text(ui, *duration_secs).into(),
                    short_date(app::local_date(*start_unix), *with_year).into(),
                )
                .to_string();
            (tr.invoke_ins_longest_title().to_string(), body)
        }
        InsightKey::NextMilestone { target, remaining } => (
            tr.invoke_ins_milestone_title().to_string(),
            tr.invoke_ins_milestone_body(
                *remaining as i32,
                *target as i32,
            )
            .to_string(),
        ),
        InsightKey::DailyRhythm { avg_secs } => (
            tr.invoke_ins_rhythm_title().to_string(),
            tr.invoke_ins_rhythm_body(hm_text(ui, *avg_secs).into())
                .to_string(),
        ),
        InsightKey::NoData => (
            tr.invoke_ins_nodata_title().to_string(),
            tr.invoke_ins_nodata_body().to_string(),
        ),
    }
}

/// Convenience: refresh BOTH the chooser list (with the mode's
/// resolved id as the selection) AND the Setup row's subtitle.
/// Most CRUD callsites in the Setup flow want this combined
/// behaviour. The Done flow uses the two helpers separately so
/// the chooser list reflects `done-label-id` instead.
fn refresh_label_state(ui: &MainWindow, mode: meditate_core::SessionMode) {
    // One read for the tick and the name; unreadable, said, both stay.
    if let Some(label) = setup_read(ui, "setup.label", |db| meditate_core::labels::resolve_label_for_mode(db, mode)) {
        refresh_chooser_items(ui, label.as_ref().map(|l| l.id));
        ui.set_label_name(label.map(|l| l.name).unwrap_or_default().into());
    }
}

/// After labels change under the chooser (create, rename, delete, or
/// a sync): rebuild the list with the selection of the screen that
/// opened it, and bring the Done and Edit-Session label rows up to
/// date. A renamed label shows its new name; a deleted one turns the
/// row off, so Save never writes an id that no longer exists.
fn refresh_after_label_change(ui: &MainWindow, mode: meditate_core::SessionMode) {
    refresh_setup_label_name(ui, mode);
    refresh_setup_summaries(ui, mode);
    refresh_label_users(ui, mode);
    // Preset subtitles in the preset list and the widget name labels.
    presets_changed(ui, mode);
}

/// The label rows outside Setup: the Edit-Session row and the chooser.
fn refresh_label_users(ui: &MainWindow, mode: meditate_core::SessionMode) {
    let edit_id = ui.get_edit_label_id();
    if edit_id > 0 {
        match find_label(ui, i64::from(edit_id)) {
            Some(Some(label)) => ui.set_edit_label_name(label.name.into()),
            Some(None) => {
                ui.set_edit_label_id(0);
                ui.set_edit_label_name("".into());
                ui.set_edit_label_enabled(false);
            }
            None => {}
        }
    }
    let picked = |id: i32| (id > 0).then_some(i64::from(id));
    let current_id = match ui.get_label_target() {
        LabelTarget::Edit => picked(ui.get_edit_label_id()),
        LabelTarget::Setup => setup_label_tick(mode),
    };
    refresh_chooser_items(ui, current_id);
}

/// The label Setup's chooser ticks: the mode's, whatever its switch
/// (as GTK). A failed read ticks nothing (OPEN-ISSUES #560).
fn setup_label_tick(mode: meditate_core::SessionMode) -> Option<i64> {
    let db = lock_db()?;
    meditate_core::labels::resolve_label_for_mode(&db, mode).ok().flatten().map(|l| l.id)
}

/// Change Box Breath's pattern or length as stored now (a failed read
/// writes nothing, never the defaults); gives what is stored, `None`
/// when it could not be saved (the user was told) or during a reload.
fn write_breathing(
    ui: &MainWindow,
    edit: impl Fn(&mut meditate_core::breath::BreathPattern, &mut u32),
) -> Option<(meditate_core::breath::BreathPattern, u32)> {
    let result = lock_db().map(|db| meditate_core::settings_keys::edit_breathing(&db, edit));
    let stored = result.as_ref().and_then(|r| r.as_ref().ok()).copied();
    setting_saved(ui, "settings.breathing", result);
    stored
}

/// False when it could not be saved (the user was told).
fn write_timer_session_secs(ui: &MainWindow, secs: u32) -> bool {
    let saved = setting_saved(ui, "settings.timer_secs", lock_db().map(|db| meditate_core::settings_keys::set_timer_session_secs(&db, secs)));
    // Bells past the new end drop out of the counts and grey out.
    if saved {
        refresh_setup_summaries(ui, setup_session_mode(ui));
    }
    saved
}

/// Update the Setup view's hours / minutes Slint properties from
/// a total seconds value. Used on mode change to swap the
/// otherwise-shared Duration row to the new mode's stored length.
fn push_session_length_to_ui(ui: &MainWindow, total_secs: u32) {
    let (hours, minutes) = hours_minutes(total_secs);
    ui.set_setup_hours(hours);
    ui.set_setup_minutes(minutes);
}

/// A length in whole hours and minutes, as the Duration row and dialog show it.
fn hours_minutes(total_secs: u32) -> (i32, i32) {
    ((total_secs / 3600) as i32, (total_secs % 3600 / 60) as i32)
}

/// Show the stored pattern's seconds on Setup's phase tiles.
fn refresh_breathing_tiles(ui: &MainWindow, pattern: meditate_core::breath::BreathPattern) {
    edit_bb_phases(ui, |phase, row| row.seconds = pattern.secs(phase) as i32);
}

/// A Box Breath phase's volume row.
fn phase_slot(phase: meditate_core::breath::Phase) -> VolumeSlot {
    use meditate_core::breath::Phase;
    match phase {
        Phase::In => VolumeSlot::Inhale,
        Phase::HoldIn => VolumeSlot::HoldIn,
        Phase::Out => VolumeSlot::Exhale,
        Phase::HoldOut => VolumeSlot::HoldOut,
    }
}

/// Setup's four Box Breath phase rows as they are, with `edit` applied
/// to each; the limits and the volume slot come with the first fill.
fn edit_bb_phases(ui: &MainWindow, mut edit: impl FnMut(meditate_core::breath::Phase, &mut BbPhaseRow)) {
    use slint::Model;
    let model = ui.get_bb_phases();
    let rows = meditate_core::breath::Phase::all().iter().enumerate().map(|(i, &phase)| {
        let mut row = model.row_data(i).unwrap_or_else(|| BbPhaseRow {
            seconds: meditate_core::breath::BreathPattern::box_breath().secs(phase) as i32,
            min_seconds: phase.min_secs() as i32,
            volume: meditate_core::bell_volume::BellVolume::default().percent().into(),
            slot: phase_slot(phase),
            ..Default::default()
        });
        edit(phase, &mut row);
        row
    }).collect();
    app::put_rows(model, rows, |m| ui.set_bb_phases(m));
}

/// The Box Breath phase a Setup row's index names.
fn bb_phase(index: i32) -> Option<meditate_core::breath::Phase> {
    usize::try_from(index).ok().and_then(|i| meditate_core::breath::Phase::all().get(i)).copied()
}

/// Build the row list for the label chooser overlay. Each row
/// carries the local rowid (id), display name, and a `selected`
/// flag that mirrors `current_id`. Returned as a plain Vec the
/// caller wraps in a `slint::VecModel`.
fn list_labels_with_selection(ui: &MainWindow, current_id: Option<i64>) -> Option<Vec<(i64, String, bool)>> {
    let labels = db_read(ui, "labels.list", meditate_core::db::list_labels_from_db)?;
    Some(labels.into_iter().map(|l| (l.id, l.name, Some(l.id) == current_id)).collect())
}

/// The label with local id `id` (`Some(None)`: gone); `None` when the
/// read failed, which says so.
fn find_label(ui: &MainWindow, id: i64) -> Option<Option<meditate_core::db::Label>> {
    db_read(ui, "labels.find", |db| meditate_core::db::find_label_by_id_from_db(db, id))
}

/// A read whose failure is logged and says the read text once the
/// snackbar is free (one notice at a time, as the names, #547); `None`
/// then.
fn db_read<T, E: std::fmt::Debug>(ui: &MainWindow, tag: &str, read: impl FnOnce(&meditate_core::Database) -> Result<T, E>) -> Option<T> {
    match lock_db().map(|db| read(&db)) {
        Some(Ok(value)) => Some(value),
        failed => {
            let why = match failed {
                Some(Err(e)) => format!("{e:?}"),
                _ => "no database".to_string(),
            };
            meditate_core::log(tag, &format!("read FAILED: {why}"));
            say_unreadable(ui);
            None
        }
    }
}

fn write_label_uuid_for_mode(ui: &MainWindow, mode: meditate_core::SessionMode, uuid: &str) {
    setting_saved(ui, "settings.label_uuid", lock_db().map(|db| meditate_core::labels::persist_uuid_for_mode(&db, mode, uuid)));
}

/// Fetch `limit` sessions from `offset` and whether older ones
/// follow (Load more); a failed read is an empty page (#545).
/// One page of the Log; `None` (said) when it can't be read, and the
/// feed stays as shown (#545).
fn load_log_page(ui: &MainWindow, offset: u32, limit: u32, filter: meditate_core::db::LogFilter) -> Option<(Vec<(i64, meditate_core::db::Session)>, bool)> {
    let filter = filter.page(offset);
    let page = db_read(ui, "log.read", |db| meditate_core::db::log_page_from_db(db, &filter, limit));
    // Nothing read yet: no "No sessions yet" either.
    ui.set_log_unread(page.is_none() && LOG_LOADED.with_borrow(Vec::is_empty));
    page
}

thread_local! {
    /// The names the Log's cards show, read when the Log reloads.
    static LOG_NAMES: RefCell<app::LogNames> = RefCell::default();
    /// Whether older sessions remain (core's `log_page_from_db`): the
    /// Log ends in Load more, as GTK shows its button.
    static LOG_MORE: Cell<bool> = const { Cell::new(false) };
}

/// Re-read the Log's names (GTK's `reload_labels` and
/// `reload_guided_names`); a failed read keeps the last ones, logged.
fn reload_log_names() {
    let Some(db) = lock_db() else { return; };
    LOG_NAMES.with_borrow_mut(|names| names.update(
        meditate_core::db::list_labels_from_db(&db),
        meditate_core::db::label_color_places_from_db(&db),
        meditate_core::db::guided_file_names_from_db(&db),
    ));
}

/// System clock convention, cached per `android_main` run (a
/// changed system setting is picked up on the next app start —
/// Mutex not OnceLock so an activity recreate refreshes it).
static CLOCK_FORMAT: std::sync::Mutex<Option<meditate_core::format::ClockFormat>> =
    std::sync::Mutex::new(None);

fn clock_format() -> meditate_core::format::ClockFormat {
    CLOCK_FORMAT.lock().ok().and_then(|g| g.clone()).unwrap_or(meditate_core::format::ClockFormat::H24)
}

/// Locale first weekday (1 = Mon … 7 = Sun), cached like CLOCK_FORMAT.
static WEEK_START: std::sync::Mutex<Option<i32>> = std::sync::Mutex::new(None);

fn week_start_dow() -> i32 {
    WEEK_START.lock().ok().and_then(|g| *g).unwrap_or(1)
}

/// The phone's short date ("9. Okt."), with the year when asked.
fn short_date(d: chrono::NaiveDate, with_year: bool) -> String {
    if with_year {
        locale_date(d, "yMMMd", "%b %-d, %Y")
    } else {
        locale_date(d, "MMMd", "%b %-d")
    }
}

/// `d` written the phone's way for an ICU skeleton; chrono's English
/// `fallback` if Android can't say.
fn locale_date(d: chrono::NaiveDate, skeleton: &str, fallback: &str) -> String {
    android_app()
        .and_then(|app| about::format_date(app, skeleton, d))
        .unwrap_or_else(|| d.format(fallback).to_string())
}

/// Locale digit-grouping separator, cached like CLOCK_FORMAT.
static GROUPING_SEPARATOR: std::sync::Mutex<Option<String>> =
    std::sync::Mutex::new(None);

/// A Stats tile's count: the dash, or the number grouped by locale.
fn render_mini_stat(n: i64) -> String {
    let sep = GROUPING_SEPARATOR.lock().ok().and_then(|g| g.clone()).unwrap_or_default();
    meditate_core::format::mini_stat_value(n).text(&sep)
}

/// Date-section header text for the Log feed: "Today" /
/// "Yesterday", else the phone's short date. Mirrors GTK's
/// date_group_display (core decides the kind).
fn day_header_text(ui: &MainWindow, header: app::DayHeader) -> slint::SharedString {
    let tr = ui.global::<Tr>();
    match header {
        app::DayHeader::Today => tr.invoke_today(),
        app::DayHeader::Yesterday => tr.invoke_yesterday(),
        app::DayHeader::Date { date, with_year } => short_date(date, with_year).into(),
    }
}

/// Reload the Log feed from its first page: every rebuild but the
/// Log dialog's save, which keeps the loaded rows (#457).
fn reset_log_feed(ui: &MainWindow) {
    reload_log_feed(ui, meditate_core::db::LOG_PAGE_SIZE);
}

/// Re-read the Log's first `rows` sessions and render them.
fn reload_log_feed(ui: &MainWindow, rows: u32) {
    // Only on the Log tab; entering it reloads (`nav_changed`).
    if ui.get_nav_page() != 2 {
        return;
    }
    // A filtered label the sheet no longer lists (deleted here or by
    // a sync) shows everything, as GTK's `refresh`.
    let mut filter = log_filter(ui);
    FILTER_LABEL_IDS.with(|shown| filter.reconcile(&shown.borrow()));
    ui.set_filter_label_id(filter.label_id.unwrap_or(0) as i32);
    let Some((rows, more)) = load_log_page(ui, 0, rows, filter) else { return };
    LOG_LOADED.set(rows);
    LOG_MORE.set(more);
    reload_log_names();
    render_log_feed(ui);
}

/// Load the Setup screen's per-mode values from the DB: on startup,
/// on a mode switch, and after a sync pull (settings sync too).
/// The page is display only (Start and every write read what is
/// stored): values that can't be read stay as shown and are said (#308).
fn load_setup_for_mode(
    ui: &MainWindow,
    mode: meditate_core::SessionMode,
) {
    let Some(v) = setup_read(ui, "setup.load", |db| meditate_core::preset_config::SetupValues::from_db(db, mode)) else {
        return;
    };
    ui.set_keep_awake_on(v.keep_awake);
    ui.set_dnd_on(v.do_not_disturb);
    ui.set_auto_finish_on(v.auto_finish);
    ui.set_cues_mode(chip_index(&SIGNAL_CHIPS, v.signal_override));
    ui.set_stopwatch_on(v.stopwatch);
    ui.set_label_active(v.label_active);
    ui.set_label_name(v.label.map(|l| l.name).unwrap_or_default().into());
    // Guided's length comes from its file; the row falls back to the
    // Timer value so it isn't blank.
    push_session_length_to_ui(ui, if mode == meditate_core::SessionMode::BoxBreath { v.breath_secs } else { v.timer_secs });
    refresh_breathing_tiles(ui, v.breath_pattern);
    refresh_setup_summaries(ui, mode);
}

/// "Settings can't be read", once; the Timer tab loads again when shown.
fn say_settings_unreadable(ui: &MainWindow) {
    SETUP_DIRTY.set(true);
    say_unreadable(ui);
}

/// `db_read` for Setup's settings: "Settings can't be read", once.
fn setup_read<T>(ui: &MainWindow, tag: &str, read: impl FnOnce(&meditate_core::Database) -> meditate_core::db::Result<T>) -> Option<T> {
    let read = db_read(ui, tag, read);
    if read.is_none() {
        SETUP_DIRTY.set(true);
    }
    read
}

/// The Session and Bells rows' subtitles, from core (GitHub #20).
fn refresh_setup_summaries(ui: &MainWindow, mode: meditate_core::SessionMode) {
    use meditate_core::preset_config::{setup_summaries, BellsSummaryPart, SessionSummaryPart, SetupSummaries};
    // Unreadable: the subtitles keep what they show, said (#308).
    let Some(SetupSummaries { session, bells, intervals }) = setup_read(ui, "setup.summaries", |db| setup_summaries(db, mode)) else {
        return;
    };
    ui.set_interval_bells_summary(interval_bells_summary(ui, intervals).into());
    // Core's parts in core's order, " · " as in preset_subtitle; GTK mirrors it.
    let tr = ui.global::<Tr>();
    let session: Vec<String> = session.into_iter().map(|part| match part {
        SessionSummaryPart::Stopwatch => tr.invoke_stopwatch().to_string(),
        SessionSummaryPart::Label(name) => name,
        SessionSummaryPart::AutoFinish => tr.invoke_auto_finish().to_string(),
    }).collect();
    let bells: Vec<String> = bells.into_iter().map(|part| match part {
        BellsSummaryPart::StartingBell => tr.invoke_starting_bell().to_string(),
        BellsSummaryPart::IntervalBells(n) => tr.invoke_n_interval_bells(n as i32).to_string(),
        BellsSummaryPart::EndBell => tr.invoke_end_bell().to_string(),
        BellsSummaryPart::PhaseCues => tr.invoke_phase_cues().to_string(),
    }).collect();
    ui.set_session_summary(session.join(" · ").into());
    ui.set_bells_summary(if bells.is_empty() { tr.invoke_no_bells().to_string() } else { bells.join(" · ") }.into());
    // An open Manage Bells greys or frees its bells with the new inputs.
    if ui.get_interval_bells_page() {
        populate_interval_bells(ui);
    }
}

/// Re-read the screens `refresh` names, each once, whichever page is
/// open. Runs after a sync brought changes from another device (and,
/// with `Refresh::ALL`, after Wipe Local empties the store). GTK's
/// counterpart is `data_changed`.
fn refresh_after_pull(
    ui: &MainWindow,
    refresh: meditate_core::db::Refresh,
    mode: meditate_core::SessionMode,
) {
    if refresh.setup {
        // Also the label name and the summaries.
        load_setup_for_mode(ui, mode);
        // Open choosers drop what was deleted elsewhere.
        bell_names_changed(ui);
        refresh_preset_list(ui, mode);
        // An open preset chooser drops a preset deleted elsewhere.
        if ui.get_preset_chooser_page() {
            populate_preset_chooser(ui, mode);
        }
    }
    // A pulled setting can switch the Setup label the open chooser ticks.
    if refresh.setup || refresh.labels {
        refresh_label_users(ui, mode);
    }
    if refresh.labels {
        refresh_filter_label_items(ui);
    }
    if refresh.guided {
        // Also the widget.
        guided_files_changed(ui);
    } else if refresh.setup {
        refresh_widget(ui);
    }
    if refresh.log {
        reset_log_feed(ui);
    }
    if refresh.stats {
        refresh_stats(ui);
    }
}

/// The Log filter the sheet's properties hold (`filter-label-id` 0 is
/// "All labels").
fn log_filter(ui: &MainWindow) -> meditate_core::db::LogFilter {
    meditate_core::db::LogFilter {
        notes_only: ui.get_filter_notes_only(),
        label_id: Some(i64::from(ui.get_filter_label_id())).filter(|&id| id > 0),
    }
}

/// "Load more" — query the next page (offset = current loaded
/// count), append to the shadow list, re-group, push. Mirrors
/// GTK's `LogView::load_more`.
fn extend_log_feed(ui: &MainWindow) {
    let offset = LOG_LOADED.with_borrow(Vec::len) as u32;
    let Some((rows, more)) = load_log_page(ui, offset, meditate_core::db::LOG_PAGE_SIZE, log_filter(ui)) else { return };
    LOG_LOADED.with_borrow_mut(|loaded| loaded.extend(rows));
    LOG_MORE.set(more);
    render_log_feed(ui);
}

/// Drain the pending deletes, delete their rows in one write, drop
/// them from the loaded rows, hide the snackbar and re-render,
/// as GTK's `commit_all_pending`. Called when the delete notice goes
/// without Undo (`commit_undo`).
/// False when the delete failed ("Delete failed" is on its way).
fn commit_pending_deletes(ui: &MainWindow) -> bool {
    let drained = LOG_PENDING_DELETES.take();
    if drained.is_empty() {
        ui.set_snackbar_visible(false);
        return true;
    }
    // All in one write: a failure (or no database at all) keeps every
    // row, with "Delete failed".
    let ids: Vec<i64> = drained.iter().map(|(id, _)| *id).collect();
    let deleted = match lock_db().map(|db| db.delete_sessions(&ids)) {
        Some(Ok(())) => true,
        Some(Err(err)) => {
            meditate_core::log("log.delete.commit.failed", &format!("{err:?}"));
            false
        }
        None => {
            meditate_core::log("log.delete.commit.failed", "database unavailable");
            false
        }
    };
    if deleted {
        // Keeps pagination offsets right for the next "Load more".
        LOG_LOADED.with_borrow_mut(|loaded| loaded.retain(|(id, _)| !ids.contains(id)));
    } else {
        show_notice_when_free(ui.global::<Tr>().invoke_delete_failed(), FAILURE_SECS);
    }
    ui.set_snackbar_visible(false);
    render_log_feed(ui);
    // Bug-audit #14: stats can be on screen when the timer-driven
    // commit lands — re-derive so deleted sessions vanish from the
    // ring/heatmap immediately. #13: the deletions sync through the
    // local-change watch in the tick loop.
    refresh_stats(ui);
    deleted
}

/// Re-render the Log feed from the loaded sessions and the cached
/// names, without the database: a header per day, its cards, then
/// Load more while older sessions remain (`LOG_MORE`, set by the
/// readers). Sessions waiting for Undo (`pending`) leave their day.
fn render_log_feed(ui: &MainWindow) {
    let hidden: std::collections::HashSet<i64> = LOG_PENDING_DELETES.with_borrow(|pending| pending.iter().map(|(id, _)| *id).collect());
    let sections = LOG_LOADED.with_borrow(|loaded| LOG_NAMES.with_borrow(|names| app::group_log_sessions(loaded, names, &hidden, &clock_format())));
    let now_unix = meditate_core::time::unix_now();
    let mut rows = Vec::new();
    for sec in sections {
        rows.push(LogRow {
            kind: LogRowKind::Header,
            date_display: day_header_text(ui, app::day_header(sec.start_unix, now_unix)),
            caption: ui.global::<Tr>().invoke_day_caption(
                sec.count as i32,
                render_hm(ui, meditate_core::format::hm_compact_key(sec.total_secs)).into(),
            ),
            ..Default::default()
        });
        rows.extend(sec.items.into_iter().map(|it| LogRow {
            kind: LogRowKind::Card,
            card: LogCardItem {
                id: it.id,
                minutes: it.minutes,
                time_of_day: it.time_of_day.into(),
                label_name: it.label_name.into(),
                guided_name: it.guided_name.into(),
                note: it.note.into(),
                color_index: it.color_index,
            },
            ..Default::default()
        }));
    }
    if LOG_MORE.get() {
        rows.push(LogRow { kind: LogRowKind::More, ..Default::default() });
    }
    app::put_rows(ui.get_log_rows(), rows, |m| ui.set_log_rows(m));
}

/// The crash-recovery snapshot of the session in `state`: what its
/// Start fixed, the meditation time so far (the saved length once
/// ended) and the mode's label now. Mirrors GTK's
/// `write_in_progress_snapshot`. `None` without a session. An unreadable
/// label is none here: the backup still lands (Save fails on it, #559).
fn session_in_progress_snapshot(db: &meditate_core::db::Database, state: &AppState, now: Duration) -> Option<meditate_core::db::SessionInProgress> {
    let started = state.started()?;
    let label = meditate_core::labels::session_label(db, started.mode).ok().flatten().map(|l| l.id);
    Some(started.snapshot(u32::try_from(state.saved_secs(now)).unwrap_or(u32::MAX), label))
}

/// Write the snapshot for a running session (the heartbeat); one
/// that fails is tried again from the tick.
fn write_session_in_progress_snapshot(state: &AppState, now: Duration) {
    let Some(db) = lock_db() else { return; };
    let Some(snapshot) = session_in_progress_snapshot(&db, state, now) else { return; };
    backup_written(BACKUP.with_borrow_mut(|b| b.write(&db, snapshot, false, now)));
}

/// After a backup write: a session kept from a crash, saved first,
/// shows on the next tick. A failure is core's to try again.
fn backup_written(written: meditate_core::db::Result<bool>) {
    if let Ok(true) = written {
        mark_pulled(meditate_core::db::Refresh::SESSIONS);
    }
}

/// A session just ended (Stop, Finish, Add or its natural end): hold
/// its recovery snapshot with the saved length until Save or Discard
/// (the heartbeat stops so it can't overwrite it; GTK keeps it until
/// `reset_mode` too), and clear what the running screen showed so the
/// next session starts clean.
fn end_session(ui: &MainWindow, state: &AppState, now: Duration) {
    SNAPSHOT_TIMER.with(slint::Timer::stop);
    hold_ended_session_snapshot(state, now);
    ui.set_bb_running_active(false);
    ui.set_overtime_add_label(ui.global::<Tr>().invoke_add_overtime("00:00".into()));
}

/// Auto-Finish ended the session: save it once the caller has let go
/// of the state, and let the save say "Session saved" with Undo.
fn on_auto_finish(ui: &MainWindow, effects: &[meditate_core::session::Effect]) {
    if !meditate_core::session::Effect::saves_now(effects) {
        return;
    }
    AUTO_FINISHED.set(true);
    // A pending "Discard Session?" no longer has a session to discard.
    close_modal(ui, Modal::Discard);
    let weak = ui.as_weak();
    slint::Timer::single_shot(Duration::ZERO, move || {
        if let Some(ui) = weak.upgrade() {
            ui.invoke_save_tap();
        }
    });
}

/// Keep the ended session recoverable with its saved length until
/// Save or Discard clears it (core `hold_ended_session`; 0 s clears).
fn hold_ended_session_snapshot(state: &AppState, now: Duration) {
    let Some(db) = lock_db() else { return; };
    // No session began, so none of its own to hold.
    let Some(snapshot) = session_in_progress_snapshot(&db, state, now) else { return; };
    backup_written(BACKUP.with_borrow_mut(|b| b.write(&db, snapshot, true, now)));
}

thread_local! {
    /// The crash-recovery heartbeat: every 60 s of a live session,
    /// like GTK's `start_snapshot_tick`.
    static SNAPSHOT_TIMER: slint::Timer = slint::Timer::default();
    /// The tick loop (`TICK`), started by `build_ui`.
    static TICK_TIMER: slint::Timer = slint::Timer::default();
    /// The ring's next pixel (`arm_ring`).
    static RING_TIMER: slint::Timer = slint::Timer::default();
    /// Auto-Finish ended the session: its save says "Session saved"
    /// with Undo.
    static AUTO_FINISHED: Cell<bool> = const { Cell::new(false) };
    /// The crash backup's writes and clears; a failed one is tried again.
    static BACKUP: RefCell<meditate_core::session::BackupRetry> = RefCell::default();
}

/// What Start would start in `mode`, as stored (never the page's
/// copy): the session's settings and, in Guided, the file. `Ok(None)`
/// when nothing can start (a 0 s Timer, no Guided file); `Err` when the
/// settings can't be read, said.
fn session_start(
    ui: &MainWindow,
    mode: meditate_core::SessionMode,
    guided: &GuidedChoice,
) -> Result<Option<(meditate_core::session::SessionSettings, Option<GuidedPick>)>, ()> {
    // The guided file goes with a Guided session only.
    let pick = guided.pick().filter(|_| mode == meditate_core::SessionMode::Guided).cloned();
    if mode == meditate_core::SessionMode::Guided && pick.is_none() {
        return Ok(None);
    }
    match lock_db().map(|db| meditate_core::session::SessionSettings::start_from_db(&db, mode, guided)) {
        Some(Ok(settings)) => Ok(settings.map(|settings| (settings, pick))),
        _ => {
            show_failure(ui, ui.global::<Tr>().invoke_session_not_started());
            Err(())
        }
    }
}

/// Start the session with the settings Start read (a Guided one once
/// its track plays).
fn begin_session(
    ui: &MainWindow,
    state: &Rc<RefCell<AppState>>,
    settings: meditate_core::session::SessionSettings,
    pick: Option<&GuidedPick>,
    now: Duration,
) {
    // An Undo would change the running session's settings:
    // every snackbar goes, a pending one is committed.
    finish_notice(ui);
    let started = app::Started::new(
        meditate_core::time::unix_to_local_iso(meditate_core::time::unix_now()),
        settings.shape.mode(),
        pick,
    );
    apply(ui, state, |s| s.start_session(settings, started, now));
}

/// Run a session transition and carry out what follows from it: the
/// effects and the notice; across a start, the first snapshot and the
/// heartbeat; across an end, the held snapshot and Auto-Finish's save;
/// the service, wake lock and guided track across a start, pause or
/// end; then the redraw. Every transition goes through here, like
/// GTK's `react`.
fn apply(ui: &MainWindow, state: &Rc<RefCell<AppState>>, f: impl FnOnce(&mut AppState) -> Vec<meditate_core::session::Effect>) {
    let now = meditate_core::time::boot_time_now();
    let mut s = state.borrow_mut();
    let (was_active, was_paused) = (s.is_active(), s.is_paused());
    let effects = f(&mut s);
    dispatch_effects(&effects);
    notify_if_complete(ui, &effects);
    let (is_active, is_paused) = (s.is_active(), s.is_paused());
    let mode = s.mode().unwrap_or(meditate_core::SessionMode::Timer);
    if !was_active && is_active {
        // First snapshot right away, so a session killed in its first
        // minute is still recovered (GTK writes one at start too).
        write_session_in_progress_snapshot(&s, now);
        start_snapshot_heartbeat(state.clone());
    }
    if was_active && !is_active {
        end_session(ui, &s, now);
        on_auto_finish(ui, &effects);
    }
    on_state_changed(ui, was_active, is_active, mode);
    if was_active && is_active && was_paused != is_paused
        && let Some(app) = android_app() {
        if mode == meditate_core::SessionMode::Guided {
            guided_follows_pause(app, &s);
        }
        wake_follows_pause(app, &s, mode);
    }
    let next = refresh(ui, &s, now);
    arm_ring(ui, state, next);
}

fn start_snapshot_heartbeat(state: Rc<RefCell<AppState>>) {
    SNAPSHOT_TIMER.with(|timer| {
        timer.stop();
        timer.start(slint::TimerMode::Repeated, Duration::from_secs(60), move || {
            // Preparation is never meditation, also after a crash.
            // Only a live session; an ended one holds its own snapshot.
            let s = state.borrow();
            if s.is_active() {
                write_session_in_progress_snapshot(&s, meditate_core::time::boot_time_now());
            }
        });
    });
}

/// Drop the crash-recovery snapshot: on Discard, and when an ended
/// session has nothing to hold, so the next launch recovers nothing
/// (which would double-count). An end holds it instead.
fn clear_session_in_progress_snapshot(state: &AppState) {
    // Only this session's: one kept from a crash waits to be saved.
    let Some(started) = state.started() else { return; };
    let Some(db) = lock_db() else { return; };
    // A failure is core's to try again, before the next session's backup.
    let _ = BACKUP.with_borrow_mut(|b| b.clear(&db, &started.start_iso, meditate_core::time::boot_time_now()));
}

thread_local! {
    /// The label ids the filter sheet lists after "All labels", so a
    /// pick names the label its row showed.
    static FILTER_LABEL_IDS: RefCell<Vec<i64>> = const { RefCell::new(Vec::new()) };
}

/// Rebuild the Log-filter label dropdown: "All labels", then every
/// label, with the active filter selected. A failed read leaves the
/// list as it was.
fn refresh_filter_label_items(ui: &MainWindow) {
    let read = lock_db().and_then(|db| {
        meditate_core::db::list_labels_from_db(&db).map_err(|e| meditate_core::log("log.labels", &format!("{e:?}"))).ok()
    });
    let Some(labels) = read else { return; };
    let ids: Vec<i64> = labels.iter().map(|l| l.id).collect();
    let row = log_filter(ui).row(&ids);
    let items: Vec<MenuItem> = std::iter::once(ui.global::<Tr>().invoke_all_labels())
        .chain(labels.into_iter().map(|l| l.name.into()))
        .map(|text| MenuItem { text, enabled: true, ..Default::default() })
        .collect();
    ui.set_filter_label_items(std::rc::Rc::new(slint::VecModel::from(items)).into());
    ui.set_filter_label_index(row as i32);
    FILTER_LABEL_IDS.with(|shown| *shown.borrow_mut() = ids);
}

/// First label in the user's list, in DB-sort order. Used by
/// the Edit-Session label-expander master-switch toggle (L-4d)
/// to adopt a sensible default when flipping the switch on
/// without any existing selection. Mirrors GTK's
/// `labels_for_toggle.first()` at `log/imp.rs:897`.
fn first_label(ui: &MainWindow) -> Option<(i64, String)> {
    db_read(ui, "labels.first", meditate_core::db::list_labels_from_db)?.into_iter().next().map(|l| (l.id, l.name))
}

/// Surface the oldest unresolved label-name conflict (LC), one at
/// a time — fills the dialog props and remembers the pair in
/// `slot` for the Merge/Keep handlers. No-op when a conflict
/// dialog is already up or none exist (the "only appears when a
/// conflict actually appears" contract).
fn check_label_conflicts(
    ui: &MainWindow,
    slot: &Slot<(i64, i64, String)>,
) {
    if ui.get_modal() != Modal::None {
        return;
    }
    let Some(conflicts) = db_read(ui, "label.conflict", |db| db.list_label_conflicts()) else { return; };
    let Some(c) = conflicts.into_iter().next() else { return; };
    *slot.borrow_mut() =
        Some((c.base_id, c.duplicate_id, c.duplicate_uuid.clone()));
    ui.set_conflict_base_name(c.base_name.into());
    ui.set_conflict_session_count(c.duplicate_session_count as i32);
    ui.set_modal(Modal::LabelConflict);
}

/// Body text for the Delete-Label dialog, as GTK's `delete_body`:
/// who loses the label, the presets only when some use it.
fn delete_label_impact_text(ui: &MainWindow, id: i64) -> Option<String> {
    use meditate_core::labels::DeleteImpactKey::*;
    let impact = db_read(ui, "labels.count", |db| meditate_core::labels::delete_impact(db, id))?;
    let tr = ui.global::<Tr>();
    let n = |count: usize| i32::try_from(count).unwrap_or(i32::MAX);
    Some(match impact {
        Unused => tr.invoke_label_unused(),
        InUse { sessions, presets: 0 } => tr.invoke_n_sessions_lose_label(n(sessions)),
        InUse { sessions: 0, presets } => tr.invoke_n_presets_lose_label(n(presets)),
        InUse { sessions, presets } => tr.invoke_n_sessions_and_presets_lose_label(n(sessions), tr.invoke_n_presets(n(presets))),
    }
    .into())
}

fn write_signal_mode_for_mode(
    ui: &MainWindow,
    mode: meditate_core::SessionMode,
    value: meditate_core::SignalMode,
) {
    let key = meditate_core::settings_keys::signal_mode_key_for_mode(mode);
    // A muted bell drops out of the counts.
    if setting_saved(ui, "settings.cues", lock_db().map(|db| db.set_setting(key, value.as_db_str()))) {
        refresh_setup_summaries(ui, mode);
    }
}

fn finalize_session(
    started: &meditate_core::session::Started,
    secs: u64,
    note: Option<String>,
) -> Result<Option<String>, meditate_core::format::SessionSaveFailureKind> {
    use meditate_core::format::{session_save_failure_log_message, SessionSaveFailureKind};
    let (elapsed_secs, start) = (secs, &started.start_iso);
    if elapsed_secs == 0 {
        // Drop sessions that ended before any seconds elapsed —
        // matches the GTK shell, which also filters zero-duration
        // rows out of insert. Avoids noise in stats from accidental
        // Start→Stop double-taps. Nothing to keep, so not a failure.
        return Ok(None);
    }
    let unopened = |detail: &str| {
        meditate_core::log(
            "session.insert",
            &session_save_failure_log_message(SessionSaveFailureKind::DbUnopened, detail),
        );
        Err(SessionSaveFailureKind::DbUnopened)
    };
    let Some(db) = lock_db() else {
        return unopened("db not open (open failed at startup) or lock poisoned");
    };
    // Core reads the Setup label with the save (#559).
    match started.save(&db, secs, note) {
        Ok((rowid, saved)) => {
            meditate_core::log(
                "session.insert",
                &format!("ok rowid={rowid} duration_secs={elapsed_secs} start={start}"),
            );
            // An Undo of this save must not find its failed backup waiting.
            BACKUP.with_borrow_mut(meditate_core::session::BackupRetry::session_saved);
            Ok(Some(saved.uuid.as_str().to_owned()))
        }
        Err(e) => {
            meditate_core::log(
                "session.insert",
                &session_save_failure_log_message(
                    SessionSaveFailureKind::StorageError,
                    &format!("{e:?} duration_secs={elapsed_secs} start={start}"),
                ),
            );
            Err(SessionSaveFailureKind::StorageError)
        }
    }
}

/// Wire the seven callbacks Material's `DatePickerAdapter` global
/// expects. All implemented in terms of chrono::NaiveDate so the
/// picker renders the same calendar grid GTK gives us (Sunday-
/// first headers, locale-aware month names via strftime).
fn wire_date_picker_adapter(ui: &MainWindow) {
    use chrono::{Datelike, Local, NaiveDate};
    use slint::ComponentHandle;

    let adapter = ui.global::<DatePickerAdapter>();

    adapter.on_month_day_count(crate::app::month_day_count);

    adapter.on_month_offset(|month, year| {
        // Day-of-week of the 1st of the month, Sunday-indexed
        // (0=Sun..6=Sat) to match the header row Material's
        // calendar renders.
        NaiveDate::from_ymd_opt(year, month as u32, 1)
            .map(|d| d.weekday().num_days_from_sunday() as i32)
            .unwrap_or(0)
    });

    // Material asks in chrono formats; its two are mapped to skeletons.
    adapter.on_format_date(|format, day, month, year| {
        let skeleton = match format.as_str() {
            "%B %Y" => "yMMMM",
            "%a, %b %d" => "EEEMMMd",
            _ => "yMMMd",
        };
        NaiveDate::from_ymd_opt(year, month as u32, day as u32)
            .map(|d| locale_date(d, skeleton, format.as_str()))
            .unwrap_or_default()
            .into()
    });

    adapter.on_year_list(|today_year| {
        std::rc::Rc::new(slint::VecModel::from(crate::app::picker_years(today_year))).into()
    });

    adapter.on_parse_date(|date, format| {
        // Returns [day, month, year] on success, empty on parse
        // failure. Material's input handler reads `.length == 3`
        // as "valid parse" so an empty Vec signals invalid.
        let parsed = NaiveDate::parse_from_str(date.as_str(), format.as_str())
            .ok()
            .map(|d| vec![d.day() as i32, d.month() as i32, d.year()])
            .unwrap_or_default();
        std::rc::Rc::new(slint::VecModel::from(parsed)).into()
    });

    adapter.on_valid_date(|date, format| {
        NaiveDate::parse_from_str(date.as_str(), format.as_str()).is_ok()
    });

    adapter.on_date_now(|| {
        let today = Local::now().date_naive();
        std::rc::Rc::new(slint::VecModel::from(vec![
            today.day() as i32,
            today.month() as i32,
            today.year(),
        ]))
        .into()
    });
}

/// The accent pick as stored ("" when unread: the default).
fn stored_accent() -> String {
    lock_db().and_then(|db| db.get_setting(meditate_core::settings_keys::ANDROID_ACCENT_KEY, "").ok()).unwrap_or_default()
}

/// False when it could not be saved (the user was told).
/// Store one setting; false when it could not be saved (said, and the
/// page springs back).
fn write_setting(ui: &MainWindow, key: &str, value: &str) -> bool {
    setting_saved(ui, key, lock_db().map(|db| db.set_setting(key, value)))
}

/// A switch's value to `key`; a failed save springs it back at once with
/// `set`, also when the re-read after it fails too.
fn save_switch(ui: &MainWindow, key: &str, on: bool, set: fn(&MainWindow, bool)) {
    if !write_setting(ui, key, meditate_core::settings_keys::format_bool(on)) {
        set(ui, !on);
    }
}

/// Display text for a resolved sound / pattern name: "Missing" when
/// the row is gone (a deleted or not-yet-synced sound a setting still
/// points at; a chooser re-pick fixes it). Mirrors GTK's bells.rs.
fn resolved_name_text(ui: &MainWindow, name: meditate_core::bells::ResolvedName) -> String {
    use meditate_core::bells::ResolvedName;
    match name {
        ResolvedName::Resolved(n) => n,
        ResolvedName::Missing => ui.global::<Tr>().invoke_missing().to_string(),
    }
}

/// Resolve a bell-sound uuid to its display name ("Missing" if the
/// row is gone).
fn bell_sound_name(ui: &MainWindow, uuid: &str) -> String {
    let name = {
        let Some(db) = lock_db() else { return String::new(); };
        meditate_core::bells::resolve_sound_name(&db, uuid)
    };
    name_or_unreadable(ui, name)
}

/// A row's sound or pattern name. A failed read leaves it empty and
/// says so, never "Missing", which would have the user re-pick a
/// sound that is fine (#365).
fn name_or_unreadable(ui: &MainWindow, read: meditate_core::db::Result<meditate_core::bells::ResolvedName>) -> String {
    names_read(ui, read).map(|name| resolved_name_text(ui, name)).unwrap_or_default()
}

/// A sound or pattern read; a failed one is logged and said once.
fn names_read<T>(ui: &MainWindow, read: meditate_core::db::Result<T>) -> Option<T> {
    read.map_err(|e| {
        // Once per notice, not per row (#547); Setup reads them again
        // when it is next shown.
        SETUP_DIRTY.set(true);
        if say_unreadable(ui) {
            meditate_core::log("bells.names", &format!("failed: {e:?}"));
        }
    })
    .ok()
}

/// The read text, once for a refresh that fails at every row, and only
/// when no other notice (an Undo offer) is up. Whether this call started
/// it. The page whose read failed reads again when it is next shown.
fn say_unreadable(ui: &MainWindow) -> bool {
    let text = ui.global::<Tr>().invoke_read_failed();
    let showing = ui.get_snackbar_visible() && ui.get_snackbar_text() == text;
    !showing && show_notice_when_free(text, FAILURE_SECS)
}

/// Resolve a bell-sound uuid to its file on this device through
/// `meditate_core::audio_files` (bundled: the file
/// `sounds::extract` wrote; custom: `<uuid>.<ext>` in the
/// sounds folder). Empty when the row or file is unknown —
/// `audio::play` no-ops on an empty path. Sibling of
/// `bell_sound_name`.
fn bell_sound_path(uuid: &str, breath: meditate_core::breath_sound::Breath) -> String {
    use meditate_core::audio_files::{bell_sound_file, BellSoundFile};
    let sound = {
        let Some(db) = lock_db() else { return String::new(); };
        db.find_bell_sound(uuid).ok().flatten()
    };
    let (Some(sound), Some(dir)) = (sound, meditate_dir()) else {
        return String::new();
    };
    let sounds_dir = dir.join("sounds");
    match bell_sound_file(&sound, &sounds_dir, |u| sounds::bundled_file(&sounds_dir, u)) {
        Some(BellSoundFile::Bundled(path) | BellSoundFile::Local(path)) => {
            path.to_string_lossy().into_owned()
        }
        Some(BellSoundFile::Breath(style)) => cache_dir()
            .and_then(|cache| meditate_core::breath_sound::made(&cache, style, breath))
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default(),
        None => String::new(),
    }
}

/// `<internal data>/meditate` — where the database, the sounds and
/// the guided files live (`open_database`, imports, sync).
fn meditate_dir() -> Option<std::path::PathBuf> {
    crate::drop_file::meditate_dir(android_app()?)
}

/// The app's cache folder, beside `files/`: the system may clear it.
fn cache_dir() -> Option<std::path::PathBuf> {
    Some(android_app()?.internal_data_path()?.parent()?.join("cache"))
}

/// This device's guided-file folder; `None` without the app's folder.
fn local_guided_dir() -> Option<std::path::PathBuf> {
    meditate_dir().map(|d| d.join("guided"))
}

/// Resolve a vibration-pattern uuid to its display name ("Missing"
/// when the row is gone). Pattern sibling of `bell_sound_name`.
fn pattern_name(ui: &MainWindow, uuid: &str) -> String {
    let name = {
        let Some(db) = lock_db() else { return String::new(); };
        meditate_core::bells::resolve_pattern_name(&db, uuid)
    };
    name_or_unreadable(ui, name)
}

/// Feed the real system insets into the UI (P8). No-op while the
/// window isn't attached (first frames) — the Slint defaults hold
/// until the first resize/attach callback lands.
fn apply_system_insets(ui: &MainWindow) {
    let Some(app) = android_app() else { return; };
    if let Some((top, bottom)) = insets::get_insets(app) {
        ui.set_status_bar_inset(top);
        ui.set_bottom_bar_inset(bottom);
    }
}

/// Apply the persisted accent to MaterialPalette.schemes (P8) and
/// the Log's label palettes.
/// Blue restores the shipped baseline verbatim; the other colours
/// are the tonal-spot scheme from their seed, surfaces included;
/// System takes every role from the phone. `baseline` is the untouched
/// shipped MaterialSchemes captured once at startup.
fn apply_accent(ui: &MainWindow, baseline: &MaterialSchemes, accent: theme::Accent, system: Option<&MaterialSchemes>) {
    let schemes = theme::accent_schemes(baseline, accent, system);
    let palette = |primary, dark| -> slint::ModelRc<slint::Color> {
        std::rc::Rc::new(slint::VecModel::from(theme::label_palette(primary, dark).to_vec())).into()
    };
    ui.set_label_palette_light(palette(schemes.light.primary, false));
    ui.set_label_palette_dark(palette(schemes.dark.primary, true));
    ui.global::<MaterialPalette>().set_schemes(schemes);
}

/// The live Setup mode from the two-way-bound mode chip — the
/// per-mode End Bell surfaces read/write whichever mode is
/// showing. Mirrors GTK's `current_mode()` lookups.
fn setup_session_mode(ui: &MainWindow) -> meditate_core::SessionMode {
    mode_chip(ui.get_setup_mode())
}

/// Core's End Bell row state for `mode` under its Stopwatch switch.
fn end_bell_row(db: &meditate_core::db::Database, mode: meditate_core::SessionMode) -> meditate_core::db::Result<meditate_core::bells::EndBellRowState> {
    let display = meditate_core::bells::display_mode_from_db(db, mode)?;
    meditate_core::bells::end_bell_row_state(db, display, mode)
}

/// Push the current bell settings into the Setup Bells-group
/// props: enable switches from `*_bell_active`, body subtitles
/// from the resolved `*_bell_sound` name (defaulting to the
/// bundled bowl). Mirrors GTK's `refresh_*_bell_sound_subtitle`
/// + enable-expansion init.
fn refresh_bell_rows(ui: &MainWindow) {
    use meditate_core::bells::{slot_bell, slot_pattern_name, slot_sound_name, interval_bells_count};
    use meditate_core::settings_keys::{read_bool, INTERVAL_BELLS_ACTIVE_KEY, PREPARATION_TIME_ACTIVE_KEY};
    let eb_mode = setup_session_mode(ui);
    let (start_slot, end_slot) = (BellSlot::Starting, BellSlot::End(eb_mode));
    // Unreadable: the rows keep what they show and say so (#308). The
    // names are read with them and said apart ("Missing" or unreadable).
    let Some((starting, end, row, prep_on, prep_secs, interval_on, count, names)) = setup_read(ui, "setup.bells", |db| {
        Ok((
            slot_bell(db, start_slot)?,
            slot_bell(db, end_slot)?,
            // End Bell row from core: off and greyed while the mode's
            // Stopwatch is on (no end to ring at), else the stored choice.
            // Mirrors GTK's refresh_end_bell_dependent_ui.
            end_bell_row(db, eb_mode)?,
            read_bool(db, PREPARATION_TIME_ACTIVE_KEY, false)?,
            meditate_core::format::prep_secs_from_db(db)?,
            read_bool(db, INTERVAL_BELLS_ACTIVE_KEY, false)?,
            interval_bells_count(db)?,
            [slot_sound_name(db, start_slot), slot_sound_name(db, end_slot), slot_pattern_name(db, start_slot), slot_pattern_name(db, end_slot)],
        ))
    }) else {
        return;
    };
    let [start_sound, end_sound, start_pattern, end_pattern] = names.map(|name| name_or_unreadable(ui, name));
    ui.set_starting_bell_active(starting.on);
    ui.set_end_bell_sensitive(row.sensitive);
    ui.set_end_bell_active(row.active);
    ui.set_starting_bell_sound_name(start_sound.into());
    ui.set_end_bell_sound_name(end_sound.into());
    ui.set_starting_bell_signal_mode(chip_index(&SIGNAL_CHIPS, starting.cue.signal_mode));
    ui.set_end_bell_signal_mode(chip_index(&SIGNAL_CHIPS, end.cue.signal_mode));
    ui.set_starting_bell_pattern_name(start_pattern.into());
    ui.set_end_bell_pattern_name(end_pattern.into());
    ui.set_starting_bell_volume(starting.cue.volume.percent().into());
    ui.set_end_bell_volume(end.cue.volume.percent().into());
    ui.set_prep_time_active(prep_on);
    ui.set_prep_time_secs(prep_secs as i32);
    ui.set_interval_bells_active(interval_on);
    ui.set_interval_bells_summary(interval_bells_summary(ui, count).into());
    // Box Breath per-phase cues (B-7); takes the lock itself.
    refresh_boxbreath_cues(ui);
}

/// Change a Setup bell as `edit` says, through core's slot writer, on
/// what is stored now (#325); a failure says so.
fn write_slot(ui: &MainWindow, slot: meditate_core::bell_volume::BellSlot, edit: &SlotEdit) {
    let res = lock_db().map(|db| meditate_core::bells::edit_slot_bell(&db, slot, edit));
    setting_saved(ui, "settings.bell", res);
}

/// A Setup bell as stored; `None` (said) when it can't be read.
fn setup_slot_bell(ui: &MainWindow, slot: BellSlot) -> Option<meditate_core::bells::SlotBell> {
    setup_read(ui, "setup.slot", |db| meditate_core::bells::slot_bell(db, slot))
}

/// Open the sound chooser for `target`.
fn open_bell_chooser(ui: &MainWindow, target: ChooserTarget) {
    BELL_CHOOSER_TARGET.set(target);
    // Unreadable (said): it stays closed, as the pattern chooser does.
    if refill_bell_chooser(ui) {
        open_page(ui, Page::BellChooser);
    }
}

/// Open the pattern chooser for `target`, its pattern ticked.
fn open_pattern_chooser(ui: &MainWindow, target: ChooserTarget) {
    PATTERN_CHOOSER_TARGET.set(target);
    // Unreadable (said): it stays closed.
    if refill_pattern_chooser(ui) {
        open_page(ui, Page::PatternChooser);
    }
}

/// Push every Box-Breath phase's stored cue (switch, Type, sound and
/// pattern names, volume) into Setup's phase rows, from one read.
/// Names go through the *locked* db (`resolve_*_name`): `bell_sound_name`
/// / `pattern_name` here would lock the same Mutex again and deadlock.
fn refresh_boxbreath_cues(ui: &MainWindow) {
    // Unreadable: the rows keep what they show and say so (#308).
    let Some((on, stored)) = setup_read(ui, "setup.cues", |db| {
        let on = meditate_core::settings_keys::read_bool(db, meditate_core::settings_keys::BOXBREATH_CUES_ACTIVE_KEY, false)?;
        // The names with the rows, said apart ("Missing" or unreadable).
        let rows = db.list_box_breath_phases()?.into_iter().map(|r| {
            // The sound that plays: one that doesn't fit the phase reads as its default.
            let names = (meditate_core::bells::slot_sound_name(db, BellSlot::BoxBreathCue(r.phase)), meditate_core::bells::resolve_pattern_name(db, r.pattern_uuid.as_ref()));
            (r, names)
        });
        Ok((on, rows.collect::<Vec<_>>()))
    }) else {
        return;
    };
    ui.set_boxbreath_cues_active(on);
    let cues: Vec<_> = stored.into_iter().map(|(r, (sound, pattern))| (r, name_or_unreadable(ui, sound), name_or_unreadable(ui, pattern))).collect();
    edit_bb_phases(ui, |phase, row| {
        let Some((r, sound, pattern)) = cues.iter().find(|(r, ..)| r.phase == phase) else { return; };
        row.active = r.enabled;
        row.signal_mode = chip_index(&SIGNAL_CHIPS, r.signal_mode);
        row.sound_name = sound.as_str().into();
        row.pattern_name = pattern.as_str().into();
        row.volume = r.volume.percent().into();
    });
}

/// "N enabled" / "1 enabled" / "None enabled" for the Manage
/// Bells row subtitle. Mirrors GTK's `intervals_count_subtitle`
/// (`meditate-gtk/src/timer/imp.rs:4031`); the count +
/// bucketing live in core, which counts only what will ring.
fn interval_bells_summary(ui: &MainWindow, n: usize) -> String {
    use meditate_core::format::IntervalsCountKey;
    match meditate_core::format::intervals_count_key(n) {
        IntervalsCountKey::None => {
            ui.global::<Tr>().invoke_none_enabled().into()
        }
        IntervalsCountKey::Enabled(n) => {
            ui.global::<Tr>().invoke_n_enabled(n as i32).into()
        }
    }
}

/// Edit Session filled from `session`, or empty (start now, no label)
/// to add one; GTK's `show_session_dialog`. A label that can't be read
/// stays on with no name, so Save keeps it.
fn open_edit_session(ui: &MainWindow, session: Option<&meditate_core::db::Session>) {
    use chrono::{Datelike, Local, Timelike};
    let tr = ui.global::<Tr>();
    ui.set_edit_session_title(if session.is_some() { tr.invoke_edit_session_title() } else { tr.invoke_add_session_title() });
    ui.set_edit_note_text(session.and_then(|s| s.notes.clone()).unwrap_or_default().into());
    let secs = session.map_or(0, |s| s.duration_secs as i64);
    ui.set_edit_original_secs(secs as i32);
    ui.set_edit_duration_hours((secs / 3600) as i32);
    ui.set_edit_duration_minutes(((secs % 3600) / 60) as i32);
    // The pickers start at the wall-clock start.
    let start = session.and_then(|s| meditate_core::time::local_dt(s.start_unix())).unwrap_or_else(Local::now);
    ui.set_edit_start_date(Date { year: start.year(), month: start.month() as i32, day: start.day() as i32 });
    ui.set_edit_start_time(Time { hour: start.hour() as i32, minute: start.minute() as i32, second: start.second() as i32 });
    // A label gone since the Log loaded is off, so Save can work; an
    // unread one stays on with no name (said), so Save keeps it.
    let (id, name) = match session.and_then(|s| s.label_id).map(|id| (id, find_label(ui, id))) {
        Some((id, Some(Some(label)))) => (id, label.name),
        Some((id, None)) => (id, String::new()),
        Some((_, Some(None))) | None => (0, String::new()),
    };
    ui.set_edit_label_enabled(id != 0);
    ui.set_edit_label_id(id as i32);
    ui.set_edit_label_name(name.into());
    open_page(ui, Page::EditSession);
}

/// Fill the interval-bell editor with `bell` and open it.
fn show_interval_editor(ui: &MainWindow, bell: &meditate_core::IntervalBell) {
    ui.set_ie_kind(bell.kind.index() as i32);
    set_ie_times(ui, bell.time, bell.jitter, bell.step);
    ui.set_ie_sound_uuid(bell.sound_uuid.as_str().into());
    ui.set_ie_sound_name(bell_sound_name(ui, bell.sound_uuid.as_str()).into());
    ui.set_ie_signal_mode(chip_index(&SIGNAL_CHIPS, bell.signal_mode));
    ui.set_ie_pattern_uuid(bell.vibration_pattern_uuid.as_str().into());
    ui.set_ie_pattern_name(pattern_name(ui, bell.vibration_pattern_uuid.as_str()).into());
    ui.set_ie_volume(bell.volume.percent().into());
    open_page(ui, Page::IntervalEditor);
}

/// Load a bell's three times into the interval editor.
fn set_ie_times(
    ui: &MainWindow,
    time: meditate_core::bells::BellTime,
    jitter: meditate_core::bells::BellTime,
    step: meditate_core::bells::BellTime,
) {
    let (n, unit) = app::bell_time_to_editor(time);
    ui.set_ie_time(n);
    ui.set_ie_time_unit(unit);
    let (n, unit) = app::bell_time_to_editor(jitter);
    ui.set_ie_jitter(n);
    ui.set_ie_jitter_unit(unit);
    let (n, unit) = app::bell_time_to_editor(step);
    ui.set_ie_step(n);
    ui.set_ie_step_unit(unit);
}

/// An interval bell's title through the Tr catalogue, from core's
/// `bell_title_key`, like GTK's `bell_title`. "+/-" where GTK has "±":
/// the phone's font lacks the sign.
fn render_bell_title(
    ui: &MainWindow,
    bell: &meditate_core::db::IntervalBell,
) -> String {
    use meditate_core::bells::{BellTitleKey, TimeUnit::Min};
    let tr = ui.global::<Tr>();
    let key = meditate_core::bells::bell_title_key(bell);
    let (BellTitleKey::Every { time, .. } | BellTitleKey::At { time } | BellTitleKey::BeforeEnd { time }) = key;
    let n = time.number() as i32;
    let title = match (key, time.unit == Min) {
        (BellTitleKey::Every { .. }, true) => tr.invoke_bell_every_n_min(n),
        (BellTitleKey::Every { .. }, false) => tr.invoke_bell_every_n_s(n),
        (BellTitleKey::At { .. }, true) => tr.invoke_bell_at_n_min(n),
        (BellTitleKey::At { .. }, false) => tr.invoke_bell_at_n_s(n),
        (BellTitleKey::BeforeEnd { .. }, true) => tr.invoke_bell_n_min_before_end(n),
        (BellTitleKey::BeforeEnd { .. }, false) => tr.invoke_bell_n_s_before_end(n),
    };
    let text = |t: meditate_core::bells::BellTime| {
        if t.unit == Min { tr.invoke_bell_n_min(t.number() as i32) } else { tr.invoke_bell_n_s(t.number() as i32) }
    };
    let BellTitleKey::Every { jitter, step, .. } = key else { return title.into() };
    match (jitter.map(text), step.map(text)) {
        (None, None) => title,
        (Some(j), None) => tr.invoke_bell_jitter(title, j),
        (None, Some(s)) => tr.invoke_bell_step(title, s),
        (Some(j), Some(s)) => tr.invoke_bell_jitter_step(title, j, s),
    }
    .into()
}

/// Fill the Interval Bells library list (read-only, B-5c-1).
/// Mirrors GTK's `rebuild_list` over `db.list_interval_bells`.
fn populate_interval_bells(ui: &MainWindow) {
    let read = db_read(ui, "bells.interval", |db| {
        let bells = db.list_interval_bells()?;
        Ok::<_, meditate_core::db::DbError>((bells, meditate_core::bells::RingLimits::from_db(db)?, db.list_bell_sounds(), meditate_core::bells::interval_bells_count(db)?))
    });
    let Some((bells, limits, sounds, count)) = read else { return; };
    let summary = interval_bells_summary(ui, count);
    // Unreadable: the names stay empty (#365).
    let library = names_read(ui, sounds);
    let tr = ui.global::<Tr>();
    let items: Vec<IntervalBellRow> = bells
        .into_iter()
        .map(|b| {
            let subtitle = library.as_deref().map(|l| {
                let sound = resolved_name_text(ui, meditate_core::bells::sound_name(b.sound_uuid.as_str(), l));
                let volume = tr.invoke_percent(b.volume.percent().into());
                format!("{sound} · {}", meditate_core::format::keep_numbers_with_units(&volume))
            }).unwrap_or_default();
            let switch = meditate_core::bells::bell_row_switch_state(&b, limits);
            IntervalBellRow {
                uuid: b.uuid.to_string().into(),
                title: meditate_core::format::keep_numbers_with_units(&render_bell_title(ui, &b)).into(),
                subtitle: subtitle.into(),
                enabled: switch.active,
                sensitive: switch.sensitive,
            }
        })
        .collect();
    app::put_rows(ui.get_interval_bell_items(), items, |m| ui.set_interval_bell_items(m));
    ui.set_interval_bells_summary(summary.into());
}

/// Fill the bell-chooser overlay with the sounds `target` lists (core
/// `list_bell_sounds_for_slot`, as GTK), the row matching
/// `current_uuid` check-marked.
fn populate_bell_chooser(ui: &MainWindow, current_uuid: &str, target: ChooserTarget) -> bool {
    // Unreadable (said): the rows stay, and a closed chooser stays closed.
    let Some(sounds) = db_read(ui, "sounds.list", |db| db.list_bell_sounds_for_slot(target.sound_slot())) else { return false };
    let items = crate::app::bell_choices(sounds, current_uuid);
    ui.set_bell_chooser_items(
        std::rc::Rc::new(slint::VecModel::from(items)).into(),
    );
    true
}

/// Fill the bell chooser for its target: that bell's category, its
/// sound ticked (a Setup bell's stored one, the editor's staged one).
/// Also after an import, rename, delete or pull.
fn refill_bell_chooser(ui: &MainWindow) -> bool {
    let target = BELL_CHOOSER_TARGET.get();
    let Some((sound, _, _)) = chooser_cue(ui, target) else { return false };
    populate_bell_chooser(ui, &sound, target)
}

/// The sound, pattern and volume a chooser's target has: a Setup bell's
/// stored cue, the editor's staged one; `None` (said) when the stored
/// one can't be read (#528).
fn chooser_cue(ui: &MainWindow, target: ChooserTarget) -> Option<(String, String, meditate_core::bell_volume::BellVolume)> {
    Some(match target {
        ChooserTarget::Bell(slot) => {
            let cue = setup_slot_bell(ui, slot)?.cue;
            (cue.sound_uuid.into_string(), cue.vibration_pattern_uuid.into_string(), cue.volume)
        }
        ChooserTarget::IntervalEditor => (
            ui.get_ie_sound_uuid().to_string(),
            ui.get_ie_pattern_uuid().to_string(),
            meditate_core::bell_volume::BellVolume::from_percent(ui.get_ie_volume().into()),
        ),
    })
}

/// Fill the pattern chooser for its target, its pattern ticked (a
/// Setup bell's stored one, the editor's staged one), as
/// `refill_bell_chooser`. Also after a rename, delete or pull.
fn refill_pattern_chooser(ui: &MainWindow) -> bool {
    let Some((_, pattern, _)) = chooser_cue(ui, PATTERN_CHOOSER_TARGET.get()) else { return false };
    populate_pattern_chooser(ui, &pattern)
}

thread_local! {
    /// Who opened the bell chooser, so a pick, a preview, an import
    /// and a refill serve that bell.
    static BELL_CHOOSER_TARGET: Cell<ChooserTarget> = Cell::new(ChooserTarget::default());
    /// The same for the pattern chooser.
    static PATTERN_CHOOSER_TARGET: Cell<ChooserTarget> = Cell::new(ChooserTarget::default());
}

/// Fill the pattern-chooser overlay from
/// `list_vibration_patterns_from_db` (custom rows first, then
/// the bundled set — the list helper already orders it), the
/// row matching `current_uuid` check-marked. Per-row Play/Stop
/// preview is wired separately via `pattern-preview-toggle`.
fn populate_pattern_chooser(ui: &MainWindow, current_uuid: &str) -> bool {
    // Unreadable (said): the rows stay, and a closed chooser stays closed.
    let Some(patterns) = db_read(ui, "patterns.list", meditate_core::db::list_vibration_patterns_from_db) else { return false };
    let items: Vec<SoundChoice> =
        patterns
            .into_iter()
            .map(|p| {
                let u = p.uuid.to_string();
                SoundChoice {
                    selected: u == current_uuid,
                    uuid: u.into(),
                    name: p.name.into(),
                    deletable: !p.is_bundled,
                    note: false,
                }
            })
            .collect();
    ui.set_pattern_chooser_items(
        std::rc::Rc::new(slint::VecModel::from(items)).into(),
    );
    true
}

/// A sound or pattern was renamed, deleted or restored: re-fill the
/// open choosers (keeping their ticks) and every row that names one; a
/// bell whose sound or pattern is gone shows "Missing".
fn bell_names_changed(ui: &MainWindow) {
    if ui.get_bell_chooser_page() {
        refill_bell_chooser(ui);
    }
    if ui.get_pattern_chooser_page() {
        refill_pattern_chooser(ui);
    }
    refresh_bell_rows(ui);
    populate_interval_bells(ui);
    ui.set_ie_sound_name(bell_sound_name(ui, ui.get_ie_sound_uuid().as_str()).into());
    ui.set_ie_pattern_name(pattern_name(ui, ui.get_ie_pattern_uuid().as_str()).into());
}

/// Edit Session's stored length; 0 is a new session.
fn edit_original(secs: i32) -> Option<u32> {
    u32::try_from(secs).ok().filter(|&s| s > 0)
}

/// A Slint date as chrono's; `None` for an impossible one.
fn naive_date(d: &Date) -> Option<chrono::NaiveDate> {
    chrono::NaiveDate::from_ymd_opt(d.year, u32::try_from(d.month).ok()?, u32::try_from(d.day).ok()?)
}

/// Custom Time on `hours`:`minutes`, its hours up to `max_hours`.
fn open_duration(ui: &MainWindow, hours: i32, minutes: i32, max_hours: u32) {
    ui.set_dialog_hours(hours);
    ui.set_dialog_minutes(minutes);
    ui.set_dialog_hours_max(i32::try_from(max_hours).unwrap_or(i32::MAX));
    ui.set_modal(Modal::Duration);
}

/// A waiting Start is off: the mode or the file changed, or the app
/// left the screen. No session, no message.
fn cancel_opening() {
    if guided::opening_session().is_some()
        && let Some(app) = android_app() {
        guided::stop(app);
    }
}

/// Show the current Guided file (or none) on the Setup row: name,
/// length for the hero, the Local Folder line, and the Start gate.
/// Mirrors GTK's `refresh_guided_selected_row`.
fn show_guided_sel(ui: &MainWindow, choice: &GuidedChoice) {
    let sel = choice.pick();
    ui.set_guided_name(sel.map(|s| s.name.clone()).unwrap_or_default().into());
    // Same keys as the Starred Files rows; a transient Open File pick has none.
    let key = sel.and_then(GuidedPick::key).map(|k| k.key());
    // The device remembers what is shown, for the next start; a pick
    // with no key forgets. With no database there is nothing to
    // remember into; before the stored choice was read, nothing either.
    if let Some(res) = lock_db().filter(|_| CHOICE_RESTORED.get()).map(|db| choice.remember(&db)) {
        write_ok(ui, "guided.remember", Some(res));
    }
    ui.set_guided_selected_key(key.clone().unwrap_or_default().into());
    ui.set_guided_duration_secs(choice.session_secs().map_or(0, |s| s as i32));
    // Import is off for library files and for Local Folder files,
    // which are played in place.
    ui.set_guided_pick_in_library(key.is_some());
    // Another file chosen while Start opens one: that open is off.
    if guided::opening_session().is_some_and(|path| Some(path.as_str()) != sel.map(|s| s.path.as_str())) {
        cancel_opening();
    }
    let subtitle = sel
        .and_then(|s| Some((s, s.local.as_ref()?)))
        .map(|(s, local)| {
            let tr = ui.global::<Tr>();
            let length = meditate_core::format::format_duration_brief(s.duration_secs);
            match local.folder.as_str() {
                "" => format!("{} · {length}", tr.invoke_local_folder()),
                folder => format!("{} · {folder} · {length}", tr.invoke_local_folder()),
            }
        })
        .unwrap_or_default();
    ui.set_guided_subtitle(subtitle.into());
}

fn build_ui(startup: Startup) -> MainWindow {
    let ui = MainWindow::new().unwrap();
    ui.set_dnd_supported(service::dnd_supported());

    // i18n (P8): select the bundled translation FIRST — the
    // component above registered the bundle (before it,
    // select_bundled_translation sees an empty context), and
    // everything below composes Rust-side strings through Tr,
    // which freeze in whatever language is active right now.
    // The Java-side locale carries the language picked in
    // Preferences, set here first, unlike slint's sys-locale auto-pick.
    // Cache the system clock convention (12/24-hour + locale
    // AM/PM markers) and the digit-grouping separator BEFORE the
    // setup passes below render the log feed + stats strings.
    if let Some(app) = android_app() {
        let choice = lock_db().and_then(|db| meditate_core::settings_keys::language_from_db(&db).ok()).flatten();
        STARTED_LANGUAGE.set(choice);
        // The phone's own first: a screen rebuilt in this process may
        // still carry an earlier pick.
        about::set_locale(app, None);
        if choice.is_some() {
            about::set_locale(app, Some(&app::chosen_tag(choice, &about::locale_tag(app))));
        }
        let clock = app::parse_clock_format(&about::time_format(app));
        ui.set_clock_24h(clock == meditate_core::format::ClockFormat::H24);
        if let Ok(mut g) = CLOCK_FORMAT.lock() {
            *g = Some(clock);
        }
        if let Ok(mut g) = GROUPING_SEPARATOR.lock() {
            *g = Some(about::grouping_separator(app));
        }
        if let Ok(mut g) = WEEK_START.lock() {
            *g = Some(meditate_core::date_math::week_start_from_sunday_one(
                about::first_day_of_week(app),
            ));
        }
    }
    // Decisions Slint asks core for, and Edit Session's dates.
    ui.on_can_start(|mode, stopwatch, secs, file_ready| {
        meditate_core::session::SessionShape::can_start(mode_chip(mode), stopwatch, u32::try_from(secs).unwrap_or(0), file_ready)
    });
    ui.on_render_date(|d| {
        // Nothing before Edit Session seeds the date.
        naive_date(&d).map_or_else(Default::default, |d| short_date(d, true).into())
    });
    ui.on_edit_can_save(|original, hours, minutes| {
        meditate_core::format::log_edit_duration_secs(edit_original(original), hours.into(), minutes.into()).is_some()
    });
    // The Edit Session time row reads like the Log's times.
    ui.on_render_time(|hour, minute| {
        let key = meditate_core::format::TimeOfDayKey { hour: hour as u8, minute: minute as u8 };
        key.text(&clock_format()).into()
    });
    if let Some(app) = android_app() {
        // Without the regional step, pt-BR/zh-CN users fell back
        // to slint's sys-locale auto-pick — the SYSTEM language,
        // not the per-app one.
        let tag = about::locale_tag(app);
        let picked = app::translation_candidates(&tag).into_iter().find(|c| slint::select_bundled_translation(c).is_ok());
        // English only as the last resort: the phone's language has no bundle.
        if picked.is_none_or(|c| c == "en" && !tag.starts_with("en")) {
            meditate_core::log(
                "i18n",
                &format!("no bundled translation for {tag}"),
            );
        }
    }

    // Wire Material's DatePickerAdapter globals (L-4c). The
    // calendar widget calls these six pure callbacks to compute
    // month-day-counts, render headers, and parse / format the
    // text input. All six are stateless arithmetic over
    // `chrono::NaiveDate`; the picker treats them as `pure` and
    // can re-invoke arbitrarily.
    wire_date_picker_adapter(&ui);

    // Daily-goal input bounds — the dialog's Set gate and its
    // "Minutes (min–max)" label both read these, so the limits
    // stay defined in meditate-core alone.
    ui.set_goal_min_mins(meditate_core::goal::DAILY_GOAL_MIN as i32);
    ui.set_bb_phase_max(meditate_core::breath::PHASE_MAX_SECS as i32);
    ui.set_prep_min_secs(meditate_core::format::PREP_SECS_MIN as i32);
    ui.set_prep_max_secs(meditate_core::format::PREP_SECS_MAX as i32);
    ui.set_lead_in_min_hundredths((meditate_core::lead_in::MIN_MS / 10) as i32);
    ui.set_lead_in_max_hundredths((meditate_core::lead_in::MAX_MS / 10) as i32);
    edit_bb_phases(&ui, |_, _| {});
    ui.set_goal_max_mins(meditate_core::goal::DAILY_GOAL_MAX as i32);

    // Interval-bell editor ranges come from core (GTK's SpinRow
    // adjustments use the same constants).
    {
        use meditate_core::bells::{bell_number_range, BellTimeField, TimeUnit};
        let range = |field| {
            let (s_lo, s_hi) = bell_number_range(field, TimeUnit::Sec);
            let (m_lo, m_hi) = bell_number_range(field, TimeUnit::Min);
            let range: Vec<i32> = [s_lo, s_hi, m_lo, m_hi].iter().map(|&n| n as i32).collect();
            slint::ModelRc::new(slint::VecModel::from(range))
        };
        ui.set_ie_time_range(range(BellTimeField::Time));
        // Jitter and step share one range.
        ui.set_ie_offset_range(range(BellTimeField::Step));
    }

    let state = Rc::new(RefCell::new(AppState::default()));
    // Active mode chip: Setup's body and the mode a Save records.
    let current_mode = Rc::new(Cell::new(meditate_core::SessionMode::Timer));

    // Guided-mode current selection (Phase 6.5 MVP). `None` =
    // nothing picked (Start disabled). Transient: the copied
    // file path + display name + probed duration; the SAF picker
    // (GM-2) fills it, on_action_tap reads the duration into
    // SessionShape::Guided. Declared here (before the mode /
    // action handlers that capture it). Core's `GuidedChoice`, as on GTK.
    let guided_sel: Rc<RefCell<GuidedChoice>> = Rc::default();
    // What this device had open last (#22), read before anything shows
    // a selection and so rewrites the memory.
    // Unreadable: Timer with nothing chosen (said below), and nothing
    // remembered this run, so the stored choice stays for the next; so
    // too without the files' folder (core's `restore_last`).
    let restored = lock_db().and_then(|db| guided_sel.borrow_mut().restore_last(&db, local_guided_dir().as_deref()).ok());
    CHOICE_RESTORED.set(restored.is_some_and(|(_, whole)| whole));
    let remembered = restored.map(|(mode, _)| mode);

    // GM-F2 import flow state. Mirrors GTK: the Import File
    // button operates on the *current* Open-File pick (it's
    // disabled until one exists), so there's no separate picker.
    // `import_src` snapshots that pick's (path, probed secs) when
    // Import is tapped, held until the name-dialog confirm.
    // `import_finalize` holds (uuid, name, dest, secs) between the
    // confirm (which kicks off the Kotlin worker) and the
    // worker's result drop-file landing. Mirrors GTK's
    // `import_picked_file` + `do_import_io` hand-off.
    let guided_import_src: Slot<(String, u32)> = Rc::default();
    let guided_import_finalize: Slot<GuidedImportFinalize> =
        Rc::new(RefCell::new(None));

    // Label-conflict dialog slot (LC): the (base_id, duplicate_id,
    // duplicate_uuid) the open dialog refers to.
    let label_conflict_slot: Slot<(i64, i64, String)> = Rc::default();

    // P-4 Save flow: the snapshot captured when "Save Settings"
    // opened the chooser (GTK's `ChooserMode::Save { snapshot }`).
    // Consumed by create-confirm (new preset) and override-confirm
    // (replace an existing preset's config).
    let pending_save_snapshot: Slot<(String, meditate_core::SessionMode)> = Rc::default();
    // Which preset the override-confirm dialog will replace.
    let pending_override_uuid: Slot<String> = Rc::default();

    // P-5 Manage state: which row the delete dialog targets.
    let delete_preset_uuid: Slot<String> = Rc::default();
    // Create-from-Manage intent: set when the chooser's "Create
    // new guided file…" row opens the picker, so the landed pick
    // routes straight into the import dialog instead of just
    // becoming the transient selection. Mirrors GTK's create row
    // calling `import_picked_file` directly.
    let guided_create_import: Rc<Cell<bool>> =
        Rc::new(Cell::new(false));
    let guided_import_converted: Slot<ImportConverted> = Rc::new(RefCell::new(None));

    // Session being edited via the Log card → Edit-Session
    // overlay: rowid and row, captured by `card-tap` and written
    // back with the dialog's fields by `edit-save-tap`. None in
    // create mode and whenever the overlay is hidden. Mirrors GTK's
    // session capture in `show_session_dialog`. Captured on open,
    // not looked up again at Save: a background sync resets the
    // paged Log feed, and an older row would no longer be in it.
    let editing_session: Slot<(i64, meditate_core::db::Session)> = Rc::default();

    {
        let weak = ui.as_weak();
        let state = state.clone();
        let current_mode = current_mode.clone();
        let guided_sel = guided_sel.clone();
        ui.on_action_tap(move || {
            let now = meditate_core::time::boot_time_now();
            let Some(ui) = weak.upgrade() else { return; };
            // A session: the play key, as core decides.
            if !state.borrow().is_idle() {
                apply(&ui, &state, |s| s.pause_or_resume(now));
                return;
            }
            // Space, a media key or the widget skip the greyed Start: a
            // track still opening starts nothing again.
            if guided::opening_session().is_some() {
                return;
            }
            let mode = current_mode.get();
            let (settings, pick) = match session_start(&ui, mode, &guided_sel.borrow()) {
                Ok(Some(start)) => start,
                // A chosen Guided file of 0 s says so; no file says nothing, as on Linux.
                Ok(None) => {
                    if mode == meditate_core::SessionMode::Guided && guided_sel.borrow().pick().is_some() {
                        show_failure(&ui, ui.global::<Tr>().invoke_playback_failed());
                    } else if mode != meditate_core::SessionMode::Guided {
                        // A page that offered Start shows what is stored.
                        reload_setup(&ui);
                    }
                    return;
                }
                Err(()) => return,
            };
            // No preview plays into the session (a Manage Files preview
            // shares the guided player, so before the track starts).
            stop_all_previews(&ui);
            // Guided: open the track first; the session starts once it
            // plays (the tick's `StartSession`). An unplayable file starts
            // no session, like GTK's audio-first start.
            if let Some(pick) = pick {
                // The document the last walk found it as, read now: a walk
                // since the pick may have changed it. None yet: Kotlin finds
                // nothing and says it is missing. A failed read says so.
                let local = match &pick.local {
                    None => None,
                    Some(l) => match lock_db().map(|db| meditate_core::db::find_local_file_from_db(&db, l.id)) {
                        Some(Ok(row)) => Some((l.root.clone(), row.and_then(|f| f.doc_id).unwrap_or_default())),
                        failed => {
                            meditate_core::log("guided.local", &format!("find at start FAILED: {:?}", failed.map(|r| r.map(drop))));
                            show_failure(&ui, ui.global::<Tr>().invoke_playback_failed());
                            return;
                        }
                    },
                };
                let local = local.as_ref().map(|(root, doc)| (root.as_str(), doc.as_str()));
                if !android_app().is_some_and(|app| guided::play(app, &pick.path, local, true)) {
                    show_failure(&ui, ui.global::<Tr>().invoke_playback_failed());
                    return;
                }
                ui.set_guided_opening(true);
                return;
            }
            begin_session(&ui, &state, settings, None, now);
        });
    }

    // The running page's buttons, by core's code. Save and Add end a
    // live session first (paused: the time so far; overtime: planned
    // or with the overtime), then save it with the note. Core's end
    // carries the length to save: the planned length for Finish, the
    // full elapsed incl. overtime for Add.
    {
        let weak = ui.as_weak();
        let state = state.clone();
        ui.on_end_button_tap(move |kind| {
            let Some(ui) = weak.upgrade() else { return; };
            match kind {
                EndKind::Pause | EndKind::Resume => ui.invoke_action_tap(),
                EndKind::Save => {
                    if state.borrow().is_active() {
                        apply(&ui, &state, |s| s.save_end(meditate_core::time::boot_time_now()));
                    }
                    ui.invoke_save_tap();
                }
                EndKind::Add => {
                    apply(&ui, &state, |s| s.add_overtime(meditate_core::time::boot_time_now()));
                    ui.invoke_save_tap();
                }
                EndKind::Discard => ui.invoke_discard_tap(),
            }
        });
    }

    // Duration row tap: seed the dialog's edit-state copies from the
    // currently configured target, then open the dialog. The Slint
    // side commits dialog → setup on Set; the next tick refresh
    // picks up the new HH:MM in both the hero and the row value.
    {
        let weak = ui.as_weak();
        ui.on_duration_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            // Edit Session covers the app while open: it is the opener then.
            if ui.get_edit_session_page() {
                // An edited session keeps its own hours past 23 (#5).
                let max = meditate_core::format::duration_hours_max(edit_original(ui.get_edit_original_secs()));
                open_duration(&ui, ui.get_edit_duration_hours(), ui.get_edit_duration_minutes(), max);
            } else {
                // The stored length, never the page's copy; unreadable,
                // said, no dialog. Guided's is kept nowhere.
                let mode = setup_session_mode(&ui);
                let secs = if mode == meditate_core::SessionMode::Guided {
                    configured_duration(&ui).as_secs() as u32
                } else {
                    let Some(secs) = setup_read(&ui, "setup.duration", |db| meditate_core::settings_keys::length_secs_from_db(db, mode)) else {
                        return;
                    };
                    secs
                };
                let max = meditate_core::format::duration_hours_max(None);
                let (hours, minutes) = hours_minutes(secs);
                open_duration(&ui, hours, minutes, max);
            }
        });
    }

    // Tick loop: drives the live countdown and the auto-finish edge.
    // A thread-local, so a recreated screen's thread drops its own.
    {
        let weak = ui.as_weak();
        let state = state.clone();
        let current_mode = current_mode.clone();
        let guided_sel = guided_sel.clone();
        let guided_import_finalize = guided_import_finalize.clone();
        let guided_create_import = guided_create_import.clone();
        let guided_import_src_tick = guided_import_src.clone();
        let guided_import_converted_tick = guided_import_converted.clone();
        let label_conflict_tick = label_conflict_slot.clone();
        // A guided file pulled during a session, followed once idle.
        let guided_follow_due = Cell::new(false);
        let mut local_watch = local_change_watch();
        let mut day_watch = meditate_core::time::DayWatch::new(meditate_core::time::today_local());
        TICK_TIMER.with(|timer| timer.start(slint::TimerMode::Repeated, TICK, move || {
            if let Some(ui) = weak.upgrade() {
                // Every Kotlin signal since the last tick (MeditateEvents).
                let events = android_app().map(guided::take_events).unwrap_or_default();
                // Drop files outlive the process: read after each resume
                // (the launch too) and after Kotlin says one was written.
                let resumed = DROPS_DUE.swap(false, std::sync::atomic::Ordering::Relaxed);
                let folder_pick = if resumed || events.contains(&app::Event::Drop) {
                    poll_drop_files(&ui, &state, &guided_sel, &guided_create_import, &guided_import_src_tick)
                } else {
                    None
                };
                // Local Folder: a chosen folder, a finished walk,
                // lengths read.
                poll_local_folder(&ui, &events, folder_pick);
                if resumed {
                    dnd_after_resume();
                }
                // A crash backup write or clear that failed, again.
                // ponytail: an attempt runs on the UI thread and can wait out the busy timeout while a sync holds the lock.
                let now = meditate_core::time::boot_time_now();
                if BACKUP.with_borrow(|b| b.due(now))
                    && let Some(db) = lock_db() {
                    backup_written(BACKUP.with_borrow_mut(|b| b.retry(&db, now)));
                }
                // Midnight passed (or the phone woke up after it):
                // "today" on Stats and the Log headers are stale.
                if day_watch.new_day(meditate_core::time::today_local()) {
                    refresh_stats(&ui);
                    // Only the headers changed: keep the loaded pages.
                    render_log_feed(&ui);
                }
                // A synced write landed since the last tick:
                // push it (bursts collapse into one sync).
                if local_watch.as_mut().is_some_and(|w| w.take_new()) {
                    trigger_sync("local change");
                    // A changed setting can make another preset active.
                    refresh_preset_list(&ui, current_mode.get());
                }
                // Sync started/finished (SY-4): refresh the
                // indicator exactly on the edges the trigger +
                // worker flag, not every frame.
                if SYNC_UI_DIRTY
                    .swap(false, std::sync::atomic::Ordering::SeqCst)
                {
                    refresh_sync_indicator(&ui);
                    // A pull may have materialised a same-name label
                    // conflict, or one waited for an open dialog: prompt
                    // on each edge (an end edge can coincide with the
                    // next sync's start).
                    check_label_conflicts(&ui, &label_conflict_tick);
                }
                // Sync passes brought changes from another device:
                // re-read the screens they touch, whichever page is open.
                let pulled = SYNC_PULLED
                    .lock()
                    .map(|mut slot| std::mem::replace(&mut *slot, meditate_core::db::Refresh::NONE))
                    .unwrap_or_default();
                if pulled.any() {
                    refresh_after_pull(
                        &ui,
                        pulled,
                        current_mode.get(),
                    );
                    if pulled.guided {
                        guided_follow_due.set(true);
                    }
                }
                // Follow a renamed or deleted guided file once back on
                // Setup, not under a running or ended session.
                if guided_follow_due.get() && state.borrow().is_idle() {
                    guided_follow_due.set(false);
                    follow_guided_sel(&ui, &guided_sel);
                }
                // Test-connection outcome (SY-3): drop the busy
                // state, raise the toast, named as the sync status
                // names it. Cheap uncontended lock on every frame.
                if let Some(result) = TEST_CONNECTION_RESULT.lock().ok().and_then(|mut g| g.take()) {
                    ui.set_prefs_test_busy(false);
                    match result {
                        Ok(()) => show_notice(&ui, ui.global::<Tr>().invoke_conn_ok(), None, 4),
                        Err(reason) => show_failure(&ui, failure_reason_text(&ui, reason).into()),
                    }
                }
                poll_import_result(&ui, &events, &guided_import_finalize, &guided_import_converted_tick, &guided_sel);
                if let Some(app) = android_app() {
                    // A button in the media control, the headphones' play/pause
                    // or their going and coming back goes through the running
                    // page's own buttons;
                    // before a session starts this tick, so an old one's tap
                    // never reaches it.
                    let taps = events.iter().filter_map(|e| match e {
                        app::Event::SessionTap(tap) => Some(*tap),
                        _ => None,
                    });
                    for tap in taps.filter(|_| state.borrow().is_active()) {
                        let tap = app::session_tap(&state.borrow(), ui.get_note_text().is_empty(), meditate_core::time::boot_time_now(), tap);
                        let Some((button, pulse)) = tap else { continue };
                        ui.invoke_let_go();
                        ui.invoke_end_button_tap(end_kind(button));
                        // After the button: a Save stops the signals still playing.
                        if pulse {
                            haptics::vibrate_waveform(app, &[(1.0, 60)], !bells_as_alarm());
                        }
                    }
                }
                // The guided track's events, for the playback they
                // belong to (`app::GuidedPlayer`).
                for event in &events {
                    use app::{OpenFailure, PlayerAction};
                    let tr = ui.global::<Tr>();
                    match guided::on_event(event) {
                        PlayerAction::StartSession => {
                            match session_start(&ui, current_mode.get(), &guided_sel.borrow()) {
                                Ok(Some((settings, pick))) => begin_session(&ui, &state, settings, pick.as_ref(), meditate_core::time::boot_time_now()),
                                // The setup changed without cancelling, or it
                                // can't be read (said): the track goes too.
                                other => {
                                    if let Some(app) = android_app() {
                                        guided::stop(app);
                                    }
                                    if other.is_ok() {
                                        show_failure(&ui, tr.invoke_playback_failed());
                                    }
                                }
                            }
                        }
                        PlayerAction::OpenFailed { why, session } => {
                            if !session {
                                ui.set_guided_manage_preview_uuid("".into());
                            }
                            match why {
                                OpenFailure::Missing => show_file_missing(&ui),
                                OpenFailure::Slow => show_failure(&ui, tr.invoke_file_too_slow()),
                                OpenFailure::Failed => show_failure(&ui, tr.invoke_playback_failed()),
                            }
                        }
                        // A Manage Files preview that played to its end:
                        // its row shows Play again. A session's track: Overtime
                        // now, so the end bell rings at the track's end, robust
                        // to a probe-vs-real length mismatch.
                        PlayerAction::Ended { session: false } => ui.set_guided_manage_preview_uuid("".into()),
                        PlayerAction::Ended { session: true } => {
                            apply(&ui, &state, |s| s.enter_overtime(meditate_core::time::boot_time_now()));
                        }
                        PlayerAction::Failed { session: false } => {
                            ui.set_guided_manage_preview_uuid("".into());
                            show_failure(&ui, tr.invoke_playback_failed());
                        }
                        // As on Linux: the broken player is gone, the session
                        // pauses and says so, and Resume runs on without sound.
                        PlayerAction::Failed { session: true } => {
                            if state.borrow().is_running() {
                                apply(&ui, &state, |s| s.pause_or_resume(meditate_core::time::boot_time_now()));
                            }
                            show_failure(&ui, tr.invoke_guided_stopped());
                        }
                        // A call or another media app took the audio: the
                        // timer and the track pause together, Running only.
                        // No auto-resume; the user resumes deliberately.
                        PlayerAction::FocusLoss => {
                            if state.borrow().is_running() {
                                apply(&ui, &state, |s| s.pause_or_resume(meditate_core::time::boot_time_now()));
                            }
                        }
                        // A call or another app took the audio: an opening track
                        // doesn't start (Start says so, as when Android refuses
                        // the audio at the tap), a preview stops.
                        PlayerAction::Cancel { session } => {
                            if let Some(app) = android_app() {
                                guided::stop(app);
                            }
                            if session {
                                show_failure(&ui, tr.invoke_playback_failed());
                            } else {
                                ui.set_guided_manage_preview_uuid("".into());
                            }
                        }
                        PlayerAction::Ignore => {}
                    }
                }
                ui.set_guided_opening(guided::opening_session().is_some());
                if let Some(app) = android_app() {
                    send_media_buttons(app, &ui, &state.borrow());
                }
            }
            let now = meditate_core::time::boot_time_now();
            let Some(ui) = weak.upgrade() else { return; };
            apply(&ui, &state, |s| s.tick(now));
            let s = state.borrow();
            // While a Box-Breath session is running, push the
            // per-frame visualisation properties (phase label,
            // remaining seconds, dot perimeter coordinates,
            // counter text). `box_breath_phase_info` returns
            // None for non-BB or non-Running shapes, so this is
            // a single guarded path that handles all the
            // "not BB" cases correctly.
            if let Some(session) = s.session() {
                if let Some(info) = session.box_breath_phase_info(now) {
                    if let Some(ui) = weak.upgrade() {
                        let elapsed = session.elapsed(now);
                        // The running session's own length: Setup may
                        // have changed since (a sync, #136).
                        let target = Some(session.completion_duration_secs())
                            .filter(|&secs| secs > 0)
                            .map(Duration::from_secs);
                        let counter = meditate_core::format::box_breath_counter_label(
                            elapsed, target,
                        );
                        let tr = ui.global::<Tr>();
                        let label = match info.phase.running_label_key() {
                            meditate_core::breath::PhaseRunningLabelKey::BreatheIn => {
                                tr.invoke_breathe_in()
                            }
                            meditate_core::breath::PhaseRunningLabelKey::Hold => tr.invoke_hold(),
                            meditate_core::breath::PhaseRunningLabelKey::BreatheOut => {
                                tr.invoke_breathe_out()
                            }
                        };
                        let phase_secs = info
                            .remaining
                            .as_secs_f64()
                            .ceil()
                            .max(0.0) as i32;
                        let t = if info.total.as_secs_f64() > 0.0 {
                            (info.elapsed_in_phase.as_secs_f64()
                                / info.total.as_secs_f64())
                            .clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        // pad=12, side=196 matches the Slint
                        // 220×220 container's 12 px inset + 196 px
                        // inner square; radius=20 matches the
                        // `border-radius: 20px` on the frame
                        // Rectangle so the dot trajectory hugs the
                        // visible corners instead of cutting them.
                        let (x, y) = app::rounded_perimeter_point(
                            info.phase, t, 12.0, 196.0, 20.0,
                        );
                        ui.set_bb_running_active(true);
                        ui.set_bb_counter_text(counter.into());
                        ui.set_bb_phase_label(label);
                        ui.set_bb_phase_seconds(phase_secs);
                        ui.set_bb_dot_x(x as f32);
                        ui.set_bb_dot_y(y as f32);
                    }
                } else if let Some(ui) = weak.upgrade() {
                    // Active but not BB (Timer mode) — make sure
                    // the BB layout is hidden.
                    ui.set_bb_running_active(false);
                }
            }
        }));
    }

    // Save tap on the Done screen: commit the pending session as a
    // DB row (with the note text the user entered, and the mode
    // that was active at session start), then dismiss to Idle.
    // The slide-off-right animation already revealed Done under
    // Running on Stop; Save / Discard just instantly swap the base
    // layer back to Setup ("the done page just disappears" per the
    // GTK pattern).
    {
        let weak = ui.as_weak();
        let state = state.clone();
        ui.on_save_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            // Read once: no path leaves it set for the next session.
            let auto = AUTO_FINISHED.take();
            // Auto-Finish's end bell plays on.
            if !auto {
                stop_active_signals();
            }
            // Core saves a whitespace-only note as no note.
            let note = Some(ui.get_note_text().to_string());
            // The Setup label (Setup already keeps it for next time),
            // and Start's file, whatever is selected now.
            let ended = state.borrow().ended().map(|(started, session)| {
                (started.clone(), session.final_duration_secs().unwrap_or(0), started.local_file)
            });
            if let Some((started, secs, local_file)) = ended {
                match finalize_session(&started, secs, note) {
                    // Saved: the insert cleared the held snapshot in
                    // the same write.
                    Ok(saved) => {
                        if auto && APP_IN_FOREGROUND.load(std::sync::atomic::Ordering::Relaxed)
                            && let Some(uuid) = saved {
                            // Undo takes back the play it counted too (#324).
                            show_notice(&ui, ui.global::<Tr>().invoke_session_saved(), Some(app::PendingUndo::Recovery(uuid, local_file)), 8);
                        }
                    }
                    Err(kind) => {
                        // Keep everything: the running page stays with
                        // Save and Discard, and the held snapshot still
                        // recovers the session on the next start.
                        show_failure(&ui, session_save_failed_text(&ui, kind));
                        return;
                    }
                }
                // Push the freshly-inserted row into the Log feed
                // so a quick nav-to-Log shows it without restart.
                reset_log_feed(&ui);
                refresh_stats(&ui);
            }
            ui.set_note_text("".into());
            apply(&ui, &state, AppState::dismiss);
        });
    }

    // Per-phase stepper, as GTK's `adjust_phase`: core steps the
    // stored phase within its limits; the tiles show what was stored.
    {
        let weak = ui.as_weak();
        ui.on_bb_adjust(move |index, delta| {
            let Some(ui) = weak.upgrade() else { return; };
            let Some(phase) = bb_phase(index) else { return; };
            if let Some((pattern, _)) = write_breathing(&ui, |p, _| if let Some(next) = p.adjusted(phase, delta) { *p = next; }) {
                refresh_breathing_tiles(&ui, pattern);
            }
        });
    }

    // Mode chip group changed — update the shared mode cell so the
    // next Save records the right SessionMode, and load any per-
    // mode persisted state into the Slint properties. Mirrors the
    // GTK shell's `on_mode_switched`, which also refreshes per-mode
    // settings rows (Cues + Keep Awake here; Stopwatch / Label /
    // others join as those rows land).
    {
        let weak = ui.as_weak();
        let current_mode = current_mode.clone();
        let guided_sel = guided_sel.clone();
        ui.on_mode_changed(move |idx| {
            let new_mode = mode_chip(idx);
            if new_mode != current_mode.get() {
                cancel_opening();
            }
            current_mode.set(new_mode);
            if let Some(ui) = weak.upgrade() {
                // An open Undo (a preset's, above all) belongs to the
                // mode left.
                finish_notice(&ui);
                // After that, so a failed save stays on screen (#22).
                // With no database, or before the stored mode was read,
                // there is nothing to remember into.
                if let Some(res) = lock_db().filter(|_| CHOICE_RESTORED.get()).map(|db| meditate_core::settings_keys::set_last_mode(&db, new_mode)) {
                    write_ok(&ui, "mode.remember", Some(res));
                }
                // Reflect the current Guided pick (if any) into
                // the Setup row + Start gate.
                show_guided_sel(&ui, &guided_sel.borrow());
                load_setup_for_mode(&ui, new_mode);
                // Starred presets are per-mode (P-2).
                refresh_preset_list(&ui, new_mode);
                // Guided starred-files list (GM-F3).
                if new_mode == meditate_core::SessionMode::Guided {
                    refresh_guided_files(&ui);
                }
                // End Bell is per-mode (2026-07-17) — reload its
                // rows for the newly-shown mode.
                refresh_bell_rows(&ui);
            }
        });
    }

    // Guided "Open File" button (Phase 6.5). Opens the SAF
    // picker for a transient play-now selection. Mirrors GTK's
    // `open_file_btn`.
    {
        let guided_create_import = guided_create_import.clone();
        ui.on_guided_open_tap(move || {
            if let Some(app) = android_app() {
                // Bug-audit #10: a cancelled Create-flow picker
                // leaves the create-import intent set (no cancel
                // drop-file exists); clear it so this plain pick
                // isn't routed into the Import dialog.
                guided_create_import.set(false);
                guided::open_picker(app);
            }
        });
    }

    // Guided "Import File" button (GM-F2). Operates on the
    // *current* Open-File pick (the button is disabled until one
    // exists) — snapshots it and raises the name dialog; no
    // separate picker. Mirrors GTK's `import_file_btn` →
    // `import_picked_file`.
    {
        let weak = ui.as_weak();
        let guided_sel = guided_sel.clone();
        let guided_import_src = guided_import_src.clone();
        ui.on_guided_import_tap(move || {
            if let Some(ui) = weak.upgrade() {
                // Import waits for the length, so 0 never imports.
                let Some((path, name, secs)) = guided_sel
                    .borrow()
                    .pick()
                    .map(|s| (s.path.clone(), s.name.clone(), s.duration_secs))
                else {
                    return; // no pick → button shouldn't be live
                };
                present_guided_import_dialog(
                    &ui,
                    &guided_import_src,
                    &path,
                    &name,
                    secs,
                    ImportKind::Guided,
                );
            }
        });
    }

    // Starred-files row tap (GM-F3) → promote that library file
    // to the Current selection, recording its uuid so the saved
    // session gets per-file attribution. Mirrors GTK's
    // `row.connect_activated` in `rebuild_starred_guided_list`.
    {
        let weak = ui.as_weak();
        let guided_sel = guided_sel.clone();
        ui.on_guided_file_tap(move |uuid| {
            if let Some(ui) = weak.upgrade() {
                // A starred Local Folder file ("local:<id>").
                if let meditate_core::local_folder::StarredGuidedId::Local(id) = meditate_core::local_folder::StarredGuidedId::from_key(&uuid) {
                    select_local_file(&ui, &guided_sel, id);
                    return;
                }
                let Some(sel) = guided_file_by_uuid(&uuid) else {
                    // Row raced a delete — drop it from the list.
                    refresh_guided_files(&ui);
                    return;
                };
                meditate_core::log(
                    "guided",
                    &format!(
                        "select starred: {} ({}s)",
                        sel.name, sel.duration_secs,
                    ),
                );
                guided_sel.borrow_mut().select(Some(sel));
                show_guided_sel(&ui, &guided_sel.borrow());
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_guided_local_unstar(move |uuid| {
            if let Some(ui) = weak.upgrade() {
                if let meditate_core::local_folder::StarredGuidedId::Local(id) = meditate_core::local_folder::StarredGuidedId::from_key(&uuid) {
                    set_local_starred(&ui, id, false);
                }
                refresh_guided_files(&ui);
            }
        });
    }

    // Sound chooser "Import sound": flag the bell kind and
    // open the SAF picker on the bell route; the landed pick
    // opens the shared import dialog from the tick poll.
    {
        ui.on_bell_import_tap(move || {
            if let Some(app) = android_app() {
                guided::open_sound_picker(app);
            }
        });
    }

    // ── The one name dialog (#415) ──────────────────────────────
    // Every keystroke asks core whether the name is taken (a failed
    // read counts as free; the write decides). Confirm writes through
    // core, which trims and checks again; the dialog closes on success
    // and otherwise stays open with the name and says why (#428).
    {
        let weak = ui.as_weak();
        ui.on_name_dialog_changed(move |text| {
            let Some(ui) = weak.upgrade() else { return; };
            NAME_DIALOG.with_borrow_mut(|open| {
                if let Some((target, field)) = open {
                    field.changed(&text, |n| target.taken(n));
                    show_name_field(&ui, field);
                }
            });
        });
    }
    {
        let weak = ui.as_weak();
        let current_mode = current_mode.clone();
        let pending_save_snapshot = pending_save_snapshot.clone();
        let guided_sel = guided_sel.clone();
        let guided_import_src = guided_import_src.clone();
        let guided_import_finalize = guided_import_finalize.clone();
        let guided_import_converted = guided_import_converted.clone();
        ui.on_name_dialog_confirm(move || {
            let Some(ui) = weak.upgrade() else { return; };
            // Save is off (a stale Enter): nothing to do.
            let Some((target, name)) = name_to_save() else { return; };
            let mode = current_mode.get();
            match target {
                NameTarget::PresetCreate => {
                    // Kept until the next Save tap replaces it, so a retry works.
                    let Some((json, mode)) = pending_save_snapshot.borrow().clone() else {
                        // No setup to save: fails like any write.
                        name_saved(&ui, "preset.save", None);
                        return;
                    };
                    let created = lock_db().map(|db| db.insert_preset(&name, mode, &json).map(drop));
                    if name_saved(&ui, "preset.save", created) {
                        close_page(&ui, Page::PresetChooser);
                        presets_changed(&ui, mode);
                    }
                }
                NameTarget::PresetRename(uuid) => {
                    let renamed = lock_db().map(|db| db.update_preset_name(&uuid, &name));
                    if name_saved(&ui, "preset.rename", renamed) {
                        presets_changed(&ui, mode);
                    }
                }
                NameTarget::LabelCreate => {
                    let created = lock_db().map(|db| db.insert_label(&name));
                    let label = created.as_ref().and_then(|r| r.as_ref().ok()).cloned();
                    if !name_saved(&ui, "labels.create", created.map(|r| r.map(drop))) {
                        return;
                    }
                    let Some(label) = label else { return; };
                    // Creating is choosing, as GTK.
                    match ui.get_label_target() {
                        LabelTarget::Edit => {
                            ui.set_edit_label_id(label.id as i32);
                            ui.set_edit_label_name(label.name.into());
                            ui.set_edit_label_enabled(true);
                        }
                        LabelTarget::Setup => {
                            write_label_uuid_for_mode(&ui, mode, label.uuid.as_str());
                            refresh_label_state(&ui, mode);
                        }
                    }
                    close_page(&ui, Page::Labels);
                }
                NameTarget::LabelRename(id) => {
                    let renamed = lock_db().map(|db| db.update_label(id, &name));
                    if name_saved(&ui, "labels.rename", renamed) {
                        refresh_after_label_change(&ui, mode);
                        refresh_filter_label_items(&ui);
                        reset_log_feed(&ui);
                    }
                }
                NameTarget::GuidedRename(uuid) => {
                    let renamed = lock_db().map(|db| db.rename_guided_file(&uuid, &name));
                    if name_saved(&ui, "guided.rename", renamed) {
                        // The renamed file may be the selection.
                        follow_guided_sel(&ui, &guided_sel);
                        guided_files_changed(&ui);
                    }
                }
                NameTarget::BellRename(uuid) => {
                    let renamed = lock_db().map(|db| db.rename_bell_sound(&uuid, &name));
                    if name_saved(&ui, "bell_sound.rename", renamed) {
                        bell_names_changed(&ui);
                    }
                }
                NameTarget::Import(kind) => {
                    // Converted already, its store failed: store it again.
                    let converted = guided_import_converted.borrow_mut().take();
                    if let Some((uuid, dest, secs)) = converted {
                        let stored = finish_import(&ui, kind, (&uuid, &name, &dest, secs), &guided_sel);
                        if !name_saved(&ui, kind.log_tag(), stored) {
                            *guided_import_converted.borrow_mut() = Some((uuid, dest, secs));
                        }
                        return;
                    }
                    // Kick off the Kotlin transcode worker; the result
                    // comes as an `ImportResult` event the tick matches with
                    // guided_import_finalize. Mirrors GTK's import
                    // button spawning `do_import_io`.
                    let src = guided_import_src.borrow().clone();
                    let started = match (src, android_app(), meditate_dir()) {
                        (Some((src, secs)), Some(app), Some(dir)) => {
                            let uuid = meditate_core::db::mint_uuid();
                            let dest_str = import_dest(&dir, kind, &uuid, std::path::Path::new(&src)).to_string_lossy().to_string();
                            ui.set_name_dialog_progress(0.0);
                            if guided::start_import(app, &src, &dest_str, secs) { Ok((uuid, dest_str, secs)) } else { Err("the converter didn't start") }
                        }
                        (None, ..) => Err("no picked file"),
                        (_, None, _) => Err("no app handle"),
                        _ => Err("no app folder"),
                    };
                    let (uuid, dest_str, secs) = match started {
                        Ok(started) => started,
                        Err(why) => {
                            meditate_core::log("guided.import", &format!("start FAILED: {why}"));
                            // The picked file stays: the user can retry or cancel.
                            ui.set_name_dialog_busy(false);
                            show_failure(&ui, ui.global::<Tr>().invoke_audio_import_failed());
                            return;
                        }
                    };
                    guided_import_src.borrow_mut().take();
                    *guided_import_finalize.borrow_mut() = Some((kind, uuid, name, dest_str, secs));
                    ui.set_name_dialog_busy(true);
                }
            }
        });
    }

    // Cancel, Back or the scrim. An import also aborts a running
    // transcode and drops its state: without this, closing the dialog
    // left the Kotlin worker running; it finished, wrote "ok", and the
    // tick poll inserted + selected the file anyway (cancelled at
    // 13 %). Clearing the finalize slot ALSO defends the race where
    // the worker completed a hair before the abort landed. A file
    // converted whose store failed is removed. Mirrors GTK's cancel flag.
    {
        let weak = ui.as_weak();
        let guided_import_finalize = guided_import_finalize.clone();
        let guided_import_src = guided_import_src.clone();
        let guided_import_converted = guided_import_converted.clone();
        ui.on_name_dialog_cancel(move || {
            let was_import = matches!(NAME_DIALOG.take(), Some((NameTarget::Import(_), _)));
            if !was_import {
                return;
            }
            if let Some(app) = android_app() {
                // Tell the worker to stop and the tick poll to stop
                // waiting; a result it wrote just before is dropped.
                if let Some((_, uuid, ..)) = guided_import_finalize.borrow_mut().take() {
                    guided::request_import_cancel(app, &uuid);
                }
            }
            if let Some((_, dest, _)) = guided_import_converted.borrow_mut().take() {
                let _ = std::fs::remove_file(dest);
            }
            *guided_import_src.borrow_mut() = None;
            if let Some(ui) = weak.upgrade() {
                ui.set_name_dialog_busy(false);
                ui.set_name_dialog_progress(0.0);
            }
        });
    }

    // ── Guided Local Folder page (GitHub #4) ─────────────────
    // Mirrors GTK's `local_folder_btn` → src/local_folder.rs.
    {
        let weak = ui.as_weak();
        ui.on_local_folder_tap(move || {
            if let Some(ui) = weak.upgrade() {
                LOCAL_DIR.with_borrow_mut(String::clear);
                refresh_local_page(&ui);
                open_page(&ui, Page::Local);
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_local_back(move || {
            if let Some(ui) = weak.upgrade() {
                let up = LOCAL_DIR.with_borrow_mut(|dir| {
                    if dir.is_empty() {
                        return false;
                    }
                    *dir = dir.rsplit_once('/').map(|(parent, _)| parent.to_string()).unwrap_or_default();
                    true
                });
                if up {
                    refresh_local_page(&ui);
                } else {
                    close_page(&ui, Page::Local);
                }
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_local_refresh(move || {
            if let Some(ui) = weak.upgrade() {
                local_scan(&ui, true);
                refresh_local_page(&ui);
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_local_choose(move || {
            let opened = android_app().is_some_and(guided::open_folder_picker);
            if let (false, Some(ui)) = (opened, weak.upgrade()) {
                show_failure(&ui, ui.global::<Tr>().invoke_folder_picker_failed());
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_local_view_changed(move |idx| {
            if let Some(ui) = weak.upgrade() {
                local_save(&ui, "list view", |db| meditate_core::local_folder::set_list_view_on(db, idx == 1));
                refresh_local_page(&ui);
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_local_sort_changed(move |idx| {
            use meditate_core::local_folder::ListSort;
            let sort = ListSort::ORDER.get(idx as usize).copied().unwrap_or(ListSort::Name);
            if let Some(ui) = weak.upgrade() {
                local_save(&ui, "sort", |db| meditate_core::local_folder::set_list_sort(db, sort));
                refresh_local_page(&ui);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let guided_sel = guided_sel.clone();
        ui.on_local_row_tap(move |is_folder, key| {
            let Some(ui) = weak.upgrade() else { return };
            if is_folder {
                LOCAL_DIR.set(key.to_string());
                refresh_local_page(&ui);
                return;
            }
            if let Ok(id) = key.parse()
                && select_local_file(&ui, &guided_sel, id) {
                close_page(&ui, Page::Local);
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_local_star_tap(move |key, starred| {
            let Some(ui) = weak.upgrade() else { return };
            let Ok(id) = key.parse::<i64>() else { return };
            set_local_starred(&ui, id, starred);
            refresh_local_page(&ui);
            refresh_guided_files(&ui);
        });
    }

    // ── GM-F4: Manage Files chooser ──────────────────────────
    // Open the chooser (GTK's `manage_guided_files_btn` →
    // `push_guided_files_chooser`).
    {
        let weak = ui.as_weak();
        ui.on_manage_guided_tap(move || {
            if let Some(ui) = weak.upgrade() {
                refresh_guided_manage(&ui);
                open_page(&ui, Page::GuidedManage);
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_guided_manage_back(move || {
            if let Some(ui) = weak.upgrade() {
                close_page(&ui, Page::GuidedManage);
            }
        });
    }
    // Star toggle — flip is_starred, refresh the chooser AND the
    // Setup starred list (GTK's star_btn → set_guided_file_starred
    // → rebuilder + on_changed).
    {
        let weak = ui.as_weak();
        ui.on_guided_manage_star_tap(move |uuid| {
            if let Some(ui) = weak.upgrade() {
                // Already gone (deleted on another device): nothing to do.
                let Some(row) = lock_db().and_then(|db| {
                    meditate_core::db::find_guided_file_by_uuid_from_db(&db, &uuid).ok().flatten()
                }) else {
                    return;
                };
                let next =
                    meditate_core::db::StarredState::from_flag(
                        !row.is_starred,
                    );
                let starred = lock_db().map(|db| db.set_guided_file_starred(&uuid, next));
                write_ok(&ui, "guided.star", starred);
                guided_files_changed(&ui);
            }
        });
    }
    // Create new guided file → flag the create intent + open
    // the picker; the landed pick routes into the import dialog
    // (GTK's create row → pick_file_for_open → import_picked_file).
    {
        let guided_create_import = guided_create_import.clone();
        ui.on_guided_manage_create(move || {
            if let Some(app) = android_app() {
                guided_create_import.set(true);
                guided::open_picker(app);
            }
        });
    }
    // Delete → remove the DB row now (it leaves every list);
    // defer the on-disk .ogg removal until the snackbar dismisses
    // WITHOUT Undo (`commit_undo`). Undo re-inserts the captured
    // row (the file was never touched). Mirrors GTK's deferred
    // toast-dismissed `remove_file` + insert-with-uuid Undo.
    {
        let weak = ui.as_weak();
        let guided_sel = guided_sel.clone();
        ui.on_guided_manage_delete_tap(move |uuid| {
            if let Some(ui) = weak.upgrade() {
                // A preview of this file stops with it, as a deleted
                // bell sound's does.
                if ui.get_guided_manage_preview_uuid() == uuid {
                    stop_guided_preview(&ui);
                }
                // The audio stays for the Undo offer (core). A row already
                // gone (deleted on another device) offers nothing.
                let deleted = local_guided_dir().and_then(|dir| lock_db().map(|db| meditate_core::guided::delete_for_undo(&db, &uuid, &dir)));
                let file = match deleted {
                    Some(Ok(Some(file))) => file,
                    Some(Ok(None)) => return,
                    failed => {
                        delete_ok(&ui, "guided.delete", failed);
                        return;
                    }
                };
                // The deleted file was the selection: clear it, so a
                // stale pick can't be started.
                follow_guided_sel(&ui, &guided_sel);
                guided_files_changed(&ui);

                show_notice(
                    &ui,
                    ui.global::<Tr>().invoke_deleted(file.name.clone().into()),
                    Some(app::PendingUndo::GuidedDelete(file)),
                    5,
                );
            }
        });
    }

    // GM-F4b: per-row Play/Stop preview. Reuses the MeditateGuided
    // slot (startAudio supersedes any prior playback, so a new tap
    // implicitly stops the previous row). Tapping the active row
    // stops. Natural end + page-leave reverts elsewhere.
    {
        let weak = ui.as_weak();
        ui.on_guided_manage_preview_tap(move |uuid| {
            if let Some(ui) = weak.upgrade() {
                if ui.get_guided_manage_preview_uuid() == uuid {
                    stop_guided_preview(&ui);
                    return;
                }
                let Some(app) = android_app() else { return; };
                let Some(path) = guided_file_by_uuid(&uuid).map(|p| p.path) else {
                    // Row raced a delete — drop it.
                    refresh_guided_manage(&ui);
                    return;
                };
                // A file that then fails to open says so from the tick.
                if !guided::play(app, &path, None, false) {
                    // The failed start already silenced the playing row.
                    ui.set_guided_manage_preview_uuid("".into());
                    show_failure(&ui, ui.global::<Tr>().invoke_playback_failed());
                    return;
                }
                ui.set_guided_manage_preview_uuid(uuid.clone());
            }
        });
    }
    // GM-F4b: rename, in the name dialog. Mirrors GTK's
    // present_rename_dialog.
    {
        let weak = ui.as_weak();
        ui.on_guided_manage_rename_tap(move |uuid, name| {
            if let Some(ui) = weak.upgrade() {
                open_name_dialog(&ui, NameTarget::GuidedRename(uuid.to_string()), &name, "".into());
            }
        });
    }

    // Preset row tap → apply (P-3). Mirrors GTK's
    // `on_preset_row_activated`: mode-guard, snapshot the
    // pre-apply state, `apply_preset_json`, then show "'X'
    // applied" with Undo. Undo re-applies the snapshot through `apply_preset`
    // (GTK's Undo calls `apply_config(&snapshot)`).
    {
        let weak = ui.as_weak();
        let current_mode = current_mode.clone();
        ui.on_preset_row_tap(move |uuid| {
            let Some(ui) = weak.upgrade() else { return; };
            let mode = current_mode.get();
            if !meditate_core::preset_config::mode_supports_presets(mode) {
                return;
            }
            let Some(preset) = find_preset_by_uuid(&ui, uuid.as_str())
            else {
                return;
            };
            // A row of another mode, left by a read that failed: refused,
            // said again.
            if preset.mode != mode {
                say_settings_unreadable(&ui);
                return;
            }
            // Snapshot BEFORE apply so Undo can restore it; a
            // failure has said so already.
            let Some(snapshot) = snapshot_setup(&ui, mode) else {
                return;
            };
            if !apply_preset_json(
                &ui,
                &preset.config_json,
                mode,
            ) {
                return;
            }
            meditate_core::log(
                "preset.apply",
                &format!("applied uuid={uuid}"),
            );

            show_notice(
                &ui,
                ui.global::<Tr>().invoke_applied(preset.name.clone().into()),
                Some(app::PendingUndo::PresetApply(snapshot)),
                5,
            );
        });
    }

    // The user chose to import the readable lines of a file.
    {
        let weak = ui.as_weak();
        ui.on_import_unreadable_confirm(move || {
            let Some(ui) = weak.upgrade() else { return; };
            close_modal(&ui, Modal::ImportUnreadable);
            if let Some(parsed) = PENDING_IMPORT.take() {
                write_import(&ui, &parsed);
            }
        });
    }

    // ── Save / Manage presets (P-4) ─────────────────────────────
    // Save Settings: snapshot current Setup, open the shared
    // chooser in Save mode (Create row + tap-to-Override).
    // Manage: same chooser, Manage mode. Mirrors GTK's save/manage btn →
    // push_presets_chooser(ChooserMode::{Save,Manage}).
    {
        let weak = ui.as_weak();
        let current_mode = current_mode.clone();
        let pending_save_snapshot = pending_save_snapshot.clone();
        ui.on_save_settings_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            let mode = current_mode.get();
            if !meditate_core::preset_config::mode_supports_presets(mode) {
                return;
            }
            // A failure has said so already.
            let Some(snap) = snapshot_setup(&ui, mode) else {
                return;
            };
            *pending_save_snapshot.borrow_mut() = Some((snap.to_json(), mode));
            populate_preset_chooser(&ui, mode);
            ui.set_preset_chooser_save_mode(true);
            open_page(&ui, Page::PresetChooser);
        });
    }
    {
        let weak = ui.as_weak();
        let current_mode = current_mode.clone();
        ui.on_manage_presets_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            let mode = current_mode.get();
            if !meditate_core::preset_config::mode_supports_presets(mode) {
                return;
            }
            populate_preset_chooser(&ui, mode);
            ui.set_preset_chooser_save_mode(false);
            open_page(&ui, Page::PresetChooser);
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_preset_chooser_back(move || {
            if let Some(ui) = weak.upgrade() {
                close_page(&ui, Page::PresetChooser);
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_preset_chooser_create(move || {
            if let Some(ui) = weak.upgrade() {
                open_name_dialog(&ui, NameTarget::PresetCreate, "", "".into());
            }
        });
    }
    {
        let weak = ui.as_weak();
        let pending_override_uuid = pending_override_uuid.clone();
        ui.on_preset_chooser_override(move |uuid, name| {
            if let Some(ui) = weak.upgrade() {
                *pending_override_uuid.borrow_mut() =
                    Some(uuid.to_string());
                ui.set_override_preset_name(name.clone());
                ui.set_modal(Modal::OverridePreset);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let current_mode = current_mode.clone();
        let pending_save_snapshot = pending_save_snapshot.clone();
        let pending_override_uuid = pending_override_uuid.clone();
        ui.on_override_preset_confirm(move || {
            let Some(ui) = weak.upgrade() else { return; };
            let mode = current_mode.get();
            let Some(uuid) = pending_override_uuid.borrow().clone() else {
                return;
            };
            let Some((json, _mode)) = pending_save_snapshot.borrow().clone() else {
                return;
            };
            // Capture the prior config BEFORE overwriting so
            // Undo can restore it (GTK's override-Undo).
            let prior =
                find_preset_by_uuid(&ui, &uuid).map(|p| p.config_json);
            let written = lock_db().map(|db| db.update_preset_config(&uuid, &json));
            close_modal(&ui, Modal::OverridePreset);
            // Nothing changed: no "Preset overridden", and no Undo
            // that would "restore" it.
            if !write_ok(&ui, "preset.override", written) {
                return;
            }
            close_page(&ui, Page::PresetChooser);
            presets_changed(&ui, mode);

            show_notice(
                &ui,
                ui.global::<Tr>().invoke_preset_overridden(),
                prior.map(|p| app::PendingUndo::Override(uuid.clone(), p)),
                5,
            );
        });
    }

    // ── Manage-mode row actions (P-5): star / rename / delete ───
    // Mirrors GTK's per-row star toggle + rename/delete buttons.
    {
        let weak = ui.as_weak();
        let current_mode = current_mode.clone();
        ui.on_preset_star_tap(move |uuid| {
            let Some(ui) = weak.upgrade() else { return; };
            let mode = current_mode.get();
            let Some(p) = find_preset_by_uuid(&ui, uuid.as_str()) else {
                return;
            };
            let next = meditate_core::db::StarredState::from_flag(
                !p.is_starred,
            );
            if !setting_saved(&ui, "preset.star", lock_db().map(|db| db.update_preset_starred(uuid.as_str(), next))) {
                return;
            }
            presets_changed(&ui, mode);
        });
    }
    // A dragged row's key rides as plain text.
    ui.global::<Drag>().on_data(slint::DataTransfer::from);
    ui.global::<Drag>().on_key(|data| data.plain_text().unwrap_or_default());
    {
        let weak = ui.as_weak();
        let current_mode = current_mode.clone();
        ui.on_preset_move(move |uuid, to| {
            let Some(ui) = weak.upgrade() else { return; };
            let mode = current_mode.get();
            let to = usize::try_from(to).unwrap_or(0);
            if !setting_saved(&ui, "preset.move", lock_db().map(|db| db.move_preset(uuid.as_str(), to))) {
                return;
            }
            presets_changed(&ui, mode);
        });
    }
    {
        let weak = ui.as_weak();
        let current_mode = current_mode.clone();
        ui.on_preset_setup_move(move |uuid, to| {
            let Some(ui) = weak.upgrade() else { return; };
            let mode = current_mode.get();
            let to = usize::try_from(to).unwrap_or(0);
            if !setting_saved(&ui, "preset.move", lock_db().map(|db| db.move_starred_preset(uuid.as_str(), to))) {
                return;
            }
            presets_changed(&ui, mode);
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_guided_starred_move(move |key, to| {
            let Some(ui) = weak.upgrade() else { return; };
            let id = meditate_core::local_folder::StarredGuidedId::from_key(&key);
            let to = usize::try_from(to).unwrap_or(0);
            write_ok(&ui, "guided.move", lock_db().map(|db| db.move_starred_guided(&id, to)));
            refresh_guided_files(&ui);
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_guided_manage_move(move |uuid, to| {
            let Some(ui) = weak.upgrade() else { return; };
            let to = usize::try_from(to).unwrap_or(0);
            write_ok(&ui, "guided.move", lock_db().map(|db| db.move_guided_file(uuid.as_str(), to)));
            guided_files_changed(&ui);
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_preset_rename_tap(move |uuid, name| {
            if let Some(ui) = weak.upgrade() {
                open_name_dialog(&ui, NameTarget::PresetRename(uuid.to_string()), &name, "".into());
            }
        });
    }
    {
        let weak = ui.as_weak();
        let delete_preset_uuid = delete_preset_uuid.clone();
        ui.on_preset_delete_tap(move |uuid| {
            if let Some(ui) = weak.upgrade() {
                let Some(p) = find_preset_by_uuid(&ui, uuid.as_str()) else {
                    return;
                };
                *delete_preset_uuid.borrow_mut() = Some(uuid.to_string());
                ui.set_delete_preset_name(p.name.into());
                ui.set_modal(Modal::DeletePreset);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let current_mode = current_mode.clone();
        let delete_preset_uuid = delete_preset_uuid.clone();
        ui.on_delete_preset_confirm(move || {
            let Some(ui) = weak.upgrade() else { return; };
            let mode = current_mode.get();
            close_modal(&ui, Modal::DeletePreset);
            let Some(uuid) = delete_preset_uuid.borrow().clone() else {
                return;
            };
            // Capture the full row so Undo can resurrect it
            // identically, in its place (core's restore_preset).
            let Some(row) = find_preset_by_uuid(&ui, &uuid) else {
                return;
            };
            let deleted = lock_db().map(|db| db.delete_preset(&uuid));
            if !delete_ok(&ui, "preset.delete", deleted) {
                return;
            }
            // Manage Presets stays open (like GTK), so several
            // presets can go in a row; the snackbar shows above it.
            presets_changed(&ui, mode);

            show_notice(
                &ui,
                ui.global::<Tr>().invoke_deleted(row.name.clone().into()),
                Some(app::PendingUndo::PresetDelete(row.clone())),
                5,
            );
        });
    }

    // Duration dialog Set committed — route the new total
    // seconds to the active mode's stored length (Timer's
    // `timer_session_secs`, Box Breath's `breathing_session_secs`),
    // matching GTK's `set_breathing_duration_secs`; Guided's goes to
    // the chosen file only.
    {
        let weak = ui.as_weak();
        let current_mode = current_mode.clone();
        let guided_sel = guided_sel.clone();
        ui.on_duration_set(move |hours, minutes| {
            let Some(ui) = weak.upgrade() else { return; };
            // Edit Session's Save reads its own pair.
            if ui.get_edit_session_page() {
                ui.set_edit_duration_hours(hours);
                ui.set_edit_duration_minutes(minutes);
                return;
            }
            let total_secs = (hours.max(0) as u32) * 3600 + (minutes.max(0) as u32) * 60;
            if current_mode.get() == meditate_core::SessionMode::Guided {
                guided_sel.borrow_mut().set_session_secs(total_secs);
                show_guided_sel(&ui, &guided_sel.borrow());
                return;
            }
            ui.set_setup_hours(hours);
            ui.set_setup_minutes(minutes);
            match current_mode.get() {
                meditate_core::SessionMode::BoxBreath => {
                    if let Some((_, secs)) = write_breathing(&ui, |_, stored| *stored = total_secs) {
                        push_session_length_to_ui(&ui, secs);
                    }
                }
                _ => {
                    write_timer_session_secs(&ui, total_secs);
                }
            }
        });
    }

    // Keep-Screen-Awake: the current mode's setting.
    {
        let current_mode = current_mode.clone();
        let weak = ui.as_weak();
        ui.on_keep_awake_toggled(move |value| {
            let Some(ui) = weak.upgrade() else { return; };
            write_setting(&ui, meditate_core::settings_keys::keep_screen_awake_key_for_mode(current_mode.get()), meditate_core::format_bool(value));
        });
    }
    // Do Not Disturb: needs Android's access, which only its own page grants.
    {
        let current_mode = current_mode.clone();
        let weak = ui.as_weak();
        ui.on_dnd_toggled(move |value| {
            let Some(ui) = weak.upgrade() else { return; };
            // Stored at once: without access every start asks until granted or off.
            if !write_setting(&ui, meditate_core::settings_keys::do_not_disturb_key_for_mode(current_mode.get()), meditate_core::format_bool(value)) {
                ui.set_dnd_on(!value);
            } else if value && !android_app().is_some_and(service::dnd_access) {
                allow_dnd(&ui);
            }
        });
    }
    {
        let current_mode = current_mode.clone();
        let weak = ui.as_weak();
        ui.on_auto_finish_toggled(move |value| {
            let Some(ui) = weak.upgrade() else { return; };
            write_setting(&ui, meditate_core::settings_keys::auto_finish_key_for_mode(current_mode.get()), meditate_core::format_bool(value));
        });
    }

    // Stopwatch Mode toggle — per-mode persistence via
    // `stopwatch_key_for_mode`. Toggling on flips the active
    // mode's session-shape choice to `*Stopwatch` at next
    // session start; the row visibility is identical across
    // modes (mirrors GTK's unconditional `set_visible(true)`).
    {
        let current_mode = current_mode.clone();
        let weak = ui.as_weak();
        ui.on_stopwatch_toggled(move |value| {
            let Some(ui) = weak.upgrade() else { return; };
            write_setting(&ui, meditate_core::settings_keys::stopwatch_key_for_mode(current_mode.get()), meditate_core::format_bool(value));
            // The End Bell row and the bell count follow it.
            refresh_bell_rows(&ui);
        });
    }

    // Cues: the current mode's signal mode, like Keep-Awake.
    {
        let current_mode = current_mode.clone();
        let weak = ui.as_weak();
        ui.on_cues_changed(move |idx| {
            let Some(ui) = weak.upgrade() else { return; };
            write_signal_mode_for_mode(&ui,
                current_mode.get(),
                signal_chip(idx),
            );
        });
    }

    // Label master switch — persist the active flag per mode.
    // Mirrors GTK's `connect_enable_expansion_notify` handler
    // (which writes via `meditate_core::labels::set_active_for_mode`).
    {
        let current_mode = current_mode.clone();
        let weak = ui.as_weak();
        ui.on_label_active_toggled(move |value| {
            let Some(ui) = weak.upgrade() else { return; };
            write_label_active_for_mode(&ui, current_mode.get(), value);
        });
    }

    // Label inner-row tap (Setup) — load the labels list with the
    // active mode's current selection marked, set label-target to setup
    // so picks route back to the mode setting, then open the
    // chooser. Mirrors GTK's `setup_label_chooser_row.activated`.
    {
        let weak = ui.as_weak();
        let current_mode = current_mode.clone();
        ui.on_label_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            // Unreadable (said): no chooser that ticks nothing.
            let mode = current_mode.get();
            let Some(label) = setup_read(&ui, "setup.label", |db| meditate_core::labels::resolve_label_for_mode(db, mode)) else {
                return;
            };
            ui.set_label_target(LabelTarget::Setup);
            // Ticked from this read, not a second one; unreadable: not opened.
            if refresh_chooser_items(&ui, label.map(|l| l.id)) {
                open_page(&ui, Page::Labels);
            }
        });
    }

    // ── Bells group (B-5a) ──────────────────────────────────────
    // Interval-bell editor mode (B-5c-3): `Some(original)` when
    // editing an existing bell (Save → `edit_interval_bell`, which
    // copies a bell a preset rings, else edits it in place),
    // `None` when creating (Save → `insert_interval_bell`).
    let editing_ib: Slot<meditate_core::db::IntervalBell> = Rc::default();

    // Vibration-editor target (Phase 6, mirrors GTK Editor's
    // `edit_uuid`): `None` = create / editing a bundled pattern
    // (Save inserts a new row — bundled is immutable in core);
    // `Some(uuid)` = editing a custom pattern (Save updates it).
    let ve_edit_uuid: Slot<String> = Rc::default();

    // Shared intensities model — Rust owns it so a drag can
    // `set_row_data` a single sample and the chart re-renders
    // live (mirrors GTK mutating `editor.intensities` +
    // `queue_draw`). `ve_drag_idx` = the control point grabbed
    // by the current drag (-1 = none).
    let ve_model: Rc<slint::VecModel<f32>> =
        Rc::new(slint::VecModel::default());
    let ve_drag_idx: Rc<Cell<i32>> = Rc::new(Cell::new(-1));

    // Plot pixel size, reported by the chart's `ve-plot-size`.
    // Rust builds the Path commands in these coords so the curve
    // registers 1:1 with the handle dots (Slint Path viewbox
    // scaling does not preserve the dots' aspect ratio).
    let ve_plot_size: Rc<Cell<(f32, f32)>> = Rc::new(Cell::new((0.0, 0.0)));

    {
        let weak = ui.as_weak();
        ui.on_starting_bell_toggled(move |value| {
            let Some(ui) = weak.upgrade() else { return; };
            write_slot(&ui, BellSlot::Starting, &SlotEdit { on: Some(value), ..Default::default() });
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_end_bell_toggled(move |value| {
            if let Some(ui) = weak.upgrade() {
                write_slot(&ui, BellSlot::End(setup_session_mode(&ui)), &SlotEdit { on: Some(value), ..Default::default() });
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_starting_bell_sound_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            open_bell_chooser(&ui, ChooserTarget::Bell(BellSlot::Starting));
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_end_bell_sound_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            open_bell_chooser(&ui, ChooserTarget::Bell(BellSlot::End(setup_session_mode(&ui))));
        });
    }

    // The room above the keyboard closes the keyboard through Android (#11).
    ui.global::<KeyboardArea>().on_hide(hide_soft_keyboard);

    // Preferences: the Bluetooth wake-up lead-in, read as each bell
    // starts; its length is stepped in hundredths and stored in ms.
    ui.global::<Hundredths>().on_parse(|text| super::app::parse_hundredths(&text).unwrap_or(-1));
    {
        let weak = ui.as_weak();
        ui.on_lead_in_toggled(move |v| {
            let Some(ui) = weak.upgrade() else { return; };
            setting_saved(&ui, meditate_core::settings_keys::BLUETOOTH_WAKE_LEAD_IN_KEY,
                lock_db().map(|db| meditate_core::settings_keys::write_bluetooth_wake_lead_in(&db, v)));
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_lead_in_length_changed(move |hundredths| {
            let Some(ui) = weak.upgrade() else { return; };
            setting_saved(&ui, meditate_core::settings_keys::BLUETOOTH_WAKE_LEAD_IN_MS_KEY,
                lock_db().map(|db| meditate_core::settings_keys::write_bluetooth_wake_lead_in_secs(&db, f64::from(hundredths) / 100.0)));
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_lead_in_test(move || {
            let Some(ui) = weak.upgrade() else { return; };
            if ui.get_volume_previewing() == VolumeSlot::LeadInTest {
                stop_volume_preview(&ui);
            } else {
                play_volume_preview(&ui, VolumeSlot::LeadInTest, meditate_core::seeds::BUNDLED_WOODBLOCK_UUID, meditate_core::bell_volume::BellVolume::default());
            }
        });
    }

    // Preferences: Void-Controls (#17); the service listens while on.
    {
        let weak = ui.as_weak();
        ui.on_void_controls_toggled(move |v| {
            let Some(ui) = weak.upgrade() else { return; };
            save_switch(&ui, meditate_core::settings_keys::VOID_CONTROLS_KEY, v, MainWindow::set_prefs_void_controls);
            void_controls_follow();
        });
    }

    // Preferences: the black session screen (#27); the canvas binds to it.
    {
        let weak = ui.as_weak();
        ui.on_black_session_toggled(move |v| {
            let Some(ui) = weak.upgrade() else { return; };
            save_switch(&ui, meditate_core::settings_keys::BLACK_SESSION_SCREEN_KEY, v, MainWindow::set_prefs_black_session);
        });
    }

    // Preferences: bells as an alarm (#10), read as each bell starts.
    {
        let weak = ui.as_weak();
        ui.on_bells_as_alarm_toggled(move |v| {
            let Some(ui) = weak.upgrade() else { return; };
            save_switch(&ui, meditate_core::settings_keys::BELLS_AS_ALARM_KEY, v, MainWindow::set_prefs_bells_as_alarm);
        });
    }

    // ── Box-Breath per-phase cues (B-7) ─────────────────────────
    // Master toggle + per-phase enable / Type / Sound / Pattern.
    // Cue firing is already wired (B-6); these only persist the
    // config via boxbreath_cues_active + db.edit_box_breath_phase.
    {
        let weak = ui.as_weak();
        ui.on_boxbreath_cues_toggled(move |v| {
            let Some(ui) = weak.upgrade() else { return; };
            save_switch(&ui, meditate_core::settings_keys::BOXBREATH_CUES_ACTIVE_KEY, v, MainWindow::set_boxbreath_cues_active);
        });
    }
    // Per-phase handlers.
    // A Box Breath phase row's controls, by the phase's index.
    let cue_slot = |i: i32| bb_phase(i).map(BellSlot::BoxBreathCue);
    {
        let weak = ui.as_weak();
        ui.on_bbc_toggled(move |i, v| {
            let (Some(ui), Some(slot)) = (weak.upgrade(), cue_slot(i)) else { return; };
            write_slot(&ui, slot, &SlotEdit { on: Some(v), ..Default::default() });
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_bbc_signal_mode_changed(move |i, m| {
            let (Some(ui), Some(slot)) = (weak.upgrade(), cue_slot(i)) else { return; };
            write_slot(&ui, slot, &SlotEdit { signal_mode: Some(signal_chip(m)), ..Default::default() });
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_bbc_sound_tap(move |i| {
            let (Some(ui), Some(slot)) = (weak.upgrade(), cue_slot(i)) else { return; };
            open_bell_chooser(&ui, ChooserTarget::Bell(slot));
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_bbc_pattern_tap(move |i| {
            let (Some(ui), Some(slot)) = (weak.upgrade(), cue_slot(i)) else { return; };
            open_pattern_chooser(&ui, ChooserTarget::Bell(slot));
        });
    }

    {
        let weak = ui.as_weak();
        ui.on_bell_chooser_pick(move |uuid| {
            let Some(ui) = weak.upgrade() else { return; };
            // Leaving the overlay always silences a preview.
            stop_all_previews(&ui);
            match BELL_CHOOSER_TARGET.get() {
                ChooserTarget::IntervalEditor => {
                    // Interval-bell editor: just stage the
                    // pick into the editor fields; it's
                    // committed when the editor's Save runs.
                    ui.set_ie_sound_uuid(uuid.clone());
                    ui.set_ie_sound_name(
                        bell_sound_name(&ui, uuid.as_str()).into(),
                    );
                }
                ChooserTarget::Bell(slot) => {
                    write_slot(&ui, slot, &SlotEdit { sound_uuid: Some(uuid.as_str().into()), ..Default::default() });
                    refresh_bell_rows(&ui);
                }
            }
            close_page(&ui, Page::BellChooser);
        });
    }
    // Bell-sound Rename / Delete (GTK sounds.rs rename_btn /
    // delete_btn). Both write through core (sync events), then
    // re-fill the chooser and the Setup / editor rows naming the sound.
    let bell_edit_uuid: Slot<String> = Rc::default();
    {
        let weak = ui.as_weak();
        ui.on_bell_rename_tap(move |uuid, name| {
            if let Some(ui) = weak.upgrade() {
                open_name_dialog(&ui, NameTarget::BellRename(uuid.to_string()), &name, "".into());
            }
        });
    }
    {
        let weak = ui.as_weak();
        let bell_edit_uuid = bell_edit_uuid.clone();
        ui.on_bell_delete_tap(move |uuid, name| {
            if let Some(ui) = weak.upgrade() {
                *bell_edit_uuid.borrow_mut() = Some(uuid.to_string());
                ui.set_bell_delete_name(name.clone());
                ui.set_modal(Modal::BellDelete);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let bell_edit_uuid = bell_edit_uuid.clone();
        ui.on_bell_delete_confirm(move || {
            if let Some(ui) = weak.upgrade() {
                let Some(uuid) = bell_edit_uuid.borrow().clone() else { return; };
                // A preview of the sound being deleted stops with it.
                stop_previews_of(&ui, &uuid);
                let deleted = lock_db().map(|db| match meditate_dir() {
                    Some(dir) => db.delete_bell_sound_with_files(&uuid, &dir.join("sounds")),
                    None => db.delete_bell_sound(&uuid),
                });
                close_modal(&ui, Modal::BellDelete);
                if !delete_ok(&ui, "bell_sound.delete", deleted) {
                    return;
                }
                bell_names_changed(&ui);
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_bell_chooser_back(move || {
            if let Some(ui) = weak.upgrade() {
                close_page(&ui, Page::BellChooser);
            }
        });
    }

    // ── Signal Type + Pattern (B-2b) ────────────────────────────
    // Type toggle persists `*_bell_signal_mode` then re-reads the
    // Bells group so the conditional Sound/Pattern rows update.
    {
        let weak = ui.as_weak();
        ui.on_starting_bell_signal_mode_changed(move |idx| {
            let Some(ui) = weak.upgrade() else { return; };
            write_slot(&ui, BellSlot::Starting, &SlotEdit { signal_mode: Some(signal_chip(idx)), ..Default::default() });
            refresh_bell_rows(&ui);
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_end_bell_signal_mode_changed(move |idx| {
            let Some(ui) = weak.upgrade() else { return; };
            write_slot(&ui, BellSlot::End(setup_session_mode(&ui)), &SlotEdit { signal_mode: Some(signal_chip(idx)), ..Default::default() });
            refresh_bell_rows(&ui);
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_starting_bell_pattern_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            open_pattern_chooser(&ui, ChooserTarget::Bell(BellSlot::Starting));
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_end_bell_pattern_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            open_pattern_chooser(&ui, ChooserTarget::Bell(BellSlot::End(setup_session_mode(&ui))));
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_pattern_chooser_pick(move |uuid| {
            let Some(ui) = weak.upgrade() else { return; };
            // Leaving the overlay always silences a preview.
            stop_all_previews(&ui);
            match PATTERN_CHOOSER_TARGET.get() {
                ChooserTarget::IntervalEditor => {
                    // Interval-bell editor: stage only; the
                    // pick is committed on the editor's Save.
                    ui.set_ie_pattern_uuid(uuid.clone());
                    ui.set_ie_pattern_name(
                        pattern_name(&ui, uuid.as_str()).into(),
                    );
                }
                ChooserTarget::Bell(slot) => {
                    write_slot(&ui, slot, &SlotEdit { pattern_uuid: Some(uuid.as_str().into()), ..Default::default() });
                    refresh_bell_rows(&ui);
                }
            }
            close_page(&ui, Page::PatternChooser);
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_pattern_chooser_back(move || {
            let Some(ui) = weak.upgrade() else { return; };
            close_page(&ui, Page::PatternChooser);
        });
    }

    // ── Vibration-pattern curve editor (Phase 6, V-2/V-3) ───────
    // Seed defaults / load existing into the `ve-*` fields
    // (mirrors GTK `Editor::new`); the chart is interactive — the
    // shared `ve_model` backs the handle dots and Rust rebuilds
    // the Path commands on every drag (mirrors GTK draw_chart +
    // drag-update).
    ui.set_ve_intensities(ve_model.clone().into());

    // Plot edge inset (px). Shared by the Path builder, the
    // Slint handle-dot positions, and the drag hit-test so all
    // three use one coordinate space (mirrors GTK chart_rect).
    const VE_PLOT_PAD: f64 = 14.0;
    ui.set_ve_pad(VE_PLOT_PAD as f32);
    // The plot's size (`ve-plot-size`) inside the inset, where the points sit.
    fn ve_inner((w, h): (f32, f32)) -> (f64, f64) {
        ((f64::from(w) - 2.0 * VE_PLOT_PAD).max(1.0), (f64::from(h) - 2.0 * VE_PLOT_PAD).max(1.0))
    }
    // Point `i` of `n`'s x in the plot's pixels, for the inner width `iw`.
    fn ve_x(i: usize, n: usize, iw: f64) -> f64 {
        VE_PLOT_PAD + meditate_core::vibration::point_x_fraction(i, n) * iw
    }

    // Graceful degradation: on no-amplitude-control devices the
    // editor is binary (0/100%). One control-point value after a
    // drag (snapped to the 10% grid, then collapsed to 0/1 when
    // binary).
    fn ve_pt_value(ui: &MainWindow, raw: f32) -> f32 {
        if ui.get_ve_binary() {
            meditate_core::vibration::binarize(raw)
        } else {
            raw
        }
    }
    // Whole-model variant for a new pattern's seed and a resample.
    fn ve_maybe_binarize(ui: &MainWindow, v: Vec<f32>) -> Vec<f32> {
        if ui.get_ve_binary() {
            v.into_iter()
                .map(meditate_core::vibration::binarize)
                .collect()
        } else {
            v
        }
    }
    // The curve resampled onto `n` points (GTK's `resample_envelope`);
    // `round` on a binary phone only for the user's own change, stored
    // points load unrounded (#139).
    fn ve_resample(ui: &MainWindow, model: &slint::VecModel<f32>, n: i32, round: bool) {
        use slint::Model;
        let old: Vec<f32> = model.iter().collect();
        let next = meditate_core::vibration::resample_envelope(&old, n.max(1) as usize);
        model.set_vec(if round { ve_maybe_binarize(ui, next) } else { next });
    }
    // A change of Duration or Points: the editor's own Points limits
    // for the length (an opened pattern's field reached its stored
    // points, #497), Points clamped into them and resampled (Slint hears
    // no echo of the write). True when it clamped.
    fn ve_points_limits(ui: &MainWindow, model: &slint::VecModel<f32>, round: bool) -> bool {
        let tenths = ui.get_ve_duration_tenths().max(0) as u32;
        let (min, max) = meditate_core::vibration::points_limits(tenths * 100);
        ui.set_ve_points_min(min as i32);
        ui.set_ve_points_max(max as i32);
        let clamped = ui.get_ve_points().clamp(min as i32, max as i32);
        if clamped == ui.get_ve_points() {
            return false;
        }
        ui.set_ve_points(clamped);
        ve_resample(ui, model, clamped, round);
        true
    }
    fn ve_device_binary() -> bool {
        android_app()
            .map(|a| !haptics::has_amplitude_control(a))
            .unwrap_or(false)
    }
    // Rebuild the area + line/step Path commands in the plot's
    // PIXEL space (`size` = its reported px w/h; the Path viewbox
    // is pinned to the same size so scale is 1:1 and the curve
    // sits exactly on the handle dots). No-op until the plot has
    // a real size (init/resize fills it). Empty model → cleared.
    fn ve_rebuild_curve(
        ui: &MainWindow,
        model: &slint::VecModel<f32>,
        size: (f32, f32),
    ) {
        use slint::Model;
        use std::fmt::Write;
        let (w, h) = (f64::from(size.0), f64::from(size.1));
        if w < 1.0 || h < 1.0 {
            return; // plot not measured yet — keep prior commands
        }
        let v: Vec<f32> = model.iter().collect();
        let n = v.len();
        if n == 0 {
            ui.set_ve_curve_cmd("".into());
            ui.set_ve_area_cmd("".into());
            return;
        }
        // The points sit inside VE_PLOT_PAD (GTK's `chart_rect`
        // padding), so the first and last handle dots don't clip at
        // the plot's edges; the dots and the hit test share it.
        // Bars still tile the full [0, w] (no gaps).
        let (iw, ih) = ve_inner(size);
        let py = |val: f32| VE_PLOT_PAD + (1.0 - f64::from(val)) * ih;
        let (line, area) = if ve_kind(ui) == meditate_core::db::ChartKind::Bar {
            // Bar: sample-and-hold. ONE closed stepped polygon
            // (baseline → up at x=0 → stair profile holding each
            // level until the midpoint to its neighbour → down at
            // x=w → close), filled solid. NO separate stroke
            // (`line` empty): a 2px outline over the same
            // shape left a white hairline where its AA met the
            // fill on the tall first/last edges — and GTK bar
            // mode is just filled rects anyway. Cells tile [0, w].
            let xs: Vec<f64> = (0..n).map(|i| ve_x(i, n, iw)).collect();
            let ys: Vec<f64> = v.iter().map(|&val| py(val)).collect();
            let mid = |i: usize| (xs[i] + xs[i + 1]) / 2.0;
            let mut area = format!("M 0.00 {h:.2} L 0.00 {:.2}", ys[0]);
            for i in 0..n {
                let xr = if i == n - 1 { w } else { mid(i) };
                let _ = write!(area, " L {xr:.2} {:.2}", ys[i]);
                if i < n - 1 {
                    let _ = write!(area, " L {:.2} {:.2}", mid(i), ys[i + 1]);
                }
            }
            let _ = write!(area, " L {w:.2} {h:.2} Z");
            (String::new(), area)
        } else {
            app::polyline_paths(v.iter().enumerate().map(|(i, &val)| (ve_x(i, n, iw), py(val))), h)
        };
        ui.set_ve_curve_cmd(line.into());
        ui.set_ve_area_cmd(area.into());
    }
    // X-axis time labels (mirrors GTK draw_chart's seconds labels),
    // for `n` points over the plot's width: on open, a resize and a
    // duration or points change; a drag leaves them. Which to show is
    // decided by core's select_xlabel_indices (overlap-thinned,
    // first/last always). No font metrics in Rust, so label width is
    // estimated chars*6px at the 10px label font — deliberately a
    // touch wide so labels never collide.
    fn ve_rebuild_labels(ui: &MainWindow, n: usize, size: (f32, f32)) {
        const VE_CHAR_W: f64 = 6.0;
        let w = f64::from(size.0);
        if w < 1.0 {
            return;
        }
        let iw = ve_inner(size).0;
        let dur_s = f64::from(ui.get_ve_duration_tenths().max(0)) / 10.0;
        let texts: Vec<String> = (0..n)
            .map(|i| {
                let secs = format!("{:.1}", dur_s * meditate_core::vibration::point_x_fraction(i, n));
                ui.global::<Tr>().invoke_secs(secs.into()).to_string()
            })
            .collect();
        let layouts: Vec<meditate_core::vibration::XLabelLayout> = texts
            .iter()
            .enumerate()
            .map(|(i, text)| {
                let lw = text.chars().count() as f64 * VE_CHAR_W;
                let lx = (ve_x(i, n, iw) - lw / 2.0).clamp(0.0, (w - lw).max(0.0));
                meditate_core::vibration::XLabelLayout { lx, lw }
            })
            .collect();
        let xlabels: Vec<VeXLabel> = meditate_core::vibration::select_xlabel_indices(&layouts, 6.0)
            .into_iter()
            .map(|i| VeXLabel { x: layouts[i].lx as f32, text: texts[i].clone().into() })
            .collect();
        ui.set_ve_x_labels(std::rc::Rc::new(slint::VecModel::from(xlabels)).into());
    }
    // The curve and its labels, for a new shape (open, size, length, points).
    fn ve_rebuild(ui: &MainWindow, model: &slint::VecModel<f32>, size: (f32, f32)) {
        use slint::Model;
        ve_rebuild_curve(ui, model, size);
        ve_rebuild_labels(ui, model.row_count(), size);
    }
    // Gate Save through the name rules (core's `validate`): not
    // empty, not another pattern's name (the edited one excepted);
    // a taken name says so under the field, as the name dialog.
    fn ve_recompute_save(ui: &MainWindow, except_uuid: &str) {
        let field = meditate_core::naming::NameField::new(&ui.get_ve_name(), |name| {
            lock_db()
                .and_then(|db| meditate_core::db::is_vibration_pattern_name_taken_from_db(&db, name, except_uuid).ok())
                .unwrap_or(false)
        });
        ve_show_name(ui, &field);
    }
    fn ve_show_name(ui: &MainWindow, field: &meditate_core::naming::NameField) {
        ui.set_ve_save_enabled(field.can_save());
        ui.set_ve_name_taken(field.note == meditate_core::naming::NameNote::Taken);
    }
    {
        let weak = ui.as_weak();
        let ve_edit_uuid = ve_edit_uuid.clone();
        let ve_model = ve_model.clone();
        let ve_plot_size = ve_plot_size.clone();
        ui.on_pattern_create_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            ve_edit_uuid.borrow_mut().take();
            ui.set_ve_title(ui.global::<Tr>().invoke_ve_new_pattern());
            ui.set_ve_name("".into());
            ve_recompute_save(&ui, ""); // empty → disabled
            let start = meditate_core::vibration::editor_start_new();
            ve_open(&ui, &start);
            let binary = ve_device_binary();
            ui.set_ve_binary(binary);
            // Bar-only when the device can't grade amplitude.
            ui.set_ve_chart_kind(ve_kind_index(if binary { meditate_core::db::ChartKind::Bar } else { meditate_core::db::ChartKind::Line }));
            ve_model.set_vec(ve_maybe_binarize(&ui, start.intensities));
            ve_rebuild(&ui, &ve_model, ve_plot_size.get());
            open_page(&ui, Page::VibrationEditor);
        });
    }
    // Delete a pattern you made (GTK's delete_btn → "Delete Pattern?"),
    // with Undo like GTK's toast.
    let pattern_delete_uuid: Slot<String> = Rc::default();
    {
        let weak = ui.as_weak();
        let pattern_delete_uuid = pattern_delete_uuid.clone();
        ui.on_pattern_delete_tap(move |uuid| {
            if let Some(ui) = weak.upgrade() {
                *pattern_delete_uuid.borrow_mut() = Some(uuid.to_string());
                ui.set_modal(Modal::PatternDelete);
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_pattern_delete_confirm(move || {
            let Some(ui) = weak.upgrade() else { return; };
            close_modal(&ui, Modal::PatternDelete);
            let Some(uuid) = pattern_delete_uuid.borrow().clone() else { return; };
            // A preview of the pattern being deleted stops with it.
            stop_previews_of(&ui, &uuid);
            // Already gone (deleted on another device): nothing to do.
            let Some(pattern) = lock_db()
                .and_then(|db| meditate_core::db::find_vibration_pattern_by_uuid_from_db(&db, &uuid).ok().flatten())
            else {
                return;
            };
            let deleted = lock_db().map(|db| db.delete_vibration_pattern(&uuid));
            if !delete_ok(&ui, "pattern.delete", deleted) {
                return;
            }
            bell_names_changed(&ui);
            show_notice(
                &ui,
                ui.global::<Tr>().invoke_deleted(pattern.name.clone().into()),
                Some(app::PendingUndo::PatternDelete(pattern)),
                5,
            );
        });
    }
    {
        let weak = ui.as_weak();
        let ve_edit_uuid = ve_edit_uuid.clone();
        let ve_model = ve_model.clone();
        let ve_plot_size = ve_plot_size.clone();
        ui.on_pattern_edit(move |uuid| {
            let Some(ui) = weak.upgrade() else { return; };
            let found = db_read(&ui, "vibration.edit", |db| meditate_core::db::find_vibration_pattern_by_uuid_from_db(db, uuid.as_str()));
            let Some(p) = found.flatten() else { return; };
            let start = meditate_core::vibration::editor_start(p.duration_ms, &p.intensities);
            ve_open(&ui, &start);
            let binary = ve_device_binary();
            ui.set_ve_binary(binary);
            // Stored points and kind load unrounded (#139): only a
            // point the user drags rounds on a binary phone.
            ui.set_ve_chart_kind(ve_kind_index(p.chart_kind));
            ve_model.set_vec(start.intensities);
            ve_rebuild(&ui, &ve_model, ve_plot_size.get());
            let except = if p.is_bundled {
                // Bundled is immutable in core — open a copy
                // (Save inserts a new row). Suffix the name so
                // it doesn't instantly collide.
                ve_edit_uuid.borrow_mut().take();
                ui.set_ve_title(ui.global::<Tr>().invoke_ve_new_pattern());
                ui.set_ve_name(ui.global::<Tr>().invoke_name_copy(p.name.clone().into()));
                String::new()
            } else {
                *ve_edit_uuid.borrow_mut() = Some(uuid.to_string());
                ui.set_ve_title(ui.global::<Tr>().invoke_ve_edit_pattern());
                ui.set_ve_name(p.name.clone().into());
                uuid.to_string()
            };
            ve_recompute_save(&ui, &except);
            open_page(&ui, Page::VibrationEditor);
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_vibration_editor_cancel(move || {
            if let Some(ui) = weak.upgrade() {
                // The pattern chooser underneath stays open.
                close_page(&ui, Page::VibrationEditor);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let ve_edit_uuid = ve_edit_uuid.clone();
        ui.on_ve_name_changed(move |_| {
            if let Some(ui) = weak.upgrade() {
                let except = ve_edit_uuid
                    .borrow()
                    .clone()
                    .unwrap_or_default();
                ve_recompute_save(&ui, &except);
            }
        });
    }
    {
        // Duration change → recompute the Points cap; a clamp
        // resamples here. Then rebuild regardless: the x-axis time
        // labels follow the duration.
        let weak = ui.as_weak();
        let ve_model = ve_model.clone();
        let ve_plot_size = ve_plot_size.clone();
        ui.on_ve_duration_changed(move |tenths| {
            if let Some(ui) = weak.upgrade() {
                // A change: Duration's own limits again (an opened
                // pattern's field reached its stored length).
                ui.set_ve_duration_min((meditate_core::vibration::EDITOR_DURATION_MIN_MS / 100) as i32);
                ui.set_ve_duration_max((meditate_core::vibration::EDITOR_DURATION_MAX_MS / 100) as i32);
                let clamped = tenths.clamp(ui.get_ve_duration_min(), ui.get_ve_duration_max());
                if clamped != tenths {
                    ui.set_ve_duration_tenths(clamped);
                }
                ve_points_limits(&ui, &ve_model, true);
                ve_rebuild(&ui, &ve_model, ve_plot_size.get());
            }
        });
    }
    {
        // Points change → resample onto the new grid (mirrors
        // GTK's points spin-row `resample_envelope`).
        let weak = ui.as_weak();
        let ve_model = ve_model.clone();
        let ve_plot_size = ve_plot_size.clone();
        ui.on_ve_points_changed(move |n| {
            if let Some(ui) = weak.upgrade() {
                if !ve_points_limits(&ui, &ve_model, true) {
                    ve_resample(&ui, &ve_model, n, true);
                }
                ve_rebuild(&ui, &ve_model, ve_plot_size.get());
            }
        });
    }
    {
        let weak = ui.as_weak();
        let ve_model = ve_model.clone();
        let ve_plot_size = ve_plot_size.clone();
        ui.on_ve_kind_changed(move |_idx| {
            if let Some(ui) = weak.upgrade() {
                ve_rebuild_curve(&ui, &ve_model, ve_plot_size.get());
            }
        });
    }
    {
        // Drag begin → core 2-D nearest-handle pick + first move.
        let weak = ui.as_weak();
        let ve_model = ve_model.clone();
        let ve_plot_size = ve_plot_size.clone();
        let ve_drag_idx = ve_drag_idx.clone();
        ui.on_ve_drag_begin(move |px, py| {
            if let Some(ui) = weak.upgrade() {
                use slint::Model;
                let v: Vec<f32> = ve_model.iter().collect();
                // The touch, moved into the inset where the points are
                // drawn; distances stay pixels, so the hit radius holds.
                let size = ve_plot_size.get();
                let (iw, ih) = ve_inner(size);
                let tx = f64::from(px) - VE_PLOT_PAD;
                let ty = f64::from(py) - VE_PLOT_PAD;
                match meditate_core::vibration::nearest_point(&v, tx, ty, iw, ih, meditate_core::vibration::EDITOR_HIT_RADIUS_PX) {
                    Some(i) => {
                        ve_drag_idx.set(i as i32);
                        ve_model.set_row_data(i, ve_pt_value(&ui, meditate_core::vibration::intensity_from_y(ty, ih)));
                        ve_rebuild_curve(&ui, &ve_model, size);
                    }
                    None => ve_drag_idx.set(-1),
                }
            }
        });
    }
    {
        let weak = ui.as_weak();
        let ve_model = ve_model.clone();
        let ve_plot_size = ve_plot_size.clone();
        let ve_drag_idx = ve_drag_idx.clone();
        ui.on_ve_drag_move(move |py| {
            if let Some(ui) = weak.upgrade() {
                use slint::Model;
                let i = ve_drag_idx.get();
                if i >= 0 && (i as usize) < ve_model.row_count() {
                    let size = ve_plot_size.get();
                    let ih = ve_inner(size).1;
                    let ty = f64::from(py) - VE_PLOT_PAD;
                    ve_model.set_row_data(i as usize, ve_pt_value(&ui, meditate_core::vibration::intensity_from_y(ty, ih)));
                    ve_rebuild_curve(&ui, &ve_model, size);
                }
            }
        });
    }
    {
        let ve_drag_idx = ve_drag_idx.clone();
        ui.on_ve_drag_end(move || {
            ve_drag_idx.set(-1);
        });
    }
    {
        // Plot reported its pixel size — stash it and rebuild the
        // curve in those coords (fires on init + every resize).
        let weak = ui.as_weak();
        let ve_model = ve_model.clone();
        let ve_plot_size = ve_plot_size.clone();
        ui.on_ve_plot_size(move |w, h| {
            if let Some(ui) = weak.upgrade() {
                ve_plot_size.set((w, h));
                ve_rebuild(&ui, &ve_model, ve_plot_size.get());
            }
        });
    }
    {
        // Save → insert (create / bundled-copy) or update
        // (custom edit); then close + repopulate the chooser with
        // the saved pattern selected (mirrors GTK's on_saved).
        let weak = ui.as_weak();
        let ve_edit_uuid = ve_edit_uuid.clone();
        ui.on_vibration_editor_save(move || {
            if let Some(ui) = weak.upgrade() {
                let name = ui.get_ve_name().trim().to_string();
                if name.is_empty() {
                    return; // gate should already prevent this
                }
                let edit = ve_edit_uuid.borrow().clone();
                let saved = ve_with_shape(&ui, |shape| lock_db().map(|db| db.save_vibration_pattern(edit.as_deref(), &name, shape)));
                match saved {
                    Some(Ok(_)) => {
                        close_page(&ui, Page::VibrationEditor);
                        // The chooser underneath keeps its tick: saving a
                        // pattern doesn't pick it for the bell (as GTK).
                        bell_names_changed(&ui);
                    }
                    // A name taken meanwhile (a sync) says so under the
                    // field; any other failure is reported. Kept open
                    // for a retry.
                    Some(Err(e)) if e.is_name_taken() => {
                        let mut field = meditate_core::naming::NameField::new(&name, |_| false);
                        field.confirm("vibration.editor", Some(Err(e)));
                        ve_show_name(&ui, &field);
                    }
                    failed => {
                        write_ok(&ui, "vibration.editor", failed);
                    }
                }
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_vibration_editor_preview_toggle(move || {
            if let Some(ui) = weak.upgrade() {
                toggle_preview(&ui, PreviewKind::Editor, "editor");
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_pattern_preview_toggle(move |uuid| {
            if let Some(ui) = weak.upgrade() {
                toggle_preview(&ui, PreviewKind::Pattern, &uuid);
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_bell_preview_toggle(move |uuid| {
            if let Some(ui) = weak.upgrade() {
                toggle_preview(&ui, PreviewKind::Bell, &uuid);
            }
        });
    }

    // Preparation Time (B-5b): enable toggle + seconds modal.
    {
        let weak = ui.as_weak();
        ui.on_prep_time_toggled(move |value| {
            let Some(ui) = weak.upgrade() else { return; };
            write_setting(&ui, meditate_core::settings_keys::PREPARATION_TIME_ACTIVE_KEY, meditate_core::format_bool(value));
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_prep_time_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            // Seed the working value from the stored one, never the page's
            // copy; unreadable, said, no dialog.
            let Some(secs) = setup_read(&ui, "setup.prep", meditate_core::format::prep_secs_from_db) else { return; };
            ui.set_prep_dialog_secs(secs as i32);
            ui.set_modal(Modal::Prep);
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_prep_secs_committed(move || {
            let Some(ui) = weak.upgrade() else { return; };
            // `parse_prep_secs` re-clamps to [MIN, MAX] even
            // though the spinbox already bounds it — keeps the
            // persisted string canonical.
            let v = meditate_core::format::parse_prep_secs(
                &ui.get_prep_time_secs().to_string(),
            );
            write_setting(&ui, meditate_core::settings_keys::PREPARATION_TIME_SECS_KEY, &v.to_string());
            ui.set_prep_time_secs(v as i32);
        });
    }

    // Interval Bells (B-5c-1): enable toggle + Manage Bells →
    // read-only library page.
    {
        let weak = ui.as_weak();
        ui.on_interval_bells_toggled(move |value| {
            let Some(ui) = weak.upgrade() else { return; };
            write_setting(&ui,
                meditate_core::settings_keys::INTERVAL_BELLS_ACTIVE_KEY,
                meditate_core::format_bool(value),
            );
        });
    }
    // Per-bell switch: persist at once, like GTK's row switch, then
    // rebuild so the row and the "N enabled" summary agree.
    {
        let weak = ui.as_weak();
        ui.on_interval_bell_toggled(move |uuid, on| {
            let Some(ui) = weak.upgrade() else { return; };
            let written = lock_db().map(|db| db.set_interval_bell_enabled(uuid.as_str(), on));
            if !write_ok(&ui, "interval_bell.toggle", written) {
                // Back at once: the re-read below may fail too.
                use slint::Model;
                let rows = ui.get_interval_bell_items();
                if let Some(i) = rows.iter().position(|r| r.uuid == uuid) {
                    rows.set_row_data(i, IntervalBellRow { enabled: !on, ..rows.row_data(i).unwrap_or_default() });
                }
            }
            populate_interval_bells(&ui);
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_manage_bells_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            populate_interval_bells(&ui);
            open_page(&ui, Page::IntervalBells);
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_interval_bells_back(move || {
            if let Some(ui) = weak.upgrade() {
                close_page(&ui, Page::IntervalBells);
            }
        });
    }
    // Session or Bells page closed (#20): no preview outlives the
    // page, and the main rows sum up what changed on it.
    {
        let weak = ui.as_weak();
        ui.on_setup_page_closed(move || {
            let Some(ui) = weak.upgrade() else { return; };
            stop_all_previews(&ui);
            refresh_setup_summaries(&ui, setup_session_mode(&ui));
        });
    }

    // ── Interval-bell editor (B-5c-2/3): create / edit / delete ─
    {
        let weak = ui.as_weak();
        let editing_ib = editing_ib.clone();
        ui.on_create_interval_bell_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            // Create mode — no original to preserve.
            editing_ib.borrow_mut().take();
            // Core's new-bell defaults, as GTK uses.
            show_interval_editor(&ui, &meditate_core::IntervalBell::new_default());
        });
    }
    {
        let weak = ui.as_weak();
        let editing_ib = editing_ib.clone();
        ui.on_interval_bell_edit(move |uuid| {
            let Some(ui) = weak.upgrade() else { return; };
            let Some(bells) = db_read(&ui, "bells.interval", |db| db.list_interval_bells()) else { return; };
            let Some(bell) = bells.into_iter().find(|b| b.uuid == uuid.as_str()) else { return; };
            show_interval_editor(&ui, &bell);
            *editing_ib.borrow_mut() = Some(bell);
        });
    }
    {
        let delete_uuid: Slot<String> = Rc::default();
        let weak = ui.as_weak();
        let uuid_ = delete_uuid.clone();
        ui.on_interval_bell_delete_tap(move |uuid| {
            if let Some(ui) = weak.upgrade() {
                *uuid_.borrow_mut() = Some(uuid.to_string());
                ui.set_modal(Modal::IntervalBellDelete);
            }
        });
        let weak = ui.as_weak();
        ui.on_interval_bell_delete_confirm(move || {
            let Some(ui) = weak.upgrade() else { return; };
            let Some(uuid) = delete_uuid.borrow().clone() else { return; };
            close_modal(&ui, Modal::IntervalBellDelete);
            let deleted = lock_db().map(|db| db.delete_interval_bell(&uuid));
            delete_ok(&ui, "interval_bell.delete", deleted);
            populate_interval_bells(&ui);
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_interval_editor_sound_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            open_bell_chooser(&ui, ChooserTarget::IntervalEditor);
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_interval_editor_pattern_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            // The pick is staged into the `ie_pattern_*` fields
            // and only committed when the editor's Save runs
            // (same contract as the sound chooser).
            open_pattern_chooser(&ui, ChooserTarget::IntervalEditor);
        });
    }
    {
        let weak = ui.as_weak();
        let editing_ib = editing_ib.clone();
        ui.on_interval_editor_cancel(move || {
            let Some(ui) = weak.upgrade() else { return; };
            // Drop edit context so the next "Create" starts
            // clean.
            editing_ib.borrow_mut().take();
            stop_volume_preview(&ui);
            close_page(&ui, Page::IntervalEditor);
        });
    }
    {
        let weak = ui.as_weak();
        let editing_ib = editing_ib.clone();
        ui.on_interval_editor_save(move || {
            let Some(ui) = weak.upgrade() else { return; };
            let kind = meditate_core::db::IntervalBellKind::from_index(ui.get_ie_kind().into());
            use meditate_core::bells::BellTimeField;
            let time = app::bell_time_from_editor(BellTimeField::Time, ui.get_ie_time(), ui.get_ie_time_unit());
            let (jitter, step) = meditate_core::bells::bell_kind_offsets(
                kind,
                app::bell_time_from_editor(BellTimeField::Jitter, ui.get_ie_jitter(), ui.get_ie_jitter_unit()),
                app::bell_time_from_editor(BellTimeField::Step, ui.get_ie_step(), ui.get_ie_step_unit()),
            );
            let sound = ui.get_ie_sound_uuid().to_string();
            let signal_mode =
                signal_chip(ui.get_ie_signal_mode());
            let pattern = ui.get_ie_pattern_uuid().to_string();
            let volume = meditate_core::bell_volume::BellVolume::from_percent(
                ui.get_ie_volume().into(),
            );
            let original = editing_ib.borrow().clone();
            let res = lock_db().map(|db| {
                // An edit keeps uuid, creation time and switch; a
                // new bell is one write with every field.
                let is_new = original.is_none();
                let bell = meditate_core::IntervalBell {
                    kind,
                    time,
                    jitter,
                    step,
                    sound_uuid: sound.into(),
                    signal_mode,
                    vibration_pattern_uuid: pattern.into(),
                    volume,
                    ..original.unwrap_or_else(meditate_core::IntervalBell::new_default)
                };
                if is_new {
                    db.insert_interval_bell(&bell).map(|_| meditate_core::preset_config::BellEdit::InPlace)
                } else {
                    meditate_core::preset_config::edit_interval_bell(&db, &bell)
                }
            });
            let copied = matches!(res, Some(Ok(meditate_core::preset_config::BellEdit::Copied(_))));
            // Failed: the editor stays open with its values.
            if !write_ok(&ui, "interval_bell.save", res) {
                return;
            }
            if copied {
                show_notice(&ui, ui.global::<Tr>().invoke_bell_saved_as_new(), None, 4);
            }
            editing_ib.borrow_mut().take();
            stop_volume_preview(&ui);
            close_page(&ui, Page::IntervalEditor);
            populate_interval_bells(&ui);
        });
    }

    // Chooser back arrow — just close the overlay. The selection
    // hasn't changed, so no Slint property refresh is needed.
    {
        let weak = ui.as_weak();
        ui.on_labels_back(move || {
            if let Some(ui) = weak.upgrade() {
                close_page(&ui, Page::Labels);
            }
        });
    }

    // "Create new label" row tap: the name dialog, empty.
    // Creating is choosing (see the name dialog's confirm), as GTK's
    // `labels.rs` create row.
    {
        let weak = ui.as_weak();
        ui.on_create_label_tap(move || {
            if let Some(ui) = weak.upgrade() {
                open_name_dialog(&ui, NameTarget::LabelCreate, "", "".into());
            }
        });
    }

    // Rename pencil tap: the name dialog with the row's current
    // name. Mirrors GTK's `present_rename_label_dialog`.
    {
        let weak = ui.as_weak();
        ui.on_rename_label_tap(move |id| {
            let Some(ui) = weak.upgrade() else { return; };
            let Some(Some(label)) = find_label(&ui, i64::from(id)) else { return; };
            open_name_dialog(&ui, NameTarget::LabelRename(i64::from(id)), &label.name, "".into());
        });
    }

    // Delete X-button tap — compose the impact body and open
    // the confirmation dialog. Mirrors the open path in GTK's
    // `present_delete_label_dialog`.
    {
        let weak = ui.as_weak();
        ui.on_delete_label_tap(move |id| {
            let Some(ui) = weak.upgrade() else { return; };
            // Unread, no dialog that would say "not used" (said instead).
            let Some(body) = delete_label_impact_text(&ui, id as i64) else { return; };
            ui.set_delete_label_id(id);
            ui.set_delete_label_body(body.into());
            ui.set_modal(Modal::DeleteLabel);
        });
    }

    // Delete button pressed — call `db.delete_label` and
    // refresh. A mode whose label was the deleted one has none
    // picked then: its row shows the "pick one" hint.
    {
        let weak = ui.as_weak();
        let current_mode = current_mode.clone();
        ui.on_delete_label_confirm(move || {
            let Some(ui) = weak.upgrade() else { return; };
            let id = ui.get_delete_label_id() as i64;
            if delete_ok(&ui, "labels.delete", lock_db().map(|db| db.delete_label(id))) {
                let mode = current_mode.get();
                refresh_after_label_change(&ui, mode);
                refresh_filter_label_items(&ui);
                reset_log_feed(&ui);
            }
            close_modal(&ui, Modal::DeleteLabel);
        });
    }

    // Label-conflict dialog (LC): Merge re-tags every session of
    // the duplicate onto the original and deletes the
    // duplicate — authored events, so peers converge on their
    // next sync. Keep-both records a device-local dismissal.
    // Both re-check afterwards: several conflicts can queue.
    {
        let weak = ui.as_weak();
        let slot = label_conflict_slot.clone();
        let current_mode = current_mode.clone();
        ui.on_conflict_merge_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            close_modal(&ui, Modal::LabelConflict);
            let Some((base_id, duplicate_id, _)) =
                slot.borrow_mut().take()
            else {
                return;
            };
            if !write_ok(&ui, "label.merge", lock_db().map(|db| db.merge_labels(duplicate_id, base_id))) {
                return;
            }
            let mode = current_mode.get();
            // An Edit page on the merged-away label follows its
            // sessions to the kept one; then Delete's cleanup (a mode
            // default on it moved in core).
            if i64::from(ui.get_edit_label_id()) == duplicate_id {
                ui.set_edit_label_id(base_id as i32);
            }
            refresh_after_label_change(&ui, mode);
            refresh_filter_label_items(&ui);
            reset_log_feed(&ui);
            refresh_stats(&ui);
            check_label_conflicts(&ui, &slot);
        });
    }
    {
        let weak = ui.as_weak();
        let slot = label_conflict_slot.clone();
        ui.on_conflict_keep_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            close_modal(&ui, Modal::LabelConflict);
            let Some((_, _, uuid)) = slot.borrow_mut().take() else {
                return;
            };
            // A failure closes it; the next check asks again.
            if write_ok(&ui, "label.conflict", lock_db().map(|db| db.dismiss_label_conflict(&uuid))) {
                check_label_conflicts(&ui, &slot);
            }
        });
    }

    // User picked a label row — route based on `label-target`:
    //   setup → Setup flow → persist UUID to the active mode's setting,
    //       refresh the Setup ExpanderRow's subtitle. Mirrors GTK's
    //       Setup `on_selected` at `imp.rs:744-749`.
    {
        let weak = ui.as_weak();
        let current_mode = current_mode.clone();
        ui.on_label_picked(move |id| {
            let Some(ui) = weak.upgrade() else { return; };
            match ui.get_label_target() {
                LabelTarget::Edit => {
                    // Edit-Session flow (L-4d) — write back to
                    // edit-label-* so the overlay re-appears
                    // showing the new selection.
                    if let Some(Some(label)) = find_label(&ui, id as i64) {
                        ui.set_edit_label_id(id);
                        ui.set_edit_label_name(label.name.into());
                        ui.set_edit_label_enabled(true);
                    }
                }
                LabelTarget::Setup => {
                    // Setup flow (existing behavior)
                    let mode = current_mode.get();
                    if let Some(Some(label)) = find_label(&ui, id as i64) {
                        write_label_uuid_for_mode(&ui, mode, label.uuid.as_str());
                    }
                    refresh_setup_label_name(&ui, mode);
                }
            }
            close_page(&ui, Page::Labels);
        });
    }

    // Discard: end a live session, drop it without writing a row, then
    // dismiss to Idle. A typed note asks first ("Your note will be
    // lost."), like GTK's `on_discard`; Cancel leaves the session as it was.
    {
        let weak = ui.as_weak();
        let state = state.clone();
        let discard = Rc::new(move || {
            let Some(ui) = weak.upgrade() else { return; };
            let live = state.borrow().is_active();
            if live {
                apply(&ui, &state, |s| s.stop(meditate_core::time::boot_time_now()));
            }
            stop_active_signals();
            clear_session_in_progress_snapshot(&state.borrow());
            ui.set_note_text("".into());
            apply(&ui, &state, AppState::dismiss);
        });
        let weak = ui.as_weak();
        let discard_now = discard.clone();
        ui.on_discard_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            if !ui.get_note_text().is_empty() {
                ui.set_modal(Modal::Discard);
                return;
            }
            discard_now();
        });
        let weak = ui.as_weak();
        ui.on_discard_confirm(move || {
            if let Some(ui) = weak.upgrade() {
                close_modal(&ui, Modal::Discard);
            }
            discard();
        });
    }

    // Setup loads through the mode switch below. Log and Stats load
    // when shown; `refresh_stats` gives the streak line meanwhile.
    refresh_sync_indicator(&ui);
    refresh_stats(&ui);

    // "Load more" tap on the Log feed — fetch the next page,
    // append + re-render. Mirrors GTK's `LogView::load_more`
    // at `meditate-gtk/src/log/imp.rs:156`.
    {
        let weak = ui.as_weak();
        ui.on_load_more_tap(move || {
            if let Some(ui) = weak.upgrade() {
                extend_log_feed(&ui);
            }
        });
    }

    // Trash IconButton on a Log card was tapped — push the row
    // into `pending_deletes`, re-render the feed with that id
    // filtered out (optimistic hide), show / refresh the undo
    // snackbar, and (re)arm the 5-second auto-commit timer.
    // Mirrors GTK's `on_delete_clicked` at
    // `meditate-gtk/src/log/imp.rs:623`. The deviation is purely
    // mechanical — Slint timer vs. adw::Toast's built-in timer,
    // shadow-filter rebuild vs. `card.set_visible(false)` — the
    // user-facing flow is identical (tap → row vanishes → 5 s
    // window with "N sessions deleted · Undo" → dismiss commits,
    // Undo restores).
    {
        let weak = ui.as_weak();
        ui.on_delete_tap(move |rowid| {
            let Some(ui) = weak.upgrade() else { return; };
            let id = rowid as i64;
            // Into the pending deletes; it stays loaded for Undo, hidden
            // by `group_log_sessions`.
            let Some(session) = loaded_session(id) else { return; };
            let count = LOG_PENDING_DELETES.with_borrow_mut(|pending| {
                pending.push((id, session));
                pending.len()
            });

            // Same strings as GTK's Log delete toast
            // (`meditate-gtk/src/log/imp.rs`), through the Tr
            // catalogue.
            show_notice(
                &ui,
                ui.global::<Tr>().invoke_n_sessions_deleted(count as i32),
                Some(app::PendingUndo::LogDeletes),
                5,
            );
            render_log_feed(&ui);
        });
    }

    // Preferences > Language: kept on this device; a pick Meditate doesn't
    // run in offers Restart under it.
    {
        use meditate_core::settings_keys::{set_language, LANGUAGES};
        let items: Vec<MenuItem> = std::iter::once(ui.global::<Tr>().invoke_system_language())
            .chain(LANGUAGES.iter().map(|(_, name)| (*name).into()))
            .map(|text| MenuItem { text, enabled: true, ..Default::default() })
            .collect();
        ui.set_language_items(std::rc::Rc::new(slint::VecModel::from(items)).into());
        let weak = ui.as_weak();
        ui.on_language_picked(move |row| {
            let Some(ui) = weak.upgrade() else { return; };
            if row == LANGUAGE_SHOWN.get() {
                return;
            }
            let code = meditate_core::settings_keys::language_at(usize::try_from(row).unwrap_or(0));
            if !write_ok(&ui, "language.write", lock_db().map(|db| set_language(&db, code))) {
                ui.set_language_index(LANGUAGE_SHOWN.get());
                return;
            }
            LANGUAGE_SHOWN.set(row);
            ui.set_restart_needed(meditate_core::settings_keys::restart_needed(code, STARTED_LANGUAGE.get()));
        });
        let weak = ui.as_weak();
        ui.on_restart_tap(move || {
            let (Some(ui), Some(app)) = (weak.upgrade(), android_app()) else { return; };
            // The process ends at once: a pending Undo is final now, as on
            // Pause. One that failed says so; the next tap restarts.
            if finish_notice(&ui) {
                about::restart(app);
            }
        });
    }

    // Undo on the snackbar: revert the one pending Undo.
    {
        let weak = ui.as_weak();
        let current_mode = current_mode.clone();
        let guided_sel = guided_sel.clone();
        ui.on_snackbar_action_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            NOTICE_TIMER.with(slint::Timer::stop);
            ui.set_snackbar_visible(false);
            // Only Undo has a pending undo; another action is the notice's own.
            let Some(undo) = NOTICE.with_borrow_mut(app::Notice::take) else {
                if let Some(act) = NOTICE_ACTION.get() {
                    act(&ui);
                }
                return;
            };
            let mode = current_mode.get();
            use app::PendingUndo as U;
            match undo {
                U::LogDeletes => {
                    LOG_PENDING_DELETES.with_borrow_mut(Vec::clear);
                    render_log_feed(&ui);
                }
                U::Recovery(uuid, local_file) => {
                    // Deleting by uuid tombstones it for sync peers
                    // too, like GTK's recovery toast Undo; the play it
                    // counted on a local file goes with it.
                    delete_ok(&ui, "session.recovery.undo", lock_db().map(|db| db.undo_session_save(&uuid, local_file)));
                    reset_log_feed(&ui);
                    refresh_stats(&ui);
                    if local_file.is_some() {
                        if ui.get_local_page() {
                            refresh_local_page(&ui);
                        }
                        refresh_guided_files(&ui);
                    }
                }
                U::PresetApply(snapshot) => {
                    apply_preset(&ui, &snapshot, mode);
                }
                U::PresetDelete(p) => {
                    write_ok(&ui, "preset.undo", lock_db().map(|db| db.restore_preset(&p)));
                    presets_changed(&ui, mode);
                }
                U::Override(u, prior) => {
                    write_ok(&ui, "preset.override.undo", lock_db().map(|db| db.update_preset_config(&u, &prior)));
                    // The preset rows on screen are the current mode's; the
                    // override may belong to the mode switched away from.
                    presets_changed(&ui, mode);
                }
                // The file was kept for Undo, so the row comes back whole.
                U::GuidedDelete(f) => match lock_db().map(|db| meditate_core::guided::undo_delete(&db, &f)) {
                    Some(Ok(_)) => {
                        guided_files_changed(&ui);
                        follow_guided_sel(&ui, &guided_sel);
                    }
                    // Another file took the name meanwhile: Undo can't
                    // work, so the delete stands (core dropped its audio).
                    Some(Err(meditate_core::db::DbError::DuplicateGuidedFile(_))) => {
                        show_failure(&ui, ui.global::<Tr>().invoke_save_failed());
                    }
                    // A sync holding the database: offer the same Undo
                    // again; the audio stays until that offer ends.
                    failed => {
                        meditate_core::log("guided.undo", &format!("FAILED: {failed:?}"));
                        show_notice(
                            &ui,
                            ui.global::<Tr>().invoke_save_failed(),
                            Some(app::PendingUndo::GuidedDelete(f)),
                            5,
                        );
                    }
                },
                U::PatternDelete(p) => {
                    write_ok(&ui, "pattern.undo", lock_db().map(|db| db.restore_vibration_pattern(&p)));
                    bell_names_changed(&ui);
                }
            }
        });
    }

    // Log "Add Session" button → open the Edit-Session overlay
    // in create mode: clear `editing_session` (None ⇒ the
    // Save handler inserts instead of updating), seed sensible
    // defaults (empty note, 0h0m, start = now, label off).
    // Mirrors GTK's `log_add_btn` → `show_session_dialog(None)`
    // at `meditate-gtk/src/log/imp.rs:315`.
    {
        let weak = ui.as_weak();
        let editing_session = editing_session.clone();
        ui.on_log_add_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            *editing_session.borrow_mut() = None;
            open_edit_session(&ui, None);
        });
    }

    // Card tap on the Log feed: Edit Session, filled from the session
    // (GTK's `show_edit_dialog`).
    {
        let weak = ui.as_weak();
        let editing_session = editing_session.clone();
        ui.on_card_tap(move |rowid| {
            let Some(ui) = weak.upgrade() else { return; };
            let id = rowid as i64;
            let Some(session) = loaded_session(id) else { return; };
            open_edit_session(&ui, Some(&session));
            *editing_session.borrow_mut() = Some((id, session));
        });
    }

    // Cancel button on the Edit-Session overlay → discard edits,
    // close the overlay. Mirrors GTK's
    // `cancel_btn.connect_clicked` at `log/imp.rs:1050`.
    {
        let weak = ui.as_weak();
        let editing_session = editing_session.clone();
        ui.on_edit_cancel_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            hide_soft_keyboard();
            *editing_session.borrow_mut() = None;
            close_page(&ui, Page::EditSession);
        });
    }

    // Edit Session's Save: the edited session back to the database,
    // then the feed (GTK's `save_btn` path).
    {
        let weak = ui.as_weak();
        let editing_session = editing_session.clone();
        ui.on_edit_save_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            hide_soft_keyboard();

            // Edit updates the session, Add inserts one (GTK's `save_btn`).
            let new_note_raw = ui.get_edit_note_text().to_string();
            let new_note = if new_note_raw.is_empty() {
                None
            } else {
                Some(new_note_raw)
            };
            // Duration through core: an untouched duration keeps
            // its exact seconds, and a new session needs one (Save
            // is disabled until then, so this only guards).
            let original_secs = editing_session
                .borrow()
                .as_ref()
                .map(|(_, session)| session.duration_secs);
            let Some(duration_secs) = meditate_core::format::log_edit_duration_secs(
                original_secs,
                i64::from(ui.get_edit_duration_hours()),
                i64::from(ui.get_edit_duration_minutes()),
            ) else {
                return;
            };
            // Recompose start_time from the picker outputs through
            // core, which never fails for a real date: a time that
            // happens twice (DST fall-back) keeps the first one, a
            // time in the skipped hour moves forward. So an edit
            // that only changes the note keeps the start as is.
            // Only an impossible date (the pickers don't produce
            // one) falls back to "now".
            let d = ui.get_edit_start_date();
            let t = ui.get_edit_start_time();
            let new_start_unix = naive_date(&d)
                .and_then(|date| date.and_hms_opt(t.hour as u32, t.minute as u32, t.second as u32))
                .map_or_else(meditate_core::time::unix_now, meditate_core::time::local_naive_to_unix);
            let label_id = ui.get_edit_label_enabled().then(|| i64::from(ui.get_edit_label_id())).filter(|&id| id > 0);

            let editing = editing_session.borrow().clone();
            let res = lock_db().map(|db| {
                match editing {
                    Some((id, mut session)) => {
                        // Mode and guided file stay as they were.
                        session.notes = new_note;
                        session.duration_secs = duration_secs as u32;
                        session.start_iso =
                            meditate_core::time::unix_to_local_iso(
                                new_start_unix,
                            );
                        session.label_id = label_id;
                        db.update_session(id, &session)
                    }
                    None => {
                        // A Timer session without a guided file, as GTK adds one.
                        let session =
                            meditate_core::db::Session::from_unix(
                                new_start_unix,
                                duration_secs,
                                label_id,
                                new_note,
                                meditate_core::SessionMode::Timer,
                                None,
                                None,
                            );
                        db.insert_session(&session).map(|_| ())
                    }
                }
            });
            // Failed: the page stays open with the edits, like
            // the Done screen's Save.
            use meditate_core::format::{session_save_failure_log_message, SessionSaveFailureKind as K};
            let failure = match res {
                Some(Ok(())) => None,
                Some(Err(err)) => Some((K::StorageError, format!("{err:?}"))),
                None => Some((K::DbUnopened, "db not open".to_string())),
            };
            if let Some((kind, detail)) = failure {
                meditate_core::log("log.edit.save", &session_save_failure_log_message(kind, &detail));
                // The plain save text: these edits have no backup a restart
                // would bring back.
                show_failure(&ui, ui.global::<Tr>().invoke_save_failed());
                return;
            }
            *editing_session.borrow_mut() = None;
            close_page(&ui, Page::EditSession);
            // The loaded pages stay (#334).
            let loaded = LOG_LOADED.with_borrow(Vec::len);
            reload_log_feed(&ui, (loaded as u32).max(meditate_core::db::LOG_PAGE_SIZE));
            refresh_stats(&ui);
        });
    }

    // Tap on the "Selected" row inside the Edit-Session Label
    // group → push the labels chooser overlay with
    // `label-target = edit` so `on_label_picked` writes the pick
    // back to `edit-label-*` rather than the Setup-mode label.
    // Mirrors GTK's chooser-row activation at `log/imp.rs:1031`.
    {
        let weak = ui.as_weak();
        ui.on_edit_label_row_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            ui.set_label_target(LabelTarget::Edit);
            let current = ui.get_edit_label_id() as i64;
            if refresh_chooser_items(&ui, (current > 0).then_some(current)) {
                open_page(&ui, Page::Labels);
            }
        });
    }

    // Edit Session's label switch: switched on with none picked, it takes
    // the first label (GTK's `connect_enable_expansion_notify`); the
    // flag itself is the two-way `edit-label-enabled`.
    {
        let weak = ui.as_weak();
        ui.on_edit_label_toggled(move |on| {
            let Some(ui) = weak.upgrade() else { return; };
            if on && ui.get_edit_label_id() == 0
                && let Some((id, name)) = first_label(&ui) {
                ui.set_edit_label_id(id as i32);
                ui.set_edit_label_name(name.into());
            }
        });
    }

    // Filter funnel tap on the Log AppBar: open the filter sheet
    // with the current labels.
    {
        let weak = ui.as_weak();
        ui.on_log_filter_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            refresh_filter_label_items(&ui);
            ui.set_filter_sheet_open(true);
        });
    }

    // Has-Notes filter toggle (L-5b). Instant apply: reload the
    // feed from page 0 with the new filter, then close the sheet,
    // as GTK's `filter_notes_row` handler. The paginator reads the live
    // `filter-notes-only` property, so just calling
    // `reset_log_feed` after the toggle picks up the new value.
    {
        let weak = ui.as_weak();
        ui.on_filter_notes_toggled(move |_on| {
            let Some(ui) = weak.upgrade() else { return; };
            reset_log_feed(&ui);
            ui.set_filter_sheet_open(false);
        });
    }

    // Label filter pick (L-5c): the row maps through the ids the
    // sheet shows; a new filter reloads the feed, and the sheet
    // closes, as GTK's `filter_label_row` handler.
    {
        let weak = ui.as_weak();
        ui.on_filter_label_selected(move |idx| {
            let Some(ui) = weak.upgrade() else { return; };
            let mut filter = log_filter(&ui);
            if FILTER_LABEL_IDS.with(|shown| filter.pick(idx.max(0) as u32, &shown.borrow())) {
                ui.set_filter_label_id(filter.label_id.unwrap_or(0) as i32);
                reset_log_feed(&ui);
            }
            ui.set_filter_sheet_open(false);
        });
    }

    // Preferences sandwich tap (SY-2) → open the Preferences
    // page, pre-filled from the saved account. Password field is
    // ALWAYS blank on open — we never echo the stored secret
    // (GTK parity: "the password row stays blank on reopen").
    {
        let weak = ui.as_weak();
        ui.on_preferences_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            let account = db_read(&ui, "sync.account", meditate_core::sync::settings::nextcloud_account_from_db).flatten();
            let (url, username) = account.map(|a| (a.url, a.username)).unwrap_or_default();
            ui.set_prefs_url(url.into());
            ui.set_prefs_username(username.into());
            ui.set_prefs_password(slint::SharedString::new());
            load_prefs(&ui);
            if let Some(app) = android_app() {
                ui.set_about_version(about::version_name(app).into());
            }
            open_page(&ui, Page::Preferences);
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_preferences_back(move || {
            if let Some(ui) = weak.upgrade() {
                close_page(&ui, Page::Preferences);
            }
        });
        let weak = ui.as_weak();
        ui.on_prefs_section_tap(move |section| {
            if let Some(ui) = weak.upgrade() {
                ui.set_prefs_section(section);
                open_page(&ui, Page::PrefsSection);
            }
        });
        let weak = ui.as_weak();
        ui.on_prefs_section_back(move || {
            if let Some(ui) = weak.upgrade() {
                // Drop any typed-but-unsaved password on leave.
                ui.set_prefs_password(slint::SharedString::new());
                close_page(&ui, Page::PrefsSection);
            }
        });
    }

    // Preferences Save (SY-2). Mirrors GTK's save_btn handler:
    // core `prepare_save` validates + plans; the password is
    // stored FIRST (Keystore), then the account row — same
    // ordering rationale as GTK (a future sync worker must never
    // read an account whose secret hasn't landed yet). Empty
    // password = PasswordAction::Keep (stored one untouched).
    {
        let weak = ui.as_weak();
        ui.on_prefs_save_tap(move || {
            use meditate_core::sync::credentials::{prepare_save, PasswordAction};
            let Some(ui) = weak.upgrade() else { return; };
            let url = ui.get_prefs_url().to_string();
            let username = ui.get_prefs_username().to_string();
            let password = ui.get_prefs_password().to_string();

            // Labeled block: every outcome breaks out with the
            // toast copy (GTK's data_toast strings), so the
            // snackbar raise below happens exactly once.
            let tr = ui.global::<Tr>();
            let saved = 'save: {
                // An empty field keeps the stored password, so
                // there must be one for this account.
                let plan = match prepare_save(&url, &username, &password, || stored_password(&url, &username)) {
                    Ok(p) => p,
                    Err(e) => break 'save Err(sync_settings_error_text(&ui, e)),
                };
                // Password FIRST (see ordering note above).
                if let PasswordAction::Store(new_password) = &plan.password {
                    let Some(app) = android_app() else { break 'save Err(tr.invoke_save_failed()) };
                    if !keychain::store_password(app, &plan.url, &plan.username, new_password) {
                        break 'save Err(tr.invoke_keystore_write_failed());
                    }
                    // Stored: blank the field (GTK parity).
                    ui.set_prefs_password(slint::SharedString::new());
                }
                match lock_db().map(|db| meditate_core::sync::settings::set_nextcloud_account(&db, &plan.url, &plan.username)) {
                    Some(Ok(())) => {}
                    Some(Err(e)) => {
                        meditate_core::log("sync.settings", &format!("save failed: {e:?}"));
                        break 'save Err(tr.invoke_save_failed());
                    }
                    None => break 'save Err(tr.invoke_save_failed()),
                }
                // Both credential pieces are in place: the first sync
                // (GTK's trigger_sync after save).
                trigger_sync("prefs save");
                Ok(tr.invoke_sync_settings_saved())
            };
            match saved {
                Ok(text) => show_notice(&ui, text, None, 4),
                Err(text) => show_failure(&ui, text),
            }
        });
    }

    // Recovery: Push My Data (SY-5). Core primitive + fresh sync;
    // mirrors GTK's run_push_local_recovery.
    {
        let weak = ui.as_weak();
        ui.on_recovery_push_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            let prep = lock_db().map(|db| meditate_core::sync::settings::prepare_push_local_recovery(&db));
            // Closed first: the notice below shows over the screen.
            close_modal(&ui, Modal::Recovery);
            match prep {
                Some(Ok(())) => {
                    meditate_core::log(
                        "recovery.push_local",
                        "prepared, triggering sync",
                    );
                    trigger_sync("recovery push-local");
                }
                // Nothing changed (one write), so it can be tried again.
                failed => {
                    meditate_core::log("recovery.push_local", &format!("prepare failed: {failed:?}"));
                    show_failure(&ui, ui.global::<Tr>().invoke_save_failed());
                }
            }
            refresh_sync_indicator(&ui);
        });
    }

    // Recovery: Wipe Local (SY-5, second-confirmation already
    // passed on the Slint side). Core primitive erases every
    // user-content row; then every screen re-reads and a fresh sync
    // replays the remote into the empty store.
    {
        let weak = ui.as_weak();
        ui.on_recovery_wipe_confirm_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            let prep = lock_db().map(|db| meditate_core::sync::settings::prepare_wipe_local_recovery(&db));
            // Closed first: the notice below shows over the screen.
            close_modal(&ui, Modal::RecoveryWipeConfirm);
            match prep {
                Some(Ok(())) => {
                    meditate_core::log(
                        "recovery.wipe_local",
                        "purged, triggering sync",
                    );
                    // Every screen re-reads on the next tick, which
                    // also follows the guided selection; the sync
                    // below re-reads again once it brings the data back.
                    mark_pulled(meditate_core::db::Refresh::ALL);
                    trigger_sync("recovery wipe-local");
                }
                // Nothing changed (one write), so it can be tried again.
                failed => {
                    meditate_core::log("recovery.wipe_local", &format!("prepare failed: {failed:?}"));
                    show_failure(&ui, ui.global::<Tr>().invoke_save_failed());
                }
            }
            refresh_sync_indicator(&ui);
        });
    }

    // Bell volume rows (issue #1): one per bell, under its Sound row.
    // Dragging changes the ringing preview at once; releasing saves
    // the level (core, synced) and plays the bell at it. The interval
    // bell editor stages its volume and saves it with the bell.
    ui.set_bell_volume_min(meditate_core::bell_volume::MIN.into());
    ui.set_bell_volume_max(meditate_core::bell_volume::MAX.into());
    ui.set_bell_volume_step(meditate_core::bell_volume::STEP.into());
    {
        let weak = ui.as_weak();
        ui.on_bell_volume_changed(move |slot, percent| {
            if let Some(ui) = weak.upgrade()
                && ui.get_volume_previewing() == slot
                && let Some(app) = android_app() {
                let volume = meditate_core::bell_volume::BellVolume::from_percent(percent.into());
                audio::set_volume(app, &bell_levels(volume));
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_bell_volume_released(move |slot, percent| {
            let Some(ui) = weak.upgrade() else { return; };
            let volume = meditate_core::bell_volume::BellVolume::from_percent(percent.into());
            let sound = match bell_slot(slot, setup_session_mode(&ui)) {
                Some(bell) => {
                    // No preview of a level that springs back.
                    let edit = SlotEdit { volume: Some(volume), ..Default::default() };
                    if !setting_saved(&ui, "bell_volume.write", lock_db().map(|db| meditate_core::bells::edit_slot_bell(&db, bell, &edit))) {
                        return;
                    }
                    let Some(stored) = setup_slot_bell(&ui, bell) else { return; };
                    stored.cue.sound_uuid.into_string()
                }
                // The bell editor: saved with the bell on Save.
                None => ui.get_ie_sound_uuid().to_string(),
            };
            play_volume_preview(&ui, slot, &sound, volume);
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_bell_volume_stop_tap(move || {
            if let Some(ui) = weak.upgrade() {
                stop_volume_preview(&ui);
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_goal_committed(move || {
            let Some(ui) = weak.upgrade() else { return; };
            let mins = i64::from(ui.get_prefs_goal_mins());
            if setting_saved(&ui, "goal.write", lock_db().map(|db| meditate_core::goal::write_daily_goal_mins(&db, mins))) {
                refresh_stats(&ui);
            }
        });
    }

    // Data page (DP): export taps write the CSV to a temp file
    // and hand it to the CREATE_DOCUMENT flow; import taps just
    // open the picker (parse happens on the tick poll when the
    // copy lands). Mirrors GTK's Data page flows.
    {
        let weak = ui.as_weak();
        ui.on_data_export_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            // The copy-out step reports its own result; a failure
            // before the save dialog opens says so too.
            if !started_export() {
                show_failure(&ui, ui.global::<Tr>().invoke_export_failed());
            }
        });
    }
    {
        ui.on_data_import_tap(move || {
            if let Some(app) = android_app() {
                guided::open_picker_for_csv(app, "import-meditate");
            }
        });
    }
    {
        ui.on_data_insight_tap(move || {
            if let Some(app) = android_app() {
                guided::open_picker_for_csv(app, "import-insight");
            }
        });
    }
    ui.on_data_meditation_assistant_tap(|| {
        if let Some(app) = android_app() {
            guided::open_picker_for_csv(app, "import-meditation-assistant");
        }
    });
    // Delete all sessions (DP danger zone). Tombstone events ride
    // sync, so peers converge on the wipe too — the dialog copy
    // says so. Refresh everything that renders sessions.
    {
        let weak = ui.as_weak();
        ui.on_delete_all_confirm(move || {
            let Some(ui) = weak.upgrade() else { return; };
            // A pending Undo is final before everything goes.
            finish_notice(&ui);
            let n = {
                let Some(db) = lock_db() else { return; };
                db.delete_all_sessions()
            };
            // Say how it went, as GTK does: a failed delete
            // otherwise looked like nothing happened.
            let said = match n {
                Ok(n) => {
                    meditate_core::log(
                        "data.delete_all",
                        &format!("deleted {n} sessions"),
                    );
                    Ok(ui.global::<Tr>().invoke_deleted_all_n(n as i32))
                }
                Err(e) => {
                    meditate_core::log(
                        "data.delete_all",
                        &format!("FAILED: {e:?}"),
                    );
                    Err(ui.global::<Tr>().invoke_delete_failed())
                }
            };
            close_modal(&ui, Modal::DeleteAll);
            reset_log_feed(&ui);
            refresh_stats(&ui);
            refresh_widget(&ui);
            match said {
                Ok(text) => show_notice(&ui, text, None, 4),
                Err(text) => show_failure(&ui, text),
            }
        });
    }

    // System insets (P8): seed now and re-query on window resize.
    {
        let weak = ui.as_weak();
        ui.on_window_resized(move || {
            if let Some(ui) = weak.upgrade() {
                apply_system_insets(&ui);
            }
        });
    }
    apply_system_insets(&ui);

    // Accent theming (P8). Capture the shipped baseline BEFORE
    // any accent applies, seed the swatch row, apply the
    // persisted pick, and wire the picker.
    {
        let baseline: MaterialSchemes =
            ui.global::<MaterialPalette>().get_schemes();
        // Read per run: Android recreates the activity when the
        // wallpaper colours change.
        let system = android_app().and_then(|app| crate::system_colors::read(app, &baseline));
        let has_system = system.is_some();
        let row = theme::accent_row(has_system);
        let swatches: Vec<AccentSwatch> = row
            .iter()
            .map(|accent| AccentSwatch {
                color: theme::swatch(&baseline, *accent, system.as_ref()),
                key: theme::accent_key(*accent).into(),
            })
            .collect();
        ui.set_accent_swatches(
            std::rc::Rc::new(slint::VecModel::from(swatches)).into(),
        );
        ui.set_accent_has_system(has_system);
        let stored = stored_accent();
        let accent = theme::picked_accent(&stored, has_system);
        ui.set_prefs_accent(theme::accent_ring(&stored, has_system) as i32);
        apply_accent(&ui, &baseline, accent, system.as_ref());

        let weak = ui.as_weak();
        ui.on_accent_picked(move |i| {
            if let Some(ui) = weak.upgrade() {
                let Some(&accent) = usize::try_from(i).ok().and_then(|i| row.get(i)) else {
                    return;
                };
                // A failed save springs back without being applied.
                if !write_setting(&ui, meditate_core::settings_keys::ANDROID_ACCENT_KEY, &theme::stored_value(accent)) {
                    return;
                }
                meditate_core::log("theme.accent", &format!("set {} ({})", theme::stored_value(accent), theme::accent_key(accent)));
                ui.set_prefs_accent(i);
                apply_accent(&ui, &baseline, accent, system.as_ref());
            }
        });
    }
    // About + diagnostics (AB).
    {
        ui.on_about_issue_tap(move || {
            if let Some(app) = android_app() {
                about::open_url(
                    app,
                    "https://github.com/janekbt/MeditationApp/issues",
                );
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_diag_open_tap(move || {
            if let Some(ui) = weak.upgrade() {
                // Tail the log: the file grows unbounded-ish over
                // months; a Text element with hundreds of KB is
                // slow to lay out and the old entries aren't what
                // a bug report needs. 64 KB ≈ the last few weeks.
                const TAIL: usize = 64 * 1024;
                let full = meditate_core::diag::read_all();
                let text = match meditate_core::diag::display_tail(&full, TAIL) {
                    Some(tail) => format!(
                        "[{}]\n{tail}",
                        ui.global::<Tr>().invoke_diag_older_left_out(),
                    ),
                    None => full,
                };
                ui.set_diag_text(text.into());
                open_page(&ui, Page::Diag);
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_diag_back(move || {
            if let Some(ui) = weak.upgrade() {
                close_page(&ui, Page::Diag);
                // Drop the big string so it isn't resident while
                // the page is closed.
                ui.set_diag_text(slint::SharedString::new());
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_diag_copy_tap(move || {
            if let Some(ui) = weak.upgrade()
                && let Some(app) = android_app() {
                about::copy_text(
                    app,
                    "meditate-diagnostics",
                    ui.get_diag_text().as_str(),
                );
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_diag_share_tap(move || {
            if let Some(ui) = weak.upgrade()
                && let Some(app) = android_app() {
                about::share_text(
                    app,
                    ui.global::<Tr>().invoke_diag_share_subject().as_str(),
                    ui.get_diag_text().as_str(),
                );
            }
        });
    }

    // Test connection (SY-3). Mirrors GTK's test_btn handler:
    // core `prepare_test` resolves credentials (blank password →
    // Keystore fallback via the deferred closure), then the
    // PROPFIND runs on a worker thread and parks its outcome in
    // TEST_CONNECTION_RESULT for the tick loop to toast. Nothing
    // is persisted.
    {
        let weak = ui.as_weak();
        ui.on_prefs_test_tap(move || {
            use meditate_core::sync::credentials::prepare_test;
            let Some(ui) = weak.upgrade() else { return; };
            let raw_url = ui.get_prefs_url().to_string();
            let raw_username =
                ui.get_prefs_username().to_string();
            let typed_pw = ui.get_prefs_password().to_string();

            // An http URL is refused before anything is sent: it would
            // carry the password in the clear.
            let creds = match prepare_test(&raw_url, &raw_username, &typed_pw, || stored_password(&raw_url, &raw_username)) {
                Ok(c) => c,
                Err(e) => {
                    show_failure(&ui, sync_settings_error_text(&ui, e));
                    return;
                }
            };

            ui.set_prefs_test_busy(true);
            std::thread::spawn(move || {
                let r = meditate_core::sync::credentials::test_connection(
                    &creds.url,
                    &creds.username,
                    &creds.password,
                );
                if let Ok(mut guard) = TEST_CONNECTION_RESULT.lock() {
                    *guard = Some(r);
                }
            });
        });
    }

    // Sync-indicator tap (SY-4): core `action_for` routes the
    // current state — data-lost → recovery dialog, anything else →
    // the status dialog (GTK's popover).
    {
        let weak = ui.as_weak();
        ui.on_sync_indicator_tap(move || {
            use meditate_core::sync::indicator::{
                action_for, state_from_db, SyncIndicatorAction,
            };
            let Some(ui) = weak.upgrade() else { return; };
            let state = {
                let Some(db) = lock_db() else { return; };
                state_from_db(
                    &db,
                    SYNC_COORDINATOR.is_in_flight(),
                )
            };
            match action_for(&state) {
                SyncIndicatorAction::OpenRecovery => {
                    ui.set_modal(Modal::Recovery);
                }
                SyncIndicatorAction::ShowStatus => {
                    refresh_sync_indicator(&ui);
                    ui.set_modal(Modal::SyncStatus);
                }
            }
        });
    }

    // The status dialog's buttons.
    {
        let weak = ui.as_weak();
        ui.on_sync_status_sync_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            close_modal(&ui, Modal::SyncStatus);
            let released = lock_db().map(|db| meditate_core::sync::indicator::sync_now(&db));
            if !matches!(released, Some(Ok(()))) {
                meditate_core::log("sync.retry", &format!("FAILED: {released:?}"));
                show_failure(&ui, ui.global::<Tr>().invoke_save_failed());
            }
            trigger_sync("status dialog (sync now)");
        });
        let weak = ui.as_weak();
        ui.on_sync_status_prefs_tap(move || {
            let Some(ui) = weak.upgrade() else { return; };
            close_modal(&ui, Modal::SyncStatus);
            ui.invoke_preferences_tap();
            ui.invoke_prefs_section_tap(PrefsSection::Sync);
        });
    }

    // Chart period toggle (S-5a). Recompute just the chart —
    // mirrors GTK's `period_toggle_group` notify → `reload_chart`
    // (the other stats sections don't depend on the period).
    {
        let weak = ui.as_weak();
        ui.on_chart_period_changed(move |_idx| {
            let Some(ui) = weak.upgrade() else { return; };
            refresh_chart(&ui);
        });
    }

    // Bottom NavigationBar selection changed: reload what the tab
    // shows (Timer after a failed Setup read, Stats, Log).
    {
        let weak = ui.as_weak();
        ui.on_nav_changed(move |idx| {
            let Some(ui) = weak.upgrade() else { return; };
            // The reloads below read the tab they are on.
            ui.set_nav_page(idx);
            // Tab order mirrors GTK: 0 Timer, 1 Stats,
            // 2 Log.
            if idx == 0 && SETUP_DIRTY.replace(false) {
                // Back on the Timer tab after a failed Setup read.
                reload_setup(&ui);
            }
            if idx == 2 {
                // Entering Log — reload from DB so a session
                // saved before opening the tab shows up.
                reset_log_feed(&ui);
            }
            if idx == 1 {
                // Entering Stats — recompute from the DB so
                // a session saved this run is reflected.
                // Mirrors GTK's `reload_all` on stats-tab
                // entry.
                refresh_stats(&ui);
            }
            // Cheap re-read on every tab switch — mirrors
            // GTK refreshing the indicator on view change
            // (`wire_log_signals` visible-child notify).
            refresh_sync_indicator(&ui);
        });
    }

    // The pages Slint opens and closes itself (Session, Bells, and all
    // of them once a start bar's session has slid over).
    {
        let weak = ui.as_weak();
        ui.on_open_page(move |page| {
            if let Some(ui) = weak.upgrade() {
                open_page(&ui, page);
            }
        });
        let weak = ui.as_weak();
        ui.on_close_page(move |page| {
            if let Some(ui) = weak.upgrade() {
                close_page(&ui, page);
            }
        });
        let weak = ui.as_weak();
        ui.on_close_pages(move || {
            if let Some(ui) = weak.upgrade() {
                close_all_pages(&ui);
            }
        });
    }
    // The phone's Back (Slint's `Key.Back`, caught by the root
    // FocusScope): a dialog first, then the filter sheet, then the page
    // opened last, by its own back or Cancel; on Stats or the Log it
    // goes to Timer. The running screen swallows it, so a stray
    // gesture never ends a session.
    {
        let weak = ui.as_weak();
        ui.on_back_pressed(move || {
            let Some(ui) = weak.upgrade() else { return; };
            if ui.get_modal() != Modal::None {
                // Back closes the damage dialog for good, like Close.
                if ui.get_modal() == Modal::DbDamaged {
                    ui.invoke_db_damage_seen();
                }
                dismiss_modal(&ui);
                return;
            }
            if ui.get_filter_sheet_open() {
                ui.set_filter_sheet_open(false);
                return;
            }
            if let Some(page) = PAGES.with_borrow(app::PageStack::top) {
                back_page(&ui, page);
                return;
            }
            if ui.get_nav_page() != 0 {
                // Any non-Timer base tab (Stats / Log) → back
                // navigates to Timer, the start destination —
                // canonical bottom-nav back behaviour on Android.
                ui.set_nav_page(0);
            }
            // Running page back is swallowed by the FocusScope
            // accepting the event but doing nothing here — keeps
            // a session safe from a stray back gesture.
            // Idle setup page: nothing to do.
        });
    }

    // Open the mode and the Guided file this device had last (core
    // restored the file above), through the same mode switch the user
    // would make; it loads Setup once. Before the recovery snackbar: a
    // mode switch closes an open notice.
    if remembered.is_none() {
        say_settings_unreadable(&ui);
    }
    select_mode(&ui, remembered.unwrap_or(current_mode.get()));

    // A refresh that didn't end before the app closed is walked again
    // (core's rule; its end comes through the tick).
    if lock_db().is_some_and(|db| meditate_core::local_folder::walk_at_start(&db)) {
        local_scan(&ui, false);
    }

    // What startup found. The recovery snackbar first: the other
    // notices wait for it, so its Undo isn't committed by the next.
    if let Some(rescued) = startup.recovered {
        let minutes = meditate_core::format::log_card_minutes(rescued.duration_secs.into());
        show_notice(
            &ui,
            ui.global::<Tr>().invoke_recovered_min(minutes as i32),
            Some(app::PendingUndo::Recovery(rescued.session_uuid, None)),
            8,
        );
    }
    for notice in startup.notices {
        let text = match notice {
            meditate_core::startup::StartupNotice::DefaultsMissing => ui.global::<Tr>().invoke_defaults_missing(),
            meditate_core::startup::StartupNotice::RecoveryFailed => ui.global::<Tr>().invoke_recovery_failed(),
        };
        show_notice_when_free(text, 8);
    }
    match startup.failure {
        Some(meditate_core::format::DbOpenFailureKey::SchemaTooNew { db, build }) => {
            ui.set_db_failure(DbFailure::TooNew);
            ui.set_db_failure_version(db as i32);
            ui.set_db_app_version(build as i32);
        }
        Some(meditate_core::format::DbOpenFailureKey::Other) => ui.set_db_failure(DbFailure::Other),
        None => {}
    }
    ui.on_quit_tap(|| {
        if let Some(app) = android_app() {
            screen::finish(app);
        }
    });
    // The file check, beside the running app; damage opens the dialog,
    // again after a screen rebuild until it is closed.
    // The current window, also for the check's answer after a rebuild.
    NOTICE_WINDOW.set(ui.as_weak());
    ui.set_db_damage_pending(DB_DAMAGE_UNSEEN.load(std::sync::atomic::Ordering::Relaxed));
    if let Some(path) = startup.check {
        // Once the event loop runs, so the read doesn't compete with the first frame.
        slint::Timer::single_shot(Duration::ZERO, move || {
            std::thread::spawn(move || {
                if !meditate_core::startup::integrity_ok(&path) {
                    DB_DAMAGE_UNSEEN.store(true, std::sync::atomic::Ordering::Relaxed);
                    let _ = slint::invoke_from_event_loop(|| {
                        if let Some(ui) = NOTICE_WINDOW.with_borrow(slint::Weak::upgrade) {
                            ui.set_db_damage_pending(true);
                        }
                    });
                }
            });
        });
    }
    let weak = ui.as_weak();
    ui.on_db_damage_seen(move || {
        DB_DAMAGE_UNSEEN.store(false, std::sync::atomic::Ordering::Relaxed);
        if let Some(ui) = weak.upgrade() {
            ui.set_db_damage_pending(false);
        }
    });

    let next = refresh(&ui, &state.borrow(), meditate_core::time::boot_time_now());
    arm_ring(&ui, &state, next);
    ui
}

// Android entry point. android-activity calls this after JNI init;
// `slint::android::init` hooks the activity into Slint's event loop.
// `set_disable_hover` mirrors the canonical Slint Material template —
// hover effects synthesised from touch events look wrong on a
// touchscreen, so we turn them off.
#[unsafe(no_mangle)]
fn android_main(android_app: slint::android::AndroidApp) {
    // `./build.sh android --debug --mcp` bakes in a port for Slint's MCP
    // server: an APK never sees the environment it was built in. Slint
    // reads SLINT_MCP_PORT when its Android init runs below.
    if let Some(port) = option_env!("MEDITATE_MCP_PORT") {
        // SAFETY: first statement of android_main, before this app starts
        // any thread that reads the environment.
        unsafe { std::env::set_var("SLINT_MCP_PORT", port) };
    }
    // Publish the AndroidApp before slint::android::init consumes
    // it: the AppState transition closures reach the JNI bridges
    // through it later. `set_` (not OnceLock) because android_main
    // re-runs on every NativeActivity recreate within a surviving
    // process — each run must replace the handle or the JNI
    // bridges keep targeting the destroyed activity.
    set_android_app(android_app.clone());
    let startup = open_database(&android_app);
    // Undo a raised alarm or media volume left behind if the app died
    // mid-bell (the device's steps are read at the first bell).
    {
        let app = &android_app;
        // Before anything Kotlin may call back into Rust.
        crate::jni_call::register_natives(app);
        audio::recover_alarm_volume(app);
        // No session survives a new screen; one recreated mid-session
        // left its service, notification, wake lock and track running.
        service::stop_leftover(app);
        guided::stop(app);
        audio::stop(app);
    }
    // Sync whenever the app comes to the foreground — Android reports
    // a resume at launch too, so this is also the launch sync. Mirrors
    // GTK syncing on every activation (`application.rs` activate).
    // It also tracks foreground / background for the "Meditation
    // complete" notification (posted only in the background), and
    // coming back withdraws a stale one.
    slint::android::init_with_event_listener(android_app, |event| {
        use slint::android::android_activity::{MainEvent, PollEvent};
        match event {
            PollEvent::Main(MainEvent::Resume { .. }) => {
                APP_IN_FOREGROUND.store(true, std::sync::atomic::Ordering::Relaxed);
                // Every drop file is written by a picker or receiver that
                // brings the app back: a lost "drop" event can't strand one.
                DROPS_DUE.store(true, std::sync::atomic::Ordering::Relaxed);
                // `self::`: the `android_app` parameter shadows it here.
                if let Some(app) = self::android_app() {
                    service::clear_complete(app);
                }
                trigger_sync("app resume");
            }
            PollEvent::Main(MainEvent::Pause) => {
                APP_IN_FOREGROUND.store(false, std::sync::atomic::Ordering::Relaxed);
                // A session can't start its service from the background.
                cancel_opening();
                // Android may kill the app in the background: a pending
                // Undo is final now, or a delete would never happen.
                if let Some(ui) = NOTICE_WINDOW.with_borrow(slint::Weak::upgrade) {
                    finish_notice(&ui);
                }
            }
            _ => {}
        }
    })
    .unwrap();
    // Translation selection happens at the top of build_ui (via
    // the android_app() accessor set above) — it must precede
    // every Rust-composed string (preset subtitles, bell
    // summaries) those setup passes populate.
    let ui = build_ui(startup);
    // Seed the widget projection once at startup so a widget added
    // while the app was dead still renders the current starred set
    // on first pull (it no-ops when no widget is installed). Sits
    // after build_ui (= after translation select) so the subtitles
    // come out in the user's language.
    refresh_widget(&ui);
    MaterialWindowAdapter::get(&ui).set_disable_hover(true);
    // The launch sync (SY-4) comes from the first resume event, see
    // the init listener above; trigger_sync skips it when no
    // account is set up.
    ui.run().unwrap();
}

/// The database this process opened once (`open_database`); a failed
/// open is tried again on the next screen. rusqlite's Connection is
/// !Sync, so the Mutex is needed for a process-wide handle.
static DATABASE: OnceLock<std::sync::Mutex<meditate_core::Database>> = OnceLock::new();

/// The stored sync password for the typed account (`Err` without the app).
fn stored_password(url: &str, username: &str) -> Result<Option<String>, meditate_core::sync::credentials::KeyringError> {
    let app = android_app().ok_or_else(|| meditate_core::sync::credentials::KeyringError::Failed("no app".into()))?;
    Ok(keychain::read_password(app, url.trim(), username.trim()))
}

/// What Save and Test say when the sync settings can't be used.
fn sync_settings_error_text(ui: &MainWindow, e: meditate_core::sync::credentials::SyncSettingsError) -> slint::SharedString {
    use meditate_core::sync::credentials::SyncSettingsError as E;
    let tr = ui.global::<Tr>();
    match e {
        E::EmptyUrl | E::EmptyUsername => tr.invoke_enter_url_and_username(),
        E::InsecureUrl => tr.invoke_url_must_be_https(),
        E::NoPassword => tr.invoke_enter_a_password(),
        E::KeyringFailed | E::NoKeyring => tr.invoke_keystore_read_failed(),
    }
}

/// The open database, locked until the returned guard drops. None
/// when it failed to open or the lock is poisoned. Never call it
/// while holding the guard: the Mutex isn't re-entrant.
fn lock_db() -> Option<std::sync::MutexGuard<'static, meditate_core::Database>> {
    DATABASE.get()?.lock().ok()
}

/// The loaded Log session with local id `id`.
fn loaded_session(id: i64) -> Option<meditate_core::db::Session> {
    LOG_LOADED.with_borrow(|loaded| loaded.iter().find(|(id_, _)| *id_ == id).map(|(_, s)| s.clone()))
}

// The snackbar and its one pending Undo live here, so any handler can
// show a notice and the one it replaces is always committed.
thread_local! {
    static NOTICE: RefCell<app::Notice> = RefCell::new(app::Notice::default());
    /// The last mode and Guided file were read back at startup: only
    /// then may a shown mode or selection overwrite them.
    static CHOICE_RESTORED: Cell<bool> = const { Cell::new(false) };
    /// A Setup read failed: the Timer tab loads again when shown.
    static SETUP_DIRTY: Cell<bool> = const { Cell::new(false) };
    /// Hides the snackbar, committing its Undo, when it times out.
    static NOTICE_TIMER: slint::Timer = slint::Timer::default();
    /// The language this process started in (`None`: System).
    static STARTED_LANGUAGE: Cell<Option<&'static str>> = const { Cell::new(None) };
    /// The Language row as stored, for a failed pick to spring back to.
    static LANGUAGE_SHOWN: Cell<i32> = const { Cell::new(0) };
    /// The current window: the notice shows on it (`finish_notice` on
    /// Pause), and the file check's answer.
    static NOTICE_WINDOW: RefCell<slint::Weak<MainWindow>> = RefCell::default();
    /// The Log feed's loaded rows.
    static LOG_LOADED: RefCell<Vec<(i64, meditate_core::db::Session)>> = const { RefCell::new(Vec::new()) };
    /// Log rows deleted but still in their Undo window (hidden from
    /// the feed, still in the database). Mirrors GTK's `pending_deletes`.
    static LOG_PENDING_DELETES: RefCell<Vec<(i64, meditate_core::db::Session)>> = const { RefCell::new(Vec::new()) };
}

thread_local! {
    /// A read file waiting for the user's word on its unreadable lines.
    static PENDING_IMPORT: RefCell<Option<meditate_core::data_io::ParsedImport>> = const { RefCell::new(None) };
}

/// Write a read file: all of it, or on an error nothing, then say
/// which and show the new sessions.
fn write_import(ui: &MainWindow, parsed: &meditate_core::data_io::ParsedImport) {
    match lock_db().map(|db| meditate_core::data_io::import_parsed(&db, parsed)) {
        Some(Ok(n)) => {
            meditate_core::log("data.import", &format!("imported {n}"));
            reset_log_feed(ui);
            refresh_stats(ui);
            refresh_widget(ui);
            show_notice(ui, ui.global::<Tr>().invoke_imported_n(n as i32), None, 4);
        }
        failed => {
            meditate_core::log("data.import", &format!("FAILED: {:?}", failed.map(|r| r.err())));
            show_failure(ui, ui.global::<Tr>().invoke_save_failed());
        }
    }
}

fn import_question_text(ui: &MainWindow, question: &meditate_core::data_io::ImportQuestion) -> String {
    use meditate_core::data_io::{ImportSentence, Unreadable};
    let tr = ui.global::<Tr>();
    let sentences: Vec<String> = question
        .sentences()
        .into_iter()
        .map(|sentence| match sentence {
            ImportSentence::Line { line, what: Unreadable::StartTime } => tr.invoke_import_line_start(line as i32),
            ImportSentence::Line { line, what: Unreadable::Duration } => tr.invoke_import_line_duration(line as i32),
            ImportSentence::More(n) => tr.invoke_import_more(n as i32),
            ImportSentence::NothingImportable => tr.invoke_import_nothing(),
        }.into())
        .collect();
    sentences.join(" ")
}

/// Make an Undo that can no longer be taken final.
/// False when the commit failed and says so.
fn commit_undo(ui: &MainWindow, undo: app::PendingUndo) -> bool {
    match undo {
        app::PendingUndo::LogDeletes => return commit_pending_deletes(ui),
        // The file was kept for Undo; GTK removes it when its toast goes.
        app::PendingUndo::GuidedDelete(file) => meditate_core::guided::drop_deleted(&file),
        _ => {}
    }
    true
}

/// #191: a setting that failed to save says so, and the page shows
/// the saved value again on the next turn (a control is mid-change
/// inside its handler).
/// The value read, or `None` after saying "Save failed" as
/// `setting_saved` does: a read a write would start from.
fn read_or_say<T, E: std::fmt::Debug>(ui: &MainWindow, tag: &str, res: Option<Result<T, E>>) -> Option<T> {
    match res {
        Some(Ok(v)) => Some(v),
        failed => {
            setting_saved(ui, tag, failed);
            None
        }
    }
}

fn setting_saved<T, E: std::fmt::Debug>(ui: &MainWindow, tag: &str, res: Option<Result<T, E>>) -> bool {
    if write_ok(ui, tag, res) {
        return true;
    }
    let weak = ui.as_weak();
    slint::Timer::single_shot(Duration::ZERO, move || {
        if let Some(ui) = weak.upgrade() {
            reload_setup(&ui);
        }
    });
    false
}

/// Show every Setup value and the accent as saved.
fn reload_setup(ui: &MainWindow) {
    // This reload answers every failed read so far (Setup and
    // Preferences); a failure sets it again.
    SETUP_DIRTY.set(false);
    load_setup_for_mode(ui, setup_session_mode(ui));
    refresh_bell_rows(ui);
    refresh_preset_list(ui, setup_session_mode(ui));
    ui.set_prefs_accent(theme::accent_ring(&stored_accent(), ui.get_accent_has_system()) as i32);
    load_prefs(ui);
    void_controls_follow();
}

/// Preferences' stored switches and the daily goal.
fn load_prefs(ui: &MainWindow) {
    let goal = setup_read(ui, "goal.read", meditate_core::goal::daily_goal_mins_from_db);
    if let Some(goal) = goal {
        ui.set_prefs_goal_mins(goal as i32);
    }
    ui.set_prefs_goal_readable(goal.is_some());
    ui.set_prefs_bells_as_alarm(bells_as_alarm());
    load_lead_in(ui);
    ui.set_prefs_void_controls(void_controls());
    load_black_session(ui);
    let language = setup_read(ui, "language.read", meditate_core::settings_keys::language_from_db);
    if let Some(code) = language {
        LANGUAGE_SHOWN.set(meditate_core::settings_keys::language_row(code) as i32);
        ui.set_language_index(LANGUAGE_SHOWN.get());
        ui.set_restart_needed(meditate_core::settings_keys::restart_needed(code, STARTED_LANGUAGE.get()));
    }
    ui.set_language_readable(language.is_some());
}

/// Did the write go through? A failed one is logged and shown, so a
/// create, edit or Undo never just vanishes (#4).
fn write_ok<T, E: std::fmt::Debug>(ui: &MainWindow, tag: &str, res: Option<Result<T, E>>) -> bool {
    landed(ui, tag, res, ui.global::<Tr>().invoke_save_failed())
}

/// The same for a delete: "Delete failed".
fn delete_ok<T, E: std::fmt::Debug>(ui: &MainWindow, tag: &str, res: Option<Result<T, E>>) -> bool {
    landed(ui, tag, res, ui.global::<Tr>().invoke_delete_failed())
}

fn landed<T, E: std::fmt::Debug>(ui: &MainWindow, tag: &str, res: Option<Result<T, E>>, failed: slint::SharedString) -> bool {
    let err = match res {
        Some(Ok(_)) => return true,
        Some(Err(e)) => format!("{e:?}"),
        None => "database unavailable".to_string(),
    };
    meditate_core::log(tag, &format!("FAILED: {err}"));
    show_failure(ui, failed);
    false
}

fn session_save_failed_text(
    ui: &MainWindow,
    kind: meditate_core::format::SessionSaveFailureKind,
) -> slint::SharedString {
    use meditate_core::format::SessionSaveFailureKind;
    let tr = ui.global::<Tr>();
    match kind {
        SessionSaveFailureKind::StorageError => tr.invoke_save_failed_storage(),
        SessionSaveFailureKind::DbUnopened => tr.invoke_save_failed_unavailable(),
    }
}

/// How long a failure shows: it also says what to do.
const FAILURE_SECS: u64 = 6;

/// A failure in the snackbar, at once.
fn show_failure(ui: &MainWindow, text: slint::SharedString) {
    show_notice(ui, text, None, FAILURE_SECS);
}

/// Show `text` in the snackbar for `secs`, with Undo when `undo` is
/// set. The Undo it replaces is committed, and so is its own when it
/// times out.
fn show_notice(
    ui: &MainWindow,
    text: slint::SharedString,
    undo: Option<app::PendingUndo>,
    secs: u64,
) {
    let action = if undo.is_some() { ui.global::<Tr>().invoke_undo() } else { Default::default() };
    NOTICE_ACTION.set(None);
    if let Some(old) = NOTICE.with_borrow_mut(|n| n.show(undo)) {
        commit_undo(ui, old);
    }
    ui.set_snackbar_text(text);
    ui.set_snackbar_action(action);
    ui.set_snackbar_visible(true);
    let weak = ui.as_weak();
    NOTICE_WINDOW.set(weak.clone());
    NOTICE_TIMER.with(|t| {
        t.start(slint::TimerMode::SingleShot, Duration::from_secs(secs), move || {
            if let Some(ui) = weak.upgrade() {
                finish_notice(&ui);
            }
        })
    });
}

/// "File not found in the local folder" with Refresh, which walks
/// the folder as the page's refresh button does.
fn show_file_missing(ui: &MainWindow) {
    let tr = ui.global::<Tr>();
    show_failure_with(ui, tr.invoke_file_not_found(), tr.invoke_refresh(), |ui| ui.invoke_local_refresh());
}

/// A failure with a button other than Undo: `label`, `act` on its tap.
fn show_failure_with(ui: &MainWindow, text: slint::SharedString, label: slint::SharedString, act: fn(&MainWindow)) {
    show_failure(ui, text);
    ui.set_snackbar_action(label);
    NOTICE_ACTION.set(Some(act));
}

thread_local! {
    /// What the button of a `show_failure_with` notice does.
    static NOTICE_ACTION: Cell<Option<fn(&MainWindow)>> = const { Cell::new(None) };
    /// Texts waiting for a free snackbar: one of each at a time.
    static QUEUED_NOTICES: RefCell<Vec<slint::SharedString>> = RefCell::default();
}

/// Show `text` once no other notice is on screen. A commit runs
/// while a notice is being replaced or hidden, so showing its failure
/// at once would take the newer notice's Undo away. False when the
/// same text is already waiting.
fn show_notice_when_free(text: slint::SharedString, secs: u64) -> bool {
    if QUEUED_NOTICES.with_borrow(|q| q.contains(&text)) {
        return false;
    }
    QUEUED_NOTICES.with_borrow_mut(|q| q.push(text.clone()));
    wait_until_free(text, Duration::ZERO, secs);
    true
}

fn wait_until_free(text: slint::SharedString, after: Duration, secs: u64) {
    slint::Timer::single_shot(after, move || {
        // The current window: a screen rebuild doesn't drop the notice.
        let ui = NOTICE_WINDOW.with_borrow(slint::Weak::upgrade);
        if ui.as_ref().is_some_and(|ui| ui.get_snackbar_visible()) {
            return wait_until_free(text, Duration::from_secs(1), secs);
        }
        QUEUED_NOTICES.with_borrow_mut(|q| q.retain(|t| *t != text));
        if let Some(ui) = ui {
            show_notice(&ui, text, None, secs);
        }
    });
}

/// Commit the pending Undo and hide the snackbar; false when the
/// commit failed and says so.
fn finish_notice(ui: &MainWindow) -> bool {
    NOTICE_TIMER.with(slint::Timer::stop);
    let committed = NOTICE.with_borrow_mut(app::Notice::take).is_none_or(|undo| commit_undo(ui, undo));
    ui.set_snackbar_visible(false);
    committed
}

// Preview state lives here, not in `build_ui`, so `stop_all_previews`
// reaches every kind from any path (widget start, Back, Start).
thread_local! {
    /// The bell chooser's preview: one sound at a time; tapping the
    /// playing row stops it, another row switches.
    static BELL_PREVIEW: RefCell<PreviewToggle> = RefCell::new(PreviewToggle::new());
    /// The pattern chooser's preview, same protocol, on the haptics.
    static PATTERN_PREVIEW: RefCell<PreviewToggle> = RefCell::new(PreviewToggle::new());
    /// The vibration editor's preview of its unsaved pattern.
    static EDITOR_PREVIEW: RefCell<PreviewToggle> = RefCell::new(PreviewToggle::new());
    /// The Volume row's bell: each release rings it again.
    static VOLUME_PREVIEW: RefCell<PreviewToggle> = RefCell::new(PreviewToggle::new());
}

/// The Play/Stop previews: the bell chooser's sounds, the pattern
/// chooser's patterns, the vibration editor's unsaved one, and the bell a
/// Volume row rings (its slot, at its level).
#[derive(Clone, Copy)]
enum PreviewKind {
    Bell,
    Pattern,
    Editor,
    Volume(VolumeSlot, meditate_core::bell_volume::BellVolume),
}

impl PreviewKind {
    fn all() -> [Self; 4] {
        [Self::Bell, Self::Pattern, Self::Editor, Self::volume()]
    }

    /// The Volume row's kind for a stop, whose slot and level don't matter.
    fn volume() -> Self {
        Self::Volume(VolumeSlot::None, Default::default())
    }

    fn toggle(self) -> &'static std::thread::LocalKey<RefCell<PreviewToggle>> {
        match self {
            Self::Bell => &BELL_PREVIEW,
            Self::Pattern => &PATTERN_PREVIEW,
            Self::Editor => &EDITOR_PREVIEW,
            Self::Volume(..) => &VOLUME_PREVIEW,
        }
    }

    /// Show `id` as the one playing; "" shows Play everywhere.
    fn show(self, ui: &MainWindow, id: &str) {
        match self {
            Self::Bell => ui.set_bell_preview_uuid(id.into()),
            Self::Pattern => ui.set_pattern_preview_uuid(id.into()),
            Self::Editor => ui.set_ve_previewing(!id.is_empty()),
            Self::Volume(slot, _) => ui.set_volume_previewing(if id.is_empty() { VolumeSlot::None } else { slot }),
        }
    }

    /// Vibrates rather than sounds: the kinds on one output cut each other.
    fn on_motor(self) -> bool {
        matches!(self, Self::Pattern | Self::Editor)
    }

    fn silence(self, app: &slint::android::AndroidApp) {
        if self.on_motor() { haptics::cancel(app) } else { audio::stop(app) }
    }

    /// Start `id`, cutting off what played on its output; its length in
    /// ms. When nothing plays, why, in words that fit the cause (#556):
    /// `Err(None)` when a failed read has said so already.
    fn play(self, ui: &MainWindow, app: &slint::android::AndroidApp, id: &str) -> Result<i64, Option<slint::SharedString>> {
        let tr = ui.global::<Tr>();
        let sound = |volume, slot: Option<BellSlot>| {
            audio::stop(app);
            // A breath sound plays at its phase's stored length; a failed read said so.
            let breath = match slot {
                Some(slot) => db_read(ui, "sound.preview", |db| meditate_core::breath_sound::preview_phase(db, slot)).ok_or(None)?,
                None => None,
            };
            let ms = audio::play(app, &bell_sound_path(id, breath), &bell_levels(volume), &lead_in());
            if ms > 0 { Ok(ms) } else { Err(Some(tr.invoke_playback_failed())) }
        };
        let motor = |shape: meditate_core::vibration::Shape| {
            if shape.plays_nothing() {
                return Err(Some(tr.invoke_pattern_plays_nothing()));
            }
            match vibrate_pattern(app, shape) {
                0 => Err(Some(tr.invoke_cant_vibrate())),
                ms => Ok(i64::from(ms)),
            }
        };
        match self {
            // At the volume of the bell being chosen for.
            Self::Bell => sound(chooser_bell_volume(ui), BELL_CHOOSER_TARGET.get().sound_slot()),
            Self::Volume(slot, volume) => sound(volume, bell_slot(slot, meditate_core::SessionMode::BoxBreath)),
            Self::Pattern => match db_read(ui, "pattern.preview", |db| meditate_core::db::find_vibration_pattern_by_uuid_from_db(db, id)) {
                None => Err(None),
                // Deleted by a sync since the list showed it.
                Some(None) => Err(Some(tr.invoke_pattern_plays_nothing())),
                Some(Some(p)) => motor(p.shape()),
            },
            Self::Editor => ve_with_shape(ui, motor),
        }
    }

    /// Run `done` once a preview of `ms` has ended. A sound is asked
    /// (headphones may cut it short); a vibration has no "done" signal,
    /// so it ends after its length.
    fn when_ends(self, ms: i64, done: impl FnOnce() + 'static) {
        if self.on_motor() {
            slint::Timer::single_shot(Duration::from_millis(ms as u64), done);
        } else {
            when_preview_ends(ms, done);
        }
    }
}

/// A Play/Stop tap on `id`: stops what plays on its output, starts `id`
/// unless it was the one playing, and shows Play again when it ends.
/// Nothing to play says why (`PreviewKind::play`) instead of a silent Stop.
fn toggle_preview(ui: &MainWindow, kind: PreviewKind, id: &str) {
    let Some(app) = android_app() else { return };
    match kind.toggle().with_borrow_mut(|p| p.request(id)) {
        PreviewAction::StopAndStart { id, generation } => {
            for other in PreviewKind::all() {
                if other.on_motor() == kind.on_motor() && std::mem::discriminant(&other) != std::mem::discriminant(&kind) {
                    stop_preview(ui, other, None);
                }
            }
            let ms = match kind.play(ui, app, &id) {
                Ok(ms) => ms,
                Err(why) => {
                    stop_preview(ui, kind, None);
                    if let Some(why) = why {
                        show_failure(ui, why);
                    }
                    return;
                }
            };
            kind.show(ui, &id);
            let weak = ui.as_weak();
            kind.when_ends(ms, move || {
                // Not if the user stopped it or started another since.
                if kind.toggle().with_borrow_mut(|p| p.timer_should_revert(generation))
                    && let Some(ui) = weak.upgrade() {
                    kind.show(&ui, "");
                }
            });
        }
        PreviewAction::StopOnly => {
            kind.silence(app);
            kind.show(ui, "");
        }
        PreviewAction::NoOp => {}
    }
}

/// Stop `kind`'s preview if one plays, or with `only`, only while that
/// one plays: a deleted item stops its own preview, never another's.
fn stop_preview(ui: &MainWindow, kind: PreviewKind, only: Option<&str>) {
    let action = kind.toggle().with_borrow_mut(|p| match only {
        Some(id) => p.stop_if(id),
        None => p.stop(),
    });
    if action == PreviewAction::StopOnly {
        if let Some(app) = android_app() {
            kind.silence(app);
        }
        kind.show(ui, "");
    }
}

/// Buzz a pattern's shape from its start, cutting off any buzz before
/// it; its length in ms, 0 when it has nothing to buzz.
fn vibrate_pattern(app: &slint::android::AndroidApp, shape: meditate_core::vibration::Shape) -> u32 {
    haptics::cancel(app);
    // Nothing to buzz (no points), or the phone didn't (no vibrator).
    if !haptics::vibrate_waveform(app, &meditate_core::vibration::build_master_envelope(shape, meditate_core::vibration::MotorProfile::Plain), !bells_as_alarm()) {
        return 0;
    }
    shape.duration_ms
}

/// The vibration editor's Duration and Points as core opens a pattern:
/// the length in tenths as Duration takes it, both fields reaching the
/// stored length and points.
fn ve_open(ui: &MainWindow, start: &meditate_core::vibration::EditorStart) {
    let tenths = start.duration_ms / 100;
    ui.set_ve_duration_min((start.min_ms / 100) as i32);
    ui.set_ve_duration_max((start.max_ms / 100) as i32);
    ui.set_ve_points_min(start.points_min as i32);
    ui.set_ve_points_max(start.points_max as i32);
    ui.set_ve_duration_tenths(tenths as i32);
    ui.set_ve_points(start.intensities.len() as i32);
}

/// The vibration editor's chip index (0 Bar, 1 Line, GTK's order) to
/// and from the stored kind.
fn ve_kind_index(k: meditate_core::db::ChartKind) -> i32 {
    match k {
        meditate_core::db::ChartKind::Bar => 0,
        meditate_core::db::ChartKind::Line => 1,
    }
}
fn ve_kind(ui: &MainWindow) -> meditate_core::db::ChartKind {
    if ui.get_ve_chart_kind() == 0 { meditate_core::db::ChartKind::Bar } else { meditate_core::db::ChartKind::Line }
}

/// Run `f` with the vibration editor's pattern as it stands, for
/// Preview and Save.
fn ve_with_shape<R>(ui: &MainWindow, f: impl FnOnce(meditate_core::vibration::Shape) -> R) -> R {
    use slint::Model;
    let points: Vec<f32> = ui.get_ve_intensities().iter().collect();
    let duration_ms = ui.get_ve_duration_tenths().max(0) as u32 * 100;
    f(meditate_core::vibration::Shape { duration_ms, intensities: &points, chart_kind: ve_kind(ui) })
}

/// Stop the Manage Files preview, if one plays; its row shows Play.
fn stop_guided_preview(ui: &MainWindow) {
    if ui.get_guided_manage_preview_uuid().is_empty() {
        return;
    }
    if let Some(app) = android_app() {
        guided::stop(app);
    }
    ui.set_guided_manage_preview_uuid("".into());
}

/// Stop every preview of `id`, a sound or pattern being deleted; one of
/// another id plays on.
fn stop_previews_of(ui: &MainWindow, id: &str) {
    for kind in PreviewKind::all() {
        stop_preview(ui, kind, Some(id));
    }
}

/// Stop every preview that may be playing (bell, pattern, editor,
/// Volume row, guided file) and reset its Play/Stop state. A session
/// start and every page close call this, so no preview outlives its
/// page or plays into a session.
fn stop_all_previews(ui: &MainWindow) {
    for kind in PreviewKind::all() {
        stop_preview(ui, kind, None);
    }
    stop_guided_preview(ui);
}

/// A bell's levels at `volume`, as media or, with "Play Bells as
/// Alarm" on, as an alarm; read as each bell starts.
fn bell_levels(volume: meditate_core::bell_volume::BellVolume) -> alarm_volume::Levels {
    // The device's steps (about 40 system calls), read at the first
    // bell or preview instead of before the first frame.
    static CURVES: std::sync::Once = std::sync::Once::new();
    CURVES.call_once(|| {
        if let Some(app) = android_app() {
            alarm_volume::set_curve(audio::alarm_steps(app));
            alarm_volume::set_media_curve(audio::media_steps(app));
            alarm_volume::set_headphone_curve(audio::headphone_steps(app));
        }
    });
    alarm_volume::levels(volume, !bells_as_alarm())
}

/// The wake-up lead-in's samples while it is on in Preferences, else
/// none; read as each bell starts, built once per length.
fn lead_in() -> Rc<Vec<i16>> {
    thread_local! { static LAST: RefCell<(u32, Rc<Vec<i16>>)> = RefCell::default(); }
    let ms = lock_db().and_then(|db| meditate_core::settings_keys::bluetooth_wake_lead_in(&db).ok().flatten());
    let Some(ms) = ms else { return Rc::default() };
    LAST.with_borrow_mut(|(at, samples)| {
        if *at != ms {
            *samples = Rc::new(meditate_core::lead_in::samples(ms, meditate_core::lead_in::RATE));
            *at = ms;
        }
        samples.clone()
    })
}

/// Show the stored lead-in switch and length in Preferences.
fn load_lead_in(ui: &MainWindow) {
    let read = setup_read(ui, "prefs.lead_in", |db| {
        Ok((meditate_core::settings_keys::bluetooth_wake_lead_in_from_db(db)?, meditate_core::settings_keys::bluetooth_wake_lead_in_ms_from_db(db)?))
    });
    // Unreadable: the rows can't be changed (a step would store a stand-in).
    ui.set_prefs_lead_in_readable(read.is_some());
    let Some((on, ms)) = read else {
        return;
    };
    ui.set_prefs_lead_in_on(on);
    ui.set_prefs_lead_in_hundredths((ms / 10) as i32);
}

/// Void-Controls in Preferences; off without a database.
fn void_controls() -> bool {
    lock_db().is_some_and(|db| meditate_core::settings_keys::void_controls_from_db(&db).unwrap_or(false))
}

/// The black session screen switch (#27). A failed read is said, keeps
/// what was shown, and the switch can't be changed until a read works
/// (a tap would store a value that was never read).
fn load_black_session(ui: &MainWindow) {
    let black = setup_read(ui, "prefs.black_session", meditate_core::settings_keys::black_session_screen_from_db);
    ui.set_prefs_black_session_readable(black.is_some());
    if let Some(black) = black {
        ui.set_prefs_black_session(black);
    }
}

/// The stored Void-Controls value to a live session's service.
fn void_controls_follow() {
    if let Some(app) = android_app() {
        service::set_void_controls(app, void_controls());
    }
}

/// "Play Bells as Alarm" in Preferences; off without a database.
fn bells_as_alarm() -> bool {
    lock_db().is_some_and(|db| meditate_core::settings_keys::bells_as_alarm_from_db(&db).unwrap_or(false))
}

/// Play `sound` at `volume` for the Volume row `slot`, showing its
/// Stop pill until the bell ends. Each release rings again: a restart,
/// never the toggle's Stop.
fn play_volume_preview(ui: &MainWindow, slot: VolumeSlot, sound: &str, volume: meditate_core::bell_volume::BellVolume) {
    stop_volume_preview(ui);
    toggle_preview(ui, PreviewKind::Volume(slot, volume), sound);
}

/// Run `done` once the preview has ended: on its own, or cut short by
/// the player (headphones plugged in or pulled). Asked every 250 ms
/// until it stops, also past its length (a lead-in that ran late); the
/// sound's `left_ms` bounds it only when the player can't be asked.
fn when_preview_ends(left_ms: i64, done: impl FnOnce() + 'static) {
    const POLL_MS: i64 = 250;
    let wait = if left_ms > 0 { left_ms.min(POLL_MS) } else { POLL_MS };
    slint::Timer::single_shot(Duration::from_millis(wait as u64), move || {
        let left = left_ms - wait;
        match android_app().and_then(audio::preview_playing) {
            Some(true) => when_preview_ends(left, done),
            None if left > 0 => when_preview_ends(left, done),
            _ => done(),
        }
    });
}

/// The volume of the bell the sound chooser is open for: a Setup
/// bell's stored one, the editor's staged one.
fn chooser_bell_volume(ui: &MainWindow) -> meditate_core::bell_volume::BellVolume {
    // Unreadable (said): the preview plays at the middle level.
    chooser_cue(ui, BELL_CHOOSER_TARGET.get()).map_or_else(Default::default, |(_, _, volume)| volume)
}

/// The Setup bell a volume row edits; `mode` is Setup's mode, whose end
/// bell `End` means. `None` for the bell editor (it stages the volume and
/// saves it with the bell) and the lead-in test.
fn bell_slot(slot: VolumeSlot, mode: meditate_core::SessionMode) -> Option<BellSlot> {
    match slot {
        VolumeSlot::Start => Some(BellSlot::Starting),
        VolumeSlot::End => Some(BellSlot::End(mode)),
        VolumeSlot::Inhale | VolumeSlot::HoldIn | VolumeSlot::Exhale | VolumeSlot::HoldOut => {
            meditate_core::breath::Phase::all().iter().copied().find(|&p| phase_slot(p) == slot).map(BellSlot::BoxBreathCue)
        }
        VolumeSlot::Interval | VolumeSlot::LeadInTest | VolumeSlot::None => None,
    }
}

/// Stop a Volume-row preview if one is ringing.
fn stop_volume_preview(ui: &MainWindow) {
    stop_preview(ui, PreviewKind::volume(), None);
}

/// The file check found damage and its dialog wasn't closed yet.
static DB_DAMAGE_UNSEEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// What this process's start found, for `build_ui` to say once.
#[derive(Default)]
struct Startup {
    /// The session a crash left, now in the Log (the Undo snackbar).
    recovered: Option<meditate_core::db::FinalizedSession>,
    notices: Vec<meditate_core::startup::StartupNotice>,
    /// The database file to check beside the running app.
    check: Option<std::path::PathBuf>,
    /// Why the database didn't open (the failure page).
    failure: Option<meditate_core::format::DbOpenFailureKey>,
}

/// Open the database through core's startup, once per process: a
/// screen rebuild runs `android_main` again and finds it open, and
/// only saves the session the lost screen held. The file layout
/// matches GTK's (`<data>/meditate/{diagnostics.log,meditate.db}`).
fn open_database(android_app: &slint::android::AndroidApp) -> Startup {
    if let Some(db) = DATABASE.get() {
        let mut notices = Vec::new();
        let recovered = db.lock().ok().and_then(|db| meditate_core::startup::rescue(&db, &mut notices));
        return Startup { recovered, notices, ..Startup::default() };
    }
    let failed = |key| Startup { failure: Some(key), ..Startup::default() };
    let Some(dir) = android_app.internal_data_path().map(|root| root.join("meditate")) else {
        // Never in normal use: a wholly broken android-activity wiring.
        eprintln!("db.open FAILED: internal_data_path unavailable");
        return failed(meditate_core::format::DbOpenFailureKey::Other);
    };
    // The diag log first, so the open's lines have a place to land.
    meditate_core::diag::init(&dir);
    crate::app::remove_old_picked_copies(&dir);
    let extracted = sounds::extract(&dir);
    let db_path = dir.join("meditate.db");
    let sounds_dir = dir.join("sounds");
    let opened = meditate_core::startup::open_for_app(
        &db_path,
        |file| sounds_dir.join(file).to_string_lossy().into_owned(),
        extracted,
        &sounds_dir,
        &dir.join("guided"),
    );
    match opened {
        Ok(opened) => {
            let _ = DATABASE.set(std::sync::Mutex::new(opened.db));
            Startup { recovered: opened.recovered, notices: opened.notices, check: Some(db_path), failure: None }
        }
        Err(key) => failed(key),
    }
}
