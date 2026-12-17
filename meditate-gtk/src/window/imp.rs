use meditate_core::db::Refresh;
use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{glib, CompositeTemplate};
use glib::clone;
use std::time::Duration;

use gtk::gio;

use meditate_core::format::format_time;

use crate::i18n::gettext;
use crate::log::LogView;
use crate::stats::StatsView;
use crate::timer::TimerView;
use meditate_core::breath::PhaseRunningLabelKey;
use meditate_core::sync::indicator::{action_for, status_buttons, StatusButton, SyncFailureKey, SyncIndicatorAction};

#[derive(Debug, Default, CompositeTemplate)]
#[template(resource = "/io/github/janekbt/Meditate/ui/window.ui")]
pub struct MeditateWindow {
    #[template_child] pub view_stack:       TemplateChild<adw::ViewStack>,
    #[template_child] pub nav_view:         TemplateChild<adw::NavigationView>,
    #[template_child] pub toast_overlay:    TemplateChild<adw::ToastOverlay>,
    #[template_child] pub timer_view:       TemplateChild<TimerView>,
    #[template_child] pub log_view:         TemplateChild<LogView>,
    #[template_child] pub stats_view:       TemplateChild<StatsView>,
    #[template_child] pub log_add_btn:      TemplateChild<gtk::Button>,
    #[template_child] pub log_filter_btn:   TemplateChild<gtk::MenuButton>,
    #[template_child] pub filter_notes_row: TemplateChild<adw::SwitchRow>,
    #[template_child] pub filter_label_row: TemplateChild<adw::ComboRow>,
    #[template_child] pub sync_status_btn:     TemplateChild<gtk::Button>,
    #[template_child] pub sync_status_stack:   TemplateChild<gtk::Stack>,
    #[template_child] pub sync_status_icon:    TemplateChild<gtk::Image>,
    #[template_child] pub sync_status_spinner: TemplateChild<gtk::Spinner>,
    #[template_child] pub sync_status_popover: TemplateChild<gtk::Popover>,
    #[template_child] pub sync_status_title:   TemplateChild<gtk::Label>,
    #[template_child] pub sync_status_body:    TemplateChild<gtk::Label>,
    #[template_child] pub sync_status_scroll:  TemplateChild<gtk::ScrolledWindow>,
    #[template_child] pub sync_status_prefs_btn:    TemplateChild<gtk::Button>,
    #[template_child] pub sync_status_sync_btn:     TemplateChild<gtk::Button>,
    #[template_child] pub sync_status_password_btn: TemplateChild<gtk::Button>,
    /// What the sync status shows: its state and title.
    sync_shown: std::cell::RefCell<Option<(meditate_core::sync::indicator::SyncIndicatorState, String)>>,
}

#[glib::object_subclass]
impl ObjectSubclass for MeditateWindow {
    const NAME: &'static str = "MeditateWindow";
    type Type = super::MeditateWindow;
    type ParentType = adw::ApplicationWindow;

    fn class_init(klass: &mut Self::Class) {
        TimerView::ensure_type();
        LogView::ensure_type();
        StatsView::ensure_type();
        klass.bind_template();
    }

    fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
        obj.init_template();
    }
}

impl ObjectImpl for MeditateWindow {
    fn dispose(&self) {
        // Parented by hand in `wire_sync_status`.
        self.sync_status_popover.unparent();
    }

    fn constructed(&self) {
        self.parent_constructed();
        self.wire_timer_signals();
        // Back in the window: "Meditation Complete" has done its job
        // (#492), as the phone clears it on resume. Start needs the
        // window, so this covers the next session too.
        self.obj().connect_is_active_notify(|window| {
            if let Some(app) = window.application().filter(|_| window.is_active()) {
                crate::timer::withdraw_complete(app.upcast_ref());
            }
        });
        self.wire_log_signals();
        self.wire_sync_status();
        self.setup_window_actions();
        self.bind_settings();
        super::select_number_on_click_with_dialogs(self.obj().upcast_ref());

        // Refresh streak, pre-warm the stats/log views and parse the
        // shortcuts window once the window is mapped. Each step yields
        // back to the frame clock before the next runs, so the compositor
        // can commit frames in between and touch input stays responsive.
        // Previously all of them ran inside one idle callback — ~290 ms of
        // Rust work on the main thread blocking frame 2 on Librem 5.
        // On the first map only: later, the views refresh when shown.
        let obj = self.obj();
        let first = std::cell::Cell::new(true);
        obj.connect_map(move |window| {
            if !first.replace(false) {
                return;
            }
            let weak = window.downgrade();
            // `idle_add_local_once` runs at GLib's DEFAULT_IDLE priority —
            // strictly lower than the frame-clock, so the future doesn't
            // start polling until frame 0 has been presented. Without this
            // outer defer, spawn_local kicks off inside the map handler
            // and runs its entire body before frame 0's paint phase,
            // cramming 300 ms of refresh work into the first visible frame.
            glib::idle_add_local_once(move || {
                glib::MainContext::default().spawn_local(async move {
                    use std::time::Duration;
                    // 16 ms = one frame clock tick; guarantees a yield
                    // past the current frame so the compositor can commit
                    // between each refresh step instead of batching them.
                    let yield_frame = || glib::timeout_future(Duration::from_millis(16));

                    // First, so Ctrl+? works right after the first frame.
                    if let Some(w) = weak.upgrade() {
                        w.imp().setup_help_overlay();
                    }
                    yield_frame().await;

                    if let Some(w) = weak.upgrade() {
                        w.imp().timer_view.load_setup();
                    }
                    yield_frame().await;

                    if let Some(w) = weak.upgrade() {
                        w.imp().stats_view.refresh();
                    }
                    yield_frame().await;

                    if let Some(w) = weak.upgrade() {
                        w.imp().log_view.refresh();
                    }
                    yield_frame().await;

                    if let Some(app) = weak.upgrade().and_then(|w| w.application()).and_downcast::<crate::application::MeditateApplication>() {
                        app.imp().check_file_beside_the_app();
                    }
                });
            });
        });
    }
}

impl WidgetImpl for MeditateWindow {}
impl WindowImpl for MeditateWindow {
    fn close_request(&self) -> glib::Propagation {
        if self.timer_view.defer_close() {
            return glib::Propagation::Stop;
        }
        // An import, export or Delete All ends first, its message in view
        // (the window is grey meanwhile).
        if crate::preferences::data_job_writing() {
            return glib::Propagation::Stop;
        }
        // A number still settling (#363): saved while a failure can still show.
        crate::volume_row::Settle::flush_all();
        // A failed delete keeps the window, its message in view (#347).
        if !self.log_view.commit_all_pending() {
            return glib::Propagation::Stop;
        }
        self.timer_view.save_snapshot_now();
        self.parent_close_request()
    }
}
impl ApplicationWindowImpl for MeditateWindow {}
impl AdwApplicationWindowImpl for MeditateWindow {}

// ── Timer ─────────────────────────────────────────────────────────────────────

impl MeditateWindow {
    fn wire_timer_signals(&self) {
        let obj = self.obj();

        self.timer_view.connect_timer_started(clone!(
            #[weak] obj,
            move |_| obj.imp().push_running_page()
        ));
        self.timer_view.connect_timer_stopped(clone!(
            #[weak] obj,
            move |_| {
                if obj.imp().nav_view.find_page("running").is_some() {
                    obj.imp().nav_view.pop();
                }
            }
        ));
    }

    pub fn push_running_page(&self) {
        if self.nav_view.find_page("running").is_some() {
            return;
        }
        // The session's own mode, never the page's.
        if self.timer_view.session_shape().is_some_and(|s| s.mode() == crate::db::SessionMode::BoxBreath) {
            self.push_breathing_running_page();
        } else {
            self.push_time_running_page();
        }
    }

    fn push_time_running_page(&self) {
        let time_label = gtk::Label::builder()
            .label(format_time(Duration::from_secs(self.timer_view.current_display_secs())))
            .css_classes(["timer-setup-display"])
            .halign(gtk::Align::Center)
            .build();
        self.timer_view.set_running_label(time_label.clone());

        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(32)
            .margin_start(12).margin_end(12)
            .build();
        content.append(&self.bell_ring(&time_label));
        let (controls, note) = self.end_controls();
        content.append(&controls);

        self.push_running_page_with_content(&gettext("Meditating"), content, note);
    }

    /// The running time inside the bell ring (Timer countdown, Guided),
    /// with the session's bell counter under it. The ring wakes only when
    /// it reaches its next pixel (core says when); the counter is looked
    /// at every quarter second too, so it moves with each bell. Both are
    /// built again only when core's quick check changed.
    fn bell_ring(&self, time_label: &gtk::Label) -> gtk::Box {
        use meditate_core::session::RingPixels;
        use std::{cell::{Cell, RefCell}, rc::Rc};
        let block = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(16).build();
        let counters = gtk::Box::builder().spacing(20).halign(gtk::Align::Center).visible(false).build();
        let area = gtk::DrawingArea::builder().content_width(300).content_height(300).halign(gtk::Align::Center).build();
        // Before the page shows, the window's scale.
        let pixels = clone!(
            #[weak(rename_to = window)] self.obj(),
            // Held here: in the stopwatch it is on no page.
            #[strong] area,
            #[upgrade_or] RingPixels::of(300.0, 1.0),
            move || RingPixels::of(f64::from(area.content_width()), scale_of(if area.native().is_some() { area.upcast_ref() } else { window.upcast_ref() }))
        );
        let seen = Cell::new(None);
        let now = self.timer_view.look_at_ring(pixels(), &seen).0.unwrap_or_default();
        if now.ring.is_none() && now.counters.is_empty() {
            block.append(time_label);
            return block;
        }
        let has_ring = now.ring.is_some();
        let ring = Rc::new(RefCell::new(now.ring));
        let shown = Rc::new(RefCell::new(None::<Vec<meditate_core::session::BellCounter>>));
        // Builds what changed, draws a changed ring, and says when its next
        // pixel is due (`Some(None)` at rest); `None` once the page is gone.
        let sync: Rc<dyn Fn() -> Option<Option<Duration>>> = Rc::new(clone!(
            #[weak(rename_to = timer_view)] self.timer_view,
            #[weak] area,
            #[weak] counters,
            #[strong] ring,
            #[strong] shown,
            #[upgrade_or] None,
            move || {
                let (now, next) = timer_view.look_at_ring(pixels(), &seen);
                if let Some(now) = now {
                    *ring.borrow_mut() = now.ring;
                    area.queue_draw();
                    show_counters(&counters, &shown, now.counters);
                }
                Some(next)
            }
        ));
        // A wake for a pixel due before the next quarter-second look;
        // later ones that look catches. At rest (paused, ended) none.
        let wake = Rc::new(RefCell::new(None::<glib::SourceId>));
        if has_ring {
            area.set_draw_func(clone!(
                #[strong] ring,
                move |_, cr, w, h| {
                    if let Some(ring) = ring.borrow().as_ref() {
                        draw_bell_ring(cr, w, h, ring, super::accent_rgb());
                    }
                }
            ));
            let overlay = gtk::Overlay::builder().child(&area).halign(gtk::Align::Center).build();
            time_label.set_valign(gtk::Align::Center);
            // Hours don't fit inside the ring at the full size.
            let fit = |label: &gtk::Label| {
                if label.label().len() > 5 {
                    label.add_css_class("in-ring-long");
                } else {
                    label.remove_css_class("in-ring-long");
                }
            };
            fit(time_label);
            time_label.connect_label_notify(fit);
            overlay.add_overlay(time_label);
            block.append(&overlay);
        } else {
            block.append(time_label);
        }
        block.append(&counters);
        show_counters(&counters, &shown, now.counters);
        let refresh = clone!(
            #[strong] wake,
            move || {
                let Some(next) = sync() else {
                    return glib::ControlFlow::Break;
                };
                wake_at_next_step(&wake, next, &sync);
                glib::ControlFlow::Continue
            }
        );
        // Only while it shows: unmapped, nothing looks or wakes (#338).
        let refresh = Rc::new(refresh);
        let looking = Rc::new(Cell::new(None::<glib::SourceId>));
        block.connect_map(clone!(
            #[strong] looking,
            move |_| {
                // Shown again: what changed meanwhile shows at once.
                if refresh().is_break() {
                    return;
                }
                let (refresh, ended) = (refresh.clone(), looking.clone());
                looking.set(Some(glib::timeout_add_local(LOOK, move || {
                    let flow = refresh();
                    if flow.is_break() {
                        ended.set(None);
                    }
                    flow
                })));
            }
        ));
        block.connect_unmap(move |_| {
            for id in [looking.take(), wake.borrow_mut().take()].into_iter().flatten() {
                id.remove();
            }
        });
        block
    }

    /// Build the Box-Breath running page: session-countdown strip at top,
    /// animated square frame in the middle (cairo-drawn frame + perimeter
    /// dot), phase label + per-phase countdown inside, Pause/Stop below.
    fn push_breathing_running_page(&self) {
        use std::cell::Cell;
        use std::rc::Rc;

        // The session's own pattern and end (none in the stopwatch), as
        // it started from what is stored, never the page's copy.
        use meditate_core::session::SessionShape;
        let (pattern, target) = match self.timer_view.session_shape() {
            Some(SessionShape::BoxBreathCountdown { pattern, target_secs }) => (pattern, Some(Duration::from_secs(u64::from(target_secs)))),
            Some(SessionShape::BoxBreathStopwatch { pattern }) => (pattern, None),
            _ => return,
        };

        // ── Top strip: "BOX BREATHING" eyebrow + counter ──
        // Counter shows "elapsed / target" when stopwatch is off
        // and just "elapsed" when on (no fixed end).
        let eyebrow = gtk::Label::builder()
            .label(gettext("Box Breathing"))
            .css_classes(["caption", "dimmed"])
            .halign(gtk::Align::Center)
            .build();
        let initial_counter = meditate_core::format::box_breath_counter_label(Duration::ZERO, target);
        let counter_label = gtk::Label::builder()
            .label(&initial_counter)
            .css_classes(["title-3", "numeric"])
            .halign(gtk::Align::Center)
            .build();

        // ── Center: DrawingArea for the square + dot, overlaid with
        //    phase label + large per-phase countdown.
        let drawing_area = gtk::DrawingArea::builder()
            .content_width(220)
            .content_height(220)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .build();
        drawing_area.add_css_class("accent");

        let phase_label = gtk::Label::builder()
            .label("")
            .css_classes(["caption", "accent"])
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .build();
        let phase_seconds_label = gtk::Label::builder()
            .label("")
            .css_classes(["title-1", "numeric"])
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .build();

        // Labels are stacked vertically inside the square, both centred.
        let inner_stack = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(2)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .build();
        inner_stack.append(&phase_label);
        inner_stack.append(&phase_seconds_label);

        let overlay = gtk::Overlay::builder()
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .build();
        overlay.set_child(Some(&drawing_area));
        overlay.add_overlay(&inner_stack);

        // Cairo draw function: rounded-square frame with accent tint + stroke,
        // and a single white-filled dot with accent halo travelling the
        // perimeter. Per user request the progress-stroke trail is omitted —
        // only the dot moves.
        // Where the breath is, as the last frame worked it out.
        let shown: Rc<Cell<Option<meditate_core::breath::PhaseInfo>>> = Rc::new(Cell::new(None));
        {
            let shown = shown.clone();
            drawing_area.set_draw_func(move |_, cr, w, h| {
                let size = f64::from(w.min(h));
                let pad = 12.0;
                let side = size - 2.0 * pad;
                let radius = 20.0;

                // The accent, with alpha tweaks for the tint vs the stroke.
                let (ar, ag, ab) = super::accent_rgb();

                // Filled rounded-square (tint).
                rounded_rect(cr, pad, pad, side, side, radius);
                cr.set_source_rgba(ar, ag, ab, 0.08);
                let _ = cr.fill();

                // Stroked frame.
                rounded_rect(cr, pad, pad, side, side, radius);
                cr.set_source_rgba(ar, ag, ab, 0.45);
                cr.set_line_width(1.5);
                let _ = cr.stroke();

                // Dot position — only rendered while we actually have a
                // non-zero cycle; otherwise the widget just shows the empty
                // frame (which is what the user sees for a split-second at
                // start-of-session before the tick fires).
                let Some(info) = shown.get() else { return; };
                let phase = info.phase;
                let t = (info.elapsed_in_phase.as_secs_f64()
                    / info.total.as_secs_f64()).clamp(0.0, 1.0);

                // Perimeter geometry lives in core so the Android
                // running page draws the same path.
                let (x, y) = phase.perimeter_point(t, pad, side);

                // Halo (semi-transparent accent).
                cr.set_source_rgba(ar, ag, ab, 0.30);
                cr.arc(x, y, 11.0, 0.0, std::f64::consts::TAU);
                let _ = cr.fill();
                // Dot body — white filled, accent-bordered.
                cr.set_source_rgb(1.0, 1.0, 1.0);
                cr.arc(x, y, 7.0, 0.0, std::f64::consts::TAU);
                let _ = cr.fill();
                cr.set_source_rgba(ar, ag, ab, 1.0);
                cr.set_line_width(2.5);
                cr.arc(x, y, 7.0, 0.0, std::f64::consts::TAU);
                let _ = cr.stroke();
            });
        }

        let top_strip = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(2)
            .halign(gtk::Align::Center)
            .build();
        top_strip.append(&eyebrow);
        top_strip.append(&counter_label);

        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(24)
            .margin_start(12).margin_end(12)
            .build();
        content.append(&top_strip);
        content.append(&overlay);
        let (controls, note) = self.end_controls();
        content.append(&controls);

        // The frame callback only draws (phase label, dot, counter), and
        // only while the session runs: paused, the frame clock rests
        // (#348) until Resume starts it again. The session itself ticks
        // on the TimerView's timer, which runs while the window isn't drawn.
        let ticking = Rc::new(Cell::new(false));
        let follow = clone!(
            #[weak] drawing_area,
            #[weak] counter_label,
            #[weak] phase_label,
            #[weak] phase_seconds_label,
            #[weak(rename_to = timer_view)] self.timer_view,
            move || {
                // A pattern of no length has nothing to draw.
                if pattern.cycle().is_zero() || ticking.replace(true) {
                    return;
                }
                let (shown, ticking) = (shown.clone(), ticking.clone());
                // What the labels show: set only when it changes.
                let (phase_shown, secs_shown, counter_shown) = (Cell::new(None), Cell::new(None), Cell::new(None));
                drawing_area.add_tick_callback(move |da, _| {
                    if timer_view.imp().ui_state() != meditate_core::session::UiState::Running {
                        ticking.set(false);
                        return glib::ControlFlow::Break;
                    }
                    // Wall-clock anchored, frozen while paused.
                    let elapsed = timer_view.breath_elapsed();
                    let info = pattern.phase_at(elapsed);
                    shown.set(Some(info));
                    da.queue_draw();
                    if phase_shown.replace(Some(info.phase)) != Some(info.phase) {
                        phase_label.set_label(&match info.phase.running_label_key() {
                            PhaseRunningLabelKey::BreatheIn => gettext("Breathe in"),
                            PhaseRunningLabelKey::Hold => gettext("Hold"),
                            PhaseRunningLabelKey::BreatheOut => gettext("Breathe out"),
                        });
                    }
                    let secs = info.remaining.as_secs_f64().ceil() as u64;
                    if secs_shown.replace(Some(secs)) != Some(secs) {
                        phase_seconds_label.set_label(&secs.to_string());
                    }
                    let counter = elapsed.as_secs();
                    if counter_shown.replace(Some(counter)) != Some(counter) {
                        counter_label.set_label(&meditate_core::format::box_breath_counter_label(Duration::from_secs(counter), target));
                    }
                    glib::ControlFlow::Continue
                });
            }
        );
        follow();
        let resumed = Cell::new(Some(self.timer_view.connect_timer_started(move |_| follow())));
        drawing_area.connect_destroy(clone!(
            #[weak(rename_to = timer_view)] self.timer_view,
            move |_| {
                if let Some(id) = resumed.take() {
                    timer_view.disconnect(id);
                }
            }
        ));

        self.push_running_page_with_content(&gettext("Box Breathing"), content, note);
    }

    /// The running page's end of a session, for both running pages: a
    /// row of one or two buttons with Discard under it, and the note
    /// the page places below them. TimerView sets what each shows from
    /// core's button set.
    fn end_controls(&self) -> (gtk::Box, gtk::Widget) {
        let button = || gtk::Button::builder().css_classes(["pill"]).build();
        let (first, second, discard) = (button(), button(), button());
        discard.set_label(&gettext("Discard"));
        discard.add_css_class("destructive-action");
        let row = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(12)
            .halign(gtk::Align::Center)
            .build();
        row.append(&first);
        row.append(&second);
        discard.set_halign(gtk::Align::Center);

        let (note, note_view) = super::note_editor(180);
        let note_clamp = adw::Clamp::builder()
            .maximum_size(480)
            .margin_start(12).margin_end(12).margin_top(18)
            .child(&note)
            .build();

        let controls = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(18).build();
        controls.append(&row);
        controls.append(&discard);

        for (i, btn) in [&first, &second].into_iter().enumerate() {
            let obj = self.obj().clone();
            btn.connect_clicked(move |_| obj.imp().timer_view.end_button_clicked(i));
        }
        let obj = self.obj().clone();
        discard.connect_clicked(move |_| obj.imp().timer_view.discard());
        self.timer_view.set_running_controls(crate::timer::RunningControls {
            first, second, discard, note: note_clamp.clone().upcast(), note_view,
        });
        (controls, note_clamp.upcast())
    }

    /// Shared scaffolding for both running pages: wraps the content in an
    /// AdwNavigationPage with a header, wires Pause/Stop/Esc, pushes onto
    /// the nav view.
    fn push_running_page_with_content(&self, title: &str, content: gtk::Box, note: gtk::Widget) {
        let header = adw::HeaderBar::builder().show_back_button(false).build();
        let toolbar_view = adw::ToolbarView::new();
        toolbar_view.add_top_bar(&header);
        // As on the phone: the time and the buttons stay where they are
        // whether the note shows or not. A spacer holds them centred in the
        // visible page; the note hangs below and the page scrolls when the
        // window has no room for it.
        let spacer = gtk::Box::builder().build();
        let column = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .margin_top(24).margin_bottom(24)
            .build();
        column.append(&spacer);
        column.append(&content);
        column.append(&note);
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&column)
            .build();
        scroll.vadjustment().connect_page_size_notify(clone!(
            #[weak] content,
            #[weak] spacer,
            #[weak] column,
            move |adj| {
                // ponytail: follows the window height only; a label that
                // wraps later grows the block downward, off centre by half a line.
                let (_, height, _, _) = content.measure(gtk::Orientation::Vertical, -1);
                let room = adj.page_size() as i32 - column.margin_top() - column.margin_bottom() - height;
                spacer.set_height_request((room / 2).max(0));
            }
        ));
        toolbar_view.set_content(Some(&scroll));

        // Black background + light foreground for low-light
        // meditation comfort. Applied to the ToolbarView (NOT the
        // inner content Box) so the dark fills the entire content
        // region edge-to-edge — the content Box has side margins
        // and centred alignment, which would otherwise leave bright
        // gaps around the timer. The HeaderBar paints its own
        // theme-supplied opaque background on top, so the header
        // stays the user's normal theme. Off in Preferences, the page
        // follows the theme (#27); an unreadable setting is said and keeps
        // the default, black.
        let black = crate::application::MeditateApplication::of(&*self.obj())
            .and_then(|app| crate::db::read_or_say("black_session_screen.read", app.with_db(meditate_core::settings_keys::black_session_screen_from_db)))
            .unwrap_or(true);
        if black {
            toolbar_view.add_css_class("running-view-dark");
        }

        // Its own overlay: a failed save or bell shows during the session.
        let overlay = adw::ToastOverlay::new();
        overlay.set_child(Some(&toolbar_view));
        let page = adw::NavigationPage::builder()
            .tag("running").title(title)
            // Back gestures and Alt+Left led to Setup, where Start
            // replaced the running session; code can still pop it.
            .can_pop(false)
            .child(&overlay)
            .build();

        // Esc on the running page pauses (not stop, not dismiss — stop
        // would commit an unintended save, dismiss would leave the timer
        // running off-screen). Matches common AdwNavigationPage UX.
        let esc = gtk::EventControllerKey::new();
        let obj3 = self.obj().clone();
        esc.connect_key_pressed(move |_, keyval, _, _| {
            if keyval == gtk::gdk::Key::Escape {
                obj3.imp().timer_view.pause();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        page.add_controller(esc);

        // Started from a page with a start bar (Session, Bells, Manage
        // Bells, #20): once the running page is in, those leave the stack
        // unseen, so Stop and Done land on Setup. Editors and choosers
        // stay (unsaved edits).
        let nav_view = self.nav_view.clone();
        page.connect_shown(move |_| {
            let stack: Vec<adw::NavigationPage> = nav_view.navigation_stack()
                .iter::<adw::NavigationPage>()
                .filter_map(Result::ok)
                .filter(|p| !p.has_css_class("with-start-bar"))
                .collect();
            if stack.len() < nav_view.navigation_stack().n_items() as usize {
                nav_view.replace(&stack);
            }
        });

        self.nav_view.push(&page);
    }
}

// ── Sync status indicator ─────────────────────────────────────────────────────

impl MeditateWindow {
    fn wire_sync_status(&self) {
        let obj = self.obj();

        // A wiped server opens the recovery dialog, so the user picks
        // Push-Local / Cancel; every other state shows the status.
        self.sync_status_popover.set_parent(&*self.sync_status_btn);
        self.sync_status_btn.connect_clicked(clone!(
            #[weak] obj,
            move |_| {
                let Some(app) = crate::application::MeditateApplication::of(&obj)
                else { return; };
                let Some(state) = sync_state(&app) else { return; };
                match action_for(&state) {
                    SyncIndicatorAction::OpenRecovery => crate::recovery_dialog::show(&app),
                    SyncIndicatorAction::ShowStatus => {
                        obj.imp().refresh_sync_status();
                        obj.imp().sync_status_popover.popup();
                    }
                }
            }
        ));
        for (btn, button) in [
            (&*self.sync_status_prefs_btn, StatusButton::Preferences),
            (&*self.sync_status_sync_btn, StatusButton::SyncNow),
            (&*self.sync_status_password_btn, StatusButton::EnterPassword),
        ] {
            btn.connect_clicked(clone!(
                #[weak] obj,
                move |_| {
                    obj.imp().sync_status_popover.popdown();
                    let Some(app) = crate::application::MeditateApplication::of(&obj)
                    else { return; };
                    match button {
                        StatusButton::SyncNow => {
                            let cleared = app.with_db(meditate_core::sync::indicator::sync_now);
                            crate::db::write_ok(&obj, "sync.retry", cleared, crate::db::Failed::Save);
                            app.trigger_sync();
                        }
                        StatusButton::Preferences | StatusButton::EnterPassword => {
                            use crate::preferences::SyncField;
                            let field = if matches!(button, StatusButton::EnterPassword) { SyncField::Password } else { SyncField::Url };
                            crate::preferences::show_preferences_at(&app, Some(field));
                        }
                    }
                }
            ));
        }

        // Defer the initial paint to `connect_map`. At `constructed()`
        // time the window isn't yet linked to its application, so
        // `obj.application()` returns None and the indicator stays
        // blank until the polling timer below catches up. `connect_map`
        // fires once the window is realised AND the application
        // binding is in place — the very first frame shows the
        // correct state.
        obj.connect_map(|window| {
            window.imp().refresh_sync_status();
        });

        // Poll every 2s for state changes. The timer self-cancels via
        // the weak-ref upgrade failing once the window is destroyed;
        // no manual SourceId tracking. Skip the refresh when the
        // window is unmapped (minimised, hidden, app backgrounded on
        // Phosh / Android) — the user can't see the indicator anyway
        // and the DB read costs eMMC IO + battery. `connect_map`
        // above refreshes once on re-show, so the user sees the
        // current state immediately when the window comes back.
        let weak = obj.downgrade();
        let mut day = meditate_core::time::DayWatch::new(meditate_core::time::today_local());
        glib::timeout_add_seconds_local(2, move || {
            match weak.upgrade() {
                Some(w) => {
                    if day.new_day(meditate_core::time::today_local()) {
                        w.imp().reload_for_new_day();
                    }
                    if !w.is_mapped() {
                        return glib::ControlFlow::Continue;
                    }
                    w.imp().refresh_sync_status();
                    glib::ControlFlow::Continue
                }
                None => glib::ControlFlow::Break,
            }
        });
    }

    /// The streak, Log headers and Stats' "today" were built for the old day.
    fn reload_for_new_day(&self) {
        if let Some(app) = crate::application::MeditateApplication::of(&*self.obj())
        {
            app.data_changed(Refresh::ALL);
        }
    }

    /// Re-read what `refresh` touches on the shown page; the others
    /// re-read when they show (the page-switch handler).
    pub(crate) fn refresh_shown(&self, refresh: Refresh) {
        match self.view_stack.visible_child_name().as_deref() {
            // Like Log and Stats, Setup re-reads only what was marked.
            Some("timer") if crate::application::MeditateApplication::of(&*self.obj()).is_some_and(|app| app.take_setup_dirty()) => self.timer_view.load_setup(),
            Some("timer") if refresh.stats => self.timer_view.refresh_streak_label(),
            Some("log") => {
                self.log_view.refresh();
                // An open popover shows the labels this refresh read.
                if refresh.labels && self.log_filter_btn.is_active() {
                    self.log_view.refresh_filter_labels(&self.filter_label_row);
                }
            }
            Some("stats") => self.stats_view.refresh(),
            _ => {}
        }
    }

    /// Recompute and apply the headerbar sync icon's state. Cheap: a
    /// few in-memory SQLite reads + an atomic load. Safe to call on
    /// every timer tick (every 2s) without measurable load.
    pub fn refresh_sync_status(&self) {
        use meditate_core::sync::indicator::{SyncIndicatorState, SyncTone};
        let Some(app) = crate::application::MeditateApplication::of(&*self.obj())
        else { return; };

        // Busy with a CSV job: look again on the next poll.
        let Some(state) = sync_state(&app) else { return; };
        let title = status_title(&state);
        // The poll asks every 2 s; the widgets change only with what
        // they show (#333). The title holds the "synced N ago" time.
        if self.sync_shown.borrow().as_ref().is_some_and(|(s, t)| *s == state && *t == title) {
            return;
        }
        let buttons = status_buttons(&state);
        let body = match &state {
            SyncIndicatorState::Error { reason, .. } => reason.map(failure_reason_text).unwrap_or_default(),
            SyncIndicatorState::NotSynced(files) => files.iter().map(not_synced_line).collect::<Vec<_>>().join("\n"),
            _ => String::new(),
        };

        let btn     = &*self.sync_status_btn;
        let stack   = &*self.sync_status_stack;
        let spinner = &*self.sync_status_spinner;

        // Icon-tint classes (`success`, `warning`) are exclusive — at
        // most one applies at a time. Reset between transitions.
        btn.remove_css_class("success");
        btn.remove_css_class("warning");

        match state.tone() {
            SyncTone::Hidden => {
                btn.set_visible(false);
                spinner.set_spinning(false);
            }
            SyncTone::Busy => {
                btn.set_visible(true);
                spinner.set_spinning(true);
                stack.set_visible_child_name("syncing");
            }
            SyncTone::Warning => self.show_idle_icon("dialog-warning-symbolic", "warning"),
            SyncTone::Success => self.show_idle_icon("object-select-symbolic", "success"),
            SyncTone::Waiting => self.show_idle_icon("meditate-sync-symbolic", ""),
        }
        btn.set_tooltip_text((!title.is_empty()).then_some(title.as_str()));
        self.sync_status_title.set_label(&title);
        self.sync_status_body.set_label(&body);
        self.sync_status_scroll.set_visible(!body.is_empty());
        self.sync_status_prefs_btn.set_visible(buttons.contains(&StatusButton::Preferences));
        self.sync_status_sync_btn.set_visible(buttons.contains(&StatusButton::SyncNow));
        self.sync_status_password_btn.set_visible(buttons.contains(&StatusButton::EnterPassword));
        if buttons.is_empty() {
            self.sync_status_popover.popdown();
        }
        *self.sync_shown.borrow_mut() = Some((state, title));
    }

    /// The button with a still icon and its tint class ("" for none).
    fn show_idle_icon(&self, icon_name: &str, css: &str) {
        self.sync_status_btn.set_visible(true);
        self.sync_status_spinner.set_spinning(false);
        self.sync_status_stack.set_visible_child_name("idle");
        self.sync_status_icon.set_icon_name(Some(icon_name));
        if !css.is_empty() {
            self.sync_status_btn.add_css_class(css);
        }
    }
}

/// Whether Space toggles the timer: not while typing or in a dialog.
fn space_toggles(focus: Option<&gtk::Widget>, dialog_open: bool) -> bool {
    let typing = focus.is_some_and(|w| w.is::<gtk::Text>() || w.is::<gtk::TextView>());
    !typing && !dialog_open
}

/// The status's title, in the user's language.
pub(crate) fn status_title(state: &meditate_core::sync::indicator::SyncIndicatorState) -> String {
    use meditate_core::sync::indicator::SyncIndicatorState;
    match state {
        SyncIndicatorState::Hidden => String::new(),
        SyncIndicatorState::Syncing => gettext("Syncing with Nextcloud…"),
        SyncIndicatorState::Error { .. } => gettext("Last sync failed"),
        SyncIndicatorState::NotSynced(_) => gettext("Some files weren't synced"),
        SyncIndicatorState::NeedsPassword => gettext("No password saved"),
        SyncIndicatorState::OkWithTs(ts) => format_synced_ago(*ts),
        SyncIndicatorState::OkNoTs => gettext("Sync configured (waiting for first run)"),
    }
}

/// Why the last sync failed, in the user's language.
pub(crate) fn failure_reason_text(key: SyncFailureKey) -> String {
    match key {
        SyncFailureKey::Network => gettext("No connection to the server. Check the internet connection, then sync again."),
        SyncFailureKey::Unauthorized => gettext("The server refused the login. Check the username and app password in Preferences."),
        SyncFailureKey::Server(None) => gettext("The server had a problem. Sync again later."),
        SyncFailureKey::Server(Some(status)) => {
            gettext("The server had a problem ({status}). Sync again later.").replace("{status}", &status.to_string())
        }
        SyncFailureKey::Redirected => gettext("The server redirected the address. Check the WebDAV URL in Preferences."),
        SyncFailureKey::UnreadableReply => gettext("The server's reply can't be read. Check the WebDAV URL in Preferences, or update Meditate."),
        SyncFailureKey::LocalDatabase => gettext("The synced data couldn't be stored on this device. Free up storage, then sync again."),
        SyncFailureKey::LocalFile => gettext("A synced file couldn't be saved on this device. Free up storage, then sync again."),
        SyncFailureKey::NotWebDavRoot => gettext("Not a WebDAV folder. Check the WebDAV URL."),
        SyncFailureKey::Keyring => gettext("The password couldn't be read. Unlock your keyring, then sync again."),
        SyncFailureKey::NoKeyring => crate::preferences::no_keyring_text(),
    }
}

/// The sync status from the database; `None` without one, or
/// while a CSV job holds it, so the window doesn't wait.
fn sync_state(app: &crate::application::MeditateApplication) -> Option<meditate_core::sync::indicator::SyncIndicatorState> {
    use meditate_core::sync::indicator;
    let is_syncing = app.is_syncing();
    app.try_with_db(|db| indicator::state_from_db(db, is_syncing))
}

/// One file that wasn't synced, as the status lists it.
pub(crate) fn not_synced_line(file: &meditate_core::sync::indicator::NotSynced) -> String {
    use meditate_core::sync::uploads::SyncRefusal;
    match file.reason {
        SyncRefusal::TooLargeToSync => gettext("{name}: too large to sync. Import a smaller copy of it."),
        SyncRefusal::TooLargeForServer => gettext("{name}: too large for the server. Ask its admin to raise the upload limit."),
        SyncRefusal::ServerFull => gettext("{name}: the server is full. Free up space on the server."),
        SyncRefusal::TooLargeToDownload => gettext("{name}: too large to download. Import it on this device instead."),
        SyncRefusal::Unreadable => gettext("{name}: can't be read on this device. Import it again."),
        SyncRefusal::NotSaved => gettext("{name}: couldn't be saved on this device. Free up storage."),
        SyncRefusal::Refused(status) => {
            gettext("{name}: refused by the server ({status}). Check the folder's permissions on the server.").replace("{status}", &status.to_string())
        }
    }
    .replace("{name}", &file.name)
}

/// "Synced N ago" for the status title: minutes in the first hour,
/// then hours, then days; core's `synced_ago_key` picks the bucket.
fn format_synced_ago(unix_ts: i64) -> String {
    use crate::i18n::{gettext, ngettext};
    use meditate_core::format::SyncedAgoKey;
    let secs_ago = meditate_core::time::unix_now() - unix_ts;
    match meditate_core::format::synced_ago_key(secs_ago) {
        SyncedAgoKey::JustNow => gettext("Synced just now"),
        SyncedAgoKey::Minutes(n) =>
            ngettext("Synced 1 minute ago", "Synced {n} minutes ago", n as u32)
                .replace("{n}", &n.to_string()),
        SyncedAgoKey::Hours(n) =>
            ngettext("Synced 1 hour ago", "Synced {n} hours ago", n as u32)
                .replace("{n}", &n.to_string()),
        SyncedAgoKey::Days(n) =>
            ngettext("Synced 1 day ago", "Synced {n} days ago", n as u32)
                .replace("{n}", &n.to_string()),
    }
}

/// Append a rounded-rectangle path to the current cairo context.
fn rounded_rect(cr: &gtk::cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    use std::f64::consts::PI;
    cr.new_sub_path();
    cr.arc(x + w - r, y + r,     r, -PI / 2.0, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0,        PI / 2.0);
    cr.arc(x + r,     y + h - r, r, PI / 2.0,   PI);
    cr.arc(x + r,     y + r,     r, PI,         3.0 * PI / 2.0);
    cr.close_path();
}

// ── Log ───────────────────────────────────────────────────────────────────────

impl MeditateWindow {
    fn wire_log_signals(&self) {
        let obj = self.obj();

        // The one page-switch handler: the Log's header buttons, and the
        // page that shows re-reads what went stale while hidden.
        self.view_stack.connect_notify_local(
            Some("visible-child"),
            clone!(
                #[weak] obj,
                move |stack, _| {
                    let name = stack.visible_child_name();
                    let imp = obj.imp();
                    let is_log = name.as_deref() == Some("log");
                    imp.log_add_btn.set_visible(is_log);
                    imp.log_filter_btn.set_visible(is_log);
                    // Only re-reads; Log and Stats only if marked stale.
                    imp.refresh_shown(Refresh::ALL);
                }
            ),
        );

        // + Add button
        self.log_add_btn.connect_clicked(clone!(
            #[weak] obj,
            move |_| obj.imp().log_view.show_add_dialog()
        ));

        // Filter: apply instantly and close the popover.
        self.filter_notes_row.connect_notify_local(
            Some("active"),
            clone!(
                #[weak] obj,
                move |row, _| {
                    let imp = obj.imp();
                    imp.log_view.set_filter_notes_only(row.is_active());
                    if let Some(p) = imp.log_filter_btn.popover() { p.popdown(); }
                }
            ),
        );

        // Rebuilt on each open, so renamed labels show their new names.
        if let Some(popover) = self.log_filter_btn.popover() {
            popover.connect_show(clone!(
                #[weak] obj,
                move |_| {
                    let imp = obj.imp();
                    imp.log_view.refresh_filter_labels(&imp.filter_label_row);
                }
            ));
        }

        self.filter_label_row.connect_notify_local(
            Some("selected"),
            clone!(
                #[weak] obj,
                move |row, _| {
                    let imp = obj.imp();
                    if imp.log_view.pick_filter_label(row.selected()) {
                        if let Some(p) = imp.log_filter_btn.popover() { p.popdown(); }
                    }
                }
            ),
        );
    }
}

// ── Help overlay & window actions ────────────────────────────────────────────

impl MeditateWindow {
    fn setup_help_overlay(&self) {
        // GtkShortcutsWindow + AdwApplicationWindow::set_help_overlay are
        // both deprecated since GTK 4.18 in favour of AdwShortcutsDialog
        // (libadwaita 1.8). Debian trixie only ships libadwaita 1.7 so we
        // can't switch yet; re-evaluate once pkg-config reports 1.8+.
        #[allow(deprecated)]
        {
            let builder = gtk::Builder::from_resource(
                "/io/github/janekbt/Meditate/ui/shortcuts.ui",
            );
            if let Some(overlay) = builder.object::<gtk::ShortcutsWindow>("help_overlay") {
                self.obj().set_help_overlay(Some(&overlay));
            }
        }
    }

    fn setup_window_actions(&self) {
        let obj = self.obj();

        // Space toggles the timer, but not while typing or in a dialog.
        // Capture phase so a focused button doesn't take it first; an
        // app accelerator would also beat the text field to the key.
        let space = gtk::ShortcutController::new();
        space.set_propagation_phase(gtk::PropagationPhase::Capture);
        space.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string("space"),
            Some(gtk::CallbackAction::new(clone!(
                #[weak] obj,
                #[upgrade_or] glib::Propagation::Proceed,
                move |_, _| {
                    if !space_toggles(gtk::prelude::GtkWindowExt::focus(&obj).as_ref(), obj.visible_dialog().is_some()) {
                        return glib::Propagation::Proceed;
                    }
                    obj.imp().timer_view.toggle_playback();
                    glib::Propagation::Stop
                }
            ))),
        ));
        obj.add_controller(space);

        // HIG-standard `win.close` shortcut (Ctrl+W). Different from
        // `app.quit` (Ctrl+Q) which exits the whole process — a
        // distinction AccelMap previously collapsed to a single no-op.
        let close_action = gtk::gio::SimpleAction::new("close", None);
        close_action.connect_activate(clone!(
            #[weak] obj,
            move |_, _| obj.close()
        ));
        obj.add_action(&close_action);
    }

    /// Bind the GSettings schema so the window size + maximised state
    /// persist across launches. Skips silently if the schema isn't
    /// installed (e.g. running a dev binary without
    /// `GSETTINGS_SCHEMA_DIR=build/data` set), so the app still boots.
    fn bind_settings(&self) {
        let Some(src) = gio::SettingsSchemaSource::default() else { return; };
        if src.lookup(crate::config::APP_ID, true).is_none() {
            let msg = format!(
                "GSettings schema '{}' not found — window size won't persist. \
                 Set GSETTINGS_SCHEMA_DIR=build/data for dev builds.",
                crate::config::APP_ID,
            );
            eprintln!("note: {msg}");
            meditate_core::log("gsettings", &msg);
            return;
        }
        let settings = gio::Settings::new(crate::config::APP_ID);
        let obj = self.obj();
        settings.bind("window-width",     &*obj, "default-width").build();
        settings.bind("window-height",    &*obj, "default-height").build();
        settings.bind("window-maximized", &*obj, "maximized").build();
    }
}

#[cfg(test)]
mod tests {
    use crate::test_src::{method, production};

    /// #347: a close right after a delete committed it on the way out;
    /// a failure said so on a window being destroyed, and the session
    /// came back at the next start.
    #[test]
    fn a_failed_delete_keeps_the_window_open() {
        crate::gtk_test::run(|| {
            use gtk::prelude::*;
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            let (app, window) = crate::gtk_test::log_host();
            let log = window.log_view();
            let id = crate::gtk_test::add_session(&app, "2025-06-01T08:00:00", 600, Some("still here"), None);
            log.refresh();
            log.imp().on_delete_clicked(id);
            // Realized, never shown: GTK ignores a close of an unrealized window.
            gtk::prelude::WidgetExt::realize(&window);
            let open = || gtk::Window::list_toplevels().iter().any(|w| w == window.upcast_ref::<gtk::Widget>());
            crate::gtk_test::without_db(&app, || window.close());
            assert!(open(), "stays open");
            assert!(crate::gtk_test::says(&window, "Couldn't delete. Try again in a moment; if it keeps failing, free up storage."));
            assert!(crate::gtk_test::shown_text(&*log.imp().feed_box).contains("still here"), "the card is back");
            window.close();
            crate::gtk_test::settle();
            assert!(!open(), "a second close closes");
            assert_eq!(app.with_db(|db| meditate_core::db::list_sessions_from_db(db).unwrap().len()).unwrap(), 1, "and keeps it");
        });
    }

    /// An app-wide Space accelerator ran before the focused widget, so
    /// typed spaces never reached text fields. A focused Entry is its
    /// inner Text, as the window sees it.
    #[test]
    fn space_toggles_the_timer_only_outside_text_fields_and_dialogs() {
        use gtk::prelude::*;
        crate::gtk_test::run(|| {
            let entry = gtk::Entry::new();
            let text = entry.first_child().and_downcast::<gtk::Text>().expect("an Entry types into its Text");
            assert!(!super::space_toggles(Some(text.upcast_ref()), false), "an Entry");
            assert!(!super::space_toggles(Some(gtk::TextView::new().upcast_ref()), false), "a TextView");
            assert!(super::space_toggles(Some(gtk::Button::new().upcast_ref()), false), "a focused button");
            assert!(super::space_toggles(None, false), "nothing focused");
            assert!(!super::space_toggles(None, true), "a dialog open");
        });
        // Before a focused button takes it; never an app accelerator,
        // which would beat a text field to the key.
        let src = production("src/window/imp.rs");
        assert!(src[src.find("let space = gtk::ShortcutController::new();").unwrap()..].starts_with("let space = gtk::ShortcutController::new();\n        space.set_propagation_phase(gtk::PropagationPhase::Capture);"));
        assert!(!production("src/application.rs").contains("timer-toggle"));
    }
    /// Left open overnight, Stats and the Log kept yesterday as today.
    #[test]
    fn the_window_poll_reloads_both_pages_on_a_new_day() {
        let src = production("src/window/imp.rs");
        let poll = &src[src.find("glib::timeout_add_seconds_local(2,").expect("the 2 s poll")..];
        let poll = &poll[..poll.find("\n        });").unwrap()];
        let ask = poll.find("day.new_day(meditate_core::time::today_local())").expect("the poll asks the day watch");
        assert!(ask < poll.find("if !w.is_mapped()").unwrap(), "asked even while hidden, so wake-up catches up");
        assert!(poll[ask..].contains("reload_for_new_day()"));
        let reload = method(&src, "fn reload_for_new_day(&self)");
        assert!(reload.contains("data_changed(Refresh::ALL)"), "every page, the Timer's streak too");
    }

    /// On the Librem 5 the ring looked at the frame clock 58 times a second
    /// and changed 3.5 times; it wakes on a timer set to core's next pixel
    /// now. Source text: whether the frame clock runs needs a shown window.
    #[test]
    fn the_ring_sleeps_between_its_steps() {
        let src = production("src/window/imp.rs");
        let ring = method(&src, "fn bell_ring(&self");
        assert!(!ring.contains("add_tick_callback"), "never the frame clock");
        let sync = &ring[ring.find("let sync: Rc<dyn Fn()").expect("one place builds what changed")..];
        let sync = &sync[..sync.find("\n        ));").unwrap()];
        let look = sync.find("timer_view.look_at_ring(pixels(), &seen)").expect("core says what changed and when next, from one clock");
        assert!(look < sync.find("if let Some(now) = now {").unwrap() && sync.contains("area.queue_draw()") && sync.contains("show_counters("));
        let refresh = &ring[ring.find("let refresh = clone!(").unwrap()..];
        assert!(refresh.contains("wake_at_next_step(&wake, next, &sync)"));
        let shown = ring.find("block.connect_map(").expect("looks while shown");
        assert!(!ring[..shown].contains("refresh();"), "no wake before the page shows");
        let unmap = &ring[ring.find("block.connect_unmap(").unwrap()..];
        assert!(unmap.contains("wake.borrow_mut().take()"), "gone once hidden");
        let all = crate::test_src::source("src/window/imp.rs");
        let wake = crate::test_src::fn_body(&all, "fn wake_at_next_step(");
        assert!(wake.contains("after < LOOK && wake.borrow().is_none()"), "one wake, only before the next look");
        assert!(wake.contains("glib::timeout_add_local_once(after + Duration::from_millis(5),") && wake.contains("wake_at_next_step(&again, sync().flatten(), &sync)"), "again while it moves");
    }

    /// Pausing used to move Discard and lift the whole column.
    #[test]
    fn the_session_buttons_keep_their_place() {
        let src = production("src/window/imp.rs");
        let page = method(&src, "fn push_running_page_with_content(");
        // As on the phone: a spacer as tall as half the room the time and
        // buttons leave in the visible page keeps them centred; the note
        // hangs below and the page scrolls when there is no room for it.
        let order = ["column.append(&spacer)", "column.append(&content)", "column.append(&note)"].map(|a| page.find(a).unwrap_or_else(|| panic!("{a}")));
        assert!(order[0] < order[1] && order[1] < order[2], "spacer, time and buttons, note");
        let follow = &page[page.find("scroll.vadjustment().connect_page_size_notify(").expect("follows the visible height")..];
        assert!(follow.contains("adj.page_size()") && follow.contains("content.measure(gtk::Orientation::Vertical, -1)"));
        assert!(follow.contains("spacer.set_height_request("), "from the visible page, never from the note");
        assert!(!follow[..follow.find("));").unwrap()].contains("note"));
        for push in ["fn push_time_running_page(&self)", "fn push_breathing_running_page(&self)"] {
            assert!(method(&src, push).contains("let (controls, note) = self.end_controls();"), "{push}");
        }
        let timer = crate::test_src::source("src/timer/imp.rs");
        let refresh = method(&timer, "fn refresh_end_buttons(&self)");
        assert!(!refresh.contains("discard"), "Discard is always there");
        assert!(refresh.contains("c.second.set_visible(buttons.second.is_some())"));
    }

    /// Each state's title, the age of the last sync counted back from
    /// now (a clock ahead on another device reads "just now"), and
    /// each failure's reason.
    #[test]
    fn the_status_says_what_happened() {
        use meditate_core::sync::indicator::{SyncFailureKey as K, SyncIndicatorState as S};
        let now = meditate_core::time::unix_now();
        for (state, title) in [
            (S::Hidden, ""),
            (S::Syncing, "Syncing with Nextcloud…"),
            (S::Error { reason: None, data_lost: false }, "Last sync failed"),
            (S::OkNoTs, "Sync configured (waiting for first run)"),
            (S::OkWithTs(now + 60), "Synced just now"),
            (S::OkWithTs(now - 30), "Synced just now"),
            (S::OkWithTs(now - 90), "Synced 1 minute ago"),
            (S::OkWithTs(now - 3 * 60), "Synced 3 minutes ago"),
            (S::OkWithTs(now - 3600), "Synced 1 hour ago"),
            (S::OkWithTs(now - 5 * 3600), "Synced 5 hours ago"),
            (S::OkWithTs(now - 86_400), "Synced 1 day ago"),
            (S::OkWithTs(now - 7 * 86_400), "Synced 7 days ago"),
        ] {
            assert_eq!(super::status_title(&state), title, "{state:?}");
        }
        for (key, text) in [
            (K::Network, "No connection to the server. Check the internet connection, then sync again."),
            (K::Unauthorized, "The server refused the login. Check the username and app password in Preferences."),
            (K::Server(None), "The server had a problem. Sync again later."),
            (K::Server(Some(507)), "The server had a problem (507). Sync again later."),
            (K::Redirected, "The server redirected the address. Check the WebDAV URL in Preferences."),
            (K::UnreadableReply, "The server's reply can't be read. Check the WebDAV URL in Preferences, or update Meditate."),
            (K::LocalDatabase, "The synced data couldn't be stored on this device. Free up storage, then sync again."),
            (K::LocalFile, "A synced file couldn't be saved on this device. Free up storage, then sync again."),
            (K::NotWebDavRoot, "Not a WebDAV folder. Check the WebDAV URL."),
            (K::Keyring, "The password couldn't be read. Unlock your keyring, then sync again."),
        ] {
            assert_eq!(super::failure_reason_text(key), text);
        }
        // In or outside Flatpak (preferences' `no_keyring_says_how_to_fix_it`).
        assert_eq!(super::failure_reason_text(K::NoKeyring), crate::preferences::no_keyring_text());
    }
}

/// The bell counters under the ring, rebuilt only when they changed.
fn show_counters(
    counters: &gtk::Box,
    shown: &std::cell::RefCell<Option<Vec<meditate_core::session::BellCounter>>>,
    now: Vec<meditate_core::session::BellCounter>,
) {
    if shown.borrow().as_ref() == Some(&now) {
        return;
    }
    while let Some(child) = counters.first_child() {
        counters.remove(&child);
    }
    for c in &now {
        let text = match c.total {
            Some(total) => gettext("{rung} of {total}")
                .replace("{rung}", &c.rung.to_string())
                .replace("{total}", &total.to_string()),
            None => c.rung.to_string(),
        };
        let counter = gtk::Box::builder().spacing(6).build();
        counter.append(&gtk::Label::builder()
            .label("●")
            .css_classes(["accent", "caption"])
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build());
        counter.append(&gtk::Label::builder().label(text).css_classes(["numeric", "dim-label"]).build());
        counters.append(&counter);
    }
    counters.set_visible(!now.is_empty());
    *shown.borrow_mut() = Some(now);
}

/// How often the running ring and its counters are looked at anyway.
const LOOK: Duration = Duration::from_millis(250);

/// Wake when the ring's `next` pixel is due, unless one is pending or the
/// next look comes first; again after it while the steps stay that short.
fn wake_at_next_step(
    wake: &std::rc::Rc<std::cell::RefCell<Option<glib::SourceId>>>,
    next: Option<Duration>,
    sync: &std::rc::Rc<dyn Fn() -> Option<Option<Duration>>>,
) {
    let Some(after) = next.filter(|&after| after < LOOK && wake.borrow().is_none()) else { return };
    let (again, sync) = (wake.clone(), sync.clone());
    // GLib cuts a wait to whole ms from its cached loop time: 5 ms more, so
    // it never fires just before the pixel (as `tick_wait`).
    *wake.borrow_mut() = Some(glib::timeout_add_local_once(after + Duration::from_millis(5), move || {
        again.borrow_mut().take();
        wake_at_next_step(&again, sync().flatten(), &sync);
    }));
}

/// The scale `widget` is drawn at, fractional too.
fn scale_of(widget: &gtk::Widget) -> f64 {
    widget.native().and_then(|n| n.surface()).map_or(f64::from(widget.scale_factor()), |s| s.scale())
}

/// The bell ring round the running time: a faint track, the filled
/// part in the accent colour from the top clockwise, the start point,
/// the preparation's small ring round it, and a bead per bell.
fn draw_bell_ring(cr: &gtk::cairo::Context, w: i32, h: i32, ring: &meditate_core::session::Ring, (ar, ag, ab): (f64, f64, f64)) {
    use std::f64::consts::PI;
    let (cx, cy) = (f64::from(w) / 2.0, f64::from(h) / 2.0);
    let r = f64::from(w.min(h)) / 2.0 - meditate_core::session::RING_INSET;
    let angle = |at: f64| -PI / 2.0 + 2.0 * PI * at;
    // The faint colour: the accent at 25 % over the page, black or the
    // theme's.
    let faint = || cr.set_source_rgba(ar, ag, ab, 0.25);
    let at = |at: f64| (cx + r * angle(at).cos(), cy + r * angle(at).sin());
    // Hollow beads (radius, place): the ring leaves out their disc and
    // the outline's outer edge, so the page shows through and an outline
    // never lies over the track twice.
    let hollow: Vec<(f64, f64)> = ring.beads.iter().filter(|b| !b.rung).map(|b| (if b.large { 7.0 } else { 5.0 }, b.at))
        .chain((!ring.start_filled).then_some((9.0, 0.0))).collect();
    cr.rectangle(0.0, 0.0, f64::from(w), f64::from(h));
    for &(radius, place) in &hollow {
        let (x, y) = at(place);
        cr.new_sub_path();
        cr.arc(x, y, radius + 1.0, 0.0, 2.0 * PI);
    }
    cr.set_fill_rule(gtk::cairo::FillRule::EvenOdd);
    cr.clip();
    cr.set_line_width(4.0);
    cr.set_line_cap(gtk::cairo::LineCap::Round);
    faint();
    cr.arc(cx, cy, r, 0.0, 2.0 * PI);
    let _ = cr.stroke();
    if ring.filled > 0.0 {
        cr.set_source_rgb(ar, ag, ab);
        cr.arc(cx, cy, r, angle(0.0), angle(ring.filled));
        let _ = cr.stroke();
    }
    cr.reset_clip();
    let bead = |place: f64, radius: f64, filled: bool| {
        let (x, y) = at(place);
        cr.new_sub_path();
        cr.arc(x, y, radius, 0.0, 2.0 * PI);
        if filled {
            cr.set_source_rgb(ar, ag, ab);
            let _ = cr.fill();
        } else {
            // The track's colour until it rings.
            faint();
            cr.set_line_width(2.0);
            let _ = cr.stroke();
        }
    };
    for b in &ring.beads {
        bead(b.at, if b.large { 7.0 } else { 5.0 }, b.rung);
    }
    bead(0.0, 9.0, ring.start_filled);
    if let Some(prep) = ring.prep {
        cr.set_source_rgb(ar, ag, ab);
        cr.set_line_width(2.0);
        cr.new_sub_path();
        cr.arc(cx, cy - r, meditate_core::session::PREP_RADIUS, angle(0.0), angle(prep));
        let _ = cr.stroke();
    }
}

#[cfg(test)]
mod ring_tests {
    use super::draw_bell_ring;
    use meditate_core::session::{Bead, Ring};

    /// Beside a hollow bead its outline crossed the faint track, and
    /// the two see-through layers made a brighter spot. The track is the
    /// accent faded into the page, black or the theme's (#27).
    #[test]
    fn the_track_beside_a_hollow_bead_is_not_brighter() {
        for page in [0.0, 1.0] {
            let mut surface = gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, 200, 200).unwrap();
            {
                let cr = gtk::cairo::Context::new(&surface).unwrap();
                cr.set_source_rgb(page, page, page);
                cr.paint().unwrap();
                let ring = Ring { filled: 0.0, prep: None, start_filled: false, beads: vec![Bead { at: 0.25, large: false, rung: false }] };
                draw_bell_ring(&cr, 200, 200, &ring, (0.2, 0.4, 0.8));
            }
            let stride = surface.stride() as usize;
            let data = surface.data().unwrap();
            let px = |x: usize, y: usize| data[y * stride + x * 4..y * stride + x * 4 + 4].to_vec();
            // The track's radius is 100 - 22 = 78. A bead's outline reaches
            // past its hollow inside: the small bead at (178, 100) 5 to 6 px
            // above it, the start point at (100, 22) 8 to 10 px beside it.
            // (22, 100) is track far from both.
            let track = px(22, 100);
            // 25 % accent over the page, BGRA: on black 51 25 13, on white 242 229 204.
            let faded = |c: f64| (255.0 * (page * 0.75 + c * 0.25)).round() as u8;
            let near = |a: &[u8], b: &[u8]| a.iter().zip(b).all(|(x, y)| x.abs_diff(*y) <= 1);
            assert!(near(&track, &[faded(0.8), faded(0.4), faded(0.2), 255]), "page {page}: track {track:?}");
            let blank = (255.0 * page) as u8;
            assert!(near(&px(178, 100), &[blank, blank, blank, 255]), "page {page}: the hollow bead shows the page: {:?}", px(178, 100));
            // Cairo may round a partly covered pixel one step either way.
            assert!(near(&px(178, 94), &track), "page {page}: beside a bead: {:?} against {track:?}", px(178, 94));
            assert!(near(&px(109, 22), &track), "page {page}: beside the start point: {:?} against {track:?}", px(109, 22));
        }
    }
}
