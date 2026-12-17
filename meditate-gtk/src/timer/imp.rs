use meditate_core::db::Refresh;
use std::cell::{Cell, RefCell};
use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{glib, CompositeTemplate};
use glib::subclass::Signal;
use std::sync::OnceLock;

use crate::db::{Phase, SessionMode};
use crate::i18n::{gettext, ngettext};
use glib::clone;

use std::time::Duration;
use meditate_core::bell_volume::BellSlot;
use meditate_core::bells::{edit_slot_bell, SlotEdit};
use meditate_core::breath::BreathPattern;
use meditate_core::format::{format_time, StreakKey};
use meditate_core::session::FireChannel;
use meditate_core::time::{boot_time_now, unix_now};
use crate::preset_subtitle::preset_subtitle;

use meditate_core::session::{
    Effect as CoreSessionEffect,
    Session as CoreSession,
    SessionSettings as CoreSessionSettings,
    SessionShape as CoreSessionShape,
};

// ── Per-mode independent state ────────────────────────────────────────────────

pub use meditate_core::session::UiState;

/// The mode toggle's names (`timer_view.blp`) and their modes.
const MODE_NAMES: [(&str, SessionMode); 3] =
    [("timer", SessionMode::Timer), ("guided", SessionMode::Guided), ("breathing", SessionMode::BoxBreath)];

/// The running page's end of a session, built by the window.
#[derive(Debug)]
pub struct RunningControls {
    pub first: gtk::Button,
    pub second: gtk::Button,
    pub discard: gtk::Button,
    /// The note caption and field, shown or hidden together.
    pub note: gtk::Widget,
    pub note_view: gtk::TextView,
}

// ── GObject impl ──────────────────────────────────────────────────────────────

/// Which chooser a Setup bell row opens.
#[derive(Clone, Copy)]
enum Choose {
    Sound,
    Pattern,
}

/// A Setup-view bell block; the end bell's edits the current mode's
/// end bell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SetupBell {
    Starting,
    End,
    Cue(Phase),
}

impl SetupBell {
    const ALL: [Self; 6] = [Self::Starting, Self::End, Self::Cue(Phase::In), Self::Cue(Phase::HoldIn), Self::Cue(Phase::Out), Self::Cue(Phase::HoldOut)];

    fn slot(self, mode: meditate_core::SessionMode) -> BellSlot {
        match self {
            Self::Starting => BellSlot::Starting,
            Self::End => BellSlot::End(mode),
            Self::Cue(phase) => BellSlot::BoxBreathCue(phase),
        }
    }

    fn expander(self, view: &TimerView) -> &adw::ExpanderRow {
        match self {
            Self::Starting => &view.starting_bell_row,
            Self::End => &view.end_bell_row,
            Self::Cue(Phase::In) => &view.boxbreath_phase_in_row,
            Self::Cue(Phase::HoldIn) => &view.boxbreath_phase_holdin_row,
            Self::Cue(Phase::Out) => &view.boxbreath_phase_out_row,
            Self::Cue(Phase::HoldOut) => &view.boxbreath_phase_holdout_row,
        }
    }
}

#[derive(Debug, Default, CompositeTemplate)]
#[template(resource = "/io/github/janekbt/Meditate/ui/timer_view.ui")]
pub struct TimerView {
    // Template children
    #[template_child] pub streak_label:          TemplateChild<gtk::Label>,
    #[template_child] pub mode_toggle_group:     TemplateChild<adw::ToggleGroup>,
    #[template_child] pub big_time_label:         TemplateChild<gtk::Label>,
    #[template_child] pub stopwatch_mode_row:     TemplateChild<adw::SwitchRow>,
    #[template_child] pub keep_screen_awake_row:  TemplateChild<adw::SwitchRow>,
    #[template_child] pub auto_finish_row:        TemplateChild<adw::SwitchRow>,
    #[template_child] pub presets_section:       TemplateChild<adw::Clamp>,
    #[template_child] pub presets_group:         TemplateChild<adw::PreferencesGroup>,
    #[template_child] pub save_settings_btn:     TemplateChild<gtk::Button>,
    #[template_child] pub manage_presets_btn:    TemplateChild<gtk::Button>,
    #[template_child] pub boxbreath_inputs:       TemplateChild<gtk::Box>,
    #[template_child] pub guided_section:         TemplateChild<adw::Clamp>,
    #[template_child] pub guided_selected_row:    TemplateChild<adw::ActionRow>,
    #[template_child] pub open_file_btn:          TemplateChild<gtk::Button>,
    #[template_child] pub import_file_btn:        TemplateChild<gtk::Button>,
    #[template_child] pub guided_files_group:     TemplateChild<adw::PreferencesGroup>,
    #[template_child] pub manage_guided_files_btn: TemplateChild<gtk::Button>,
    #[template_child] pub local_folder_btn:      TemplateChild<gtk::Button>,
    #[template_child] pub phase_tiles_grid:       TemplateChild<gtk::Grid>,
    #[template_child] pub start_btn:             TemplateChild<gtk::Button>,
    #[template_child] pub session_group:          TemplateChild<adw::PreferencesGroup>,
    #[template_child] pub cues_signal_toggle:      TemplateChild<adw::ToggleGroup>,
    #[template_child] pub duration_row:            TemplateChild<adw::ActionRow>,
    #[template_child] pub duration_value_label:    TemplateChild<gtk::Label>,
    #[template_child] pub setup_label_enabled_row: TemplateChild<adw::ExpanderRow>,
    #[template_child] pub setup_label_chooser_row: TemplateChild<adw::ActionRow>,
    #[template_child] pub starting_bell_row:        TemplateChild<adw::ExpanderRow>,
    #[template_child] pub preparation_time_row:     TemplateChild<adw::ExpanderRow>,
    #[template_child] pub preparation_time_secs_row:TemplateChild<adw::SpinRow>,
    #[template_child] pub interval_bells_enabled_row: TemplateChild<adw::ExpanderRow>,
    #[template_child] pub interval_bells_row:       TemplateChild<adw::ActionRow>,
    #[template_child] pub end_bell_row:            TemplateChild<adw::ExpanderRow>,
    #[template_child] pub boxbreath_phase_section:         TemplateChild<adw::Clamp>,
    #[template_child] pub boxbreath_master_row:           TemplateChild<adw::ExpanderRow>,
    #[template_child] pub boxbreath_phase_in_row:                  TemplateChild<adw::ExpanderRow>,
    #[template_child] pub boxbreath_phase_holdin_row:                  TemplateChild<adw::ExpanderRow>,
    #[template_child] pub boxbreath_phase_out_row:                  TemplateChild<adw::ExpanderRow>,
    #[template_child] pub boxbreath_phase_holdout_row:                  TemplateChild<adw::ExpanderRow>,
    #[template_child] pub time_unit_label:        TemplateChild<gtk::Label>,
    #[template_child] pub time_btn:               TemplateChild<gtk::Button>,
    #[template_child] pub session_summary_row:    TemplateChild<adw::ActionRow>,
    #[template_child] pub bells_summary_row:      TemplateChild<adw::ActionRow>,
    #[template_child] pub session_page:           TemplateChild<adw::NavigationPage>,
    #[template_child] pub bells_page:             TemplateChild<adw::NavigationPage>,
    #[template_child] pub session_toolbar:        TemplateChild<adw::ToolbarView>,
    #[template_child] pub bells_toolbar:          TemplateChild<adw::ToolbarView>,

    // ── Active session state ─────────────────────────────────────────
    // Only one session runs at a time across the three modes.
    // The high-level state (Idle / Preparing / Running / Overtime /
    // Paused / Done) is derived from `core_session.ui_state()` —
    // Session retains its `Stopped` phase + the saved duration after
    // a session ends, so the Done view reads both off the Session
    // until the shell drops it at reset_mode.
    /// What the active session's Start fixed (`None` without one):
    /// Save, the crash backup and Discard read it.
    started: RefCell<Option<meditate_core::session::Started>>,
    /// The crash backup's writes and clears; a failed one is tried again.
    backup: RefCell<meditate_core::session::BackupRetry>,
    /// The retry of a failed backup write or clear is scheduled.
    backup_retrying: Cell<bool>,

    /// Active glib timeout handle (at most one mode runs at a time).
    tick_source: RefCell<Option<glib::SourceId>>,

    /// Slow heartbeat that refreshes the crash-recovery snapshot's
    /// `accumulated_secs`. Separate from `tick_source` so the 1 Hz
    /// running-display tick can stay decoupled from the on-disk
    /// snapshot write (which is ~hundreds of µs of eMMC fsync). One
    /// fire per ~60s while a session is in flight; cleared at
    /// `reset_mode`.
    snapshot_tick_source: RefCell<Option<glib::SourceId>>,

    /// Held PatternPlayback handle for the most recent bell or
    /// phase-cue vibration. Replacing it with a new handle drops the
    /// previous one — the Drop impl fires `Vibrate(app_id, [])` to
    /// cancel any pattern still playing — so newest-wins overlap
    /// behaviour is automatic.
    current_vibration: RefCell<Option<crate::vibration::PatternPlayback>>,
    /// Bumped by every stop of the signals: a vibration still waiting
    /// for its bell's lead-in is dropped.
    signal_gen: Cell<u64>,
    /// Cookie returned by `gtk::Application::inhibit` while a session
    /// is running and the active mode's keep-screen-awake toggle is
    /// on. 0 means "no inhibit held". Released on every `timer-stopped`
    /// emit site (user-stop, countdown finish, breath finish).
    screen_awake_cookie: Cell<u32>,
    /// Weak ref to the running-page time label for live updates.
    running_label: RefCell<Option<gtk::Label>>,
    /// The running page's buttons and note, set from core's button
    /// set by `refresh_end_buttons`. Dropped when the page pops.
    running_controls: RefCell<Option<RunningControls>>,
    /// The buttons the row last showed, so a tick that changes none
    /// doesn't restyle them.
    drawn_buttons: Cell<Option<meditate_core::session::EndButtons>>,
    /// Currently-selected countdown duration in seconds, set by preset
    /// chips or the "Custom" dialog. Default 10 min; used as the target
    /// when the user taps Start (and Stopwatch Mode is off).
    countdown_target_secs: Cell<u32>,
    /// A rebuild queued by a write (`queue_presets_rebuild`).
    presets_rebuild_queued: RefCell<Option<glib::SourceId>>,
    /// The open Manage Bells list's rebuild, while that page lives.
    pub(crate) manage_bells: RefCell<crate::Rebuilder>,
    /// The Setup view's bell blocks, built in `setup_bells`.
    bells: std::cell::OnceCell<Vec<(SetupBell, super::bell_rows::BellRows)>>,
    /// The Setup view's bell Volume rows, set from stored state by
    /// `refresh_volume_rows`.
    volume_rows: RefCell<Vec<(SetupBell, crate::volume_row::VolumeRow)>>,
    /// Starred-preset rows currently attached to `presets_group`,
    /// paired with their preset uuid. Tracked so the list can be
    /// rebuilt cleanly on mode switch / sync update without leaking
    /// rows from the previous mode.
    starred_preset_rows: RefCell<Vec<(adw::ActionRow, String)>>,
    /// Setup is showing stored values: its widgets' handlers save nothing
    /// (a never-saved default would become a synced event).
    loading: Cell<bool>,
    /// The window was closed while Save wrote: it closes once Save did.
    close_after_save: Cell<bool>,
    /// A Save write is in flight; a second tap must not insert twice.
    saving: Cell<bool>,
    /// The open "Discard Session?" question, closed when the session
    /// saves itself under it.
    discard_dialog: RefCell<Option<adw::AlertDialog>>,

    // ── Guided meditation state ──────────────────────────────────────
    /// Transient "Open File" pick — set when the user picks a file via
    /// the file dialog, cleared when they tap Import File (which
    /// promotes it into the library) or pick a starred row from the
    /// list. Drives the hero countdown's target during a guided run.
    guided: RefCell<meditate_core::guided::GuidedChoice>,
    /// The last mode and file were read back: only from then on may a
    /// shown selection or mode overwrite them.
    choice_restored: Cell<bool>,
    /// Starred guided-file rows currently attached to the home-list
    /// group. Same shape as `starred_preset_rows` so the rebuild path
    /// can drain and re-add cleanly without leaking rows.
    starred_guided_rows: RefCell<Vec<adw::ActionRow>>,
    /// The pickable starred rows by key (`<uuid>` or `local:<id>`) with
    /// their check, so the selected one is marked in place (#189).
    starred_guided_checks: RefCell<Vec<(String, adw::ActionRow, gtk::Image)>>,
    /// Active gst playbin instance during a Guided session. Set by
    /// `start_session`'s Guided arm, paused/resumed alongside the
    /// hero countdown, and torn down (Drop runs set_state(Null) +
    /// removes the bus signal-watch) on every session-end path.
    guided_playback: RefCell<Option<crate::guided::GuidedPlayback>>,

    // ── Breathing (Box Breath) state ─────────────────────────────────
    /// Four phase durations. Defaults 4/4/4/4 (classic box breathing).
    breathing_pattern: Cell<BreathPattern>,
    /// Total session length in minutes, drives the hero label and the
    /// cycle-aligned stop condition.
    breathing_session_secs: Cell<u32>,
    /// Per-phase stepper buttons + value labels, indexed 0..=3 (In, HoldIn,
    /// Out, HoldOut). Kept so `refresh_phase_tiles` can update the displayed
    /// values without rebuilding the DOM.
    phase_value_labels: RefCell<[Option<gtk::Label>; 4]>,
    /// Boot-time anchor at session start. Suspend-resilient (see boot_time_now).
    start_boot_time: Cell<Option<std::time::Duration>>,
    /// `meditate_core::session::Session` — the portable state machine
    /// that owns prep / running / overtime / box-breath / bells /
    /// pause logic. Sole source of truth for elapsed time across
    /// every mode and phase.
    /// `Some` between start_session and on_stop / finish_overtime /
    /// add_overtime_and_finish; `None` while idle.
    pub(super) core_session: RefCell<Option<CoreSession>>,
    /// The session as a media player in the shell; `None` without one.
    media_player: RefCell<Option<crate::mpris::Player>>,
    /// The player couldn't be registered: no retry until the next session.
    media_failed: Cell<bool>,
}

#[glib::object_subclass]
impl ObjectSubclass for TimerView {
    const NAME: &'static str = "TimerView";
    type Type = super::TimerView;
    type ParentType = gtk::Widget;

    fn class_init(klass: &mut Self::Class) {
        klass.bind_template();
        klass.set_layout_manager_type::<gtk::BinLayout>();
    }

    fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
        obj.init_template();
    }
}

impl ObjectImpl for TimerView {
    fn signals() -> &'static [Signal] {
        static SIGNALS: OnceLock<Vec<Signal>> = OnceLock::new();
        SIGNALS.get_or_init(|| {
            vec![
                Signal::builder("timer-started").build(),
                Signal::builder("timer-stopped").build(),
            ]
        })
    }

    fn constructed(&self) {
        self.parent_constructed();
        // Defaults match the blueprint's hero label (`00:10`) and the
        // canonical 4-4-4-4 / 5-min box-breath baseline. The core
        // constants pin them across shells; `load_*_settings`
        // overrides from the DB in a moment.
        self.countdown_target_secs.set(meditate_core::session::TIMER_DEFAULT_SECS);
        self.breathing_pattern.set(BreathPattern::box_breath());
        self.breathing_session_secs.set(meditate_core::session::BREATHING_DEFAULT_SECS);
        self.setup_bells();
        // A mode's text wraps instead of being cut; its label stays what a screen reader says.
        for i in 0..self.mode_toggle_group.n_toggles() {
            let toggle = self.mode_toggle_group.toggle(i).expect("a mode");
            toggle.set_child(Some(&gtk::Label::builder().label(toggle.label().unwrap_or_default())
                .wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).justify(gtk::Justification::Center).build()));
        }
        self.setup_buttons();
        // Back from a chooser: the bells' sound or pattern may be renamed
        // or gone. The rows sit on the Bells page (#20), which a pop
        // shows again without mapping this view.
        let view = self.obj().downgrade();
        self.bells_page.connect_shown(move |_| {
            if let Some(view) = view.upgrade() {
                view.imp().refresh_bell_row_names();
            }
        });
        self.build_phase_tiles();
        self.configure_preparation_time_secs_row();
        self.setup_volume_rows();
    }

    fn dispose(&self) {
        self.cancel_tick();
        if let Some(w) = self.obj().first_child() { w.unparent() }
    }
}

impl WidgetImpl for TimerView {}

// ── Button wiring ─────────────────────────────────────────────────────────────

impl TimerView {
    fn setup_buttons(&self) {
        let obj = self.obj();

        // Mode toggle — Adw.ToggleGroup is one-of-N, so one
        // active-name change per switch. Single notify handler.
        self.mode_toggle_group.connect_active_name_notify(clone!(
            #[weak(rename_to = this)] obj,
            move |_| {
                this.imp().on_mode_switched();
            }
        ));

        // The mode's own Stopwatch, Keep Screen Awake and Auto-Finish.
        use meditate_core::settings_keys::{auto_finish_key_for_mode, keep_screen_awake_key_for_mode, stopwatch_key_for_mode};
        for (row, key) in [
            (&*self.stopwatch_mode_row, stopwatch_key_for_mode as fn(_) -> _),
            (&*self.keep_screen_awake_row, keep_screen_awake_key_for_mode),
            (&*self.auto_finish_row, auto_finish_key_for_mode),
        ] {
            row.connect_active_notify(clone!(
                #[weak(rename_to = this)] obj,
                move |row| { this.imp().save_switch(row, key(this.imp().current_mode()), row.is_active()); }
            ));
        }
        // Stopwatch flips the hero, the Duration row and the end bell.
        self.stopwatch_mode_row.connect_active_notify(clone!(
            #[weak(rename_to = this)] obj,
            move |_| if !this.imp().loading.get() { this.imp().refresh_stopwatch_dependent_ui(); }
        ));
        // Switches shared by every mode, on the Bells page.
        for (row, key) in [
            (&*self.preparation_time_row, meditate_core::settings_keys::PREPARATION_TIME_ACTIVE_KEY),
            (&*self.interval_bells_enabled_row, meditate_core::settings_keys::INTERVAL_BELLS_ACTIVE_KEY),
            (&*self.boxbreath_master_row, meditate_core::settings_keys::BOXBREATH_CUES_ACTIVE_KEY),
        ] {
            row.connect_enable_expansion_notify(clone!(
                #[weak(rename_to = this)] obj,
                move |row| { this.imp().save_switch(row, key, row.enables_expansion()); }
            ));
        }

        self.start_btn.connect_clicked(clone!(
            #[weak(rename_to = this)] obj,
            move |_| this.imp().on_start()
        ));

        // ── Session and Bells pages (#20) ───────────────────────────
        // The time opens the Duration dialog wherever the Duration row
        // would; elsewhere (Guided, Stopwatch) it doesn't react at all.
        self.time_btn.connect_clicked(clone!(
            #[weak(rename_to = this)] obj,
            move |_| this.imp().on_time_tapped()
        ));
        let follow_duration_row = clone!(
            #[weak(rename_to = this)] obj,
            move |row: &adw::ActionRow| {
                let on = row.is_visible() && row.is_sensitive();
                this.imp().time_btn.set_can_target(on);
                this.imp().time_btn.set_focusable(on);
            }
        );
        follow_duration_row(&self.duration_row);
        for prop in ["visible", "sensitive"] {
            let follow = follow_duration_row.clone();
            self.duration_row.connect_notify_local(Some(prop), move |row, _| follow(row));
        }
        for (row, page) in [
            (self.session_summary_row.get(), self.session_page.get()),
            (self.bells_summary_row.get(), self.bells_page.get()),
        ] {
            row.connect_activated(clone!(
                #[weak(rename_to = this)] obj,
                #[weak] page,
                move |_| {
                    if let Some(window) = this.root().and_downcast::<crate::window::MeditateWindow>() {
                        window.push_page(&page);
                    }
                }
            ));
            page.connect_hidden(clone!(
                #[weak(rename_to = this)] obj,
                move |_| {
                    // The Bells page holds Volume rows; a preview stops with it.
                    crate::sound::stop_preview();
                    this.imp().refresh_setup_summaries();
                }
            ));
        }
        self.session_toolbar.add_bottom_bar(&self.build_start_bar());
        self.bells_toolbar.add_bottom_bar(&self.build_start_bar());

        // ── Duration row: tap opens the H:M dialog ──────────────────
        // The only entry point for setting an ad-hoc Timer duration
        // (one not in any saved preset). Greyed out when stopwatch
        // mode is on — the planned-duration concept doesn't apply.
        self.duration_row.connect_activated(clone!(
            #[weak(rename_to = this)] obj,
            move |_| this.imp().show_custom_time_dialog(),
        ));

        // ── Save Settings / Manage Presets buttons ──────────────────
        // Both push the same chooser NavigationPage — the variant
        // (Save vs Manage) determines whether the synthetic "Create
        // new preset…" row appears, whether row taps trigger an
        // override-confirmation dialog, and whether rename/delete
        // suffix buttons render.
        self.save_settings_btn.connect_clicked(clone!(
            #[weak(rename_to = this)] obj,
            move |_| {
                let imp = this.imp();
                let Some(app) = imp.get_app() else { return; };
                let Some(window) = this.root()
                    .and_downcast::<crate::window::MeditateWindow>()
                else { return; };
                let session_mode: crate::db::SessionMode = imp.current_mode();
                if !meditate_core::preset_config::mode_supports_presets(session_mode) {
                    return;
                }
                // A failure has said so already.
                let Some(snapshot) = imp.snapshot_current_setup() else { return; };
                window.push_presets_chooser(&app, session_mode, crate::presets::ChooserMode::Save { snapshot: snapshot.into() });
            },
        ));
        self.manage_presets_btn.connect_clicked(clone!(
            #[weak(rename_to = this)] obj,
            move |_| {
                let imp = this.imp();
                let Some(app) = imp.get_app() else { return; };
                let Some(window) = this.root()
                    .and_downcast::<crate::window::MeditateWindow>()
                else { return; };
                let session_mode: crate::db::SessionMode = imp.current_mode();
                if !meditate_core::preset_config::mode_supports_presets(session_mode) {
                    return;
                }
                window.push_presets_chooser(&app, session_mode, crate::presets::ChooserMode::Manage);
            },
        ));

        // ── Guided-mode buttons ─────────────────────────────────────
        // Open File: pop the gtk::FileDialog, on success populate the
        // Selected row + hero countdown, ungrey Import.
        self.open_file_btn.connect_clicked(clone!(
            #[weak(rename_to = this)] obj,
            move |_| {
                let this_for_pick = this.clone();
                crate::guided::pick_file_for_open(this.upcast_ref(), move |picked| {
                    use crate::guided::OpenFile;
                    let imp = this_for_pick.imp();
                    // Core drops a late result and gives back the choice a failed one replaced.
                    let mut choice = imp.guided.borrow_mut();
                    let changed = match picked {
                        OpenFile::Reading { name, path } => {
                            choice.open_file(name, path);
                            true
                        }
                        OpenFile::Read(pick) => choice.open_file_read(&pick.path, Some(pick.duration_secs)),
                        OpenFile::Failed { path } => choice.open_file_read(&path, None),
                    };
                    drop(choice);
                    if !changed {
                        return;
                    }
                    imp.refresh_guided_selected_row();
                    // A read can end seconds later, in a session: its time stays.
                    if imp.ui_state() == UiState::Idle {
                        imp.refresh_hero_for_idle();
                    }
                });
            },
        ));

        // Import File: take the current transient pick, run the name
        // dialog → transcode → DB insert pipeline, and on success
        // promote the row into the starred list. The button is greyed
        // when there's no transient pick to import (toggled in
        // refresh_guided_selected_row).
        self.import_file_btn.connect_clicked(clone!(
            #[weak(rename_to = this)] obj,
            move |_| {
                let imp = this.imp();
                let Some(app) = imp.get_app() else { return; };
                let Some(pick) = imp.guided.borrow().pick().cloned() else { return; };
                let this_for_done = this.clone();
                crate::guided::import_picked_file(
                    this.upcast_ref(),
                    &app,
                    pick,
                    move |row| {
                        // Promote the freshly-imported row into the
                        // Selected slot — it stays as the active pick
                        // (now with a uuid attached), so the user can
                        // hit Start without re-tapping anything.
                        let imp = this_for_done.imp();
                        imp.guided.borrow_mut().imported(library_pick(&row));
                        imp.rebuild_starred_guided_list();
                        imp.refresh_guided_selected_row();
                        // Under a session the running time stays.
                        if imp.ui_state() == UiState::Idle {
                            imp.refresh_hero_for_idle();
                        }
                    },
                );
            },
        ));

        // Manage Files: push the chooser NavigationPage. On every
        // change inside (rename / star toggle / delete / import),
        // refresh the home-list so the Setup view reflects state.
        self.manage_guided_files_btn.connect_clicked(clone!(
            #[weak(rename_to = this)] obj,
            move |_| {
                let imp = this.imp();
                let Some(app) = imp.get_app() else { return; };
                let Some(window) = this.root()
                    .and_downcast::<crate::window::MeditateWindow>()
                else { return; };
                let this_for_changed = this.clone();
                window.push_guided_files_chooser(
                    &app,
                    move || {
                        let imp = this_for_changed.imp();
                        imp.rebuild_starred_guided_list();
                        imp.follow_selected_guided_file();
                    },
                );
            },
        ));

        // Local Folder: browse the user's own folder; a tapped file
        // becomes the current file, played in place.
        self.local_folder_btn.connect_clicked(clone!(
            #[weak(rename_to = this)] obj,
            move |_| {
                let imp = this.imp();
                let Some(app) = imp.get_app() else { return; };
                let Some(window) = this.root()
                    .and_downcast::<crate::window::MeditateWindow>()
                else { return; };
                let this_for_pick = this.clone();
                window.push_local_folder_page(&app, std::rc::Rc::new(move |pick| {
                    this_for_pick.imp().select_local_pick(pick);
                }));
            },
        ));
        // A scan or a length read: refresh Starred Files.
        let weak = obj.downgrade();
        crate::local_folder::on_change(move || {
            let Some(this) = weak.upgrade() else { return false };
            this.imp().on_local_folder_change();
            true
        });

        // A label renamed or deleted in the chooser (or by sync) shows
        // as it is now when the row is back on screen.
        self.setup_label_chooser_row.connect_map(clone!(
            #[weak(rename_to = this)] obj,
            move |_| this.imp().refresh_setup_label_chooser_subtitle()
        ));

        self.setup_cues_signal_mode_toggle();

        // ── Setup-page label expander ───────────────────────────────
        // Master toggle persists `label_active_<mode>`; the inner
        // chooser-row pushes the label chooser and persists the
        // selected uuid per-mode.
        self.setup_label_enabled_row.connect_enable_expansion_notify(clone!(
            #[weak(rename_to = this)] obj,
            move |row| {
                let imp = this.imp();
                if imp.loading.get() { return; }
                let on = row.enables_expansion();
                let mode = imp.current_mode();
                if let Some(app) = imp.get_app() {
                    setting_saved(row, "timer.setting", app.with_db(|db| meditate_core::labels::set_active_for_mode(db, mode, on)));
                }
                imp.refresh_setup_label_chooser_subtitle();
            }
        ));
        self.setup_label_chooser_row.connect_activated(clone!(
            #[weak(rename_to = this)] obj,
            move |_| {
                let imp = this.imp();
                let Some(app) = imp.get_app() else { return; };
                let Some(window) = this.root()
                    .and_then(|r| r.downcast::<crate::window::MeditateWindow>().ok())
                else { return; };
                let mode = imp.current_mode();
                // Unreadable (said): no chooser that ticks nothing.
                let Some(current) = setup_read(&app, |db| meditate_core::labels::resolve_label_for_mode(db, mode)) else { return; };
                let current_id = current.map(|l| l.id);
                let this_for_pick = this.clone();
                window.push_label_chooser(&app, current_id, move |label| {
                    let imp2 = this_for_pick.imp();
                    let mode = imp2.current_mode();
                    imp2.persist_label_uuid_for_mode(mode, label.uuid.as_str());
                    imp2.refresh_setup_label_chooser_subtitle();
                });
            }
        ));

        // "Manage Bells" row — tap pushes the bell-library NavigationPage.
        self.interval_bells_row.connect_activated(clone!(
            #[weak(rename_to = this)] obj,
            move |_| {
                let imp = this.imp();
                let Some(app) = imp.get_app() else { return; };
                let Some(window) = this.root()
                    .and_then(|r| r.downcast::<crate::window::MeditateWindow>().ok())
                else { return; };
                window.push_bells_page(&app);
            }
        ));

        // Preparation Time SpinRow — value persisted as a plain integer
        // string, parsed on read via `meditate_core::format::parse_prep_secs`
        // so out-of-range or garbage values can never crash the shell.
        self.preparation_time_secs_row.connect_notify_local(
            Some("value"),
            clone!(
                #[weak(rename_to = this)] obj,
                move |row, _| {
                    let imp = this.imp();
                    if imp.loading.get() { return; }
                    let v = row.value().round() as i64;
                    let v = v.clamp(
                        i64::from(meditate_core::format::PREP_SECS_MIN),
                        i64::from(meditate_core::format::PREP_SECS_MAX),
                    );
                    if let Some(app) = imp.get_app() {
                        setting_saved(row, "timer.setting", app.with_db(|db| db.set_setting(meditate_core::settings_keys::PREPARATION_TIME_SECS_KEY, &v.to_string())));
                    }
                }
            ),
        );
    }

    /// Set the SpinRow's adjustment to the bell prep-time bounds. Called
    /// once at construction; `load_setup` shows the stored value.
    fn configure_preparation_time_secs_row(&self) {
        let adj = gtk::Adjustment::new(
            f64::from(meditate_core::format::PREP_SECS_DEFAULT),
            f64::from(meditate_core::format::PREP_SECS_MIN),
            f64::from(meditate_core::format::PREP_SECS_MAX),
            5.0, 15.0, 0.0,
        );
        self.preparation_time_secs_row.set_adjustment(Some(&adj));
    }

    /// The per-mode Cues toggle at the top of the Session group saves
    /// to the mode on screen; `load_setup` shows it.
    fn setup_cues_signal_mode_toggle(&self) {
        self.cues_signal_toggle.connect_active_name_notify(clone!(
            #[weak(rename_to = this)] self.obj(),
            move |tg| {
                show_no_vibration_note(tg);
                let imp = this.imp();
                // Loading the stored value writes nothing back.
                if imp.loading.get() { return; }
                let Some(app) = imp.get_app() else { return; };
                let Some(name) = tg.active_name() else { return; };
                let mode = crate::db::SignalMode::from_db_str(&name).unwrap_or(crate::db::SignalMode::Both);
                let key = meditate_core::settings_keys::signal_mode_key_for_mode(imp.current_mode());
                if setting_saved(tg, "timer.setting", app.with_db(|db| db.set_setting(key, mode.as_db_str()))) {
                    // A muted bell drops out of the counts.
                    imp.refresh_setup_summaries();
                }
            }
        ));
    }

    /// Hold a suspend inhibit while the session runs (not while
    /// paused), plus an idle inhibit when the mode's keep-screen-awake
    /// setting is on. Says so when the system refuses it.
    /// Cookie is stashed on `screen_awake_cookie`;
    /// release_screen_awake_lock uninhibits and clears it. No-op if
    /// the cookie is already held (idempotent).
    pub(crate) fn acquire_screen_awake_lock(
        &self,
        app: &crate::application::MeditateApplication,
    ) {
        if self.screen_awake_cookie.get() != 0 { return; }
        let mode = self.current_mode();
        let keep_screen_on = app
            .with_db(|db| meditate_core::settings_keys::keep_screen_awake_from_db(db, mode))
            .and_then(Result::ok)
            .unwrap_or(false);
        let window = app.active_window();
        let cookie = app.inhibit(
            window.as_ref(),
            inhibit_flags(keep_screen_on),
            Some(&gettext("Meditation session running")),
        );
        if cookie == 0 {
            crate::db::show_failure_in_view(gettext("Couldn't keep the computer awake for the bells. Turn off automatic suspend while you meditate."));
        }
        self.screen_awake_cookie.set(cookie);
    }

    /// Release the inhibit cookie acquired at session start, if
    /// any. Idempotent.
    pub(crate) fn release_screen_awake_lock(
        &self,
        app: &crate::application::MeditateApplication,
    ) {
        let cookie = self.screen_awake_cookie.get();
        if cookie == 0 { return; }
        app.uninhibit(cookie);
        self.screen_awake_cookie.set(0);
    }

    /// Build every Setup-view bell's Volume row: save the level when
    /// its slider rests, then play the bell at it.
    fn setup_volume_rows(&self) {
        let obj = self.obj();
        let mut installed = Vec::new();
        for key in SetupBell::ALL {
            let row = &self.bell(key).volume_row;
            let view = obj.downgrade();
            let target = {
                let view = view.clone();
                move || Some(key.slot(view.upgrade()?.imp().current_mode()))
            };
            let save = move |&slot: &BellSlot, volume| {
                let app = view.upgrade()?.imp().get_app()?;
                let this = view.upgrade()?;
                // No preview of a level that springs back.
                if !setting_saved(key.expander(this.imp()), "bell_volume.write", app.with_db(|db| edit_slot_bell(db, slot, &SlotEdit { volume: Some(volume), ..Default::default() }))) {
                    return None;
                }
                Some((setup_slot_bell(&app, slot)?.cue.sound_uuid.into_string(), crate::sound::preview_breath(&app, slot)))
            };
            installed.push((key, crate::volume_row::VolumeRow::install(row, target, save)));
        }
        *self.volume_rows.borrow_mut() = installed;
        self.refresh_volume_rows();
    }

    /// Save every level whose slider hasn't rested yet.
    fn flush_volume_rows(&self) {
        for (_, row) in self.volume_rows.borrow().iter() {
            row.flush();
        }
    }

    /// Show every Setup-view bell's stored volume (the end bell's for
    /// the current mode).
    pub(crate) fn refresh_volume_rows(&self) {
        let Some(app) = self.get_app() else { return; };
        // A level still settling belongs to the bell and mode it was set in.
        self.flush_volume_rows();
        let mode: meditate_core::SessionMode = self.current_mode();
        for (key, row) in self.volume_rows.borrow().iter() {
            let slot = key.slot(mode);
            // Unreadable: no key or wheel step from the level it shows.
            let bell = setup_slot_bell(&app, slot);
            row.set_sensitive(bell.is_some());
            if let Some(bell) = bell {
                row.set_volume(bell.cue.volume);
            }
        }
    }

    /// Build every Setup bell's Type, Sound, Volume and Pattern rows
    /// into its expander and wire them, and the expander's switch.
    fn setup_bells(&self) {
        let obj = self.obj();
        let mut bells = Vec::new();
        for key in SetupBell::ALL {
            let rows = super::bell_rows::BellRows::new(&match key {
                SetupBell::Cue(_) => gettext("Sound"),
                _ => gettext("Bell Sound"),
            });
            let expander = key.expander(self);
            rows.add_to(|row| expander.add_row(row));
            expander.connect_enable_expansion_notify(clone!(
                #[weak(rename_to = this)] obj,
                move |row| this.imp().save_bell(key, &SlotEdit { on: Some(row.enables_expansion()), ..Default::default() })
            ));
            rows.connect_signal(clone!(
                #[weak(rename_to = this)] obj,
                move |mode| this.imp().save_bell(key, &SlotEdit { signal_mode: Some(mode), ..Default::default() })
            ));
            rows.sound_row.connect_activated(clone!(
                #[weak(rename_to = this)] obj,
                move |_| this.imp().choose_bell(key, Choose::Sound)
            ));
            rows.pattern_row.connect_activated(clone!(
                #[weak(rename_to = this)] obj,
                move |_| this.imp().choose_bell(key, Choose::Pattern)
            ));
            bells.push((key, rows));
        }
        // An expander row only appends: Preparation Time goes back under the bell's rows.
        self.starting_bell_row.remove(&*self.preparation_time_row);
        self.starting_bell_row.add_row(&*self.preparation_time_row);
        let _ = self.bells.set(bells);
    }

    fn bell(&self, key: SetupBell) -> &super::bell_rows::BellRows {
        let bells = self.bells.get().expect("setup_bells runs in constructed");
        &bells.iter().find(|(k, _)| *k == key).expect("every SetupBell is built").1
    }

    /// Save the user's flip of a switch under `key`; loading saves nothing.
    fn save_switch(&self, row: &impl IsA<gtk::Widget>, key: &str, on: bool) {
        if self.loading.get() { return; }
        let Some(app) = self.get_app() else { return; };
        setting_saved(row, "timer.setting", app.with_db(|db| db.set_setting(key, meditate_core::format_bool(on))));
    }

    /// Save the user's change to a Setup bell; loading it saves nothing.
    fn save_bell(&self, key: SetupBell, edit: &SlotEdit) {
        if self.loading.get() { return; }
        self.save_slot(key, key.slot(self.current_mode()), edit);
    }

    fn save_slot(&self, key: SetupBell, slot: BellSlot, edit: &SlotEdit) {
        let Some(app) = self.get_app() else { return; };
        // On the Bells page, so a failed save says so there.
        setting_saved(key.expander(self), "timer.setting", app.with_db(|db| edit_slot_bell(db, slot, edit)));
    }

    /// Open the sound or pattern chooser for a Setup bell; a pick is
    /// saved for the bell and mode it was opened for.
    fn choose_bell(&self, key: SetupBell, what: Choose) {
        let Some(app) = self.get_app() else { return; };
        let obj = self.obj();
        let Some(window) = obj.root().and_downcast::<crate::window::MeditateWindow>() else { return; };
        let slot = key.slot(self.current_mode());
        let Some(cue) = setup_slot_bell(&app, slot).map(|b| b.cue) else { return; };
        let view = obj.clone();
        let picked = move |edit: SlotEdit| {
            view.imp().save_slot(key, slot, &edit);
            view.imp().refresh_bell(key);
        };
        match what {
            Choose::Sound => window.push_sound_chooser(&app, Some(slot), Some(cue.sound_uuid.into_string()), cue.volume, move |uuid| {
                // The row as stored now: a volume dragged since stays (#325).
                picked(SlotEdit { sound_uuid: Some(uuid.as_str().into()), ..Default::default() });
            }),
            Choose::Pattern => window.push_vibrations_chooser(&app, Some(cue.vibration_pattern_uuid.into_string()), move |uuid| {
                picked(SlotEdit { pattern_uuid: Some(uuid.as_str().into()), ..Default::default() });
            }),
        }
    }

    /// Show a Setup bell's stored Type, sound and pattern (kept as shown
    /// when the read fails), saving nothing.
    fn refresh_bell(&self, key: SetupBell) {
        let Some(app) = self.get_app() else { return; };
        let slot = key.slot(self.current_mode());
        let rows = self.bell(key);
        // Unreadable (said): the rows keep what they show, names too.
        let Some(bell) = setup_slot_bell(&app, slot) else { return; };
        rows.show(bell.cue.signal_mode);
        rows.sound_row.set_subtitle(&self.slot_sound_name(slot));
        rows.pattern_row.set_subtitle(&self.slot_pattern_name(slot));
    }

}

/// The name of the row that has the keyboard focus, so a rebuild can
/// give it back (a list rebuilt after every change would otherwise drop
/// the focus on the page's first row).
fn focused_row_name<'a>(mut rows: impl Iterator<Item = &'a adw::ActionRow>) -> Option<String> {
    rows.find(|row| row.is_focus() || row.focus_child().is_some()).map(|row| row.widget_name().to_string())
}

fn refocus_row<'a>(name: Option<&str>, mut rows: impl Iterator<Item = &'a adw::ActionRow>) {
    if let Some(row) = name.and_then(|n| rows.find(|row| row.widget_name() == n)) { row.grab_focus(); }
}

/// #191: a Timer page setting that failed to save says so, and the
/// page shows the saved value again on the next turn (a spin row or
/// toggle is still mid-change inside its handler).
pub(crate) fn setting_saved<T, E: std::fmt::Debug + 'static>(
    anchor: &impl IsA<gtk::Widget>,
    tag: &str,
    result: Option<std::result::Result<T, E>>,
) -> bool {
    if crate::db::write_ok(anchor, tag, result, crate::db::Failed::Save) {
        return true;
    }
    // The Session and Bells pages sit outside the view's widget tree (#20).
    let view = anchor.ancestor(super::TimerView::static_type()).and_downcast::<super::TimerView>()
        .or_else(|| anchor.root().and_downcast::<crate::window::MeditateWindow>().map(|w| w.timer_view()));
    if let Some(view) = view {
        glib::idle_add_local_once(move || { view.imp().load_setup(); });
    }
    false
}

/// On a device that can't vibrate, say under the choice's row what a
/// Vibration or Both choice still plays.
pub(crate) fn show_no_vibration_note(toggle_group: &adw::ToggleGroup) {
    use meditate_core::bells::{no_vibration_note, NoVibrationNote};
    let Some(row) = toggle_group.ancestor(adw::ActionRow::static_type()).and_downcast::<adw::ActionRow>() else {
        return;
    };
    let haptic = crate::application::MeditateApplication::get().is_none_or(|app| app.has_haptic());
    let note = no_vibration_note(super::bell_rows::choice(toggle_group), haptic);
    row.set_subtitle(&match note {
        None => String::new(),
        Some(NoVibrationNote::Silent) => gettext("This device can't vibrate, so nothing plays"),
        Some(NoVibrationNote::SoundOnly) => gettext("This device can't vibrate, so only the sound plays"),
    });
    // The note would take width from the choices until they read "S…";
    // at 360 px the row still fits with every choice whole.
    let whole = note.map_or(-1, |_| toggle_group.measure(gtk::Orientation::Horizontal, -1).1);
    toggle_group.set_size_request(whole, -1);
}

// ── Mode switching ────────────────────────────────────────────────────────────

impl TimerView {
    /// The mode the toggle group shows; exactly one is active.
    pub(crate) fn current_mode(&self) -> SessionMode {
        let name = self.mode_toggle_group.active_name();
        MODE_NAMES.iter().find(|(n, _)| Some(*n) == name.as_deref()).map_or(SessionMode::Timer, |(_, m)| *m)
    }

    /// Called when any of the three mode toggles gains active state.
    fn on_mode_switched(&self) {
        let mode = self.current_mode();
        // An open Undo (a preset's, above all) belongs to the mode left.
        if let Some(window) = self.obj().root().and_downcast::<crate::window::MeditateWindow>() {
            window.dismiss_toasts();
        }
        // The device opens in this mode next time (#22). After the
        // dismiss, so a failed save stays on screen.
        // A failed write says so, but has no Setup value to reload.
        if let Some(app) = self.get_app().filter(|_| self.choice_restored.get()) {
            if let Some(res) = app.with_db(|db| meditate_core::settings_keys::set_last_mode(db, mode)) {
                crate::db::write_ok(&*self.obj(), "mode.remember", Some(res), crate::db::Failed::Save);
            }
        }

        self.load_setup();
    }

    /// Show only `mode`'s rows, by core's table, which the phone
    /// shares. The outer clamps hide, so no empty slot keeps its gap.
    fn apply_setup_visibility(&self, mode: SessionMode) {
        let v = meditate_core::preset_config::setup_visibility(mode);
        self.boxbreath_inputs.set_visible(v.boxbreath);
        self.guided_section.set_visible(v.guided);
        self.boxbreath_phase_section.set_visible(v.boxbreath_phase);
        self.starting_bell_row.set_visible(v.starting_bell);
        self.interval_bells_enabled_row.set_visible(v.interval_bells);
        self.presets_section.set_visible(v.presets);
    }

    /// The shared Duration row: the mode's length, as H:MM; greyed out
    /// for a stopwatch, and in Guided until a file is chosen.
    fn refresh_duration_value_label(&self) {
        let mode = self.current_mode();
        self.duration_value_label.set_label(&meditate_core::format::format_hhmm(self.setup_target_secs(mode)));
        let file = mode != SessionMode::Guided || self.guided.borrow().session_secs().is_some();
        self.duration_row.set_sensitive(file && !self.stopwatch_mode_row.is_active());
        self.refresh_start_sensitive(mode);
    }

    /// Set the hero time display + subtitle to their idle-state values for
    /// whichever mode is currently active.
    fn refresh_hero_for_idle(&self) {
        // Stopwatch flips the hero to "00:00" in any mode — there's
        // no target to display, the running tick will count up from
        // zero. When stopwatch is off the mode-specific target shows
        // (Timer's countdown, Box Breath's session duration, Guided's
        // picked file length).
        let label = meditate_core::format::idle_hero_label(
            meditate_core::bells::DisplayMode::from_stopwatch_flag(self.stopwatch_mode_row.is_active()),
            self.setup_target_secs(self.current_mode()),
        );
        self.big_time_label.set_label(&label);
        // A new guided file changes the Duration too.
        self.refresh_duration_value_label();
    }

    /// What follows the mode's Stopwatch: the hero shows 00:00 or the
    /// target, the Duration row greys out (presets stay: a preset sets
    /// the switch too), and the summaries drop the bells counted from
    /// an end that a stopwatch doesn't have, the End Bell row with them.
    fn refresh_stopwatch_dependent_ui(&self) {
        // The hero refresh takes the Duration row along.
        if self.ui_state() == UiState::Idle {
            self.refresh_hero_for_idle();
        } else {
            self.refresh_duration_value_label();
        }
        self.refresh_setup_summaries();
        self.refresh_end_bell_dependent_ui();
        self.auto_finish_row.set_sensitive(!self.stopwatch_mode_row.is_active());
    }

    /// Mute / restore the End Bell row as a function of the
    /// stopwatch toggle. UI-only override — the persisted
    /// `end_bell_active` setting stays as the user left it, so
    /// flipping stopwatch off brings the previous state back. Shown
    /// quietly, so the row's own handler saves nothing.
    fn refresh_end_bell_dependent_ui(&self) {
        // Stopwatch is a per-mode concept; the cell always reflects
        // the current mode's persisted state, so the gate applies
        // uniformly. The persisted `end_bell_active` setting stays
        // as the user left it — flipping stopwatch off in any mode
        // brings the previous state back.
        let stopwatch_on = self.stopwatch_mode_row.is_active();
        // Unreadable: the row stays as shown, said.
        let Some(app) = self.get_app() else { return; };
        let display = meditate_core::bells::DisplayMode::from_stopwatch_flag(stopwatch_on);
        let Some(state) = setup_read(&app, |db| meditate_core::bells::end_bell_row_state(db, display, self.current_mode())) else { return; };
        self.quietly(|| {
            self.end_bell_row.set_enable_expansion(state.active);
            self.end_bell_row.set_expanded(state.active);
        });
        self.end_bell_row.set_sensitive(state.sensitive);
    }
}

// ── Timer state machine ───────────────────────────────────────────────────────

impl TimerView {
    pub(crate) fn on_start(&self) {
        // Space, a media key or the widget skip the greyed Start: a
        // length still being read starts nothing, before anything else goes.
        if self.guided_reading(self.current_mode()) {
            crate::db::show_in_view(gettext("Reading length"));
            return;
        }
        let mode = self.current_mode();
        // Guided without a file starts nothing and says nothing, before
        // anything goes (as on the phone).
        if mode == SessionMode::Guided && self.guided.borrow().pick().is_none() {
            return;
        }
        // A Volume-row preview doesn't ring into the session, and a
        // level still settling is what the session's bells read.
        crate::sound::stop_preview();
        crate::sound::rearm_audio_error_toast();
        self.flush_volume_rows();
        // Nor can an Undo change its settings: every toast goes.
        if let Some(window) = self.obj().root().and_downcast::<crate::window::MeditateWindow>() {
            window.dismiss_toasts();
        }

        // The shape and the settings as stored, never the page's copy
        // (preparation, bells, cues come from core too), read before the
        // track: a start that can't read them starts nothing.
        // `CoreSession::start` opens in Prep when `prep_secs` is set.
        let pick = if mode == SessionMode::Guided { self.guided.borrow().pick().cloned() } else { None };
        let Some(app) = self.get_app() else { return; };
        let read = app.with_db(|db| CoreSessionSettings::start_from_db(db, mode, &self.guided.borrow()));
        let core_settings = match read {
            Some(Ok(Some(settings))) => settings,
            // Nothing to count down starts nothing; a file of 0 s says so.
            Some(Ok(None)) => {
                if pick.is_some() {
                    crate::db::show_failure_in_view(playback_failed_text());
                } else {
                    // A page that offered Start shows what is stored.
                    self.load_setup();
                }
                return;
            }
            _ => {
                crate::db::show_failure_in_view(gettext("The session didn't start: Meditate can't read its data right now. Try again in a moment."));
                return;
            }
        };
        if let Some(pick) = &pick {
            if crate::guided::local_file_gone(pick) {
                crate::local_folder::show_file_missing(&app);
                return;
            }
            // Audio first: a failure here (corrupt file, missing
            // codec) bails the whole start path so the user sees
            // a toast and the session never enters Running. The
            // track's end slides into Overtime in case the file ends
            // slightly before the probed duration.
            let obj_for_eos = self.obj().clone();
            let obj_for_error = self.obj().clone();
            match crate::guided::GuidedPlayback::start(
                &crate::guided::source_path(pick),
                move |/* on_eos */| {
                    // Core decides: the session's end, or only the
                    // player's past a longer Duration (StopGuidedAudio drops
                    // the track here, from its own callback); nothing once
                    // the tick already reached the end.
                    let imp = obj_for_eos.imp();
                    let now = imp.elapsed_since_start();
                    let effects = imp.core_session.borrow_mut().as_mut()
                        .map(|s| s.enter_overtime(now))
                        .unwrap_or_default();
                    imp.react(&effects);
                },
                move || {
                    // A track that fails mid-session pauses it and says
                    // so; it goes, so Resume runs on without sound.
                    let imp = obj_for_error.imp();
                    *imp.guided_playback.borrow_mut() = None;
                    imp.on_pause();
                    crate::db::show_failure_in_view(gettext("Guided audio stopped playing. Check the sound output, then start the session again."));
                },
            ) {
                Ok(playback) => {
                    *self.guided_playback.borrow_mut() = Some(playback);
                }
                Err(e) => {
                    meditate_core::log("guided.start", &format!("failed: {e}"));
                    crate::db::show_failure_in_view(playback_failed_text());
                    return;
                }
            }
        }

        crate::sound::refresh_bluetooth(&app);
        self.start_boot_time.set(Some(boot_time_now()));
        let (session, start_effects) = CoreSession::start(
            core_settings,
            std::time::Duration::ZERO,
        );
        self.dispatch_session_effects(&start_effects);
        *self.core_session.borrow_mut() = Some(session);

        *self.started.borrow_mut() = Some(meditate_core::session::Started::new(
            meditate_core::time::unix_to_local_iso(unix_now()),
            mode,
            pick.as_ref(),
        ));

        // Crash-recovery snapshot. Initial write with accumulated_secs=0
        // so a process death before the first 60 s heartbeat still
        // leaves a row the next launch can finalise (as a 0-min
        // session — toast still surfaces, Undo trivially dismisses).
        // The snapshot heartbeat rewrites this with the current
        // elapsed every 60 s while the session is in flight.
        self.write_in_progress_snapshot(0, false);
        self.start_snapshot_tick();

        // Inhibit display sleep if the active mode requested it. Cookie
        // released at every timer-stopped emit site (user-stop,
        // countdown finish, breath finish).
        if let Some(app) = self.get_app() {
            self.acquire_screen_awake_lock(&app);
        }

        // The starting bell fires via Session's effects:
        // - No-prep Timer: returned by CoreSession::start and
        //   dispatched above.
        // - With-prep Timer: dispatched by the tick that ends the
        //   preparation.
        // - Box Breath / Guided: starting_bell is None in their
        //   SessionSettings, so no effect ever emits — matches the
        //   prior Timer-only behaviour.

        // Every mode ticks on a timer, so a minimised window or a
        // blank screen doesn't stop the session; Box Breath's
        // DrawingArea frame callback only draws.
        self.start_tick();
        self.media_failed.set(false);
        self.refresh_media();
        self.obj().emit_by_name::<()>("timer-started", &[]);
    }

    fn on_resume(&self) {
        let now = self.elapsed_since_start();
        // Session resumes uniformly; phase is preserved across the
        // pause window so the post-resume timer_state() automatically
        // returns to Preparing or Running based on Session.phase.
        // The gst playbin is the only gtk-side side-resume left.
        if let Some(s) = self.core_session.borrow_mut().as_mut() {
            s.resume(now);
        }
        if let Some(p) = self.guided_playback.borrow().as_ref() {
            p.resume();
        }

        self.start_tick();
        if let Some(app) = self.get_app() {
            self.acquire_screen_awake_lock(&app);
        }
        // Redraw now, not up to a second later with the first tick, so
        // no second looks skipped.
        self.react(&[]);
        self.refresh_media();
        self.obj().emit_by_name::<()>("timer-started", &[]);
    }

    /// Called by the window when the running page's Pause button is pressed.
    pub fn on_pause(&self) {
        // Esc reaches here in any state; overtime can't pause (#126).
        if self.toggle_action() != meditate_core::session::ToggleAction::Pause {
            return;
        }
        self.cancel_tick();

        let now = self.elapsed_since_start();
        // Session decides whether pause is meaningful + what side
        // effects (StopActiveSignals on the leading edge) the shell
        // should run; we just dispatch. The gst playbin pause for
        // Guided is purely a shell mechanism — no Session-level
        // analogue.
        let effects = self
            .core_session
            .borrow_mut()
            .as_mut()
            .map(|s| s.pause(now))
            .unwrap_or_default();
        self.react(&effects);
        if let Some(p) = self.guided_playback.borrow().as_ref() {
            p.pause();
        }
        // A forgotten pause shouldn't keep the computer awake.
        if let Some(app) = self.get_app() {
            self.release_screen_awake_lock(&app);
        }

        self.refresh_media();
    }

    /// End the in-flight session with `f` (stop, finish or add) and
    /// leave the running page showing the ended session's buttons.
    fn end_in_flight<F>(&self, f: F)
    where
        F: FnOnce(&mut CoreSession, Duration) -> Vec<CoreSessionEffect>,
    {
        let now = self.elapsed_since_start();
        let effects = self.core_session.borrow_mut().as_mut().map(|s| f(s, now)).unwrap_or_default();
        self.react(&effects);
    }

    /// Shell side of any end: the track stops, the inhibit goes, the
    /// snapshot holds the final length for a kill before Save, and
    /// the page shows Save and Discard.
    fn session_ended(&self) {
        // Drop runs set_state(Null) + drops the bus signal-watch.
        *self.guided_playback.borrow_mut() = None;
        if let Some(app) = self.get_app() {
            self.release_screen_awake_lock(&app);
        }
        // The heartbeat stops with the session, as on Android: it must
        // not write a saved session's row back on the Done screen.
        self.cancel_snapshot_tick();
        self.write_in_progress_snapshot(self.saved_secs().try_into().unwrap_or(u32::MAX), true);
        self.refresh_media();
    }

    /// Show the session in the shell's media controls, or take it
    /// off once there is no live session.
    fn refresh_media(&self) {
        // A failed registration leaves no player to update or drop.
        if self.media_failed.get() {
            return;
        }
        let now = self.elapsed_since_start();
        let started = self.started.borrow();
        let guided = started.as_ref().and_then(|s| s.guided_name.as_deref());
        let shown = self.core_session.borrow().as_ref().and_then(|s| crate::mpris::shown(s, now, guided));
        drop(started);
        let Some(shown) = shown else {
            self.media_player.take();
            return;
        };
        if let Some(player) = self.media_player.borrow().as_ref() {
            player.update(shown);
            return;
        }
        // A test run puts no player in the desktop's media controls.
        let Some(conn) = self.get_app().and_then(|app| app.dbus_connection()).filter(|_| !cfg!(test)) else { return; };
        let weak = self.obj().downgrade();
        let toggle = move || {
            if let Some(obj) = weak.upgrade() {
                obj.imp().toggle_playback();
            }
        };
        let weak = self.obj().downgrade();
        let raise = move || {
            if let Some(win) = weak.upgrade().and_then(|o| o.root()).and_downcast::<gtk::Window>() {
                win.present();
            }
        };
        let player = crate::mpris::Player::start(&conn, shown, toggle, raise);
        self.media_failed.set(player.is_none());
        *self.media_player.borrow_mut() = player;
    }

    /// Set the running page's buttons and note from core's button set.
    fn refresh_end_buttons(&self) {
        use meditate_core::session::EndButton;
        let Some(buttons) = self.core_session.borrow().as_ref().map(CoreSession::end_buttons) else { return; };
        let controls = self.running_controls.borrow();
        let Some(c) = controls.as_ref() else { return; };
        let changed = self.drawn_buttons.replace(Some(buttons)) != Some(buttons);
        for (btn, which) in [&c.first, &c.second].into_iter().zip(buttons.row()) {
            let Some(which) = which else { continue; };
            // Only Add's label moves, with the overtime.
            if which == EndButton::Add {
                btn.set_label(&overtime_add_button_label(self.overtime()));
            }
            if !changed {
                continue;
            }
            let (label, classes): (Option<String>, &[&str]) = match which {
                EndButton::Pause => (Some(gettext("Pause")), &["pill"]),
                EndButton::Resume => (Some(gettext("Resume")), &["pill", "suggested-action"]),
                EndButton::Save => (Some(gettext("Save")), &["pill", "suggested-action"]),
                EndButton::Add => (None, &["pill", "tabular-nums"]),
            };
            if let Some(label) = label {
                btn.set_label(&label);
            }
            btn.set_css_classes(classes);
            // "+ 03:00 and Save" takes two lines where one doesn't fit.
            if let Some(text) = btn.child().and_downcast::<gtk::Label>() {
                text.set_wrap(true);
                text.set_justify(gtk::Justification::Center);
            }
        }
        if changed {
            c.second.set_visible(buttons.second.is_some());
            c.note.set_visible(buttons.note);
        }
    }

    /// One of the running page's two row buttons was clicked.
    pub(crate) fn end_button_clicked(&self, index: usize) {
        use meditate_core::session::EndButton;
        let Some(buttons) = self.core_session.borrow().as_ref().map(CoreSession::end_buttons) else { return; };
        let Some(which) = buttons.row()[index] else { return; };
        match which {
            EndButton::Pause => self.on_pause(),
            EndButton::Resume => self.on_resume(),
            EndButton::Add => {
                self.end_in_flight(CoreSession::add_overtime_and_finish);
                self.on_save(false);
            }
            EndButton::Save => {
                self.end_in_flight(CoreSession::save_end);
                self.on_save(false);
            }
        }
    }

    /// "Meditation Complete" when the window isn't focused; the page
    /// itself shows the end otherwise.
    fn notify_complete(&self, planned_secs: u64) {
        let Some(app) = self.get_app() else { return; };
        if app.active_window().is_some_and(|w| w.is_active()) {
            return;
        }
        let n = gtk::gio::Notification::new(&gettext("Meditation Complete"));
        n.set_body(Some(&gettext("Session: {duration}").replace("{duration}", &format_time(Duration::from_secs(planned_secs)))));
        // A test run shows nothing on the desktop.
        if !cfg!(test) {
            app.send_notification(Some("timer-done"), &n);
        }
        super::COMPLETE_SENT.set(true);
    }

    /// The meditation seconds to record now (core's `saved_secs`): what
    /// Save and the crash-recovery snapshot write. 0 in preparation.
    fn saved_secs(&self) -> u64 {
        let now = self.elapsed_since_start();
        self.core_session.borrow().as_ref().map_or(0, |s| s.saved_secs(now))
    }

    fn on_save(&self, auto: bool) {
        if self.saving.get() {
            return;
        }
        // Auto-Finish's end bell plays on.
        if !auto {
            self.stop_active_signals();
        }
        let elapsed = self.saved_secs();
        let started = self.started.borrow().clone();
        let Some(started) = started.filter(|_| elapsed > 0) else {
            // Nothing to save; a 0 s backup left by a failed hold is
            // dropped by the next launch's recovery.
            self.reset_mode(false);
            return;
        };

        // Core saves a whitespace-only note as no note, and reads Setup's
        // label with the save (Setup already keeps it for next time).
        let note = Some(self.note_text());
        // A file from the Local Folder: the save counts its play.
        let local_file_id = started.local_file;

        // Fire-and-forget DB write on the blocking pool. SQLite fsync on
        // eMMC costs ~15 ms even with synchronous=NORMAL; doing it on the
        // main thread is directly felt as a stall at session end. When
        // the write lands we're back on the main thread (spawn_local) to
        // re-read the shown page (`data_changed`).
        if let Some(app) = self.get_app() {
            self.saving.set(true);
            // Nor can Discard take back a session Save is writing.
            self.end_controls_sensitive(false);
            let obj = self.obj().clone();
            glib::MainContext::default().spawn_local(async move {
                let result = app
                    .with_db_blocking(move |db| crate::db::save_ended_session(db, &started, elapsed, note))
                    .await;
                obj.imp().saving.set(false);
                use meditate_core::format::SessionSaveFailureKind as Failure;
                let saved = match result {
                    Some(Ok(s)) => Ok(s),
                    Some(Err(e)) => Err((Failure::StorageError, e.to_string())),
                    None => Err((Failure::DbUnopened, "with_db_blocking returned None".to_string())),
                };
                let session = match saved {
                    Ok(s) => s,
                    Err((kind, detail)) => {
                        meditate_core::log("session.save", &meditate_core::format::session_save_failure_log_message(kind, &detail));
                        crate::db::show_failure_in_view(match kind {
                            Failure::StorageError => gettext("Couldn't save the session. Try saving again in a moment; if it keeps failing, free up storage."),
                            Failure::DbUnopened => gettext("Couldn't save the session. Restart Meditate: the session comes back to be saved."),
                        });
                        // The window stays, with the session to save again.
                        obj.imp().close_after_save.set(false);
                        obj.imp().end_controls_sensitive(true);
                        return;
                    }
                };

                // Only now: on a failed write the page stays up, because the
                // next Start would overwrite the snapshot, the only copy.
                obj.imp().backup.borrow_mut().session_saved();
                obj.imp().reset_mode(false);
                if obj.imp().close_after_save.take() {
                    if let Some(win) = obj.root().and_downcast::<gtk::Window>() {
                        win.close();
                    }
                }
                let uuid = session.uuid.clone();
                app.data_changed(Refresh::SESSIONS);
                let win = app.main_window();
                if let Some(win) = win {
                    if auto && win.is_active() {
                        let app_for_undo = app.clone();
                        let win_for_undo = win.clone();
                        let toast = crate::db::undo_toast(gettext("Session saved"), move || {
                            // The play it counted goes with it (#324).
                            let deleted = app_for_undo.with_db(|db| db.undo_session_save(&uuid, local_file_id));
                            crate::db::write_ok(&win_for_undo, "session.auto_finish.undo", deleted, crate::db::Failed::Delete);
                            app_for_undo.data_changed(Refresh::ALL);
                        }, || {});
                        toast.set_timeout(8);
                        crate::db::post_toast(&win, Some("session.saved"), toast);
                    }
                }
            });
        }
    }

    /// The running page's buttons answer, or wait while Save writes.
    fn end_controls_sensitive(&self, on: bool) {
        if let Some(c) = self.running_controls.borrow().as_ref() {
            for button in [&c.first, &c.second, &c.discard] {
                button.set_sensitive(on);
            }
        }
    }

    /// The running page's note, empty when there is no page.
    fn note_text(&self) -> String {
        self.running_controls.borrow().as_ref().map_or_else(String::new, |c| {
            let buffer = c.note_view.buffer();
            let (start, end) = buffer.bounds();
            buffer.text(&start, &end, false).to_string()
        })
    }

    pub(crate) fn on_discard(&self) {
        if !self.note_text().is_empty() {
            let dialog = adw::AlertDialog::builder()
                .heading(gettext("Discard Session?"))
                .body(gettext("Your note will be lost."))
                .close_response("cancel")
                .default_response("discard")
                .build();
            // libadwaita-rs 0.9 doesn't expose set_response_use_underline,
            // so we can't mark a mnemonic letter on AdwAlertDialog buttons
            // without the underscore rendering literally. Return and Esc
            // still cover the common activations.
            dialog.add_response("cancel", &gettext("Cancel"));
            dialog.add_response("discard", &gettext("Discard"));
            dialog.set_response_appearance("discard", adw::ResponseAppearance::Destructive);

            let obj = self.obj().clone();
            dialog.connect_response(None, move |_, id| {
                obj.imp().discard_dialog.take();
                if id == "discard" {
                    obj.imp().stop_active_signals();
                    obj.imp().reset_mode(true);
                }
            });
            self.discard_dialog.replace(Some(dialog.clone()));

            dialog.present(Some(&*self.obj()));
        } else {
            self.stop_active_signals();
            self.reset_mode(true);
        }
    }

    /// End the session and show Setup again. `clear_snapshot` is false
    /// only for Save, whose insert clears it.
    fn reset_mode(&self, clear_snapshot: bool) {
        // Discard can end a session that still runs.
        self.cancel_tick();
        if let Some(app) = self.get_app() {
            self.release_screen_awake_lock(&app);
        }
        // Session is the sole owner of session timing state; drop
        // it once, regardless of mode. The gst playbin is the only
        // mode-specific gtk-side artefact left that still needs
        // explicit teardown.
        *self.core_session.borrow_mut() = None;
        self.media_player.take();
        // Drop stops the track and its bus watch; it may be gone already.
        *self.guided_playback.borrow_mut() = None;
        // Dropping core_session above also drops the saved final
        // duration, so the next refresh sees `ui_state == Idle`.
        let started = self.started.take();

        // Cancel the 60 s snapshot heartbeat and drop the crash-
        // recovery snapshot. Every path that ends a session funnels
        // through here; Save leaves the drop to its own insert.
        self.cancel_snapshot_tick();
        if let Some(started) = started.filter(|_| clear_snapshot) {
            self.clear_in_progress_snapshot(&started.start_iso);
        }

        // The running page pops; its widgets go with it.
        *self.running_label.borrow_mut() = None;
        *self.running_controls.borrow_mut() = None;
        self.obj().emit_by_name::<()>("timer-stopped", &[]);

        self.load_setup();
    }

    /// Write the crash-recovery snapshot of the active session with
    /// `accumulated_secs`: at Start (0), every 60 s and on a window
    /// close, so a crash leaves a row the next launch saves; `hold` at
    /// the session's end keeps its length until Save or Discard.
    fn write_in_progress_snapshot(&self, accumulated_secs: u32, hold: bool) {
        let label_id = self.setup_selected_label_id();
        let Some(snapshot) = self.started.borrow().as_ref().map(|s| s.snapshot(accumulated_secs, label_id)) else { return; };
        self.backup_do(Box::new(move |b, db, now| b.write(db, snapshot, hold, now)));
    }

    /// Drop the crash-recovery snapshot of the session that began at
    /// `start_iso`, if any; a session kept from a crash stays.
    fn clear_in_progress_snapshot(&self, start_iso: &str) {
        self.backup_do(Box::new(|b, db, now| b.clear(db, start_iso, now).map(|()| false)));
    }

    /// Run a backup write or clear through core, which keeps a failed
    /// one; it is tried again when due until it lands. Local rows, no
    /// event: nothing for a sync to push. A session kept from a crash,
    /// saved first, shows in the Log.
    fn backup_do(&self, op: BackupOp<'_>) {
        let Some(app) = self.get_app() else { return; };
        if let Some(Ok(true)) = app.with_db(|db| op(&mut self.backup.borrow_mut(), db, boot_time_now())) {
            app.data_changed(Refresh::SESSIONS);
        }
        if !self.backup.borrow().pending() || self.backup_retrying.replace(true) {
            return;
        }
        // ponytail: an attempt runs on the main thread and can wait out the connection's busy timeout while a sync holds the lock; move it to `with_db_blocking` if that hitch shows.
        let obj = self.obj().downgrade();
        glib::timeout_add_seconds_local(1, move || {
            let Some(obj) = obj.upgrade() else { return glib::ControlFlow::Break; };
            let imp = obj.imp();
            // Save holds the database on the pool: a retry now would wait
            // for it on the main thread. After Save there is none left.
            if !imp.saving.get() && imp.backup.borrow().due(boot_time_now()) {
                imp.backup_do(Box::new(|b, db, now| b.retry(db, now)));
            }
            if imp.backup.borrow().pending() {
                return glib::ControlFlow::Continue;
            }
            imp.backup_retrying.set(false);
            glib::ControlFlow::Break
        });
    }

    /// A close while Save writes waits for it: a failed Save keeps the
    /// window and its session, which the close would lose.
    pub(super) fn defer_close(&self) -> bool {
        self.close_after_save.set(self.saving.get());
        self.saving.get()
    }

    /// Rewrite the snapshot with the current time, for a window close:
    /// the 60 s heartbeat alone would lose up to 59 s, and an ended
    /// session's hold may have failed. A close waits out a Save first
    /// (`defer_close`), which may just have cleared the backup.
    pub(super) fn save_snapshot_now(&self) {
        let secs = self.saved_secs().try_into().unwrap_or(u32::MAX);
        match self.ui_state() {
            UiState::Idle => {}
            UiState::Done => self.write_in_progress_snapshot(secs, true),
            UiState::Preparing | UiState::Running | UiState::Paused | UiState::Overtime => self.write_in_progress_snapshot(secs, false),
        }
    }

    /// Rewrite the snapshot every 60 s with the time so far, so a
    /// killed process loses at most a minute. Its own source, so an
    /// eMMC fsync stall doesn't hitch the 1 Hz running label.
    fn start_snapshot_tick(&self) {
        self.cancel_snapshot_tick();
        let obj = self.obj().clone();
        let source_id = glib::timeout_add_seconds_local(60, move || {
            let imp = obj.imp();
            // No session in flight → tick has nothing to do. Bail
            // without rescheduling so a stale source after a session
            // ends doesn't keep waking up.
            if imp.core_session.borrow().is_none() {
                return glib::ControlFlow::Break;
            }
            let elapsed = imp.saved_secs();
            let secs_u32: u32 = elapsed.try_into().unwrap_or(u32::MAX);
            imp.write_in_progress_snapshot(secs_u32, false);
            glib::ControlFlow::Continue
        });
        *self.snapshot_tick_source.borrow_mut() = Some(source_id);
    }

    /// Drop the 60 s snapshot heartbeat. Called from `reset_mode`
    /// so every session-end path cancels it.
    fn cancel_snapshot_tick(&self) {
        if let Some(src) = self.snapshot_tick_source.borrow_mut().take() {
            src.remove();
        }
    }

    fn start_tick(&self) {
        self.cancel_tick();
        let obj = self.obj().clone();
        // Box Breath cues land on phase boundaries, so it ticks every
        // 200 ms like the Android app; the others tick on the session
        // clock's whole seconds, which preparation's end and Resume shift.
        // GLib cuts a wait to whole ms from its cached loop time: without
        // the 5 ms it fires just before the second, then again on it.
        let wait = tick_wait(self.core_session.borrow().as_ref(), self.elapsed_since_start());
        let source_id = glib::timeout_add_local_once(wait, move || {
            let imp = obj.imp();
            // This source is done; the next tick is a new one.
            imp.tick_source.borrow_mut().take();
            let goes_on = imp.session_tick();
            imp.refresh_media();
            if goes_on {
                imp.start_tick();
            }
        });
        *self.tick_source.borrow_mut() = Some(source_id);
    }

    /// One tick: core moves the session on, the page follows. False
    /// once nothing is left to tick (ended, paused, gone).
    fn session_tick(&self) -> bool {
        if !matches!(self.ui_state(), UiState::Preparing | UiState::Running | UiState::Overtime) {
            return false;
        }
        let now = self.elapsed_since_start();
        let effects = self.core_session.borrow_mut().as_mut().map(|s| s.tick(now)).unwrap_or_default();
        self.react(&effects);
        CoreSessionEffect::ended_secs(&effects).is_none()
    }

    /// Carry out a session call's effects, then redraw the running page
    /// from core. Every tick, the guided track's end and the end
    /// buttons come through here.
    pub(crate) fn react(&self, effects: &[CoreSessionEffect]) {
        self.dispatch_session_effects(effects);
        if let Some(planned) = CoreSessionEffect::completed_secs(effects) {
            self.notify_complete(planned);
        }
        if CoreSessionEffect::ended_secs(effects).is_some() {
            self.cancel_tick();
            self.session_ended();
        }
        if let Some(label) = self.running_label.borrow().as_ref() {
            label.set_label(&format_time(Duration::from_secs(self.current_display_secs())));
        }
        self.refresh_end_buttons();
        if CoreSessionEffect::saves_now(effects) {
            // Auto-Finish: a pending "Discard Session?" has no session
            // left to discard.
            if let Some(dialog) = self.discard_dialog.take() {
                dialog.close();
            }
            self.on_save(true);
        }
    }

    /// How far into overtime the session is; zero outside it.
    fn overtime(&self) -> Duration {
        let now = self.elapsed_since_start();
        self.core_session.borrow().as_ref().and_then(|s| s.overtime(now)).unwrap_or_default()
    }

    /// What the play/pause key does now: Start without a session.
    fn toggle_action(&self) -> meditate_core::session::ToggleAction {
        self.core_session.borrow().as_ref().map_or(meditate_core::session::ToggleAction::Start, CoreSession::toggle_action)
    }

    /// Pause-frozen elapsed of the in-flight session; ZERO without one
    /// (the Box Breath page's dot follows it).
    pub(super) fn session_elapsed(&self) -> Duration {
        let now = self.elapsed_since_start();
        self.core_session
            .borrow()
            .as_ref()
            .map(|s| s.elapsed(now))
            .unwrap_or_default()
    }

    /// High-level UI state — delegated to the portable Session;
    /// `None` (no in-flight session) → `UiState::Idle`. Cheap: one
    /// RefCell borrow + a couple of comparisons inside core.
    pub(crate) fn ui_state(&self) -> UiState {
        self.core_session.borrow().as_ref().map_or(UiState::Idle, CoreSession::ui_state)
    }

    /// Suspend-resilient monotonic time since on_start set the anchor.
    /// Returns ZERO if no session has been started.
    fn elapsed_since_start(&self) -> std::time::Duration {
        match self.start_boot_time.get() {
            Some(start) => boot_time_now().saturating_sub(start),
            None => std::time::Duration::ZERO,
        }
    }

    fn cancel_tick(&self) {
        if let Some(src) = self.tick_source.borrow_mut().take() {
            src.remove();
        }
        // Don't drop running_label here — cancel_tick is also called
        // from on_pause now, and the running page stays up across
        // pause/resume so the label widget is still valid. Sessions
        // ending (on_stop, end_overtime_session) drop it explicitly.
    }

    /// Only the streak chip, for a change that can't touch Setup.
    pub fn refresh_streak_label(&self) {
        if let Some(Ok(streak)) = self.get_app().and_then(|app| app.with_db(|db| meditate_core::db::get_streak_from_db(db, meditate_core::time::today_local()))) {
            self.set_streak_text(streak);
        }
    }

    fn set_streak_text(&self, streak: u32) {
        // .streak-chip applies text-transform: uppercase, so we keep the
        // source text sentence-case here.
        let text = match meditate_core::format::streak_key(streak) {
            StreakKey::Zero => gettext("Start your streak today"),
            StreakKey::Days(n) =>
                ngettext("1 day streak", "{n} day streak", n)
                    .replace("{n}", &n.to_string()),
        };
        self.streak_label.set_label(&text);
    }

    /// Show Setup as stored for the mode on screen, and the streak.
    /// Under a session only what leaves its time alone: Setup's target
    /// would cover it; `reset_mode` loads Setup when the session ends.
    /// The page is display only (Start and every write read what is
    /// stored): values that can't be read stay as shown and are said,
    /// the layout still follows the mode, the next show loads again.
    pub fn load_setup(&self) {
        if self.ui_state() != UiState::Idle {
            self.refresh_streak_label();
            self.refresh_setup_label_chooser_subtitle();
            self.refresh_setup_summaries();
            return;
        }
        let Some(app) = self.get_app() else { return; };
        let mode = self.current_mode();
        // This load answers every mark so far, its own writes' too.
        app.take_setup_dirty();
        let stored = setup_read(&app, |db| meditate_core::preset_config::SetupValues::from_db(db, mode));
        self.refresh_streak_label();
        // The length steps from what it shows: only once it was read.
        self.preparation_time_secs_row.set_sensitive(stored.is_some());
        if let Some(v) = stored {
            self.countdown_target_secs.set(v.timer_secs);
            self.breathing_pattern.set(v.breath_pattern);
            self.breathing_session_secs.set(v.breath_secs);
            self.refresh_phase_tiles();
            // A sync may have renamed or deleted the selected guided file.
            self.follow_selected_guided_file();
            self.quietly(|| {
                self.stopwatch_mode_row.set_active(v.stopwatch);
                self.keep_screen_awake_row.set_active(v.keep_awake);
                self.auto_finish_row.set_active(v.auto_finish);
                self.cues_signal_toggle.set_active_name(Some(v.signal_override.as_db_str()));
                self.preparation_time_secs_row.set_value(f64::from(v.prep_secs));
                let switches = [v.starting_bell_on, v.prep_on, v.interval_bells_on, v.cues_on];
                let rows = [&*self.starting_bell_row, &*self.preparation_time_row, &*self.interval_bells_enabled_row, &*self.boxbreath_master_row];
                let phase_rows = v.phases.iter().map(|p| (SetupBell::Cue(p.phase).expander(self), p.enabled));
                // libadwaita follows a switch with the expansion only on a tap.
                for (row, on) in rows.into_iter().zip(switches).chain(phase_rows) {
                    row.set_enable_expansion(on);
                    row.set_expanded(on);
                }
            });
        }
        show_no_vibration_note(&self.cues_signal_toggle);
        self.apply_setup_visibility(mode);
        // The hero, the Duration row, the summaries and the End Bell row.
        self.refresh_stopwatch_dependent_ui();
        self.refresh_bell_row_names();
        self.refresh_volume_rows();
        self.refresh_setup_label_chooser_subtitle();
        if mode == SessionMode::Guided {
            self.rebuild_starred_guided_list();
            self.refresh_guided_selected_row();
        } else {
            self.rebuild_starred_presets_list();
        }
        self.rebuild_open_manage_bells();
    }

    /// Run `f` with Setup's handlers saving nothing.
    fn quietly(&self, f: impl FnOnce()) {
        let was = self.loading.replace(true);
        f();
        self.loading.set(was);
    }

    /// After a Setup write: rebuild once the writes pause, so a held
    /// spin button or a dragged slider rebuilds once, not per step.
    pub fn queue_presets_rebuild(&self) {
        if let Some(queued) = self.presets_rebuild_queued.take() { queued.remove(); }
        let obj = self.obj().downgrade();
        let id = glib::timeout_add_local_once(Duration::from_millis(300), move || {
            if let Some(obj) = obj.upgrade() {
                obj.imp().presets_rebuild_queued.take();
                obj.imp().rebuild_starred_presets_list();
            }
        });
        self.presets_rebuild_queued.replace(Some(id));
    }

    /// Rebuild the visible starred-preset list — mode-strict, so a
    /// Timer-mode user only ever sees Timer presets here (and same
    /// for Box Breath). Empty list ⇒ a description hint sitting under
    /// the group title prompts the user to Save Settings; non-empty ⇒
    /// the description is cleared and one row per preset is appended,
    /// each tap-to-apply. Replaces a queued rebuild.
    pub fn rebuild_starred_presets_list(&self) {
        if let Some(queued) = self.presets_rebuild_queued.take() { queued.remove(); }
        let session_mode: crate::db::SessionMode = self.current_mode();
        // Guided mode rebuilds via `rebuild_starred_guided_list`
        // instead of this path. load_setup routes them.
        let Some(app) = self.get_app() else { return; };
        let read = if meditate_core::preset_config::mode_supports_presets(session_mode) {
            // Unreadable: the rows and their marks stay as shown (a tap on
            // another mode's row is refused), said.
            let Some(read) = setup_read(&app, |db| {
                let presets = meditate_core::db::list_starred_presets_for_mode_from_db(db, session_mode)?;
                // Once per rebuild, so each row's subtitle lookup is O(1).
                let label_names = meditate_core::db::label_names_from_db(db)?;
                let active = meditate_core::preset_config::active_presets(db, session_mode, &presets, false)?;
                Ok((presets, label_names, active))
            }) else {
                return;
            };
            Some(read)
        } else {
            None
        };
        // Drop any rows from the previous mode / refresh — Adw groups
        // don't expose a .clear() so we walk the tracking vec.
        let focused = focused_row_name(self.starred_preset_rows.borrow().iter().map(|(row, _)| row));
        for (row, _) in self.starred_preset_rows.borrow_mut().drain(..) {
            self.presets_group.remove(&row);
        }
        let Some((presets, label_names, active)) = read else { return };

        if presets.is_empty() {
            self.presets_group.set_description(Some(
                &gettext("Tap Save Settings to create your first preset"),
            ));
            return;
        }
        self.presets_group.set_description(None::<&str>);

        let obj = self.obj();
        let move_to: crate::presets::MoveTo = {
            let obj = obj.downgrade();
            std::rc::Rc::new(move |anchor, uuid, to| {
                let Some(obj) = obj.upgrade() else { return };
                let imp = obj.imp();
                let Some(app) = imp.get_app() else { return };
                let written = app.with_db(|db| db.move_starred_preset(uuid, to));
                setting_saved(anchor, "preset.move", written);
                // At once: the rows' indices drive the next key move.
                imp.rebuild_starred_presets_list();
            })
        };
        let mut tracked: Vec<(adw::ActionRow, String)> = Vec::with_capacity(presets.len());
        for (index, p) in presets.into_iter().enumerate() {
            let row = adw::ActionRow::builder()
                .use_markup(false)
                .title(&p.name)
                .subtitle(preset_subtitle(&p, &label_names))
                .activatable(true)
                .build();
            if active.contains(p.uuid.as_str()) {
                // Setup matches this preset: the choosers' check plus
                // the accent title.
                let check = gtk::Image::from_icon_name("object-select-symbolic");
                check.add_css_class("selected-check");
                row.add_suffix(&check);
                row.add_css_class("accent");
                row.update_state(&[gtk::accessible::State::Selected(Some(true))]);
            }
            let uuid = p.uuid.to_string();
            row.connect_activated(clone!(
                #[weak(rename_to = this)] obj,
                #[strong] uuid,
                move |_| this.imp().on_preset_row_activated(&uuid),
            ));
            crate::presets::add_reordering(&row, p.uuid.to_string(), index, move_to.clone());
            row.set_widget_name(p.uuid.as_str());
            self.presets_group.add(&row);
            tracked.push((row, p.uuid.into_string()));
        }
        refocus_row(focused.as_deref(), tracked.iter().map(|(row, _)| row));
        *self.starred_preset_rows.borrow_mut() = tracked;
    }

    /// Rebuild the starred-guided-files list under
    /// `guided_files_group`. Mirrors `rebuild_starred_presets_list`
    /// shape — drain the tracking vec, query the DB for starred rows,
    /// rebuild fresh. Tap on a row populates the Selected slot AND
    /// makes it the choice (with its uuid) so the session-save
    /// path can record per-file attribution.
    pub fn rebuild_starred_guided_list(&self) {
        let app_opt = self.get_app();
        // Unreadable: the rows stay as shown, said.
        let Some(starred) = app_opt.as_ref().and_then(|app| setup_read(app, meditate_core::local_folder::starred_guided_from_db)) else { return; };
        let focused = focused_row_name(self.starred_guided_rows.borrow().iter());
        for row in self.starred_guided_rows.borrow_mut().drain(..) {
            self.guided_files_group.remove(&row);
        }
        self.starred_guided_checks.borrow_mut().clear();

        if starred.is_empty() {
            // Empty-state row inside the group keeps the section
            // visually tall enough that the [Open / Import] buttons
            // above don't feel cramped against the group title.
            // Mirrors the bells.rs empty-state pattern.
            let row = adw::ActionRow::builder()
                .title(gettext("No starred files"))
                .subtitle(gettext(
                    "Tap Open File then Import File, or star a file in Manage Imports",
                ))
                .activatable(false)
                .selectable(false)
                .build();
            row.add_css_class("dim-label");
            self.guided_files_group.add(&row);
            self.starred_guided_rows.borrow_mut().push(row);
            return;
        }

        let move_to: crate::presets::MoveTo = {
            let obj = self.obj().downgrade();
            std::rc::Rc::new(move |anchor, key, to| {
                let Some(obj) = obj.upgrade() else { return };
                let imp = obj.imp();
                let Some(app) = imp.get_app() else { return };
                let id = meditate_core::local_folder::StarredGuidedId::from_key(key);
                let written = app.with_db(|db| db.move_starred_guided(&id, to));
                setting_saved(anchor, "guided.move", written);
                imp.rebuild_starred_guided_list();
            })
        };
        let mut tracked: Vec<adw::ActionRow> = Vec::with_capacity(starred.len());
        let mut checks = Vec::with_capacity(starred.len());
        for (index, entry) in starred.into_iter().enumerate() {
            let drag_key = entry.id().key();
            let (row, key) = match entry {
                meditate_core::local_folder::StarredGuided::Library(f) => (self.starred_library_row(f), Some(drag_key.clone())),
                meditate_core::local_folder::StarredGuided::Local { file, found } => {
                    (self.starred_local_row(file, found), found.then(|| drag_key.clone()))
                }
            };
            if let Some(key) = key {
                let check = gtk::Image::from_icon_name("object-select-symbolic");
                check.add_css_class("selected-check");
                row.add_suffix(&check);
                checks.push((key, row.clone(), check));
            }
            row.set_widget_name(&drag_key);
            crate::presets::add_reordering(&row, drag_key, index, move_to.clone());
            self.guided_files_group.add(&row);
            tracked.push(row);
        }
        refocus_row(focused.as_deref(), tracked.iter());
        *self.starred_guided_rows.borrow_mut() = tracked;
        *self.starred_guided_checks.borrow_mut() = checks;
        self.mark_selected_starred_row();
    }

    /// Mark the selected file's starred row as the preset rows mark
    /// theirs: the check, the accent title and the selected state.
    fn mark_selected_starred_row(&self) {
        let key = self.guided.borrow().pick().and_then(meditate_core::guided::GuidedPick::key).map(|k| k.key());
        for (k, row, check) in self.starred_guided_checks.borrow().iter() {
            let on = key.as_deref() == Some(k.as_str());
            check.set_visible(on);
            if on {
                row.add_css_class("accent");
            } else {
                row.remove_css_class("accent");
            }
            row.update_state(&[gtk::accessible::State::Selected(Some(on))]);
        }
    }

    /// A starred library file: tap makes it the current file.
    fn starred_library_row(&self, f: crate::db::GuidedFile) -> adw::ActionRow {
        let row = adw::ActionRow::builder()
            .use_markup(false)
            .title(&f.name)
            .subtitle(crate::guided::format_duration_brief(f.duration_secs))
            .activatable(true)
            .build();
        // Star prefix (always on for the home-list — destarring
        // happens via Manage Files).
        let star = gtk::Image::from_icon_name("starred-symbolic");
        star.add_css_class("preset-star-on");
        row.add_prefix(&star);

        let obj = self.obj().clone();
        row.connect_activated(move |_| {
            let imp = obj.imp();
            imp.guided.borrow_mut().select(Some(library_pick(&f)));
            imp.refresh_guided_selected_row();
            imp.refresh_hero_for_idle();
        });
        row
    }

    /// A starred Local Folder file. One the last scan did not find is
    /// highlighted, can't be picked, and can be unstarred right here.
    fn starred_local_row(
        &self,
        file: meditate_core::db::LocalGuidedFile,
        found: bool,
    ) -> adw::ActionRow {
        let detail = if found {
            // Found means its length is read.
            crate::guided::format_duration_brief(file.duration_secs.unwrap_or_default())
        } else {
            gettext("not found")
        };
        let row = adw::ActionRow::builder()
            .use_markup(false)
            .title(meditate_core::local_folder::file_name(&file.rel_path))
            .subtitle(format!("{} · {detail}", gettext("Local file")))
            .activatable(true)
            .build();
        let Some(app) = self.get_app() else { return row };
        if found {
            let star = gtk::Image::from_icon_name("starred-symbolic");
            star.add_css_class("preset-star-on");
            row.add_prefix(&star);
            let obj = self.obj().clone();
            row.connect_activated(move |_| {
                match crate::local_folder::pick_for(&app, &file) {
                    Some(pick) => obj.imp().select_local_pick(pick),
                    None => crate::db::show_failure(&obj, crate::local_folder::file_not_found_text()),
                }
            });
            return row;
        }
        row.add_css_class("warning");
        row.add_prefix(&gtk::Image::from_icon_name("dialog-warning-symbolic"));
        let unstar = gtk::Button::builder()
            .icon_name("starred-symbolic")
            .tooltip_text(gettext("Unstar"))
            .valign(gtk::Align::Center)
            .css_classes(["flat", "preset-star-on"])
            .build();
        let (id, app_for_unstar) = (file.id, app.clone());
        let obj = self.obj().clone();
        unstar.connect_clicked(move |_| {
            crate::local_folder::save(&app_for_unstar, |db| db.set_local_file_starred(id, false));
            obj.imp().rebuild_starred_guided_list();
        });
        row.add_suffix(&unstar);
        let obj = self.obj().clone();
        row.connect_activated(move |_| {
            crate::db::show_failure(&obj, crate::local_folder::file_not_found_text());
        });
        row
    }

    /// Update the Selected row's title/subtitle from the current
    /// Guided choice: empty state if nothing's picked, file
    /// name + duration otherwise. Also updates the Open File button
    /// label to "Open New File" when a pick is already populated, so
    /// the user understands tapping it replaces the selection.
    pub fn refresh_guided_selected_row(&self) {
        let (pick, reading) = {
            let choice = self.guided.borrow();
            (choice.pick().cloned(), choice.reading().map(|r| r.name.clone()))
        };
        let has_pick = pick.is_some() || reading.is_some();
        let shown = match (&reading, &pick) {
            (Some(name), _) => Some((name.as_str(), gettext("Reading length"))),
            (None, Some(pick)) => {
                let length = crate::guided::format_duration_brief(pick.duration_secs);
                let subtitle = match pick.local.as_ref().map(|l| l.folder.as_str()) {
                    None => length,
                    Some("") => format!("{} · {length}", gettext("Local folder")),
                    Some(folder) => format!("{} · {folder} · {length}", gettext("Local folder")),
                };
                Some((pick.name.as_str(), subtitle))
            }
            (None, None) => None,
        };
        match shown {
            Some((name, subtitle)) => {
                self.guided_selected_row.set_title(name);
                self.guided_selected_row.set_subtitle(&subtitle);
                self.guided_selected_row.remove_css_class("dim-label");
            }
            None => {
                self.guided_selected_row.set_title(&gettext("No file selected"));
                self.guided_selected_row.set_subtitle(
                    &gettext("Tap Open File or pick from list below"),
                );
                self.guided_selected_row.add_css_class("dim-label");
            }
        }
        // Reflect the "you already have a pick — tapping replaces it"
        // semantic in the button label so the affordance is honest.
        self.open_file_btn.set_label(&if has_pick {
            gettext("Open New File")
        } else {
            gettext("Open File")
        });
        // Import takes an Open File pick with its length read: a library
        // file is imported already, a Local Folder file plays in place.
        let open_file = pick.as_ref().is_some_and(|p| p.key().is_none());
        self.import_file_btn.set_sensitive(open_file);
        self.refresh_start_sensitive(self.current_mode());
        self.mark_selected_starred_row();
        // The device remembers what is shown, for the next start; an
        // Open File pick (no uuid, no local row) forgets.
        if let Some(app) = self.get_app().filter(|_| self.choice_restored.get()) {
            if let Some(res) = app.with_db(|db| self.guided.borrow().remember(db)) {
                crate::db::write_ok(&*self.obj(), "guided.remember", Some(res), crate::db::Failed::Save);
            }
        }
    }

    /// Open the mode and the Guided file this device had last (#22).
    /// Once, before the window shows and before the recovery toast
    /// (a mode switch dismisses toasts).
    pub fn restore_last_choice(&self) {
        let Some(app) = self.get_app() else { return };
        let dir = crate::sync_runner::local_guided_dir();
        // Unreadable: Timer with nothing chosen, said, and nothing
        // remembered this run, so the stored choice stays for the next.
        let Some((mode, whole)) = setup_read(&app, |db| self.guided.borrow_mut().restore_last(db, Some(&dir))) else { return; };
        self.choice_restored.set(whole);
        let name = MODE_NAMES.iter().find(|(_, m)| (*m) == mode).map_or("timer", |(n, _)| *n);
        self.mode_toggle_group.set_active_name(Some(name));
        self.refresh_guided_selected_row();
        self.refresh_hero_for_idle();
    }

    /// The length Setup shows for `mode`: Guided's is its file's (0 without one).
    fn setup_target_secs(&self, mode: SessionMode) -> u32 {
        match mode {
            SessionMode::Timer => self.countdown_target_secs.get(),
            SessionMode::BoxBreath => self.breathing_session_secs.get(),
            SessionMode::Guided => self.guided.borrow().session_secs().unwrap_or(0),
        }
    }

    /// Start as core allows it; Guided waits while a pick's length is read.
    fn refresh_start_sensitive(&self, mode: SessionMode) {
        let file_ready = self.guided.borrow().pick().is_some() && !self.guided_reading(mode);
        let on = CoreSessionShape::can_start(mode, self.stopwatch_mode_row.is_active(), self.setup_target_secs(mode), file_ready);
        self.start_btn.set_sensitive(on);
    }

    /// Guided, and the file's length is still being read: Start waits.
    fn guided_reading(&self, mode: SessionMode) -> bool {
        mode == SessionMode::Guided && self.guided.borrow().reading().is_some()
    }

    /// The selected library file was renamed or deleted (Manage Files,
    /// or a sync): show its new name, or clear it. Undo of that delete
    /// selects it again. Only on Setup: under a session the running
    /// page covers it, and `reset_mode` loads Setup after.
    fn follow_selected_guided_file(&self) {
        if self.ui_state() != UiState::Idle {
            return;
        }
        let Some(app) = self.get_app() else { return };
        let dir = crate::sync_runner::local_guided_dir();
        if app.with_db(|db| self.guided.borrow_mut().follow(db, &dir)) != Some(true) {
            return;
        }
        self.refresh_guided_selected_row();
        self.refresh_hero_for_idle();
    }

    /// Make a Local Folder file the current file.
    pub fn select_local_pick(&self, pick: crate::guided::GuidedPick) {
        self.guided.borrow_mut().select(Some(pick));
        self.refresh_guided_selected_row();
        self.refresh_hero_for_idle();
    }

    /// After a Local Folder scan or length read.
    fn on_local_folder_change(&self) {
        if self.current_mode() == SessionMode::Guided {
            self.rebuild_starred_guided_list();
        }
    }

    /// Snapshot the live Setup state into a `PresetConfig`. Reads
    /// from the same persistence points the apply path writes to, so
    /// `apply_config(snapshot_current_setup())` is a round-trip with
    /// no observable change. Used by the Undo path on preset-tap
    /// (capture pre-apply state) and "Save current setup" (capture
    /// state to write into a new or overwritten preset). `None` when
    /// it can't be read (that said "Save failed") and in Guided, which
    /// has no presets.
    fn snapshot_current_setup(&self) -> Option<meditate_core::preset_config::PresetConfig> {
        let mode = self.current_mode();
        // Guided has no presets (its buttons are hidden); a
        // snapshot there would carry no length to apply.
        if mode == SessionMode::Guided {
            return None;
        }
        // Setup as stored, never the page's copy; a setup that can't
        // be read is no preset: "Save failed" (#291).
        match self.get_app().and_then(|app| app.with_db(|db| meditate_core::preset_config::current_setup(db, mode))) {
            Some(Ok(cfg)) => Some(cfg),
            failed => {
                setting_saved(&*self.obj(), "preset.snapshot", failed);
                None
            }
        }
    }

    /// Apply a `PresetConfig` to the live Setup state. Delegates the
    /// persistence work (settings + interval-bell replay +
    /// box-breath phase rows, the length) to
    /// `meditate_core::preset_config::apply`, then shows Setup as
    /// stored with `load_setup`.
    ///
    /// Returns true iff the apply happened. On a DB error (or no DB)
    /// nothing of it was stored, and a failure has said "Save failed".
    fn apply_config(&self, cfg: &meditate_core::preset_config::PresetConfig) -> bool {
        use meditate_core::preset_config::apply;
        let Some(app) = self.get_app() else { return false; };
        let mode = self.current_mode();

        if !setting_saved(&*self.obj(), "preset.apply", app.with_db(|db| apply(db, cfg, mode, false))) {
            return false;
        }
        // Core stored all of it, the length included; the reload shows it.
        self.load_setup();
        true
    }

    /// Tap-to-apply on a starred preset row. Snapshots pre-apply
    /// state so a follow-up Undo button on the toast can put things
    /// back where they were. Mode-strict: cross-mode application is
    /// rejected defensively (the visible list is mode-filtered, but
    /// a sync race could still surface a stale row); the mode toggle
    /// is never side-effected from a tap.
    fn on_preset_row_activated(&self, uuid: &str) {
        use meditate_core::preset_config::PresetConfig;

        let Some(app) = self.get_app() else { return; };
        let preset = match app.with_db(|db| meditate_core::db::find_preset_by_uuid_from_db(db, uuid)) {
            Some(Ok(Some(p))) => p,
            Some(Ok(None)) => return,
            _ => {
                settings_unreadable(&app);
                return;
            }
        };
        let cfg = match PresetConfig::from_json(&preset.config_json) {
            Ok(c) => c,
            // A newer version's entry, over sync: nothing is applied.
            Err(e) => {
                meditate_core::log("preset.apply", &format!("unreadable: {e}"));
                crate::db::show_failure_in_view(gettext("This preset was made by a newer Meditate. Update Meditate to use it."));
                return;
            }
        };
        let want_session_mode: crate::db::SessionMode = self.current_mode();
        // Preset rows aren't surfaced in Guided mode; this would
        // only fire from a stale callback retained across a mode
        // switch. Refuse rather than mutating Setup state.
        if !meditate_core::preset_config::mode_supports_presets(want_session_mode) {
            return;
        }
        // A row of another mode, left by a read that failed (said again).
        if preset.mode != want_session_mode {
            settings_unreadable(&app);
            return;
        }

        // A failure has said so already.
        let Some(snapshot) = self.snapshot_current_setup() else { return; };
        if !self.apply_config(&cfg) { return; }

        // Toast with Undo. The action callback re-applies the
        // pre-apply snapshot, putting every persistence point back to
        // its previous value (including a destructive interval-bells
        // round-trip — same DB cost as the forward apply, accepted
        // for what's already a low-frequency action).
        //
        // A second tap replaces this offer: undoing the previous preset
        // no longer makes sense.
        let obj = self.obj().clone();
        let toast = crate::db::undo_toast(
            gettext("'{name}' applied").replace("{name}", &preset.name),
            move || { obj.imp().apply_config(&snapshot); },
            || {},
        );
        crate::db::post_toast(&*self.obj(), Some("preset.apply"), toast);
    }

    /// False when the length could not be saved (the user was told).
    fn set_countdown_target(&self, secs: u32) -> bool {
        self.countdown_target_secs.set(secs);
        let label = meditate_core::format::format_hhmm(secs);
        self.big_time_label.set_label(&label);
        self.refresh_duration_value_label();
        let Some(app) = self.get_app() else { return true; };
        let saved = setting_saved(&*self.obj(), "timer.setting", app.with_db(|db| {
            meditate_core::settings_keys::set_timer_session_secs(db, secs)
        }));
        // Bells past the new end drop out of the counts and grey out.
        if saved {
            self.refresh_setup_summaries();
            self.rebuild_open_manage_bells();
        }
        saved
    }

    /// Show the H:M spin-button dialog; apply on Set. Same shape in
    /// both modes — both store seconds internally; the H:M dialog
    /// reads / writes minute-aligned values, multiplied by 60 on the
    /// way in. Both modes share the same 0-23 hour / 0-59 minute
    /// spinner ranges.
    fn show_custom_time_dialog(&self) {
        let mode = self.current_mode();
        // Timer and Box Breath: the stored length, never the page's copy;
        // unreadable, said, no dialog. Guided: the file's, kept nowhere.
        let secs = if mode == SessionMode::Guided {
            self.setup_target_secs(mode)
        } else {
            let Some(app) = self.get_app() else { return; };
            let Some(secs) = setup_read(&app, |db| meditate_core::settings_keys::length_secs_from_db(db, mode)) else { return; };
            secs
        };
        let (dialog, hours_spin, minutes_spin) = custom_time_dialog(f64::from(secs / 3600), f64::from(secs % 3600 / 60));
        let obj = self.obj().clone();
        dialog.connect_response(None, move |_, response| {
            if response != "set" { return; }
            let Some(mins) = custom_time_minutes(&hours_spin, &minutes_spin) else { return; };
            match mode {
                SessionMode::Timer => { obj.imp().set_countdown_target(mins * 60); }
                SessionMode::BoxBreath => { obj.imp().set_breathing_duration_secs(mins * 60); }
                SessionMode::Guided => {
                    obj.imp().guided.borrow_mut().set_session_secs(mins * 60);
                    obj.imp().refresh_hero_for_idle();
                }
            }
        });
        dialog.present(Some(&*self.obj()));
    }


    /// The label the crash backup keeps: Setup's for the active mode,
    /// `None` when off, gone or unreadable (the backup still lands; Save
    /// reads it again and fails on an unreadable one, #559).
    fn setup_selected_label_id(&self) -> Option<i64> {
        let mode = self.current_mode();
        self.get_app()?.with_db(|db| meditate_core::labels::session_label(db, mode))?.ok().flatten().map(|l| l.id)
    }

    /// Refresh the Setup-view label chooser-row's subtitle to show
    /// the currently-resolved label name (or a hint when the toggle
    /// is off / the mode-default row has been deleted).
    fn refresh_setup_label_chooser_subtitle(&self) {
        let mode = self.current_mode();
        // Unreadable: the row keeps what it shows, said.
        let Some(app) = self.get_app() else { return; };
        let Some((active, label)) = setup_read(&app, |db| Ok((meditate_core::labels::label_active_from_db(db, mode)?, meditate_core::labels::resolve_label_for_mode(db, mode)?))) else { return; };
        // The chooser-row sits inside the ExpanderRow's expansion
        // body; its visibility tracks the toggle automatically.
        // We still update its subtitle so it's correct the moment
        // the user expands the row.
        let subtitle = if active {
            label.map_or_else(|| gettext("(none, pick one)"), |l| l.name)
        } else {
            gettext("Off")
        };
        self.setup_label_chooser_row.set_subtitle(&subtitle);

        // Also keep the ExpanderRow's switch state in sync without
        // re-firing the persist callback.
        self.quietly(|| self.setup_label_enabled_row.set_enable_expansion(active));
    }

    fn get_app(&self) -> Option<crate::application::MeditateApplication> {
        crate::application::MeditateApplication::of(&*self.obj())
    }

    pub fn current_display_secs(&self) -> u64 {
        // The portable Session encapsulates "what number does the
        // hero show right now?" across every phase (Prep / Running
        // / Overtime) and every mode (Timer / Box Breath / Guided)
        // — ceiling vs floor + the stopwatch_display override are
        // all internal to `Session::display_secs`.
        let now = self.elapsed_since_start();
        self.core_session
            .borrow()
            .as_ref()
            .map_or(0, |s| s.display_secs(now))
    }

    /// The ring and counters when core's check changed (without a session
    /// the empty ring once, so the page doesn't keep the last one), and
    /// when its next pixel is due; one look at the clock for both.
    pub fn look_at_ring(
        &self,
        px: meditate_core::session::RingPixels,
        seen: &std::cell::Cell<Option<meditate_core::session::RingKey>>,
    ) -> (Option<meditate_core::session::BellRing>, Option<Duration>) {
        let now = self.elapsed_since_start();
        match self.core_session.borrow().as_ref() {
            Some(s) => s.look_at_ring(now, px, seen),
            None => (seen.replace(None).map(|_| Default::default()), None),
        }
    }

    pub fn set_running_label(&self, label: gtk::Label) {
        *self.running_label.borrow_mut() = Some(label);
    }

    /// Both running pages hand over their buttons and note.
    pub fn set_running_controls(&self, controls: RunningControls) {
        *self.running_controls.borrow_mut() = Some(controls);
        self.drawn_buttons.set(None);
        self.refresh_end_buttons();
    }

    pub fn toggle_playback(&self) {
        use meditate_core::session::ToggleAction;
        match self.toggle_action() {
            ToggleAction::Start => self.on_start(),
            ToggleAction::Pause => self.on_pause(),
            ToggleAction::Resume => self.on_resume(),
            ToggleAction::NoOp => {}
        }
    }
}

// ── Public refresh hooks ─────────────────────────────────────────────────────

impl TimerView {
    /// Refresh just the "Manage Bells" subtitle, after a change on the
    /// bell-library page (`refresh_setup_summaries` sets it otherwise).
    pub(crate) fn refresh_interval_bells_count(&self) {
        // Unreadable: the subtitle keeps what it shows, said.
        let Some(app) = self.get_app() else { return; };
        if let Some(count) = setup_read(&app, meditate_core::bells::interval_bells_count) {
            self.interval_bells_row.set_subtitle(&intervals_count_subtitle(count));
        }
    }

    fn refresh_bell_row_names(&self) {
        if self.get_app().is_none() {
            return; // Not wired yet; the first load_setup fills them.
        }
        for key in SetupBell::ALL {
            self.refresh_bell(key);
        }
    }

    /// Cut any in-flight bell sound + vibration pattern. Sole shell-
    /// side implementation of `Effect::StopActiveSignals`; only
    /// called from `dispatch_session_effects` and from `on_save` /
    /// `on_discard` (which are pure shell flows with no Session
    /// alive). The decision *when* to stop signals belongs to
    /// Session — see the variant's doc-comment in core.
    fn stop_active_signals(&self) {
        self.signal_gen.set(self.signal_gen.get().wrapping_add(1));
        crate::sound::stop_all();
        // Dropping the handle cancels the pattern.
        self.current_vibration.borrow_mut().take();
    }

    /// Run portable Session effects through their gtk-shell native
    /// dispatchers. Handles `StopActiveSignals` (sound + vibration
    /// cancel) and `Fire`, whose cue carries an *effective*
    /// `signal_mode` (Session already AND'd per-cue with per-mode
    /// override) so the shell just plays / vibrates per it.
    /// "Complete" and the end are taken by `react`.
    pub(crate) fn dispatch_session_effects(&self, effects: &[CoreSessionEffect]) {
        let mut app = None;
        for effect in effects {
            if matches!(effect, CoreSessionEffect::StopActiveSignals) {
                self.stop_active_signals();
            }
            // Guided: drop the playbin before the end bell in the
            // same batch, so the bell isn't competing with the last
            // frames of audio (gst playbin buffers ahead of the wall
            // clock). Drop runs set_state(Null) + removes the bus
            // watch.
            if matches!(effect, CoreSessionEffect::StopGuidedAudio) {
                *self.guided_playback.borrow_mut() = None;
            }
            if let CoreSessionEffect::Fire { channel, breath, cue } = effect {
                self.dispatch_fire(&mut app, *channel, *breath, cue);
            }
        }
    }

    /// Ring a fired cue: per its effective signal_mode (the mode's
    /// setting already applied by Session), play the sound via the
    /// right MEDIA slot, fire the haptic pattern when the device
    /// supports it, stash the resulting handle.
    fn dispatch_fire(
        &self,
        app_cache: &mut Option<Option<crate::application::MeditateApplication>>,
        channel: FireChannel,
        breath: crate::sound::Breath,
        cue: &meditate_core::bells::BellCue,
    ) {
        let app = app_cache.get_or_insert_with(|| self.get_app());
        let Some(app) = app.as_ref() else { return; };
        let wait = if cue.signal_mode.includes_sound() {
            match channel {
                FireChannel::Interval => crate::sound::play_interval_sound(cue.sound_uuid.as_str(), cue.volume, breath, app),
                FireChannel::Starting => crate::sound::play_starting_uuid(cue.sound_uuid.as_str(), cue.volume, app),
                FireChannel::End => crate::sound::play_end_bell_uuid(cue.sound_uuid.as_str(), cue.volume, app),
            }
        } else {
            std::time::Duration::ZERO
        };
        let pattern = if cue.signal_mode.includes_vibration() && app.has_haptic() {
            app.with_db(|db| meditate_core::db::find_vibration_pattern_by_uuid_from_db(db, cue.vibration_pattern_uuid.as_str()))
                .and_then(std::result::Result::ok)
                .flatten()
        } else {
            None
        };
        meditate_core::log(
            channel.log_tag(breath),
            &format!(
                "signal_mode={} fired={}",
                cue.signal_mode.as_db_str(),
                pattern.is_some(),
            ),
        );
        match pattern {
            // With a lead-in the sound starts late; the buzz waits for it.
            Some(pattern) if !wait.is_zero() => {
                let generation = self.signal_gen.get();
                let this = self.obj().downgrade();
                let app = app.clone();
                glib::timeout_add_local_once(wait, move || {
                    let Some(this) = this.upgrade() else { return };
                    if this.imp().signal_gen.get() != generation {
                        return;
                    }
                    let handle = crate::vibration::PatternPlayback::play(&app, pattern.shape());
                    crate::vibration::replace_playback(&mut this.imp().current_vibration.borrow_mut(), Some(handle));
                });
            }
            pattern => {
                let handle = pattern.map(|pattern| crate::vibration::PatternPlayback::play(app, pattern.shape()));
                crate::vibration::replace_playback(&mut self.current_vibration.borrow_mut(), handle);
            }
        }
    }

    /// The slot's sound name for its Setup row; empty when it can't be
    /// read (`db::read_or_say`).
    fn slot_sound_name(&self, slot: BellSlot) -> String {
        let Some(app) = self.get_app() else { return String::new(); };
        crate::bells::name_text(app.with_db(|db| meditate_core::bells::slot_sound_name(db, slot)))
    }

    /// Same for the slot's pattern.
    fn slot_pattern_name(&self, slot: BellSlot) -> String {
        let Some(app) = self.get_app() else { return String::new(); };
        crate::bells::name_text(app.with_db(|db| meditate_core::bells::slot_pattern_name(db, slot)))
    }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

/// What a guided file that doesn't start says.
fn playback_failed_text() -> String {
    gettext("Couldn't start playback. Check the sound output and that the file still plays, then try again.")
}

/// Setup can't read what it would show: it says so (one toast) and
/// loads again at its next show.
pub(crate) fn settings_unreadable(app: &crate::application::MeditateApplication) {
    crate::db::show_failure_in_view(crate::db::read_failed_text());
    app.mark_setup_dirty();
}

/// `read` what Setup shows or uses; unreadable (or no database): said
/// (`settings_unreadable`) and `None`.
pub(crate) fn setup_read<T>(app: &crate::application::MeditateApplication, read: impl FnOnce(&meditate_core::db::Database) -> meditate_core::db::Result<T>) -> Option<T> {
    let value = crate::db::read_or_say("setup.read", app.with_db(read));
    if value.is_none() {
        app.mark_setup_dirty();
    }
    value
}

/// A Setup bell as stored; `None` (said) when it can't be read.
fn setup_slot_bell(app: &crate::application::MeditateApplication, slot: BellSlot) -> Option<meditate_core::bells::SlotBell> {
    setup_read(app, |db| meditate_core::bells::slot_bell(db, slot))
}

/// A library file as the current pick, played from this device's copy.
fn library_pick(f: &crate::db::GuidedFile) -> crate::guided::GuidedPick {
    crate::guided::GuidedPick::from_library(f, &crate::sync_runner::local_guided_dir())
}

/// One backup write, clear or retry, run by `backup_do` (boxed: the
/// retry runs `backup_do` again from inside it).
type BackupOp<'a> = Box<dyn FnOnce(&mut meditate_core::session::BackupRetry, &meditate_core::db::Database, Duration) -> meditate_core::db::Result<bool> + 'a>;

/// How long the next tick waits at `now`: Box Breath (or no session)
/// every 200 ms, the others just after the session's next second.
pub(super) fn tick_wait(session: Option<&CoreSession>, now: Duration) -> Duration {
    match session {
        Some(s) if s.mode() != SessionMode::BoxBreath => s.until_next_second(now) + Duration::from_millis(5),
        _ => Duration::from_millis(200),
    }
}

/// "+ MM:SS and Save" running-page button label. `{time}` is the
/// placeholder for the formatted overtime duration; translators can
/// position it anywhere in the localised string. Core returns the
/// formatted MM:SS via `format_time`; the shell owns word order via
/// this gettext template.
fn overtime_add_button_label(overtime: std::time::Duration) -> String {
    gettext("+ {time} and Save")
        .replace("{time}", &meditate_core::format::format_time(overtime))
}

/// The Session and Bells rows' subtitles: core's parts in core's order (#20).
fn session_summary_text(parts: &[meditate_core::preset_config::SessionSummaryPart]) -> String {
    use meditate_core::preset_config::SessionSummaryPart;
    parts.iter().map(|p| match p {
        SessionSummaryPart::Stopwatch => gettext("Stopwatch"),
        SessionSummaryPart::Label(name) => name.clone(),
        SessionSummaryPart::AutoFinish => gettext("Auto-Finish"),
    }).collect::<Vec<_>>().join(" · ")
}

fn bells_summary_text(parts: &[meditate_core::preset_config::BellsSummaryPart]) -> String {
    use meditate_core::preset_config::BellsSummaryPart;
    if parts.is_empty() {
        return gettext("No bells");
    }
    parts.iter().map(|p| match *p {
        BellsSummaryPart::StartingBell => gettext("Starting Bell"),
        BellsSummaryPart::IntervalBells(n) => ngettext("1 interval bell", "{n} interval bells", n as u32)
            .replace("{n}", &n.to_string()),
        BellsSummaryPart::EndBell => gettext("End Bell"),
        BellsSummaryPart::PhaseCues => gettext("Cues during phases"),
    }).collect::<Vec<_>>().join(" · ")
}

/// The Manage Bells row's subtitle: how many of the interval bell
/// library's bells are currently enabled. Uses gettext so the count
/// can be localised; "None" is its own string for grammatical reasons
/// in some languages.
fn intervals_count_subtitle(enabled_count: usize) -> String {
    use meditate_core::format::IntervalsCountKey;
    match meditate_core::format::intervals_count_key(enabled_count) {
        IntervalsCountKey::None => gettext("None enabled"),
        IntervalsCountKey::Enabled(n) => ngettext("1 enabled", "{n} enabled", n as u32)
            .replace("{n}", &n.to_string()),
    }
}

// ── Breathing (Box Breath) setup wiring ───────────────────────────────────────

impl TimerView {
    fn build_phase_tiles(&self) {
        use crate::i18n::gettext;
        // Index-aligned with the four fields of `BreathPattern`.
        let specs: [(&str, &str); 4] = [
            (&gettext("Inhale"),       "go-up-symbolic"),
            (&gettext("Hold (full)"),  "media-playback-pause-symbolic"),
            (&gettext("Exhale"),       "go-down-symbolic"),
            (&gettext("Hold (empty)"), "media-playback-pause-symbolic"),
        ];
        let obj = self.obj();
        let mut value_labels = self.phase_value_labels.borrow_mut();
        for (i, (title, icon_name)) in specs.iter().enumerate() {
            let tile = self.build_phase_tile(Phase::all()[i], title, icon_name, &obj);
            value_labels[i] = Some(tile.1);
            // 2×2 layout: (col, row) = (i%2, i/2).
            let col = (i % 2) as i32;
            let row = (i / 2) as i32;
            self.phase_tiles_grid.attach(&tile.0, col, row, 1, 1);
        }
    }

    /// Build a single phase tile: icon + title on one row, −/value/+ stepper
    /// below. Returns the tile Box and the value Label so the caller can
    /// update it on state change.
    fn build_phase_tile(
        &self,
        phase: Phase,
        title: &str,
        icon_name: &str,
        timer_obj: &super::TimerView,
    ) -> (gtk::Box, gtk::Label) {
        let tile = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .css_classes(["card", "phase-tile"])
            .build();

        // Top row: icon + title.
        let head = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(6)
            .margin_top(10)
            .margin_start(12)
            .margin_end(12)
            .build();
        let icon = gtk::Image::from_icon_name(icon_name);
        icon.add_css_class("accent");
        let title_label = gtk::Label::builder()
            .label(title)
            .xalign(0.0)
            .hexpand(true)
            .css_classes(["caption", "dimmed"])
            .build();
        head.append(&icon);
        head.append(&title_label);
        tile.append(&head);

        // Stepper row: − value +
        let stepper = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(6)
            .halign(gtk::Align::Center)
            .margin_bottom(10)
            .margin_start(12)
            .margin_end(12)
            .build();
        let minus = gtk::Button::builder()
            .icon_name("list-remove-symbolic")
            .css_classes(["flat", "circular"])
            .tooltip_text(gettext("Decrease"))
            .build();
        let value_label = gtk::Label::builder()
            .label("4s")
            .width_request(40)
            .xalign(0.5)
            .css_classes(["title-4", "numeric"])
            .build();
        let plus = gtk::Button::builder()
            .icon_name("list-add-symbolic")
            .css_classes(["flat", "circular"])
            .tooltip_text(gettext("Increase"))
            .build();
        stepper.append(&minus);
        stepper.append(&value_label);
        stepper.append(&plus);
        tile.append(&stepper);

        let tv = timer_obj.clone();
        minus.connect_clicked(move |_| tv.imp().adjust_phase(phase, -1));
        let tv = timer_obj.clone();
        plus.connect_clicked(move |_| tv.imp().adjust_phase(phase, 1));

        (tile, value_label)
    }

    /// The Box Breath length from the H:M dialog, stored through core
    /// (which clamps it to 1 min..23 h 59 min).
    fn set_breathing_duration_secs(&self, secs: u32) {
        self.edit_breathing(|_, stored| *stored = secs);
    }

    fn adjust_phase(&self, phase: Phase, delta: i32) {
        self.edit_breathing(|p, _| if let Some(next) = p.adjusted(phase, delta) { *p = next; });
    }

    /// Change the pattern or length as stored now (not the page's copy,
    /// which holds the defaults after a failed read); the page shows
    /// what was stored, and a failed read or write says "Save failed".
    fn edit_breathing(&self, edit: impl Fn(&mut BreathPattern, &mut u32)) {
        let Some(app) = self.get_app() else { return; };
        let result = app.with_db(|db| meditate_core::settings_keys::edit_breathing(db, edit));
        if let Some(Ok((p, secs))) = &result {
            self.breathing_pattern.set(*p);
            self.breathing_session_secs.set(*secs);
            self.refresh_phase_tiles();
            if self.current_mode() == SessionMode::BoxBreath {
                self.refresh_hero_for_idle();
            }
        }
        setting_saved(&*self.obj(), "timer.setting", result);
    }

    fn refresh_phase_tiles(&self) {
        let p = self.breathing_pattern.get();
        let labels = self.phase_value_labels.borrow();
        for (label, &phase) in labels.iter().zip(Phase::all()) {
            if let Some(l) = label {
                l.set_label(&crate::format::secs_text(&p.secs(phase).to_string()));
            }
        }
    }

    /// The Session and Bells rows' subtitles on the main screen (#20).
    pub(crate) fn refresh_setup_summaries(&self) {
        use meditate_core::preset_config::setup_summaries;
        let Some(app) = self.get_app() else { return; };
        let mode: SessionMode = self.current_mode();
        // Unreadable: the subtitles keep what they show, said.
        let Some(summaries) = setup_read(&app, |db| setup_summaries(db, mode)) else { return; };
        self.session_summary_row.set_subtitle(&session_summary_text(&summaries.session));
        self.bells_summary_row.set_subtitle(&bells_summary_text(&summaries.bells));
        self.interval_bells_row.set_subtitle(&intervals_count_subtitle(summaries.intervals));
    }

    /// An open Manage Bells greys or frees its bells with new inputs.
    fn rebuild_open_manage_bells(&self) {
        // Not borrowed while it runs: a rebuild may open the page again.
        let rebuilder = self.manage_bells.borrow().clone();
        rebuilder.rebuild();
    }

    fn on_time_tapped(&self) {
        if self.duration_row.is_visible() && self.duration_row.is_sensitive() {
            self.show_custom_time_dialog();
        }
    }

    /// The start bar of Session, Bells and Manage Bells (#20): the main
    /// screen's time and Start, so a session starts without going back.
    pub(crate) fn build_start_bar(&self) -> gtk::Widget {
        let obj = self.obj();
        let time = gtk::Label::builder().css_classes(["start-bar-time"]).build();
        let unit = gtk::Label::builder().label(self.time_unit_label.label()).css_classes(["caption", "dimmed"]).build();
        self.big_time_label.bind_property("label", &time, "label").sync_create().build();
        let column = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).build();
        column.append(&time);
        column.append(&unit);
        let time_btn = gtk::Button::builder()
            .child(&column)
            .tooltip_text(gettext("Duration"))
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        for prop in ["can-target", "focusable"] {
            self.time_btn.bind_property(prop, &time_btn, prop).sync_create().build();
        }
        time_btn.connect_clicked(clone!(
            #[weak(rename_to = this)] obj,
            move |_| this.imp().on_time_tapped()
        ));
        let start = gtk::Button::builder()
            .hexpand(true)
            .valign(gtk::Align::Center)
            .css_classes(["pill", "suggested-action", "start-bar-button"])
            .build();
        for prop in ["label", "sensitive", "visible"] {
            self.start_btn.bind_property(prop, &start, prop).sync_create().build();
        }
        start.connect_clicked(clone!(
            #[weak(rename_to = this)] obj,
            move |_| this.imp().start_btn.emit_clicked()
        ));
        let bar = gtk::Box::builder().spacing(18).margin_top(6).margin_bottom(6).margin_start(18).margin_end(18).build();
        bar.append(&time_btn);
        bar.append(&start);
        adw::Clamp::builder().maximum_size(360).tightening_threshold(300).child(&bar).build().upcast()
    }

    fn persist_label_uuid_for_mode(&self, mode: SessionMode, uuid: &str) {
        let Some(app) = self.get_app() else { return; };
        setting_saved(&*self.setup_label_chooser_row, "timer.setting", app.with_db(|db| meditate_core::labels::persist_uuid_for_mode(db, mode, uuid)));
    }
}

/// The Custom Time dialog and its two spins, opened on `h`:`m`.
fn custom_time_dialog(h: f64, m: f64) -> (adw::AlertDialog, gtk::SpinButton, gtk::SpinButton) {
    // Tooltips double as accessible names — without them screen
    // readers only announce the raw numeric value.
    let hours_spin = gtk::SpinButton::builder()
        .orientation(gtk::Orientation::Vertical)
        .numeric(true)
        .width_chars(2)
        .adjustment(&gtk::Adjustment::new(h, 0.0, f64::from(meditate_core::format::duration_hours_max(None)), 1.0, 1.0, 0.0))
        .tooltip_text(gettext("Hours"))
        .build();
    let minutes_spin = gtk::SpinButton::builder()
        .orientation(gtk::Orientation::Vertical)
        .numeric(true)
        .width_chars(2)
        .adjustment(&gtk::Adjustment::new(m, 0.0, 59.0, 1.0, 5.0, 0.0))
        .tooltip_text(gettext("Minutes"))
        .build();

    let colon = gtk::Label::builder()
        .label(":")
        .css_classes(["title-2"])
        .valign(gtk::Align::Center)
        .build();
    let row = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(6)
        .halign(gtk::Align::Center)
        .margin_top(6)
        .margin_bottom(6)
        .build();
    row.append(&hours_spin);
    row.append(&colon);
    row.append(&minutes_spin);

    let dialog = adw::AlertDialog::builder()
        .heading(gettext("Custom Time"))
        .body(gettext("Hours : Minutes"))
        .close_response("cancel")
        .default_response("set")
        .extra_child(&row)
        .build();
    dialog.add_response("cancel", &gettext("Cancel"));
    dialog.add_response("set", &gettext("Set"));
    dialog.set_response_appearance("set", adw::ResponseAppearance::Suggested);
    // Never 0:00 (#475): Set is off while both are zero, as typed
    // (a spin takes typed text only on Tab or Enter; empty commits as 0).
    let gate = |dialog: &adw::AlertDialog, h: &gtk::SpinButton, m: &gtk::SpinButton| {
        let shown = |s: &gtk::SpinButton| s.text().trim().parse::<f64>().unwrap_or(0.0);
        dialog.set_response_enabled("set", shown(h) > 0.0 || shown(m) > 0.0);
    };
    gate(&dialog, &hours_spin, &minutes_spin);
    for spin in [&hours_spin, &minutes_spin] {
        spin.connect_changed(clone!(
            #[weak] dialog, #[weak] hours_spin, #[weak] minutes_spin,
            move |_| gate(&dialog, &hours_spin, &minutes_spin)
        ));
    }

    (dialog, hours_spin, minutes_spin)
}

/// The minutes Set chose, typed text included; `None` at 0:00.
fn custom_time_minutes(h: &gtk::SpinButton, m: &gtk::SpinButton) -> Option<u32> {
    h.update();
    m.update();
    let total = h.value() as u32 * 60 + m.value() as u32;
    (total > 0).then_some(total)
}

/// Every session blocks suspend so bells and the end stay on time;
/// the screen stays on only with "Keep screen awake".
pub(super) fn inhibit_flags(keep_screen_on: bool) -> gtk::ApplicationInhibitFlags {
    if keep_screen_on {
        gtk::ApplicationInhibitFlags::SUSPEND | gtk::ApplicationInhibitFlags::IDLE
    } else {
        gtk::ApplicationInhibitFlags::SUSPEND
    }
}

#[cfg(test)]
mod tests {
    use adw::prelude::*;
    use gtk::subclass::prelude::ObjectSubclassIsExt;
    use crate::test_src::{method, production};
    use crate::gtk_test::says;

    /// What tests in other files drive and read of the Timer page.
    impl super::TimerView {
        /// `by` more of the session, then one tick.
        pub(crate) fn advance(&self, by: std::time::Duration) {
            self.shift(by);
            self.session_tick();
        }

        /// `by` more of the session, with no tick.
        pub(crate) fn shift(&self, by: std::time::Duration) {
            self.start_boot_time.set(self.start_boot_time.get().map(|t| t.saturating_sub(by)));
        }

        /// The suspend block held: its cookie, 0 for none.
        pub(crate) fn suspend_cookie(&self) -> u32 {
            self.screen_awake_cookie.get()
        }

        /// Whether the next tick is set.
        pub(crate) fn ticking(&self) -> bool {
            self.tick_source.borrow().is_some()
        }

        /// Whether the crash backup's heartbeat runs.
        pub(crate) fn heartbeat(&self) -> bool {
            self.snapshot_tick_source.borrow().is_some()
        }

        /// The start text the running session's Start fixed.
        pub(crate) fn start_text(&self) -> Option<String> {
            self.started.borrow().as_ref().map(|s| s.start_iso.clone())
        }

        /// Make `text` the running session's start text.
        pub(crate) fn fix_start_text(&self, text: &str) {
            if let Some(started) = self.started.borrow_mut().as_mut() {
                started.start_iso = text.into();
            }
        }

        /// Whether a guided track plays for the session.
        pub(crate) fn guided_track(&self) -> bool {
            self.guided_playback.borrow().is_some()
        }

        /// Whether a Save write is in flight.
        pub(crate) fn is_saving(&self) -> bool {
            self.saving.get()
        }

        /// The Volume row of bell `key`.
        pub(in crate::timer) fn volume_row(&self, key: super::SetupBell) -> crate::volume_row::VolumeRow {
            self.volume_rows.borrow().iter().find(|(k, _)| *k == key).unwrap().1.clone()
        }

        /// End a session left running (the test runner, after each test).
        pub(crate) fn end_session(&self) {
            if self.core_session.borrow().is_some() {
                self.stop_active_signals();
                self.reset_mode(true);
            }
        }
    }
    /// Start greys by core's rule on the real Setup page (#459): a
    /// Timer at 0:00 without Stopwatch or Guided without a file can't
    /// start; Stopwatch or a length can.
    #[test]
    fn start_greys_when_there_is_nothing_to_start() {
        crate::gtk_test::run(|| {
            // Another test may have registered them already.
            let _ = gtk::gio::resources_register_include!("compiled.gresource");
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            let view: super::super::TimerView = glib::Object::new();
            let imp = view.imp();
            let start = |stopwatch: bool, secs: u32, mode: super::SessionMode| {
                gtk::prelude::ObjectExt::set_property(&*imp.stopwatch_mode_row, "active", stopwatch);
                imp.countdown_target_secs.set(secs);
                imp.refresh_start_sensitive(mode);
                gtk::prelude::WidgetExt::is_sensitive(&*imp.start_btn)
            };
            assert!(!start(false, 0, super::SessionMode::Timer), "Timer at 0:00");
            assert!(start(true, 0, super::SessionMode::Timer), "Stopwatch");
            assert!(start(false, 60, super::SessionMode::Timer), "1 min");
            assert!(!start(false, 60, super::SessionMode::Guided), "Guided without a file");
        });
    }

    /// Showing a mode's stored Setup writes nothing: a never-set key
    /// loaded as its default would become a synced event that can beat
    /// the other device's newer value.
    #[test]
    fn loading_setup_writes_no_event() {
        crate::gtk_test::run(|| {
            let _ = gtk::gio::resources_register_include!("compiled.gresource");
            use gtk::prelude::*;
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            let app = crate::application::MeditateApplication::new();
            let db = meditate_core::db::Database::open_in_memory().unwrap();
            // Timer counts up and keeps the screen on; Guided was never set.
            db.set_setting("timer_stopwatch_active", "true").unwrap();
            db.set_setting("timer_keep_screen_awake", "true").unwrap();
            *app.imp().db.lock().unwrap() = Some(db);
            let settings = || app.with_db(|db| db.pending_events().unwrap()).unwrap()
                .into_iter().filter(|(_, e)| e.kind == "setting_changed").count();
            let before = settings();
            let view: super::super::TimerView = glib::Object::new();
            let window = gtk::Window::new();
            window.set_application(Some(&app));
            window.set_child(Some(&view));
            view.imp().load_setup();
            assert!(view.imp().stopwatch_mode_row.is_active(), "Timer's own value shows");
            view.imp().mode_toggle_group.set_active_name(Some("guided"));
            assert!(!view.imp().stopwatch_mode_row.is_active(), "Guided's default shows");
            view.imp().mode_toggle_group.set_active_name(Some("timer"));
            assert_eq!(settings(), before, "loading wrote a setting");
        });
    }

    /// A close keeps the backup of a running or ended session current
    /// (a close during Save waits for it, see `defer_close`).
    #[test]
    fn closing_the_window_keeps_the_backup_current() {
        crate::gtk_test::run(|| {
            let _ = gtk::gio::resources_register_include!("compiled.gresource");
            use gtk::prelude::*;
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            let app = crate::application::MeditateApplication::new();
            *app.imp().db.lock().unwrap() = Some(meditate_core::db::Database::open_in_memory().unwrap());
            let view: super::super::TimerView = glib::Object::new();
            let window = gtk::Window::new();
            window.set_application(Some(&app));
            window.set_child(Some(&view));
            let imp = view.imp();
            let shape = super::CoreSessionShape::new(super::SessionMode::Timer, false, 600, super::BreathPattern::box_breath()).unwrap();
            let (session, _) = super::CoreSession::start(super::CoreSessionSettings { shape, ..Default::default() }, std::time::Duration::ZERO);
            *imp.core_session.borrow_mut() = Some(session);
            imp.start_boot_time.set(Some(super::boot_time_now()));
            *imp.started.borrow_mut() = Some(meditate_core::session::Started::new("2026-12-06T08:00:00".into(), super::SessionMode::Timer, None));
            let backup = || app.with_db(|db| db.get_session_in_progress().unwrap()).unwrap();

            imp.save_snapshot_now();
            assert!(backup().is_some(), "a running session is kept current");
            // Ended, its hold failed: the close holds it again.
            imp.core_session.borrow_mut().as_mut().unwrap().stop(std::time::Duration::from_secs(5));
            app.with_db(|db| db.clear_session_in_progress("2026-12-06T08:00:00")).unwrap().unwrap();
            imp.save_snapshot_now();
            assert!(backup().is_some(), "the ended session is held for its Save");
        });
    }

    /// Each mode shows its own stored Setup after a switch, and a label
    /// renamed elsewhere (the Log's editor) shows by its new name. Names
    /// with "&" show as written (#555).
    #[test]
    fn each_mode_shows_its_own_setup() {
        crate::gtk_test::run(|| {
            let _ = gtk::gio::resources_register_include!("compiled.gresource");
            use adw::prelude::*;
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            use meditate_core::settings_keys::{auto_finish_key_for_mode, keep_screen_awake_key_for_mode, stopwatch_key_for_mode};
            use super::SessionMode::{BoxBreath, Guided, Timer};
            let app = crate::application::MeditateApplication::new();
            let db = meditate_core::db::Database::open_in_memory().unwrap();
            db.set_setting(stopwatch_key_for_mode(Timer), "true").unwrap();
            db.set_setting(keep_screen_awake_key_for_mode(Guided), "true").unwrap();
            db.set_setting(auto_finish_key_for_mode(BoxBreath), "true").unwrap();
            let label = db.insert_label("Work & Study").unwrap();
            meditate_core::labels::set_active_for_mode(&db, Timer, true).unwrap();
            meditate_core::labels::persist_uuid_for_mode(&db, Timer, label.uuid.as_str()).unwrap();
            let mut config = meditate_core::preset_config::PresetConfig::default();
            config.label.enabled = true;
            config.label.uuid = Some(label.uuid.clone());
            db.insert_preset("Calm & Quiet", Timer, &config.to_json()).unwrap();
            *app.imp().db.lock().unwrap() = Some(db);
            let view: super::super::TimerView = glib::Object::new();
            let window = gtk::Window::new();
            window.set_application(Some(&app));
            window.set_child(Some(&view));
            let imp = view.imp();
            imp.load_setup();
            for (name, stopwatch, awake, auto_finish) in [("guided", false, true, false), ("breathing", false, false, true), ("timer", true, false, false)] {
                imp.mode_toggle_group.set_active_name(Some(name));
                assert_eq!(
                    (imp.stopwatch_mode_row.is_active(), imp.keep_screen_awake_row.is_active(), imp.auto_finish_row.is_active()),
                    (stopwatch, awake, auto_finish),
                    "{name}"
                );
            }
            assert!(crate::gtk_test::shown_text(&*imp.setup_label_chooser_row).contains("Work & Study"));
            let presets = crate::gtk_test::shown_text(&*imp.presets_group);
            assert!(presets.contains("Calm & Quiet") && presets.contains("Work & Study"), "{presets:?}");
            // Renamed in the Log's editor: the write marks Setup, which shows it on return.
            app.with_db(|db| db.update_label(label.id, "Dawn")).unwrap().unwrap();
            assert!(app.take_setup_dirty(), "the rename marks Setup");
            imp.load_setup();
            assert_eq!(imp.setup_label_chooser_row.subtitle().as_deref(), Some("Dawn"));
        });
    }

    /// A window over a test app whose database holds a 25-minute Timer
    /// with Stopwatch on and one starred preset saved from it.
    fn setup_host() -> (crate::application::MeditateApplication, crate::window::MeditateWindow) {
        let _ = gtk::gio::resources_register_include!("compiled.gresource");
        use gtk::subclass::prelude::ObjectSubclassIsExt;
        let app = crate::application::MeditateApplication::new();
        let db = meditate_core::db::Database::open_in_memory().unwrap();
        crate::gtk_test::seed_twenty_five(&db, true);
        *app.imp().db.lock().unwrap() = Some(db);
        crate::gtk_test::start(&app);
        let window = crate::window::MeditateWindow::new(&app);
        (app, window)
    }

    fn preset_row(imp: &super::TimerView, uuid: &str) -> adw::ActionRow {
        imp.starred_preset_rows.borrow().iter().find(|(_, u)| u == uuid).expect("the preset's row").0.clone()
    }

    fn pending_events(app: &crate::application::MeditateApplication) -> usize {
        app.with_db(|db| db.pending_events().unwrap().len()).unwrap()
    }

    #[test]
    fn an_unreadable_setup_keeps_the_page_and_says_so() {
        crate::gtk_test::run(|| {
            use gtk::prelude::*;
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            let (app, window) = setup_host();
            let view = window.timer_view();
            let imp = view.imp();
            // A start whose stored mode and file can't be read: Timer,
            // nothing chosen, said, and no remembering this run.
            crate::gtk_test::without_db(&app, || {
                imp.restore_last_choice();
                assert!(!imp.choice_restored.get(), "nothing remembered this run");
                assert_eq!(imp.current_mode(), super::SessionMode::Timer);
                assert!(imp.guided.borrow().pick().is_none(), "nothing chosen");
                assert!(app.take_setup_dirty(), "said, and tried again");
            });
            imp.restore_last_choice();
            assert!(imp.choice_restored.get(), "read back: remembered from now on");
            imp.load_setup();
            assert_eq!(imp.countdown_target_secs.get(), 1500);
            crate::gtk_test::without_db(&app, || {
                imp.load_setup();
                assert_eq!(imp.countdown_target_secs.get(), 1500, "never the 10-minute default");
                assert!(imp.stopwatch_mode_row.is_active(), "never the default off");
                assert!(!imp.preparation_time_secs_row.property::<bool>("sensitive"), "no step from a length never read");
                assert!(imp.volume_rows.borrow().iter().all(|(_, row)| !row.is_sensitive()), "no key or wheel step from a level never read");
                assert!(app.take_setup_dirty(), "the next show tries again");
            });
            // A good load frees them again.
            imp.load_setup();
            assert!(imp.preparation_time_secs_row.property::<bool>("sensitive"), "a good load frees the length again");
            assert!(imp.volume_rows.borrow().iter().all(|(_, row)| row.is_sensitive()));
            // A switch goes ahead: the layout follows, the values stay as shown.
            crate::gtk_test::without_db(&app, || {
                imp.mode_toggle_group.set_active_name(Some("breathing"));
                assert_eq!(imp.current_mode(), super::SessionMode::BoxBreath);
                assert!(imp.boxbreath_inputs.property::<bool>("visible"), "Box Breath's rows show");
            });
            // Every choice reads the store; a refusal says why and changes nothing.
            imp.mode_toggle_group.set_active_name(Some("timer"));
            // Custom Time is the length's: Stopwatch off.
            imp.stopwatch_mode_row.set_active(false);
            crate::gtk_test::settle();
            crate::gtk_test::without_db(&app, || {
            window.dismiss_toasts();
            imp.load_setup();
            assert!(says(&window, "Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate."), "a failed load says so");
            window.dismiss_toasts();
            adw::prelude::ActionRowExt::activate(&preset_row(imp, "p-25"));
            assert!(says(&window, "Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate."), "a preset");
            assert_eq!(imp.countdown_target_secs.get(), 1500);
            window.dismiss_toasts();
            let pages = window.imp().nav_view.navigation_stack().n_items();
            adw::prelude::ActionRowExt::activate(&*imp.setup_label_chooser_row);
            assert!(says(&window, "Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate."), "the label row");
            assert_eq!(window.imp().nav_view.navigation_stack().n_items(), pages, "no chooser on a label never read");
            window.dismiss_toasts();
            imp.time_btn.emit_clicked();
            assert!(says(&window, "Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate."), "Custom Time");
            assert!(window.visible_dialog().is_none(), "no dialog from a length never read");
            // Guided without a file: nothing goes, nothing is read.
            imp.mode_toggle_group.set_active_name(Some("guided"));
            crate::gtk_test::settle();
            window.dismiss_toasts();
            assert!(crate::db::show_in_view("Up".to_string()));
            crate::gtk_test::settle();
            imp.on_start();
            assert!(says(&window, "Up") && !says(&window, "Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate."), "nothing goes, nothing is read");
            });
            // A page that offered Start shows what is stored: here 0:00.
            imp.mode_toggle_group.set_active_name(Some("timer"));
            imp.stopwatch_mode_row.set_active(false);
            crate::gtk_test::set(&app, meditate_core::settings_keys::TIMER_SESSION_SECS_KEY, "0");
            imp.on_start();
            assert_eq!(imp.ui_state(), meditate_core::session::UiState::Idle);
            assert_eq!(imp.duration_value_label.label(), "00:00", "the stored length shows");
            // The running page follows the session's own mode (a window line).
            let window_src = crate::test_src::source("src/window/imp.rs");
            assert!(window_src.contains("if self.timer_view.session_shape().is_some_and(|s| s.mode() == crate::db::SessionMode::BoxBreath) {"), "the running page follows the session");
        });
    }

    #[test]
    fn an_unreadable_setup_keeps_the_active_mark() {
        crate::gtk_test::run(|| {
            use gtk::prelude::*;
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            let (app, window) = setup_host();
            let view = window.timer_view();
            let imp = view.imp();
            imp.load_setup();
            let marked = || imp.starred_preset_rows.borrow().iter().any(|(row, uuid)| uuid == "p-25" && row.has_css_class("accent"));
            assert!(marked(), "the preset matches Setup");
            *app.imp().db.lock().unwrap() = None;
            imp.rebuild_starred_presets_list();
            assert!(marked(), "the mark stays");
        });
    }

    #[test]
    fn a_start_with_unreadable_settings_starts_nothing() {
        crate::gtk_test::run(|| {
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            let (app, window, view) = crate::gtk_test::timer_host();
            let imp = view.imp();
            crate::gtk_test::without_db(&app, || imp.on_start());
            assert!(imp.core_session.borrow().is_none(), "no session runs");
            assert_eq!(imp.ui_state(), meditate_core::session::UiState::Idle, "Setup stays");
            assert!(says(&window, "The session didn't start: Meditate can't read its data right now. Try again in a moment."), "says so");
            // The shape as stored, never the page's cells.
            app.with_db(|db| meditate_core::settings_keys::set_timer_session_secs(db, 600)).unwrap().unwrap();
            assert_eq!(imp.countdown_target_secs.get(), 1500, "the page still shows 25 min");
            imp.on_start();
            assert_eq!(view.session_shape().and_then(|s| s.target_secs()), Some(600));
        });
    }

    /// Save, then close the window at once: the buttons rest while the
    /// write runs, the close waits for it, and the session is in the Log
    /// once with no backup left to recover it a second time.
    #[test]
    fn save_then_close_at_once() {
        crate::gtk_test::run(|| {
            let _ = gtk::gio::resources_register_include!("compiled.gresource");
            use gtk::prelude::*;
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            let app = crate::application::MeditateApplication::new();
            *app.imp().db.lock().unwrap() = Some(meditate_core::db::Database::open_in_memory().unwrap());
            let window = crate::window::MeditateWindow::new(&app);
            let view = window.timer_view();
            let imp = view.imp();
            imp.load_setup();
            // A Timer two minutes in (Start itself needs a registered app
            // for its suspend inhibit, which a test app can't be).
            let shape = super::CoreSessionShape::new(super::SessionMode::Timer, false, 600, super::BreathPattern::box_breath()).unwrap();
            let (session, _) = super::CoreSession::start(super::CoreSessionSettings { shape, ..Default::default() }, std::time::Duration::ZERO);
            *imp.core_session.borrow_mut() = Some(session);
            imp.start_boot_time.set(Some(super::boot_time_now() - std::time::Duration::from_secs(120)));
            *imp.started.borrow_mut() = Some(meditate_core::session::Started::new("2026-12-06T08:00:00".into(), super::SessionMode::Timer, None));
            view.emit_by_name::<()>("timer-started", &[]);
            // [Pause][Save]
            imp.end_button_clicked(1);
            let discard = imp.running_controls.borrow().as_ref().map(|c| c.discard.clone()).expect("the running page");
            assert!(imp.saving.get() && !discard.is_sensitive(), "the buttons rest while Save writes");
            // Never shown: a test window must not appear on the screen.
            // A closed window leaves GTK's list of open ones.
            let closed = || !gtk::Window::list_toplevels().iter().any(|w| w == window.upcast_ref::<gtk::Widget>());
            // Realized, never shown: GTK ignores a close of an unrealized window.
            gtk::prelude::WidgetExt::realize(&window);
            window.close();
            assert!(!closed() && imp.close_after_save.get(), "the close waits for Save");
            crate::gtk_test::pump_until(closed);
            assert!(closed(), "closed once saved");
            let (count, backup) = app.with_db(|db| (meditate_core::db::list_sessions_from_db(db).unwrap().len(), db.get_session_in_progress().unwrap())).unwrap();
            assert_eq!((count, backup), (1, None));
        });
    }

    /// Set at 0:00 closed the dialog and changed nothing, without a
    /// word (#475): Set is off while the time is zero.
    #[test]
    fn custom_time_cannot_be_set_to_zero() {
        use adw::prelude::*;
        crate::gtk_test::run(|| {
            let (dialog, hours, minutes) = super::custom_time_dialog(0.0, 10.0);
            assert!(dialog.is_response_enabled("set"));
            minutes.set_value(0.0);
            assert!(!dialog.is_response_enabled("set"), "0:00");
            hours.set_value(1.0);
            assert!(dialog.is_response_enabled("set"), "1:00");
            // Typed, not yet committed by Tab or Enter.
            hours.set_text("0");
            assert!(!dialog.is_response_enabled("set"), "0 typed");
            minutes.set_text("5");
            assert!(dialog.is_response_enabled("set"), "5 typed");
            // An emptied field is 0 to GTK when it commits.
            minutes.set_value(10.0);
            minutes.set_text("");
            assert!(!dialog.is_response_enabled("set"), "0 and empty");
            // Each field on its own: "-1" commits as 0 hours.
            hours.set_text("-1");
            minutes.set_text("1");
            assert!(dialog.is_response_enabled("set"), "-1 and 1");
            // Set takes typed text that Tab or Enter never committed.
            let (_, hours, minutes) = super::custom_time_dialog(0.0, 0.0);
            minutes.set_text("5");
            assert_eq!(super::custom_time_minutes(&hours, &minutes), Some(5));
            hours.set_text("1");
            minutes.set_text("");
            assert_eq!(super::custom_time_minutes(&hours, &minutes), Some(60));
            hours.set_text("0");
            assert_eq!(super::custom_time_minutes(&hours, &minutes), None);
            let (dialog, _, _) = super::custom_time_dialog(0.0, 0.0);
            assert!(!dialog.is_response_enabled("set"), "opened at 0:00");
        });
    }

    /// #525: the label switch's failed save showed on the main page,
    /// under the Session page.
    #[test]
    fn a_failed_label_switch_save_shows_on_the_session_page() {
        crate::gtk_test::run(|| {
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            let (app, window, view) = crate::gtk_test::timer_host();
            let imp = view.imp();
            window.push_page(&imp.session_page);
            let row = &imp.setup_label_enabled_row;
            crate::gtk_test::without_db(&app, || row.set_enable_expansion(!row.enables_expansion()));
            assert!(says(&window, "Couldn't save. Try again in a moment; if it keeps failing, free up storage."), "on the Session page");
        });
    }

    #[test]
    fn a_failed_setting_says_so_and_springs_back() {
        // #191: a Timer page setting that fails to save says "Save
        // failed", and the page shows the saved value again, on the
        // next main-loop turn (spin rows are mid-change in the handler).
        crate::gtk_test::run(|| {
            use gtk::prelude::*;
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            let (app, window, view) = crate::gtk_test::timer_host();
            let imp = view.imp();
            // The Session page is in the window while its rows change.
            window.push_page(&imp.session_page);
            crate::gtk_test::without_db(&app, || imp.stopwatch_mode_row.set_active(true));
            assert!(says(&window, "Couldn't save. Try again in a moment; if it keeps failing, free up storage."));
            assert!(!imp.stopwatch_mode_row.is_active(), "back to the stored value");
            window.dismiss_toasts();
            assert!(!crate::gtk_test::without_db(&app, || imp.set_countdown_target(600)), "a length");
            assert!(says(&window, "Couldn't save. Try again in a moment; if it keeps failing, free up storage."));
            assert_eq!(imp.countdown_target_secs.get(), 1500, "back to the stored length");
            window.dismiss_toasts();
            // A volume that didn't save plays no preview, and springs back.
            window.imp().nav_view.pop();
            window.push_page(&imp.bells_page);
            let row = imp.volume_row(super::SetupBell::End);
            crate::gtk_test::without_db(&app, || {
                row.scale().set_value(30.0);
                row.flush();
            });
            assert!(says(&window, "Couldn't save. Try again in a moment; if it keeps failing, free up storage."));
            assert!(!crate::sound::previewing(), "no preview of a level that wasn't saved");
            assert_eq!(row.scale().value(), 50.0, "the stored level shows again");
            // The memory of the last mode has no Setup value to show again:
            // its failure says so without a reload, which would write again.
            let code = production("src/timer/imp.rs");
            let at = code.find("\"mode.remember\"").unwrap();
            assert!(code[..at].rfind("crate::db::write_ok(").is_some_and(|w| at - w < 40));
        });
    }

    #[test]
    fn setup_summaries_follow_a_sync_and_leaving_a_page_stops_a_preview() {
        // #20 review: a sync pull and closing Preferences only call
        // load_setup, so the rows' summaries must follow there; the
        // Bells page holds Volume rows, so leaving it stops a preview.
        crate::gtk_test::run(|| {
            use adw::prelude::*;
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            let (app, _window, view) = crate::gtk_test::timer_host();
            let imp = view.imp();
            let before = imp.bells_summary_row.subtitle();
            crate::gtk_test::set(&app, meditate_core::settings_keys::STARTING_BELL_ACTIVE_KEY, "true");
            imp.load_setup();
            assert_ne!(imp.bells_summary_row.subtitle(), before, "the summary follows the stored bells");
            let sound = crate::gtk_test::bell_sound(&app, None);
            crate::sound::play_preview(&sound, meditate_core::bell_volume::BellVolume::default(), None);
            assert!(crate::sound::previewing());
            imp.bells_page.emit_by_name::<()>("hidden", &[]);
            assert!(!crate::sound::previewing(), "leaving the Bells page stops it");
        });
    }

    #[test]
    fn a_failed_preset_apply_is_not_written_twice() {
        // K3 #193: core applies a preset whole or not at all, so a
        // failure leaves the setup from before; writing it again could
        // fail on the same lock and leave half of it. A write that
        // fails while reads work can't be made in a test: read.
        let code = production("src/timer/imp.rs");
        let apply = method(&code, "fn apply_config(&self");
        assert_eq!(apply.matches("apply(db, ").count(), 1, "one apply");
        assert!(!apply.contains("snapshot_current_setup"), "nothing to put back");
        crate::gtk_test::run(|| {
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            let (app, window, view) = crate::gtk_test::timer_host();
            let imp = view.imp();
            let cfg = meditate_core::preset_config::current_setup(app.imp().db.lock().unwrap().as_ref().unwrap(), super::SessionMode::Timer).unwrap();
            let before = pending_events(&app);
            assert!(!crate::gtk_test::without_db(&app, || imp.apply_config(&cfg)));
            assert!(says(&window, "Couldn't save. Try again in a moment; if it keeps failing, free up storage."), "a failure says Save failed");
            assert_eq!(pending_events(&app), before, "and writes nothing later");
        });
    }

    #[test]
    fn an_unreadable_preset_says_so() {
        // A preset with an entry this version can't read (a newer
        // version's, over sync) changes nothing and says so.
        crate::gtk_test::run(|| {
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            let (app, window, view) = crate::gtk_test::timer_host_with(|db| db.insert_preset_with_uuid("p-new", "Newer", super::SessionMode::Timer, true, "{\"timer_secs\": \"soon\"}").map(drop).unwrap());
            let imp = view.imp();
            let before = pending_events(&app);
            // What its row's tap runs.
            imp.on_preset_row_activated("p-new");
            assert!(says(&window, "This preset was made by a newer Meditate. Update Meditate to use it."));
            assert_eq!(pending_events(&app), before, "nothing applied");
            assert_eq!(imp.countdown_target_secs.get(), 1500);
        });
    }

    #[test]
    fn showing_a_saved_signal_mode_writes_nothing() {
        // #191 review: the reload after a failed save puts the saved
        // Sound / Vibration / Both back; that must not write again (it
        // would wait on the same lock a second time). Every switch,
        // Cues and bell choice shows its stored value quietly: Timer's
        // own values, then Box Breath's never-set defaults, write nothing.
        crate::gtk_test::run(|| {
            use meditate_core::settings_keys as k;
            let (app, _window, view) = crate::gtk_test::timer_host();
            let timer = super::SessionMode::Timer;
            app.with_db(|db| {
                db.set_setting(k::keep_screen_awake_key_for_mode(timer), "true").unwrap();
                db.set_setting(k::auto_finish_key_for_mode(timer), "true").unwrap();
                db.set_setting(k::signal_mode_key_for_mode(timer), "vibration").unwrap();
                db.set_setting(k::end_bell_signal_mode_key_for_mode(timer), "both").unwrap();
                db.set_setting(k::end_bell_active_key_for_mode(timer), "false").unwrap();
                db.set_setting(k::stopwatch_key_for_mode(timer), "true").unwrap();
            }).unwrap();
            view.imp().load_setup();
            let before = pending_events(&app);
            view.imp().mode_toggle_group.set_active_name(Some("breathing"));
            view.imp().mode_toggle_group.set_active_name(Some("timer"));
            assert_eq!(pending_events(&app), before, "showing writes nothing");
            // The preparation length is shared by the modes: its guard is read.
            let code = production("src/timer/imp.rs");
            let spin = &code[code.find("self.preparation_time_secs_row.connect_notify_local(").unwrap()..];
            assert!(spin[..spin.find("\n        );").unwrap()].contains("if imp.loading.get() { return; }"));
        });
    }

    /// A new day or a pull under a paused session put the Setup target
    /// over the session's time.
    #[test]
    fn setup_re_reads_only_while_no_session_runs() {
        crate::gtk_test::run(|| {
            use adw::prelude::*;
            let (app, _window, view) = crate::gtk_test::timer_host();
            let imp = view.imp();
            imp.on_start();
            imp.on_pause();
            let label = app.with_db(|db| meditate_core::db::list_labels_from_db(db).unwrap()).unwrap().remove(0);
            app.with_db(|db| {
                use meditate_core::settings_keys as k;
                k::set_timer_session_secs(db, 600).unwrap();
                db.set_setting(k::STARTING_BELL_ACTIVE_KEY, "true").unwrap();
                db.set_setting(k::label_active_key_for_mode(super::SessionMode::Timer), "true").unwrap();
                db.set_setting(k::label_uuid_key_for_mode(super::SessionMode::Timer), label.uuid.as_str()).unwrap();
            }).unwrap();
            let summary = imp.bells_summary_row.subtitle();
            imp.load_setup();
            assert_eq!(imp.countdown_target_secs.get(), 1500, "the session's time stays");
            assert_ne!(imp.bells_summary_row.subtitle(), summary, "the summaries follow");
            assert_eq!(imp.setup_label_chooser_row.subtitle().as_deref(), Some(label.name.as_str()), "and the label");
            imp.on_discard();
            assert_eq!(imp.countdown_target_secs.get(), 600, "read once it ended");
        });
    }

    /// What can change the bell inputs while Manage Bells is open (its
    /// start bar's length; a sync, preset or Undo through
    /// `load_setup`) rebuilds that list, so greyed bells follow at
    /// once. Not the summary refresh: closing the Bells page under a
    /// freshly opened Manage Bells would build it twice (#353).
    #[test]
    fn an_open_manage_bells_follows_the_bell_inputs() {
        crate::gtk_test::run(|| {
            let (_app, _window, view) = crate::gtk_test::timer_host();
            let imp = view.imp();
            let built = std::rc::Rc::new(std::cell::Cell::new(0));
            let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
            let count = built.clone();
            imp.manage_bells.replace(crate::Rebuilder::new(&page, move |_| count.set(count.get() + 1)));
            assert!(imp.set_countdown_target(240));
            assert_eq!(built.get(), 1, "a new length");
            imp.load_setup();
            assert_eq!(built.get(), 2, "a reload");
            imp.refresh_setup_summaries();
            assert_eq!(built.get(), 2, "not the summaries");
        });
    }

    #[test]
    fn an_auto_finished_session_is_saved_with_undo() {
        // #6: with Auto-Finish the countdown saves itself (note
        // included, same path as Save), then "Session saved" offers
        // Undo; a failed Undo says "Delete failed".
        crate::gtk_test::run(|| {
            use adw::prelude::*;
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            let (app, window, view) = crate::gtk_test::timer_host();
            let imp = view.imp();
            imp.auto_finish_row.set_active(true);
            imp.on_start();
            super::super::COMPLETE_SENT.set(false);
            imp.advance(std::time::Duration::from_secs(1500));
            assert!(crate::gtk_test::pump_until(|| imp.ui_state() == meditate_core::session::UiState::Idle), "saved itself");
            assert_eq!(crate::gtk_test::stored(&app, 1).duration_secs, 1500);
            assert_eq!(imp.ui_state(), meditate_core::session::UiState::Idle, "back on Setup");
            assert!(super::super::COMPLETE_SENT.get(), "the notification still goes out");
            // Away from the window (never shown here) no toast is left waiting.
            assert!(!says(&window, "Session saved"));
            // The toast with Undo needs an active window.
            let code = production("src/timer/imp.rs");
            let save = method(&code, "    fn on_save(&self, auto: bool) {");
            assert!(save.find("obj.imp().reset_mode(false);") < save.find("if auto && win.is_active() {"), "only after the write landed");
            assert!(code.contains("crate::db::write_ok(&win_for_undo, \"session.auto_finish.undo\", deleted, crate::db::Failed::Delete);\n                            app_for_undo.data_changed(Refresh::ALL);"));
            // The switch greys out, not hidden, under Stopwatch.
            imp.stopwatch_mode_row.set_active(true);
            assert!(!imp.auto_finish_row.is_sensitive() && imp.auto_finish_row.get_visible());
        });
    }

    #[test]
    fn the_add_button_says_that_it_saves() {
        assert_eq!(super::overtime_add_button_label(std::time::Duration::from_secs(180)), "+ 03:00 and Save");
        // Two lines where one doesn't fit.
        crate::gtk_test::run(|| {
            use gtk::prelude::*;
            let (_app, _window, view) = crate::gtk_test::timer_host();
            let imp = view.imp();
            imp.on_start();
            imp.advance(std::time::Duration::from_secs(1680));
            let add = imp.running_controls.borrow().as_ref().unwrap().second.clone();
            assert_eq!(add.label().as_deref(), Some("+ 03:00 and Save"));
            let text = add.child().and_downcast::<gtk::Label>().unwrap();
            assert!(text.wraps() && text.justify() == gtk::Justification::Center);
        });
    }

    #[test]
    fn an_auto_save_lets_the_end_bell_ring() {
        // #6 review: the save silenced everything, so the end bell
        // that Auto-Finish just rang was cut at once. A tapped Save
        // still silences it.
        crate::gtk_test::run(|| {
            use adw::prelude::*;
            let (app, _window, view) = crate::gtk_test::timer_host();
            let imp = view.imp();
            imp.auto_finish_row.set_active(true);
            imp.on_start();
            imp.advance(std::time::Duration::from_secs(1500));
            assert!(crate::gtk_test::pump_until(|| imp.ui_state() == meditate_core::session::UiState::Idle));
            assert_eq!(crate::gtk_test::stored_count(&app), 1, "saved itself");
            assert!(crate::sound::slots().end.is_some_and(|m| m.is_playing()), "the end bell rings on");
            imp.auto_finish_row.set_active(false);
            imp.on_start();
            imp.advance(std::time::Duration::from_secs(1500));
            assert!(crate::sound::slots().end.is_some_and(|m| m.is_playing()), "overtime: the end bell rings");
            imp.end_button_clicked(0);
            assert!(crate::sound::slots().end.is_none(), "a tapped Save silences it");
            assert!(crate::gtk_test::pump_until(|| crate::gtk_test::stored_count(&app) == 2));
        });
    }

    #[test]
    fn a_discard_question_closes_when_the_session_saves_itself() {
        // #6 review: Discard asked, the time ran out, the session saved
        // itself behind the dialog, and the later "Discard" did nothing.
        crate::gtk_test::run(|| {
            use adw::prelude::*;
            let (app, _window, view) = crate::gtk_test::timer_host_with(|db| crate::gtk_test::starting_bell(db, 50.0));
            let imp = view.imp();
            imp.auto_finish_row.set_active(true);
            let note = |text: &str| imp.running_controls.borrow().as_ref().unwrap().note_view.buffer().set_text(text);
            imp.on_start();
            note("a note");
            imp.on_discard();
            assert!(imp.discard_dialog.borrow().is_some(), "asked");
            // Asking silences nothing: Cancel leaves a ringing bell ringing.
            assert!(crate::sound::slots().starting.is_some_and(|m| m.is_playing()), "the starting bell rings on");
            imp.advance(std::time::Duration::from_secs(1500));
            assert!(imp.discard_dialog.borrow().is_none(), "the question goes with the session");
            assert!(crate::gtk_test::pump_until(|| imp.ui_state() == meditate_core::session::UiState::Idle));
            assert_eq!(crate::gtk_test::stored_count(&app), 1, "saved itself");
            // Discard confirmed silences the bells.
            imp.on_start();
            note("a note");
            imp.on_discard();
            let dialog = imp.discard_dialog.borrow().clone().unwrap();
            crate::gtk_test::answer(&dialog, "discard");
            assert!(crate::sound::slots().starting.is_none(), "silenced");
            assert_eq!(imp.ui_state(), meditate_core::session::UiState::Idle);
        });
    }

    #[test]
    fn setup_rereads_bell_rows_when_shown_again() {
        // #84: back from a chooser where the bell's sound or pattern
        // was renamed or deleted, Setup shows the new name or "Missing".
        crate::gtk_test::run(|| {
            use adw::prelude::*;
            let (app, _window, view) = crate::gtk_test::timer_host_with(|db| {
                let mine = db.list_bell_sounds().unwrap().into_iter().find(|s| s.name == "My Chime").unwrap();
                let edit = meditate_core::bells::SlotEdit { sound_uuid: Some(mine.uuid), ..Default::default() };
                meditate_core::bells::edit_slot_bell(db, super::BellSlot::Starting, &edit).unwrap();
            });
            let mine = crate::gtk_test::bell_sound(&app, Some("My Chime"));
            let imp = view.imp();
            let sound = || imp.bell(super::SetupBell::Starting).sound_row.subtitle().unwrap_or_default().to_string();
            assert_eq!(sound(), "My Chime");
            app.with_db(|db| db.rename_bell_sound(mine.uuid.as_str(), "Our Chime")).unwrap().unwrap();
            imp.bells_page.emit_by_name::<()>("shown", &[]);
            assert_eq!(sound(), "Our Chime", "renamed");
            app.with_db(|db| db.delete_bell_sound(mine.uuid.as_str())).unwrap().unwrap();
            imp.bells_page.emit_by_name::<()>("shown", &[]);
            let missing = sound();
            assert_ne!(missing, "Our Chime", "deleted: {missing}");
            // A failed read keeps the rows as shown, names too.
            crate::gtk_test::without_db(&app, || imp.bells_page.emit_by_name::<()>("shown", &[]));
            assert_eq!(sound(), missing);
        });
    }

    #[test]
    fn manage_files_changes_follow_the_selected_file() {
        // #124: a selected file deleted or renamed in Manage Files, or
        // by a sync pull, is cleared or renamed on Setup, never during
        // a session or on Done (Save reads the selection).
        crate::gtk_test::run(|| {
            use adw::prelude::*;
            let (app, _window, view) = crate::gtk_test::timer_host();
            let imp = view.imp();
            imp.mode_toggle_group.set_active_name(Some("guided"));
            let file = app.with_db(|db| meditate_core::db::list_guided_files_from_db(db).unwrap()).unwrap().into_iter().find(|f| f.name == "Body Scan").unwrap();
            imp.guided.borrow_mut().select(Some(super::library_pick(&file)));
            let picked = || imp.guided.borrow().pick().map(|p| p.name.clone());
            app.with_db(|db| db.rename_guided_file("guided-a", "Body Scan 2")).unwrap().unwrap();
            imp.load_setup();
            assert_eq!(picked().as_deref(), Some("Body Scan 2"), "after a pull");
            assert_eq!(imp.guided_selected_row.title(), "Body Scan 2");
            // During a session the selection stays (Save reads it).
            imp.mode_toggle_group.set_active_name(Some("timer"));
            imp.on_start();
            app.with_db(|db| db.delete_guided_file("guided-a")).unwrap().unwrap();
            imp.follow_selected_guided_file();
            assert_eq!(picked().as_deref(), Some("Body Scan 2"), "not during a session");
            imp.on_discard();
            imp.mode_toggle_group.set_active_name(Some("guided"));
            assert_eq!(picked(), None, "deleted: cleared on Setup");
            // Back from Manage Files it follows too (the chooser's callback).
            let code = production("src/timer/imp.rs");
            assert!(method(&code, "self.manage_guided_files_btn.connect_clicked(").contains("follow_selected_guided_file()"));
        });
    }

    #[test]
    fn a_track_ending_before_a_longer_duration_lets_go_of_its_player() {
        crate::gtk_test::run(|| {
            let (_app, _window, view) = crate::gtk_test::timer_host();
            let imp = view.imp();
            imp.mode_toggle_group.set_active_name(Some("guided"));
            let path = concat!(env!("CARGO_MANIFEST_DIR"), "/data/sounds/woodblock.ogg");
            imp.select_local_pick(crate::guided::GuidedPick::from_open_file("Knock".into(), path.into(), 1));
            imp.guided.borrow_mut().set_session_secs(600);
            imp.on_start();
            assert!(crate::gtk_test::pump_until(|| imp.guided_playback.borrow().is_some()), "playing");
            // So a Resume in the silence can't play it again.
            assert!(crate::gtk_test::pump_until(|| imp.guided_playback.borrow().is_none()), "let go at its end");
            assert_eq!(imp.ui_state(), meditate_core::session::UiState::Running, "the session runs on");
        });
    }

    #[test]
    fn a_failed_guided_track_pauses_and_says_so() {
        crate::gtk_test::run(|| {
            let (_app, window, view) = crate::gtk_test::timer_host();
            let imp = view.imp();
            imp.mode_toggle_group.set_active_name(Some("guided"));
            // A start that skips the greyed button while the length is read.
            imp.guided.borrow_mut().open_file("Talk".into(), "/nonexistent/talk.ogg".into());
            imp.on_start();
            assert!(says(&window, "Reading length"));
            assert_eq!(imp.ui_state(), meditate_core::session::UiState::Idle);
            // A track that breaks mid-session: paused, the player gone, said.
            let path = crate::data_dir().join("broken.ogg");
            crate::gtk_test::write_file(&path, b"not audio at all, only some junk bytes");
            imp.select_local_pick(crate::guided::GuidedPick::from_open_file("Broken".into(), path.to_string_lossy().into_owned(), 60));
            imp.on_start();
            assert!(crate::gtk_test::pump_until(|| imp.ui_state() == meditate_core::session::UiState::Paused), "paused");
            assert!(imp.guided_playback.borrow().is_none(), "so Resume can't restart it");
            assert!(says(&window, "Guided audio stopped playing. Check the sound output, then start the session again."));
        });
    }
}
