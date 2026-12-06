mod bell_rows;
mod imp;

pub use imp::RunningControls;
pub(crate) use bell_rows::BellRows;
pub(crate) use imp::show_no_vibration_note;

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

    pub fn is_breathing_mode(&self) -> bool {
        self.imp().current_mode() == crate::db::SessionMode::BoxBreath
    }

    pub fn breathing_pattern(&self) -> meditate_core::breath::BreathPattern {
        self.imp().breathing_pattern.get()
    }

    pub fn breathing_target_secs(&self) -> u64 {
        self.imp().breathing_target_secs()
    }

    pub fn breath_elapsed(&self) -> std::time::Duration {
        self.imp().session_elapsed()
    }

    /// Active mode's stopwatch flag (refreshed on visit, on mode
    /// switch, and on toggle). Used by the running pages to render
    /// the counter as elapsed-only instead of elapsed/target when on.
    pub fn stopwatch_active(&self) -> bool {
        self.imp().stopwatch_mode_row.is_active()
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
    /// Which bells may ring in which mode is decided in
    /// `meditate_core::bells`: every session takes its starting and
    /// interval bells from the core helpers, never from a literal
    /// "none" (that hand-written copy of the rule is how Android came
    /// to ring Timer bells in Guided, issue #3).
    #[test]
    fn every_session_takes_its_bells_from_core() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/timer/imp.rs");
        let source = std::fs::read_to_string(path).unwrap();
        let code = source.split("#[cfg(test)]\nmod tests").next().unwrap();
        for literal in ["bells: Vec::new()", "bells: vec![]", "starting_bell: None"] {
            assert!(!code.contains(literal), "found `{literal}`");
        }
        // One build for every mode, in core (R3).
        assert_eq!(code.matches("CoreSessionSettings::from_db(").count(), 1);
    }

    /// Start greys by core's rule after every input that changes it
    /// (the hero shows the same inputs), and a Guided file of 0 s
    /// keeps Start on and says it can't play, as on the phone.
    #[test]
    fn an_empty_guided_file_says_playback_failed() {
        let imp = read("src/timer/imp.rs");
        let start = body_of(&imp, "    fn on_start(&self) {");
        let no_shape = start.split("CoreSessionShape::new(").nth(1).unwrap().split("};").next().unwrap();
        // A chosen file of 0 s only; no file says nothing (as on the phone).
        assert!(no_shape.contains("if pick.is_some() {\n                crate::db::show_in_view(gettext(\"Couldn't start playback\"));"), "{no_shape}");
        let gate = body_of(&imp, "    fn refresh_start_sensitive(&self, mode: SessionMode) {");
        assert!(gate.contains("CoreSessionShape::can_start("), "{gate}");
        // Stopwatch flips the hero; every length change sets the Duration row.
        for f in ["    fn refresh_hero_for_idle(&self) {", "    fn refresh_duration_value_label(&self) {"] {
            assert!(body_of(&imp, f).contains("self.refresh_start_sensitive("), "{f}");
        }
    }

    /// Custom Time's hours limit is core's, on both its dialogs (#5).
    #[test]
    fn custom_time_takes_its_hours_limit_from_core() {
        assert!(read("src/log/imp.rs").contains("meditate_core::format::duration_hours_max(original_secs)"));
        assert!(read("src/timer/imp.rs").contains("meditate_core::format::duration_hours_max(None)"));
    }

    /// Start and a mode switch close every toast: an Undo left up
    /// would change the running session, or put one mode's settings
    /// into another.
    #[test]
    fn start_and_a_mode_switch_close_every_toast() {
        let imp = read("src/timer/imp.rs");
        for sig in ["    fn on_start(&self) {", "    fn on_mode_switched(&self) {"] {
            assert!(body_of(&imp, sig).contains("window.dismiss_toasts();"), "{sig}");
        }
        assert!(read("src/window/mod.rs").contains("self.imp().toast_overlay.dismiss_all();"));
    }

    /// Everything `CoreSession::start` returns (the starting bell
    /// without prep) is dispatched at once; there is no second call
    /// to forget.
    #[test]
    fn every_start_dispatches_what_core_returns() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/timer/imp.rs");
        let source = std::fs::read_to_string(path).unwrap();
        let code = source.split("#[cfg(test)]\nmod tests").next().unwrap();
        assert!(!code.contains("start_signals"));
        let starts: Vec<usize> = code.match_indices("CoreSession::start(").map(|(i, _)| i).collect();
        assert_eq!(starts.len(), 1, "one start for every mode, prep or not");
        for at in starts {
            let rest = &code[at..];
            let dispatch = rest
                .find("self.dispatch_session_effects(&start_effects);")
                .expect("start effects dispatched");
            assert!(!rest[1..dispatch].contains("CoreSession::start("), "dispatched right after its own start");
        }
        assert_eq!(code.matches("let (session, start_effects) = CoreSession::start(").count(), 1);
    }

    /// Every Setup bell has a Volume row with a slider (issue #1); the
    /// row shows with the Sound row (`bell_rows` tests).
    #[test]
    fn every_setup_bell_has_a_volume_row() {
        let imp = read("src/timer/imp.rs");
        let rows = method(&imp, "    fn setup_volume_rows(&self) {");
        assert!(rows.contains("for key in SetupBell::ALL {") && rows.contains("let row = &self.bell(key).volume_row;"), "{rows}");
        let bells = method(&imp, "    fn setup_bells(&self) {");
        assert!(bells.contains("for key in SetupBell::ALL {") && bells.contains("rows.add_to(|row| expander.add_row(row));"), "{bells}");
    }

    fn read(rel: &str) -> String {
        std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)).unwrap()
    }

    /// A top-level function, up to its closing brace.
    fn top_level_fn<'a>(source: &'a str, signature: &str) -> &'a str {
        let at = source.find(signature).unwrap_or_else(|| panic!("{signature} not found"));
        &source[at..at + source[at..].find("\n}\n").unwrap()]
    }

    /// Loading the Cues toggle wrote "sound" on every launch of a
    /// device without vibration, and the phone took that over.
    #[test]
    fn the_cues_toggle_writes_nothing_while_it_loads() {
        let imp = read("src/timer/imp.rs");
        assert!(body_of(&imp, "    fn setup_cues_signal_mode_toggle(&self) {").contains("if imp.loading.get() { return; }"));
    }

    /// Without vibration every choice stays selectable, so a mistaken
    /// tap on Sound can be taken back, and the row says what still
    /// plays. The session plays the choice minus the vibration.
    #[test]
    fn every_signal_choice_stays_selectable_without_vibration() {
        for file in ["src/timer/imp.rs", "src/bells.rs"] {
            let source = read(file);
            let code = source.split("#[cfg(test)]\nmod tests").next().unwrap();
            assert!(!code.contains("set_enabled(false)"), "{file}");
            assert!(!code.contains("clamp_signal_mode_for_haptic"), "{file}");
        }
        let imp = read("src/timer/imp.rs");
        for sig in ["    fn setup_cues_signal_mode_toggle(", "    pub fn load_setup("] {
            assert!(method(&imp, sig).contains("show_no_vibration_note("), "{sig}");
        }
        let rows = read("src/timer/bell_rows.rs");
        for sig in ["    pub fn new(", "    pub fn show("] {
            assert!(method(&rows, sig).contains("super::show_no_vibration_note("), "{sig}");
        }
        assert!(read("src/bells.rs").contains("crate::timer::BellRows::new("), "the interval-bell editor");
        // The note's width squeezed the choices until they read "S…".
        assert!(top_level_fn(&imp, "pub(crate) fn show_no_vibration_note(").contains("toggle_group.set_size_request("));
    }

    fn body_of<'a>(source: &'a str, signature: &str) -> &'a str {
        let at = source.find(signature).unwrap_or_else(|| panic!("{signature} not found"));
        let end = source[at + 1..].find("\n    fn ").map_or(source.len(), |e| at + 1 + e);
        &source[at..end]
    }

    /// Going back to Setup before the write succeeded let the next
    /// Start overwrite the only copy of a session whose save failed.
    /// Only `reset_mode` pops the running page, and Save reaches it
    /// only once the write landed.
    #[test]
    fn only_a_successful_save_leaves_the_running_page() {
        let imp = read("src/timer/imp.rs");
        let code = imp.split("#[cfg(test)]\nmod tests").next().unwrap();
        let body = body_of(code, "    fn on_save(&self, auto: bool) {");
        let resets: Vec<usize> = body.match_indices("reset_mode(false)").map(|(i, _)| i).collect();
        // Nothing to save; then only once the write succeeded.
        assert_eq!(resets.len(), 2);
        assert!(resets[0] < body.find("self.saving.set(true)").unwrap() && resets[1] > body.find("Err((kind, detail)) => {").unwrap(), "reset only once the write succeeded");
        assert!(body.contains("if self.saving.get() {"), "a second tap during the write is ignored");
        // A close during the write waits for it: done, the window closes;
        // failed, it stays with the session.
        let ok = &body[body.find("obj.imp().reset_mode(false);").unwrap()..];
        assert!(ok.contains("if obj.imp().close_after_save.take() {"), "{ok}");
        let failed = &body[body.find("Err((kind, detail)) => {").unwrap()..];
        assert!(failed.find("obj.imp().close_after_save.set(false);") < failed.find("return;"), "a failure keeps the window");
        assert!(read("src/window/imp.rs").contains("if self.timer_view.defer_close() {\n            return glib::Propagation::Stop;"));
        // Nor can Discard take back a session Save is writing: the
        // buttons grey out for the write and come back when it fails.
        assert!(body.find("self.end_controls_sensitive(false);").is_some_and(|g| g < body.find("spawn_local(async move").unwrap()), "{body}");
        assert!(failed.find("obj.imp().end_controls_sensitive(true);") < failed.find("return;"), "a failure gives the buttons back");
        assert!(method(code, "    fn end_controls_sensitive(").contains("[&c.first, &c.second, &c.discard]"));
        assert_eq!(code.matches("emit_by_name::<()>(\"timer-stopped\"").count(), 1, "one place pops the page");
        assert!(method(code, "    fn reset_mode(").contains("emit_by_name::<()>(\"timer-stopped\""));
    }

    /// A time zone change mid-session gave the same session another
    /// start text: Save missed its snapshot and the next start saved
    /// it a second time (#548). The text is made once, at Start.
    #[test]
    fn a_session_keeps_the_start_text_of_its_start() {
        let imp = read("src/timer/imp.rs");
        let code = imp.split("#[cfg(test)]\nmod tests").next().unwrap();
        assert_eq!(code.matches("unix_to_local_iso(").count(), 1, "made once");
        assert!(body_of(code, "    fn on_start(&self) {").contains("Started::new(\n            meditate_core::time::unix_to_local_iso(unix_now()),"));
        // Core's `Started` gives the snapshot and the save that text.
        assert!(body_of(code, "    fn write_in_progress_snapshot(").contains(".snapshot(accumulated_secs, label_id)"), "the snapshot");
        assert!(body_of(code, "    fn reset_mode(").contains("self.clear_in_progress_snapshot(&started.start_iso);"), "Discard");
        assert!(body_of(code, "    fn on_save(&self, auto: bool) {").contains("started.record(elapsed,"), "Save");
        assert!(!code.contains("session_start_time"), "no second start to make it from");
    }

    /// The heartbeat ran on into the Done screen: one firing between
    /// Save's write and its return to Setup wrote the saved session's
    /// row back, and the next Start saved it a second time. A kept
    /// session a snapshot saved first didn't show in a built Log.
    #[test]
    fn an_ended_session_stops_its_heartbeat_and_shows_a_saved_kept_one() {
        let imp = read("src/timer/imp.rs");
        let code = imp.split("#[cfg(test)]\nmod tests").next().unwrap();
        let ended = body_of(code, "    fn session_ended(&self) {");
        assert!(ended.find("self.cancel_snapshot_tick();") < ended.find("self.write_in_progress_snapshot("), "stopped, then held");
        assert!(ended.contains("self.cancel_snapshot_tick();"));
        assert!(body_of(code, "    fn write_in_progress_snapshot(").contains("self.backup_do("));
        assert!(body_of(code, "    fn backup_do(").contains("if let Some(Ok(true)) = app.with_db(|db| op(&mut self.backup.borrow_mut(), db, boot_time_now())) {\n            app.data_changed(Refresh::SESSIONS);"));
    }

    /// Two screens and two taps ended a session (#6): the running
    /// page now saves and discards itself, with the note, drawn from
    /// core's button set, and the label comes from Setup.
    #[test]
    fn the_running_page_is_the_only_end_screen() {
        let blp = read("data/ui/timer_view.blp");
        for gone in ["name: \"done\"", "done_label_enabled_row", "Gtk.Button save_btn", "stop_from_pause_btn"] {
            assert!(!blp.contains(gone), "{gone}");
        }
        let imp = read("src/timer/imp.rs");
        let code = imp.split("#[cfg(test)]\nmod tests").next().unwrap();
        for gone in ["fn show_done(", "done_selected_label_id", "resolve_persist_action", "Failed::LabelDefault"] {
            assert!(!code.contains(gone), "{gone}");
        }
        assert!(body_of(code, "    fn on_save(&self, auto: bool) {").contains("self.setup_selected_label_id()"));
        let refresh = method(code, "    fn refresh_end_buttons(&self) {");
        assert!(refresh.contains("CoreSession::end_buttons"), "core decides the buttons");
        let win = read("src/window/imp.rs");
        assert!(win.contains("super::note_editor("), "the note lives on the running page");
        assert_eq!(win.matches("fn end_controls(").count(), 1, "one set of controls for both running pages");
        assert!(!win.contains("timer_view.stop()"));
    }

    /// One Space press in overtime ended the session through Finish;
    /// without a Done page that would save at once.
    #[test]
    fn space_never_ends_a_session() {
        let imp = read("src/timer/imp.rs");
        // Core's `toggle_action` makes overtime and an ended session a
        // no-op (meditate-core session tests); the key goes through it.
        assert!(method(&imp, "    pub fn toggle_playback(&self) {").contains("match self.toggle_action() {"));
        assert!(!imp.contains("FinishOvertime"));
    }

    /// Alt+Left, the mouse Back button or a swipe returned to Setup,
    /// where Start replaced the running session.
    #[test]
    fn the_running_page_cannot_be_popped_by_the_user() {
        let win = read("src/window/imp.rs");
        let page = &win[win.find(".tag(\"running\")").unwrap()..];
        assert!(page[..page.find(".build()").unwrap()].contains(".can_pop(false)"));
    }

    /// An app-wide Space accelerator runs before the focused widget,
    /// so typed spaces never reached text fields.
    #[test]
    fn space_toggles_the_timer_only_outside_text_fields_and_dialogs() {
        let app = read("src/application.rs");
        assert!(!app.contains("timer-toggle"));
        let win = read("src/window/imp.rs");
        for needle in ["PropagationPhase::Capture", "is::<gtk::Text>()", "is::<gtk::TextView>()", "visible_dialog()"] {
            assert!(win.contains(needle), "{needle}");
        }
    }

    /// Closing the window dropped Log deletes still waiting for Undo
    /// and up to 59 s of a running session; Ctrl+Q skipped close.
    #[test]
    fn closing_keeps_pending_deletes_and_the_session_time() {
        let win = read("src/window/imp.rs");
        let close = body_of(&win, "    fn close_request(&self)");
        assert!(close.contains("commit_all_pending()"));
        assert!(close.contains("save_snapshot_now()"));
        let app = read("src/application.rs");
        let quit = &app[app.find("SimpleAction::new(\"quit\"").unwrap()..];
        assert!(!quit[..quit.find("add_action").unwrap()].contains("app.quit()"), "Ctrl+Q goes through close");
    }

    /// Box Breath ticked only from the drawing area's frame clock, so
    /// a minimised window or a blank screen stopped its cues and its
    /// end. It now ticks on a timer like Android; frames only draw.
    #[test]
    fn box_breath_ticks_on_a_timer_not_on_redraws() {
        let imp = read("src/timer/imp.rs");
        let tick = body_of(&imp, "    fn start_tick(&self) {");
        assert!(tick.contains("Duration::from_millis(200)"), "Box Breath ticks every 200 ms");
        assert!(tick.contains("imp.session_tick()"));
        for sig in ["    fn on_start(&self) {", "    fn on_resume(&self) {"] {
            assert!(!body_of(&imp, sig).contains("if mode != SessionMode::BoxBreath"), "{sig}");
        }
        let window = read("src/window/imp.rs");
        assert!(!window.contains("box_breath_session_tick()"), "the frame callback only draws");
    }

    /// The once-a-second tick counted from the session's start, so after
    /// a preparation or a Resume each bell came up to a second late.
    #[test]
    fn the_tick_follows_the_sessions_seconds() {
        let imp = read("src/timer/imp.rs");
        let tick = body_of(&imp, "    fn start_tick(&self) {");
        assert!(tick.contains("until_next_second("), "each tick waits for the session's next second");
        assert!(!tick.contains("Duration::from_secs(1)"), "not a fixed second from the start");
        assert!(tick.contains("imp.start_tick()"), "and sets the next one after it");
        assert!(tick.contains("until_next_second(now) + Duration::from_millis(5)"), "a little after the second, never just before it");
    }

    /// Automatic suspend could hit mid-session on Linux: only the
    /// screen was kept on, and only with "Keep screen awake".
    #[test]
    fn a_running_session_blocks_suspend() {
        let imp = read("src/timer/imp.rs");
        let lock = body_of(&imp, "    pub(crate) fn acquire_screen_awake_lock(");
        assert!(lock.contains("let mut flags = gtk::ApplicationInhibitFlags::SUSPEND;"), "SUSPEND whatever the setting");
        assert!(!lock.contains("if !active { return; }"), "suspend is blocked even without Keep screen awake");
    }

    /// A paused session held the suspend block, so a forgotten pause
    /// kept the computer awake for hours.
    #[test]
    fn a_paused_session_lets_the_computer_suspend() {
        let imp = read("src/timer/imp.rs");
        assert!(body_of(&imp, "    pub fn on_pause(&self) {").contains("self.release_screen_awake_lock(&app)"));
        assert!(body_of(&imp, "    fn on_resume(&self) {").contains("self.acquire_screen_awake_lock(&app)"));
    }

    /// GNOME or the portal can refuse the block (cookie 0); the
    /// session then ran without it and nothing said so.
    #[test]
    fn a_refused_suspend_block_tells_the_user() {
        let imp = read("src/timer/imp.rs");
        let lock = body_of(&imp, "    pub(crate) fn acquire_screen_awake_lock(");
        assert!(lock.contains("if cookie == 0 {"));
        assert!(lock.contains("show_in_view(gettext(\"Couldn't keep the computer awake for the bells\"))"));
    }

    /// One method of an impl block, up to its own closing brace
    /// (`body_of` runs on past `pub fn` boundaries).
    fn method<'a>(source: &'a str, signature: &str) -> &'a str {
        let at = source.find(signature).unwrap_or_else(|| panic!("{signature} not found"));
        &source[at..at + source[at..].find("\n    }\n").unwrap()]
    }

    /// A phase step, a new length or "Save current setup" started from
    /// the page's copy of the pattern: after a failed read at load it
    /// held 4-4-4-4, which the next step stored and synced.
    #[test]
    fn a_breath_change_starts_from_the_stored_pattern() {
        let imp = read("src/timer/imp.rs");
        for sig in ["    fn adjust_phase(", "    fn set_breathing_duration_secs("] {
            let body = method(&imp, sig);
            assert!(body.contains("self.edit_breathing("), "{sig}");
            assert!(!body.contains("breathing_pattern.get()") && !body.contains("set_breathing("), "{sig}");
        }
        let edit = method(&imp, "    fn edit_breathing(");
        assert!(edit.contains("settings_keys::edit_breathing(") && edit.contains("setting_saved("), "a failed read says Save failed");
        assert!(!imp.contains("settings_keys::set_breathing("), "no write from the page's copy");
        let snapshot = method(&imp, "    fn snapshot_current_setup(");
        assert!(snapshot.contains("PresetTiming::box_breath_from_db(") && !snapshot.contains("breathing_pattern.get()"));
    }

    /// Coming back from Stats in Box Breath, the Duration row showed
    /// the Timer length: several places wrote the shared label.
    #[test]
    fn the_duration_row_always_shows_the_selected_modes_length() {
        let imp = read("src/timer/imp.rs");
        let squeezed: String = imp.split_whitespace().collect();
        let refresh: String = method(&imp, "    fn refresh_duration_value_label(&self) {").split_whitespace().collect();
        assert_eq!(refresh.matches(".duration_value_label").count(), 1);
        assert_eq!(squeezed.matches(".duration_value_label").count(), 1, "only the refresh writes the row");
    }

    /// Esc in overtime paused a session that can't pause; "Pause"
    /// then ended it and dropped the overtime.
    #[test]
    fn escape_pauses_only_where_the_pause_button_would() {
        let imp = read("src/timer/imp.rs");
        let pause = method(&imp, "    pub fn on_pause(&self) {");
        let guard = pause
            .find("if self.toggle_action() != meditate_core::session::ToggleAction::Pause {")
            .expect("on_pause asks core whether this state pauses");
        assert!(guard < pause.find("self.cancel_tick()").unwrap(), "before anything is stopped");
    }

    /// Save joins Pause once the session runs; the row only changed on
    /// pause, resume and overtime, so after a preparation it stayed [Pause].
    #[test]
    fn save_joins_pause_when_preparation_ends() {
        let imp = read("src/timer/imp.rs");
        // Every tick redraws the buttons from core, the one after the
        // preparation too.
        assert!(method(&imp, "    fn session_tick(&self) -> bool {").contains("self.react(&effects);"));
        let react = method(&imp, "    pub(crate) fn react(&self, effects: &[CoreSessionEffect]) {");
        assert!(react.contains("\n        self.refresh_end_buttons();\n"), "unconditionally");
    }

    /// A mode switch within 0.4 s of an End Bell drag saved the level
    /// into the new mode: the mode was read when the save ran.
    #[test]
    fn a_volume_change_keeps_the_mode_it_was_made_in() {
        let imp = read("src/timer/imp.rs");
        let rows = method(&imp, "    fn setup_volume_rows(&self) {");
        let target = rows.find("let target =").expect("the bell and mode are taken when the slider moves");
        let save = rows.find("let save = move |").unwrap();
        assert!(target < save);
        assert!(rows[target..save].contains("current_mode()"));
        assert!(!rows[save..].contains("current_mode()"), "the save uses the captured mode");
    }

    /// A Starting Bell drag right before a mode switch: the rows
    /// reloaded the old level before the pending save landed.
    #[test]
    fn a_pending_volume_is_saved_before_the_rows_reload() {
        let imp = read("src/timer/imp.rs");
        let refresh = method(&imp, "    pub(crate) fn refresh_volume_rows(&self) {");
        let flush = refresh.find("self.flush_volume_rows()").expect("pending saves are written first");
        assert!(flush < refresh.find("setup_slot_bell(").unwrap());
    }

    /// Start within 0.4 s of a Starting Bell drag rang the bell at
    /// the old level: the session reads the stored one.
    #[test]
    fn start_saves_a_pending_volume_first() {
        let imp = read("src/timer/imp.rs");
        let start = method(&imp, "    fn on_start(&self) {");
        let flush = start.find("self.flush_volume_rows()").expect("pending levels are saved at Start");
        assert!(flush < start.find("CoreSession::start").unwrap(), "before the session reads them");
    }
}
