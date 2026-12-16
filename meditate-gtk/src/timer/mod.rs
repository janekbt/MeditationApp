mod bell_rows;
mod imp;

pub use imp::RunningControls;
pub(crate) use bell_rows::BellRows;
pub(crate) use imp::show_no_vibration_note;
pub(crate) use imp::setup_read;

use gtk::glib;
use gtk::glib::prelude::*;
use gtk::glib::subclass::prelude::ObjectSubclassIsExt;

glib::wrapper! {
    pub struct TimerView(ObjectSubclass<imp::TimerView>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl TimerView {
    /// Open the mode and Guided file this device had last.
    pub fn restore_last_choice(&self) {
        self.imp().restore_last_choice();
    }

    /// Show Setup as stored, and the streak.
    pub fn load_setup(&self) {
        self.imp().load_setup();
    }

    /// Only the streak chip.
    pub fn refresh_streak_label(&self) {
        self.imp().refresh_streak_label();
    }

    /// Refresh the "Manage Bells" subtitle (count of enabled interval
    /// bells). Called by the window after the user pops back from the
    /// bell-library page so the timer page reflects the new state
    /// without rebuilding everything else.
    pub fn refresh_interval_bells_count(&self) {
        self.imp().refresh_interval_bells_count();
    }

    /// A start bar for a settings page (#20).
    pub fn build_start_bar(&self) -> gtk::Widget {
        self.imp().build_start_bar()
    }

    /// Rebuild the visible starred-preset list from the database.
    /// Called by the chooser pages (P.4c onward) after a preset is
    /// created, updated, deleted, or re-starred so the home-view chip
    /// list converges without the user having to leave + return.
    pub fn rebuild_starred_presets_list(&self) {
        self.imp().rebuild_starred_presets_list();
    }

    /// Returns the current display time in seconds.
    pub fn current_display_secs(&self) -> u64 {
        self.imp().current_display_secs()
    }

    /// The ring and counters when core's quick check changed since `seen`
    /// last saw it; `seen` then holds the new check (`None` without a session).
    pub fn bell_ring_if_changed(
        &self,
        seen: &std::cell::Cell<Option<meditate_core::session::RingKey>>,
    ) -> Option<meditate_core::session::BellRing> {
        self.imp().bell_ring_if_changed(seen)
    }

    /// Store a reference to the running-page time label so tick updates it.
    pub fn set_running_label(&self, label: gtk::Label) {
        self.imp().set_running_label(label);
    }

    /// Hand over the running page's end controls; TimerView sets
    /// what they show from core's button set.
    pub fn set_running_controls(&self, controls: RunningControls) {
        self.imp().set_running_controls(controls);
    }

    /// One of the two row buttons (0 left, 1 right) was clicked.
    pub fn end_button_clicked(&self, index: usize) {
        self.imp().end_button_clicked(index);
    }

    /// The running page's Discard button.
    pub fn discard(&self) {
        self.imp().on_discard();
    }

    /// Called by the window when the running page's Pause button is pressed.
    pub fn pause(&self) {
        self.imp().on_pause();
    }

    /// A close while Save writes waits for it (true: stop this close).
    pub fn defer_close(&self) -> bool {
        self.imp().defer_close()
    }

    /// Rewrite the crash backup with the time so far, for a window close.
    pub fn save_snapshot_now(&self) {
        self.imp().save_snapshot_now();
    }

    /// The play key: Start, Pause or Resume, as core says; nothing in
    /// overtime or after the end.
    pub fn toggle_playback(&self) {
        self.imp().toggle_playback();
    }

    /// Connect to the "timer-started" signal (emitted on Start and Resume).
    pub fn connect_timer_started<F: Fn(&Self) + 'static>(&self, f: F) -> glib::SignalHandlerId {
        self.connect_local("timer-started", false, move |values| {
            let obj = values[0].get::<Self>().unwrap();
            f(&obj);
            None
        })
    }

    /// Connect to the "timer-stopped" signal.
    pub fn connect_timer_stopped<F: Fn(&Self) + 'static>(&self, f: F) -> glib::SignalHandlerId {
        self.connect_local("timer-stopped", false, move |values| {
            let obj = values[0].get::<Self>().unwrap();
            f(&obj);
            None
        })
    }

    // ── Box-Breath integration ────────────────────────────────────────
    // Thin wrappers used by window/imp.rs to build the square-frame
    // running page. All read from imp state; no side effects.

    /// The running session's shape, as it started (never the page's copy).
    pub fn session_shape(&self) -> Option<meditate_core::session::SessionShape> {
        self.imp().core_session.borrow().as_ref().map(|s| s.shape().clone())
    }

    pub fn breath_elapsed(&self) -> std::time::Duration {
        self.imp().session_elapsed()
    }

}

thread_local! {
    /// "Meditation Complete" is in the notification list.
    static COMPLETE_SENT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Withdraw "Meditation Complete" if it was sent (#492): the user is back.
pub(crate) fn withdraw_complete(app: &gtk::gio::Application) {
    if COMPLETE_SENT.take() {
        gtk::gio::prelude::ApplicationExt::withdraw_notification(app, "timer-done");
    }
}

#[cfg(test)]
mod tests {
    use adw::prelude::*;
    use gtk::subclass::prelude::ObjectSubclassIsExt;
    use meditate_core::session::UiState;
    use meditate_core::settings_keys as keys;
    use super::imp::SetupBell;
    use crate::db::SessionMode;
    use crate::gtk_test::{button_in, plays_at, running, says, set, setting, settle, started_timer, starting_bell, stored, stored_count, timer_host, timer_host_with, widgets_in};

    /// Whether `page` shows a button `label`.
    fn shows_button(page: &adw::NavigationPage, label: &str) -> bool {
        widgets_in(page).into_iter().filter_map(|w| w.downcast::<gtk::Button>().ok()).any(|b| b.label().as_deref() == Some(label) && b.get_visible())
    }

    /// Start greys by core's rule after every input that changes it
    /// (the hero shows the same inputs), and a Guided file of 0 s
    /// keeps Start on and says it can't play, as on the phone.
    #[test]
    fn an_empty_guided_file_says_playback_failed() {
        crate::gtk_test::run(|| {
            let (_app, window, view) = timer_host_with(|db| db.set_setting(keys::TIMER_SESSION_SECS_KEY, "0").unwrap());
            let imp = view.imp();
            assert!(!imp.start_btn.is_sensitive(), "a Timer at 0:00");
            imp.stopwatch_mode_row.set_active(true);
            assert!(imp.start_btn.is_sensitive(), "Stopwatch");
            imp.stopwatch_mode_row.set_active(false);
            assert!(!imp.start_btn.is_sensitive(), "Stopwatch off again");
            // No file says nothing; a chosen file of 0 s says it can't play.
            imp.mode_toggle_group.set_active_name(Some("guided"));
            imp.on_start();
            assert!(!says(&window, "Couldn't start playback. Check the sound output and that the file still plays, then try again."));
            imp.select_local_pick(crate::guided::GuidedPick::from_open_file("Empty".into(), "/nonexistent/empty.ogg".into(), 0));
            imp.on_start();
            assert!(says(&window, "Couldn't start playback. Check the sound output and that the file still plays, then try again."));
            assert_eq!(imp.ui_state(), UiState::Idle, "nothing started");
        });
    }

    /// Custom Time's hours limit is core's, on both its dialogs (#5).
    #[test]
    fn custom_time_takes_its_hours_limit_from_core() {
        crate::gtk_test::run(|| {
            let (app, window, view) = timer_host();
            view.imp().time_btn.emit_clicked();
            let custom = window.visible_dialog().expect("Custom Time");
            let hours = widgets_in(&custom).into_iter().find_map(|w| w.downcast::<gtk::SpinButton>().ok()).unwrap();
            assert_eq!(hours.adjustment().upper(), 23.0);
            custom.force_close();
            settle();
            let id = crate::gtk_test::add_session(&app, "2025-06-01T08:00:00", 25 * 3600, None, None);
            window.log_view().refresh();
            window.log_view().imp().show_edit_dialog(id);
            let edit = window.visible_dialog().expect("the Log editor");
            let hours = crate::gtk_test::row_in(&edit, "Hours").downcast::<adw::SpinRow>().unwrap();
            assert_eq!(hours.adjustment().upper(), 25.0, "a 25 h session keeps its hours");
            edit.force_close();
        });
    }

    /// Guided gets a Duration from its file's length up, set like
    /// Timer's; a stopwatch greys it out with Auto-Finish.
    #[test]
    fn a_longer_guided_duration_shows_and_starts() {
        crate::gtk_test::run(|| {
            let (_app, window, view) = timer_host();
            let imp = view.imp();
            imp.mode_toggle_group.set_active_name(Some("guided"));
            assert!(!imp.duration_row.is_sensitive() && !imp.time_btn.can_target(), "no file, nothing to set");
            let path = crate::data_dir().join("talk.ogg");
            crate::gtk_test::write_file(&path, b"not audio at all, only some junk bytes");
            imp.select_local_pick(crate::guided::GuidedPick::from_open_file("Talk".into(), path.to_string_lossy().into_owned(), 900));
            assert!(imp.duration_row.is_visible() && imp.duration_row.is_sensitive());
            assert_eq!(imp.duration_value_label.label(), "00:15", "the file's length");
            let set = |h: f64, m: f64| {
                imp.time_btn.emit_clicked();
                let dialog = window.visible_dialog().expect("Duration").downcast::<adw::AlertDialog>().unwrap();
                let spins: Vec<_> = widgets_in(&dialog).into_iter().filter_map(|w| w.downcast::<gtk::SpinButton>().ok()).collect();
                spins[0].set_value(h);
                spins[1].set_value(m);
                dialog.emit_by_name::<()>("response", &[&"set"]);
                dialog.force_close();
                settle();
            };
            set(0.0, 10.0);
            assert_eq!(imp.duration_value_label.label(), "00:15", "never below the file");
            set(0.0, 25.0);
            assert_eq!((imp.duration_value_label.label().as_str(), imp.big_time_label.label().as_str()), ("00:25", "00:25"));
            imp.stopwatch_mode_row.set_active(true);
            assert!(!imp.duration_row.is_sensitive() && !imp.auto_finish_row.is_sensitive() && !imp.end_bell_row.is_sensitive(), "a stopwatch has no end");
            imp.stopwatch_mode_row.set_active(false);
            imp.on_start();
            assert!(crate::gtk_test::pump_until(|| imp.ui_state() != UiState::Idle), "started");
            assert_eq!(imp.current_display_secs(), 1500, "counts down the Duration");
        });
    }

    /// Start and a mode switch close every toast: an Undo left up
    /// would change the running session, or put one mode's settings
    /// into another.
    #[test]
    fn start_and_a_mode_switch_close_every_toast() {
        crate::gtk_test::run(|| {
            let (_app, window, view) = timer_host();
            let imp = view.imp();
            let setup = window.overlay_in_view();
            assert!(crate::db::show_in_view("Up".to_string()));
            assert!(crate::db::shows_toast(&setup, "Up"));
            imp.mode_toggle_group.set_active_name(Some("breathing"));
            assert!(!crate::db::shows_toast(&setup, "Up"), "a mode switch");
            imp.mode_toggle_group.set_active_name(Some("timer"));
            assert!(crate::db::show_in_view("Up".to_string()));
            // Up before Start, which closes it.
            settle();
            imp.on_start();
            assert!(!crate::db::shows_toast(&setup, "Up"), "Start");
        });
    }

    /// Everything `CoreSession::start` returns (the starting bell
    /// without prep) is dispatched at once.
    #[test]
    fn every_start_dispatches_what_core_returns() {
        crate::gtk_test::run(|| {
            let (_app, _window, view) = timer_host_with(|db| starting_bell(db, 30.0));
            let imp = view.imp();
            imp.on_start();
            let bell = crate::sound::slots().starting.expect("the starting bell rings at Start");
            assert!(bell.is_playing() && bell.is_muted(), "and nothing reaches the speakers");
            assert!(plays_at(&bell, 30.0));
        });
    }

    /// Every Setup bell has a Volume row with a slider (issue #1); the
    /// row shows with the Sound row (`bell_rows` tests).
    #[test]
    fn every_setup_bell_has_a_volume_row() {
        crate::gtk_test::run(|| {
            let (_app, _window, view) = timer_host();
            let imp = view.imp();
            for bell in [&*imp.starting_bell_row, &*imp.end_bell_row, &*imp.boxbreath_phase_in_row, &*imp.boxbreath_phase_holdin_row, &*imp.boxbreath_phase_out_row, &*imp.boxbreath_phase_holdout_row] {
                assert_eq!(widgets_in(bell).iter().filter(|w| w.is::<gtk::Scale>()).count(), 1, "{}", bell.title());
            }
        });
    }

    /// Without vibration every choice stays selectable, so a mistaken
    /// tap on Sound can be taken back, and the row says what still
    /// plays. The session plays the choice minus the vibration.
    #[test]
    fn every_signal_choice_stays_selectable_without_vibration() {
        crate::gtk_test::run(|| {
            let (app, window, view) = timer_host();
            assert!(!app.has_haptic(), "a computer");
            let imp = view.imp();
            let all_enabled = |group: &adw::ToggleGroup| (0..group.n_toggles()).all(|i| group.toggle(i).unwrap().is_enabled());
            let note = |group: &adw::ToggleGroup| group.ancestor(adw::ActionRow::static_type()).and_downcast::<adw::ActionRow>().unwrap().subtitle().unwrap_or_default();
            // Setup's bells and the Cues.
            let mut groups: Vec<adw::ToggleGroup> = widgets_in(&*imp.starting_bell_row).into_iter().filter_map(|w| w.downcast().ok()).collect();
            groups.push(imp.cues_signal_toggle.clone());
            for group in &groups {
                group.set_active_name(Some("vibration"));
                assert!(all_enabled(group), "every choice stays");
                assert_eq!(note(group), "This device can't vibrate, so nothing plays");
                // The note's width squeezed the choices until they read "S…".
                assert!(group.size_request().0 > 0, "the choices keep their width");
                group.set_active_name(Some("sound"));
                assert_eq!(note(group), "");
            }
            // The interval-bell editor's rows.
            let rows = super::BellRows::new("Sound");
            let list = gtk::ListBox::new();
            rows.add_to(|row| list.append(row));
            window.set_content(Some(&list));
            rows.show(meditate_core::db::SignalMode::Both);
            assert!(all_enabled(&rows.toggle));
            assert_eq!(note(&rows.toggle), "This device can't vibrate, so only the sound plays");
        });
    }

    /// Going back to Setup before the write succeeded let the next
    /// Start overwrite the only copy of a session whose save failed.
    /// The running page goes only once the write landed; meanwhile
    /// its buttons rest, and a close waits.
    #[test]
    fn only_a_successful_save_leaves_the_running_page() {
        crate::gtk_test::run(|| {
            let (app, window, view) = started_timer(120);
            let imp = view.imp();
            let page = running(&window).expect("the running page");
            let (save, discard) = (button_in(&page, "Save"), button_in(&page, "Discard"));
            let open = || gtk::Window::list_toplevels().iter().any(|w| w == window.upcast_ref::<gtk::Widget>());
            gtk::prelude::WidgetExt::realize(&window);
            crate::gtk_test::without_db(&app, || {
                save.emit_clicked();
                assert!(imp.is_saving() && !discard.is_sensitive() && !save.is_sensitive(), "the buttons rest while Save writes");
                window.close();
                assert!(crate::gtk_test::pump_until(|| !imp.is_saving()));
            });
            assert!(running(&window).is_some(), "a failed write keeps the running page");
            assert!(save.is_sensitive() && discard.is_sensitive(), "and gives the buttons back");
            assert!(says(&window, "Couldn't save the session. Restart Meditate: the session comes back to be saved."));
            assert!(open(), "the window stays");
            assert_eq!(stored_count(&app), 0);
            // Saved now; the close asked for during the failed write is gone.
            button_in(&page, "Save").emit_clicked();
            // A second tap during the write saves nothing twice.
            imp.end_button_clicked(0);
            assert!(crate::gtk_test::pump_until(|| running(&window).is_none()), "the page goes once saved");
            assert_eq!(stored_count(&app), 1, "once");
            assert!(open(), "the failed save's close was dropped");
        });
    }

    /// A time zone change mid-session gave the same session another
    /// start text: Save missed its snapshot and the next start saved
    /// it a second time (#548). The text is made once, at Start.
    #[test]
    fn a_session_keeps_the_start_text_of_its_start() {
        crate::gtk_test::run(|| {
            let (app, window, view) = started_timer(0);
            assert!(view.imp().start_text().is_some(), "fixed at Start");
            // One no clock gives: a save that made its own would differ.
            let text = "2000-01-01T08:00:00";
            view.imp().fix_start_text(text);
            view.imp().advance(std::time::Duration::from_secs(90));
            view.imp().save_snapshot_now();
            let backup = app.with_db(|db| db.get_session_in_progress()).unwrap().unwrap().expect("the backup");
            assert_eq!(backup.start_iso, text, "the snapshot");
            button_in(&running(&window).unwrap(), "Save").emit_clicked();
            assert!(crate::gtk_test::pump_until(|| stored_count(&app) == 1));
            assert_eq!(stored(&app, 1).start_iso, text, "the save");
        });
    }

    /// The heartbeat ran on into the Done screen: one firing between
    /// Save's write and its return to Setup wrote the saved session's
    /// row back, and the next Start saved it a second time. A kept
    /// session a snapshot saved first didn't show in a built Log.
    #[test]
    fn an_ended_session_stops_its_heartbeat_and_shows_a_saved_kept_one() {
        crate::gtk_test::run(|| {
            let (app, _window, view) = timer_host();
            set(&app, "breathing_session_secs", "60");
            // A crash's row whose rescue failed: the next backup saves it first.
            let kept = meditate_core::db::SessionInProgress { start_iso: "2025-06-01T08:00:00".into(), accumulated_secs: 300, mode: SessionMode::Timer, guided_file_name: None, label_id: None, guided_file_uuid: None };
            app.with_db(|db| db.set_session_in_progress(&kept)).unwrap().unwrap();
            app.take_log_dirty();
            let imp = view.imp();
            imp.mode_toggle_group.set_active_name(Some("breathing"));
            imp.on_start();
            assert_eq!(stored_count(&app), 1, "the kept one saved");
            assert!(app.take_log_dirty(), "and a built Log reads it");
            assert!(imp.heartbeat());
            imp.advance(std::time::Duration::from_secs(70));
            assert_eq!(imp.ui_state(), UiState::Done);
            assert!(!imp.heartbeat(), "the heartbeat stops with the session");
            let backup = app.with_db(|db| db.get_session_in_progress()).unwrap().unwrap().expect("held");
            assert_eq!(backup.accumulated_secs, 64, "its length held");
        });
    }

    /// Two screens and two taps ended a session (#6): the running
    /// page now saves and discards itself, with the note, drawn from
    /// core's button set, and the label comes from Setup.
    #[test]
    fn the_running_page_is_the_only_end_screen() {
        crate::gtk_test::run(|| {
            let (app, window, view) = timer_host();
            let label = app.with_db(|db| meditate_core::db::list_labels_from_db(db).unwrap()).unwrap().remove(0);
            set(&app, keys::label_active_key_for_mode(SessionMode::Timer), "true");
            set(&app, keys::label_uuid_key_for_mode(SessionMode::Timer), label.uuid.as_str());
            view.imp().load_setup();
            view.imp().on_start();
            view.imp().advance(std::time::Duration::from_secs(60));
            let page = running(&window).unwrap();
            assert!(shows_button(&page, "Pause") && shows_button(&page, "Save"), "core's [Pause][Save]");
            assert!(widgets_in(&page).iter().any(|w| w.is::<gtk::TextView>()), "the note is on the running page");
            button_in(&page, "Save").emit_clicked();
            assert!(crate::gtk_test::pump_until(|| stored_count(&app) == 1));
            assert_eq!(stored(&app, 1).label_id, Some(label.id), "Setup's label");
            let win = crate::test_src::source("src/window/imp.rs");
            assert_eq!(win.matches("fn end_controls(").count(), 1, "one set of controls for both running pages");
        });
    }

    /// One Space press in overtime ended the session through Finish;
    /// without a Done page that would save at once.
    #[test]
    fn space_never_ends_a_session() {
        crate::gtk_test::run(|| {
            let (app, _window, view) = started_timer(1505);
            assert_eq!(view.imp().ui_state(), UiState::Overtime);
            view.imp().toggle_playback();
            assert_eq!(view.imp().ui_state(), UiState::Overtime, "still running");
            settle();
            assert_eq!(stored_count(&app), 0, "nothing saved");
        });
    }

    /// Alt+Left, the mouse Back button or a swipe returned to Setup,
    /// where Start replaced the running session.
    #[test]
    fn the_running_page_cannot_be_popped_by_the_user() {
        crate::gtk_test::run(|| {
            let (_app, window, _view) = started_timer(1);
            assert!(!running(&window).unwrap().can_pop());
        });
    }

    /// Closing the window dropped Log deletes still waiting for Undo
    /// and up to 59 s of a running session; Ctrl+Q skipped close.
    #[test]
    fn closing_keeps_pending_deletes_and_the_session_time() {
        crate::gtk_test::run(|| {
            let (app, window, view) = started_timer(0);
            let id = crate::gtk_test::add_session(&app, "2025-06-01T08:00:00", 600, None, None);
            window.log_view().refresh();
            window.log_view().imp().on_delete_clicked(id);
            view.imp().advance(std::time::Duration::from_secs(50));
            gtk::prelude::WidgetExt::realize(&window);
            window.close();
            assert_eq!(stored_count(&app), 0, "the delete waiting for Undo is done");
            let backup = app.with_db(|db| db.get_session_in_progress()).unwrap().unwrap().expect("the backup");
            assert_eq!(backup.accumulated_secs, 50, "the time since the last heartbeat is kept");
            view.imp().on_discard();
            let src = crate::test_src::source("src/application.rs");
            let quit = &src[src.find("SimpleAction::new(\"quit\"").unwrap()..];
            assert!(!quit[..quit.find("add_action").unwrap()].contains("app.quit()"), "Ctrl+Q goes through close");
        });
    }

    /// Box Breath ticked only from the drawing area's frame clock, so
    /// a minimised window or a blank screen stopped its cues and its
    /// end. It ticks on a timer like Android; frames only draw.
    #[test]
    fn box_breath_ticks_on_a_timer_not_on_redraws() {
        crate::gtk_test::run(|| {
            let (app, _window, view) = timer_host();
            set(&app, "breathing_session_secs", "60");
            let imp = view.imp();
            imp.mode_toggle_group.set_active_name(Some("breathing"));
            imp.on_start();
            // Past its end without a tick; the window is never shown, so
            // no frame is drawn.
            imp.shift(std::time::Duration::from_secs(70));
            assert!(crate::gtk_test::pump_until(|| imp.ui_state() == UiState::Done), "a timer ended it");
        });
    }

    /// The once-a-second tick counted from the session's start, so after
    /// a preparation or a Resume each bell came up to a second late.
    #[test]
    fn the_tick_follows_the_sessions_seconds() {
        use std::time::Duration;
        let start = |mode: SessionMode| {
            use meditate_core::session::{Session, SessionSettings, SessionShape};
            let shape = SessionShape::new(mode, false, 600, meditate_core::breath::BreathPattern::box_breath()).unwrap();
            Session::start(SessionSettings { shape, ..Default::default() }, Duration::ZERO).0
        };
        let timer = start(SessionMode::Timer);
        assert_eq!(super::imp::tick_wait(Some(&timer), Duration::from_millis(2300)), Duration::from_millis(705), "just after its next second");
        assert_eq!(super::imp::tick_wait(Some(&timer), Duration::from_secs(3)), Duration::from_millis(1005), "never just before it");
        assert_eq!(super::imp::tick_wait(Some(&start(SessionMode::BoxBreath)), Duration::from_millis(2300)), Duration::from_millis(200), "Box Breath every 200 ms");
        // Each tick sets the next one: the time runs on by itself.
        crate::gtk_test::run(|| {
            let (_app, window, view) = started_timer(0);
            let page = running(&window).unwrap();
            assert!(crate::gtk_test::pump_until(|| crate::gtk_test::shown_text(&page).contains("24:59")), "a tick");
            assert!(view.imp().ticking(), "and the next one set");
        });
    }

    /// Automatic suspend could hit mid-session on Linux: only the
    /// screen was kept on, and only with "Keep screen awake".
    #[test]
    fn a_running_session_blocks_suspend() {
        use gtk::ApplicationInhibitFlags as F;
        assert_eq!(super::imp::inhibit_flags(false), F::SUSPEND, "suspend is blocked even without Keep screen awake");
        assert_eq!(super::imp::inhibit_flags(true), F::SUSPEND | F::IDLE);
        crate::gtk_test::run(|| {
            let (app, _window, view) = started_timer(1);
            let held = view.imp().suspend_cookie();
            assert_ne!(held, 0, "held while it runs");
            view.imp().acquire_screen_awake_lock(&app);
            assert_eq!(view.imp().suspend_cookie(), held, "one at a time");
            view.imp().on_discard();
            assert_eq!(view.imp().suspend_cookie(), 0, "let go at the end");
        });
    }

    /// A paused session held the suspend block, so a forgotten pause
    /// kept the computer awake for hours.
    #[test]
    fn a_paused_session_lets_the_computer_suspend() {
        crate::gtk_test::run(|| {
            let (_app, _window, view) = started_timer(1);
            view.imp().on_pause();
            assert_eq!(view.imp().suspend_cookie(), 0, "let go while paused");
            view.imp().end_button_clicked(0);
            assert_eq!(view.imp().ui_state(), UiState::Running, "Resume");
            assert_ne!(view.imp().suspend_cookie(), 0, "held again");
        });
    }

    /// GNOME or the portal can refuse the block (cookie 0); the
    /// session then ran without it and nothing said so. A refusal
    /// can't be made on the host.
    #[test]
    fn a_refused_suspend_block_tells_the_user() {
        assert!(crate::test_src::production("src/timer/imp.rs").contains("if cookie == 0 {\n            crate::db::show_failure_in_view(gettext(\"Couldn't keep the computer awake for the bells. Turn off automatic suspend while you meditate.\"));"));
    }

    /// A phase step, a new length or "Save current setup" started from
    /// the page's copy of the pattern: after a failed read at load it
    /// held 4-4-4-4, which the next step stored and synced.
    #[test]
    fn a_breath_change_starts_from_the_stored_pattern() {
        crate::gtk_test::run(|| {
            let (app, _window, view) = timer_host();
            let imp = view.imp();
            imp.mode_toggle_group.set_active_name(Some("breathing"));
            // The page shows 4-4-4-4; the store holds 5-5-5-5 (a pull it hasn't shown).
            for key in &keys::BREATHING_KEYS[..4] {
                set(&app, key, "5");
            }
            let plus = widgets_in(&*imp.phase_tiles_grid).into_iter()
                .filter_map(|w| w.downcast::<gtk::Button>().ok())
                .find(|b| b.icon_name().as_deref() == Some("list-add-symbolic")).unwrap();
            plus.emit_clicked();
            let stored: Vec<_> = keys::BREATHING_KEYS[..4].iter().map(|k| setting(&app, k).unwrap()).collect();
            assert_eq!(stored, ["6", "5", "5", "5"], "one step on the stored pattern");
            let code = crate::test_src::production("src/timer/imp.rs");
            let snapshot = crate::test_src::method(&code, "    fn snapshot_current_setup(");
            assert!(snapshot.contains("preset_config::current_setup("), "Save current setup reads the store");
        });
    }

    /// Coming back from Stats in Box Breath, the Duration row showed
    /// the Timer length: several places wrote the shared label.
    #[test]
    fn the_duration_row_always_shows_the_selected_modes_length() {
        crate::gtk_test::run(|| {
            let (app, _window, view) = timer_host();
            set(&app, "breathing_session_secs", "300");
            let imp = view.imp();
            imp.mode_toggle_group.set_active_name(Some("breathing"));
            assert_eq!(imp.duration_value_label.label(), "00:05");
            imp.load_setup();
            assert_eq!(imp.duration_value_label.label(), "00:05", "a reload (back from Stats)");
            imp.mode_toggle_group.set_active_name(Some("timer"));
            assert_eq!(imp.duration_value_label.label(), "00:25");
            imp.mode_toggle_group.set_active_name(Some("breathing"));
            assert_eq!(imp.duration_value_label.label(), "00:05");
        });
    }

    /// Esc in overtime paused a session that can't pause; "Pause"
    /// then ended it and dropped the overtime.
    #[test]
    fn escape_pauses_only_where_the_pause_button_would() {
        crate::gtk_test::run(|| {
            let (_app, _window, view) = started_timer(1505);
            view.pause();
            assert_eq!(view.imp().ui_state(), UiState::Overtime, "not paused");
            assert!(view.imp().ticking(), "the time runs on");
        });
    }

    /// Save joins Pause once the session runs; the row only changed on
    /// pause, resume and overtime, so after a preparation it stayed [Pause].
    #[test]
    fn save_joins_pause_when_preparation_ends() {
        crate::gtk_test::run(|| {
            let (_app, window, view) = timer_host_with(|db| {
                // A preparation needs the starting bell that ends it.
                starting_bell(db, 50.0);
                db.set_setting(keys::PREPARATION_TIME_ACTIVE_KEY, "true").unwrap();
                db.set_setting(keys::PREPARATION_TIME_SECS_KEY, "5").unwrap();
            });
            view.imp().on_start();
            assert_eq!(view.imp().ui_state(), UiState::Preparing);
            let page = running(&window).unwrap();
            assert!(shows_button(&page, "Pause") && !shows_button(&page, "Save"), "[Pause] while preparing");
            view.imp().advance(std::time::Duration::from_secs(6));
            assert!(shows_button(&page, "Pause") && shows_button(&page, "Save"), "[Pause][Save] once it runs");
        });
    }

    /// A mode switch within 0.4 s of an End Bell drag saved the level
    /// into the new mode: the mode was read when the save ran.
    #[test]
    fn a_volume_change_keeps_the_mode_it_was_made_in() {
        crate::gtk_test::run(|| {
            let (app, _window, view) = timer_host();
            let imp = view.imp();
            imp.volume_row(SetupBell::End).scale().set_value(30.0);
            imp.mode_toggle_group.set_active_name(Some("breathing"));
            assert_eq!(setting(&app, keys::end_bell_volume_key_for_mode(SessionMode::Timer)).as_deref(), Some("30"), "Timer's, where it was moved");
            assert_eq!(setting(&app, keys::end_bell_volume_key_for_mode(SessionMode::BoxBreath)), None, "Box Breath's untouched");
        });
    }

    /// A Starting Bell drag right before a mode switch: the rows
    /// reloaded the old level before the pending save landed.
    #[test]
    fn a_pending_volume_is_saved_before_the_rows_reload() {
        crate::gtk_test::run(|| {
            let (app, _window, view) = timer_host();
            let imp = view.imp();
            let row = imp.volume_row(SetupBell::Starting);
            row.scale().set_value(30.0);
            imp.refresh_volume_rows();
            assert_eq!(setting(&app, keys::STARTING_BELL_VOLUME_KEY).as_deref(), Some("30"), "saved");
            assert_eq!(row.scale().value(), 30.0, "and shown");
        });
    }

    /// Start within 0.4 s of a Starting Bell drag rang the bell at
    /// the old level: the session reads the stored one.
    #[test]
    fn start_saves_a_pending_volume_first() {
        crate::gtk_test::run(|| {
            let (app, _window, view) = timer_host_with(|db| starting_bell(db, 50.0));
            let imp = view.imp();
            imp.volume_row(SetupBell::Starting).scale().set_value(30.0);
            imp.on_start();
            assert_eq!(setting(&app, keys::STARTING_BELL_VOLUME_KEY).as_deref(), Some("30"), "saved at Start");
            let bell = crate::sound::slots().starting.expect("rings");
            assert!(plays_at(&bell, 30.0), "at the new level");
        });
    }
}
