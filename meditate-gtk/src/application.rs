mod imp {
    use adw::prelude::*;
    use adw::subclass::prelude::*;
    use gtk::{gdk, gio, glib};
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    use crate::db::Database;
    use crate::i18n::{gettext, ngettext};
    use crate::window::MeditateWindow;
    use glib::clone;

    // The Database lives behind an Arc<Mutex<_>> so it can be accessed
    // either from the GTK main thread (cheap sync `with_db`) or from the
    // GIO blocking pool (async `with_db_blocking` for writes on eMMC).
    // Main-thread contention is effectively zero — the only concurrent
    // access is when a worker task holds the lock during a write.
    #[derive(Debug)]
    pub struct MeditateApplication {
        pub db: Arc<Mutex<Option<Database>>>,
        // Dirty flags consumed by StatsView::refresh / LogView::refresh so
        // the aggregations re-run only when data actually changed — not on
        // every tab switch. Start `true` so the first show populates them.
        pub(super) stats_dirty: std::cell::Cell<bool>,
        pub(super) log_dirty:   std::cell::Cell<bool>,
        /// Setup's stored values changed since the Timer page showed them
        /// (its own writes too: one extra load, never a stale page).
        pub(super) setup_dirty: std::cell::Cell<bool>,

        /// Whether the device exposes feedbackd's `Haptic` interface
        /// (i.e. has a vibration motor and feedbackd reachable on the
        /// session bus): the probe startup runs on a thread, answered
        /// once through `app.has_haptic()`.
        pub has_haptic: std::cell::OnceCell<bool>,
        pub haptic_probe: Mutex<Option<std::thread::JoinHandle<bool>>>,

        /// Path to the SQLite file. Cached here so the sync worker
        /// thread can open its OWN connection (rusqlite::Connection
        /// is !Send so the main-thread DB can't be shared). `None`
        /// before `startup` runs.
        pub db_path: Mutex<Option<PathBuf>>,

        /// At-most-one-sync coordination. `request()` returns the
        /// action the trigger should take; `drain` runs the worker's
        /// passes and frees the slot. The rules that keep a request
        /// from being lost across a pass live in core.
        pub sync_coordinator: Arc<meditate_core::sync::coordinator::SyncCoordinator>,

        /// Set by `startup` if `db::open` failed. `activate`
        /// reads it to present an error window instead of the main
        /// window — without this, the user lands on an inert UI
        /// whose every action silently no-ops.
        pub last_open_error: Mutex<Option<meditate_core::format::DbOpenFailureKey>>,

        /// Set by `startup` when `finalize_session_in_progress` rescued
        /// an in-flight session left behind by a crash / OOM / battery
        /// death. `activate` reads it once the window exists and
        /// surfaces an Undo toast — startup itself can't toast because
        /// no window exists yet.
        pub pending_recovery_toast: Mutex<Option<meditate_core::db::FinalizedSession>>,

        /// What startup couldn't do without stopping; activate says it.
        pub startup_notices: Mutex<Vec<meditate_core::startup::StartupNotice>>,
    }

    impl Default for MeditateApplication {
        fn default() -> Self {
            Self {
                db: Arc::default(),
                stats_dirty: std::cell::Cell::new(true),
                log_dirty:   std::cell::Cell::new(true),
                setup_dirty: std::cell::Cell::new(false),
                has_haptic: std::cell::OnceCell::new(),
                haptic_probe: Mutex::new(None),
                db_path: Mutex::new(None),
                last_open_error: Mutex::new(None),
                pending_recovery_toast: Mutex::new(None),
                startup_notices: Mutex::default(),
                sync_coordinator: Arc::new(
                    meditate_core::sync::coordinator::SyncCoordinator::new(),
                ),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for MeditateApplication {
        const NAME: &'static str = "MeditateApplication";
        type Type = super::MeditateApplication;
        type ParentType = adw::Application;
    }

    impl ObjectImpl for MeditateApplication {}

    impl ApplicationImpl for MeditateApplication {
        fn shutdown(&self) {
            // A number still settling (#363) when no window closed first.
            crate::volume_row::Settle::flush_all();
            self.parent_shutdown();
        }

        fn activate(&self) {
            self.parent_activate();
            let app = self.obj();
            crate::sound::refresh_bluetooth(&app);

            // If the DB couldn't be opened in startup, show a recovery
            // window instead of the main UI. Without this the user
            // lands on an inert MeditateWindow whose every action
            // silently no-ops because `with_db*` returns None.
            if let Some(key) = self.last_open_error.lock().unwrap().clone() {
                if app.active_window().is_none() {
                    db_open_error_window(&app, &key).present();
                }
                return;
            }

            if let Some(window) = app.active_window() {
                window.present();
                // Re-activation (user clicked the launcher again with
                // the app already running) is a "user opened the app"
                // signal — pull anything new from Nextcloud in the
                // background.
                app.trigger_sync();
                return;
            }

            let window = MeditateWindow::new(&*app);
            // The mode and Guided file used last, before the first frame
            // and before the recovery toast below.
            window.timer_view().restore_last_choice();
            window.present();
            // First activation after startup: pull whatever a peer
            // device authored while we were closed.
            app.trigger_sync();
            // A refresh that didn't end before the app closed is walked again.
            crate::local_folder::at_start(&app);

            // If startup's finalize_session_in_progress rescued a
            // crash-leftover session, surface the Undo toast now that
            // the window exists. The session is already in the log
            // (and in pending sync events); the toast just tells the
            // user it happened and gives them a one-tap undo.
            self.present_recovery_toast_if_pending();
            self.present_startup_notices();
        }

        fn startup(&self) {
            self.parent_startup();
            // Probe whether feedbackd's Haptic interface is reachable
            // beside the whole start (up to 500 ms); the first `has_haptic()`
            // waits for the answer.
            *self.haptic_probe.lock().unwrap() = Some(std::thread::spawn(|| {
                let has_haptic = crate::vibration::probe_haptic();
                meditate_core::log("haptic.probe", &format!("has_haptic={has_haptic}"));
                has_haptic
            }));

            crate::format::read_clock_format();

            // A test's app comes seeded (`gtk_test::start`): nothing is
            // opened, and no sync gets a path.
            let seeded = cfg!(test) && self.db.lock().unwrap().is_some();
            if !seeded {
                // Open (or create) the SQLite database in the user data directory.
                let db_path = crate::data_dir().join("meditate.db");
                match meditate_core::startup::open_for_app(&db_path, crate::db::resource_path, true, &crate::sync_runner::local_sounds_dir(), &crate::sync_runner::local_guided_dir()) {
                    Ok(opened) => {
                        // Activate shows these once the window exists.
                        *self.pending_recovery_toast.lock().unwrap() = opened.recovered;
                        *self.startup_notices.lock().unwrap() = opened.notices;
                        // Activate starts the first sync itself, after the window.
                        *self.db.lock().unwrap() = Some(opened.db);
                    }
                    Err(key) => {
                        eprintln!("Failed to open database: {key:?}");
                        *self.last_open_error.lock().unwrap() = Some(key);
                    }
                }
                // Cache the path so the sync worker thread can open its own
                // connection later. We do this even if the open above failed —
                // a successful retry by the worker would be a nice surprise,
                // and there's no harm in handing it the path either way.
                *self.db_path.lock().unwrap() = Some(db_path);
            }

            // Once per process: the display outlives an app (tests start several).
            static DISPLAY_SET_UP: std::sync::Once = std::sync::Once::new();
            DISPLAY_SET_UP.call_once(|| {
                // Register the bundled app icon so the About dialog and GNOME Shell
                // can find it in development builds (installed builds use the
                // hicolor theme path; GResource acts as a fallback).
                let display = gdk::Display::default().expect("No display");
                gtk::IconTheme::for_display(&display)
                    .add_resource_path("/io/github/janekbt/Meditate/icons");

                // Load application CSS (chart bar styles, etc.)
                let provider = gtk::CssProvider::new();
                provider.load_from_resource("/io/github/janekbt/Meditate/style.css");
                gtk::style_context_add_provider_for_display(
                    &display,
                    &provider,
                    gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
                );
            });

            self.setup_actions();
            self.setup_accels();
        }
    }

    impl GtkApplicationImpl for MeditateApplication {}
    impl AdwApplicationImpl for MeditateApplication {}

    /// The window for a `db::open` that failed at startup: what to do,
    /// Diagnostics (the About dialog, whose Troubleshooting page holds
    /// the log) and Quit (#344).
    pub(super) fn db_open_error_window(
        app: &super::MeditateApplication,
        key: &meditate_core::format::DbOpenFailureKey,
    ) -> adw::ApplicationWindow {
        use meditate_core::format::DbOpenFailureKey;
        let (title_txt, body_txt) = match key {
            DbOpenFailureKey::SchemaTooNew { db, build } => (
                gettext("Database is newer than this app"),
                gettext(
                    "Your data was saved by a newer version of Meditate \
                     (database version {db}, this app reads up to {build}). \
                     Install the newest Meditate; your data stays as it is."
                )
                .replace("{db}", &db.to_string())
                .replace("{build}", &build.to_string()),
            ),
            DbOpenFailureKey::Other => (
                gettext("Couldn't open database"),
                gettext(
                    "Check that this device has free storage, then restart \
                     Meditate. If it still fails, report it and attach the \
                     diagnostics."
                ),
            ),
        };

        let status = adw::StatusPage::builder()
            .icon_name("dialog-error-symbolic")
            .title(&title_txt)
            .description(&body_txt)
            .build();

        let buttons = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(12)
            .halign(gtk::Align::Center)
            .build();

        let diagnostics = gtk::Button::builder()
            .label(gettext("Diagnostics"))
            .build();

        let quit_btn = gtk::Button::builder()
            .label(gettext("Quit"))
            .css_classes(["suggested-action"])
            .build();
        let app_for_quit = app.clone();
        quit_btn.connect_clicked(move |_| app_for_quit.quit());

        buttons.append(&diagnostics);
        buttons.append(&quit_btn);
        status.set_child(Some(&buttons));

        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title(gettext("Meditate"))
            .default_width(480)
            .default_height(380)
            .content(&status)
            .build();
        diagnostics.connect_clicked(|btn| super::about_dialog().present(Some(btn)));
        window
    }

    /// Close every window as its close button does. A window's close
    /// only closes an open dialog (Preferences), also one still animating
    /// out: the dialogs go first, the windows once every one is closed.
    fn close_all(app: &gtk::Application) {
        let close = |app: &gtk::Application| app.windows().iter().for_each(|w| w.close());
        let open: Vec<adw::Dialog> = app.windows().into_iter()
            .filter_map(|w| w.downcast::<adw::ApplicationWindow>().ok())
            .flat_map(|w| w.dialogs().iter::<adw::Dialog>().flatten().collect::<Vec<_>>())
            .collect();
        if open.is_empty() {
            return close(app);
        }
        let left = std::rc::Rc::new(std::cell::Cell::new(open.len()));
        for dialog in &open {
            let (app, left) = (app.clone(), left.clone());
            dialog.connect_closed(move |_| {
                left.set(left.get() - 1);
                if left.get() == 0 {
                    close(&app);
                }
            });
        }
        open.iter().for_each(adw::Dialog::force_close);
    }

    impl MeditateApplication {
        fn setup_actions(&self) {
            let app = self.obj();

            // app.preferences — opens AdwPreferencesWindow (Phase 6)
            let preferences_action = gio::SimpleAction::new("preferences", None);
            preferences_action.connect_activate(clone!(
                #[weak]
                app,
                move |_, _| {
                    crate::preferences::show_preferences(&app);
                }
            ));
            app.add_action(&preferences_action);

            // app.about
            let about_action = gio::SimpleAction::new("about", None);
            about_action.connect_activate(clone!(
                #[weak]
                app,
                move |_, _| super::about_dialog().present(app.active_window().as_ref())
            ));
            app.add_action(&about_action);

            // app.quit — HIG-standard Ctrl+Q action. Without this the
            // accel below mapped to a non-existent action (silent no-op).
            // Closing the windows (not `quit()`) runs their close
            // handler, which saves pending deletes and the session time.
            let quit_action = gio::SimpleAction::new("quit", None);
            quit_action.connect_activate(clone!(
                #[weak] app,
                move |_, _| close_all(app.upcast_ref())
            ));
            app.add_action(&quit_action);
        }

        /// If startup's `finalize_session_in_progress` rescued an
        /// in-flight session, render an Undo toast on the active
        /// window. Single-shot: takes the stashed FinalizedSession
        /// out, so a subsequent re-activate doesn't re-toast the same
        /// recovery.
        ///
        /// The recovered row already lives in `sessions` (and an
        /// authored `session_insert` event is in the pending queue)
        /// — the toast just narrates that to the user and offers a
        /// one-tap undo. Tapping Undo calls `delete_session_by_uuid`,
        /// which emits a tombstoning `session_delete` event so peers
        /// converge on the deletion too.
        fn present_recovery_toast_if_pending(&self) {
            let Some(finalized) = self.pending_recovery_toast.lock().unwrap().take()
            else { return; };
            let app = self.obj();
            let Some(win) = app.main_window() else {
                // No window yet (shouldn't happen since we're called
                // from activate after present, but defensive). Put the
                // FinalizedSession back so the next activate gets it.
                *self.pending_recovery_toast.lock().unwrap() = Some(finalized);
                return;
            };

            // Log and Stats start stale; the map handler re-reads them.

            let minutes = meditate_core::format::log_card_minutes(finalized.duration_secs.into()) as u32;
            let title = ngettext("Recovered 1 min session", "Recovered {n} min session", minutes)
                .replace("{n}", &minutes.to_string());
            let app_for_undo = app.clone();
            let session_uuid = finalized.session_uuid.clone();
            let win_for_undo = win.clone();
            let toast = crate::db::undo_toast(title, move || {
                let deleted = app_for_undo.with_db(|db| db.delete_session_by_uuid(&session_uuid));
                if crate::db::write_ok(&win_for_undo, "session.recovery", deleted, crate::db::Failed::Delete) {
                    app_for_undo.data_changed(meditate_core::db::Refresh::ALL);
                }
            }, || {});
            toast.set_timeout(8);
            crate::db::post_toast(&win, Some("session.recovered"), toast);
        }

        /// Toasts for what startup couldn't do; the overlay queues them
        /// behind the recovery toast, so its Undo stays.
        fn present_startup_notices(&self) {
            let Some(win) = self.obj().main_window() else { return };
            for notice in std::mem::take(&mut *self.startup_notices.lock().unwrap()) {
                let text = match notice {
                    meditate_core::startup::StartupNotice::DefaultsMissing => {
                        gettext("Some defaults couldn't be created. Free up storage; Meditate tries again at the next start.")
                    }
                    meditate_core::startup::StartupNotice::RecoveryFailed => gettext(
                        "The session from before the crash couldn't be saved. Meditate tries again at the next start; if this repeats, free up storage.",
                    ),
                };
                let toast = crate::db::plain_toast(text);
                toast.set_timeout(8);
                crate::db::post_toast(&win, None, toast);
            }
        }

        /// The database file check, beside the running app; damage opens a
        /// dialog that offers the backup export. The window's first-map
        /// warm-up starts it last, so its read doesn't compete with the first frames.
        pub(crate) fn check_file_beside_the_app(&self) {
            let Some(path) = self.db_path.lock().unwrap().clone() else { return };
            let app = self.obj().clone();
            glib::MainContext::default().spawn_local(async move {
                let healthy = gio::spawn_blocking(move || meditate_core::startup::integrity_ok(&path))
                    .await
                    .unwrap_or(true);
                if let (false, Some(anchor)) = (healthy, app.main_window()) {
                    let dialog = adw::AlertDialog::new(
                        Some(&gettext("Database damaged")),
                        Some(&gettext("Meditate found damage in its database file. Export your sessions now as a backup.")),
                    );
                    dialog.add_responses(&[("close", &gettext("Close")), ("export", &gettext("Export"))]);
                    dialog.set_response_appearance("export", adw::ResponseAppearance::Suggested);
                    dialog.set_default_response(Some("export"));
                    dialog.set_close_response("close");
                    let window = anchor.clone();
                    dialog.connect_response(Some("export"), move |_, _| {
                        let (app, window) = (app.clone(), window.clone());
                        glib::spawn_future_local(async move {
                            crate::preferences::export_session_log(&app, window.upcast_ref()).await;
                        });
                    });
                    dialog.present(Some(&anchor));
                }
            });
        }

        pub(super) fn setup_accels(&self) {
            let app = self.obj();
            app.set_accels_for_action("app.preferences", &["<Control>comma"]);
            app.set_accels_for_action("win.show-help-overlay", &["<Control>question"]);
            // Per HIG these are two distinct actions: Ctrl+W closes the
            // current window, Ctrl+Q quits the whole application.
            app.set_accels_for_action("app.quit", &["<Control>q"]);
            app.set_accels_for_action("win.close", &["<Control>w"]);
        }
    }
}

use gtk::glib;

use adw::prelude::*;
use gtk::gio;
use std::sync::Arc;
use meditate_core::db::Refresh;
use gtk::glib::subclass::prelude::ObjectSubclassIsExt;

glib::wrapper! {
    pub struct MeditateApplication(ObjectSubclass<imp::MeditateApplication>)
        @extends adw::Application, gtk::Application, gtk::gio::Application,
        @implements gtk::gio::ActionGroup, gtk::gio::ActionMap;
}

impl MeditateApplication {
    pub fn new() -> Self {
        glib::Object::builder()
            .property("application-id", crate::config::APP_ID)
            .property("flags", gtk::gio::ApplicationFlags::FLAGS_NONE)
            .build()
    }
}

/// The About dialog. Every stable release's notes, newest first, are
/// read from the metainfo and translated with its gettext entries, so
/// the dialog can't fall behind a bump.
fn about_dialog() -> adw::AboutDialog {
    let notes = meditate_core::release_notes::about_markup(
        include_str!("../data/io.github.janekbt.Meditate.metainfo.xml.in"),
        crate::i18n::gettext::<String>,
    );
    adw::AboutDialog::builder()
        .application_name("Meditate")
        .application_icon(crate::config::APP_ID)
        .version(crate::config::VERSION)
        .developer_name("Janek")
        .website("https://github.com/janekbt/MeditationApp")
        .issue_url("https://github.com/janekbt/MeditationApp/issues")
        .license_type(gtk::License::Gpl30)
        .release_notes_version(crate::config::VERSION)
        .release_notes(&notes)
        // Debug Info view in AdwAboutDialog has built-in
        // Copy + Save buttons, so wiring the diag log here
        // gives us the "Copy diagnostics" UX for free.
        .debug_info(meditate_core::diag::read_all())
        .debug_info_filename("meditate-diagnostics.log")
        .build()
}

impl Default for MeditateApplication {
    fn default() -> Self {
        Self::new()
    }
}

impl MeditateApplication {
    /// Whether the device exposes feedbackd's `Haptic` interface (set
    /// by the synchronous probe in `startup`). UI consumers gate
    /// vibration affordances on this — Vibrate / Both segments of
    /// Sound/Vibration/Both ToggleGroups go insensitive when false,
    /// the per-mode "what plays" toggle is forced to `'sound'`,
    /// per-bell vibration playback short-circuits to a no-op.
    /// `false` until `startup` finishes (probe runs synchronously
    /// before any UI assembles, so any read after that point sees
    /// the real answer).
    pub fn has_haptic(&self) -> bool {
        let imp = self.imp();
        *imp.has_haptic.get_or_init(|| {
            imp.haptic_probe.lock().unwrap().take().is_some_and(|probe| probe.join().unwrap_or(false))
        })
    }

    /// Run a closure with the open database, on the current thread,
    /// holding its lock: keep the work short. `None` if the database
    /// failed to open at startup. A write that changed something starts
    /// a sync and marks the views it touches (`wrote`).
    #[must_use]
    pub fn with_db<F, R>(&self, f: F) -> Option<R>
    where
        F: FnOnce(&crate::db::Database) -> R,
    {
        let (r, changed) = {
            let guard = self.imp().db.lock().unwrap();
            let db = guard.as_ref()?;
            (f(db), db.take_committed())
        };
        self.wrote(changed);
        Some(r)
    }

    /// `with_db` for a write the Log shows by itself: it leaves the
    /// Log's mark as it was, so one set before (a sync, a rename) stays.
    #[must_use]
    pub fn with_db_in_log<F: FnOnce(&crate::db::Database) -> R, R>(&self, f: F) -> Option<R> {
        let marked = self.imp().log_dirty.get();
        let r = self.with_db(f);
        self.imp().log_dirty.set(marked);
        r
    }

    /// A read, or `None` at once while another thread holds the
    /// database (a CSV job): for the status poll, which must not stop
    /// the window drawing (#359).
    pub fn try_with_db<R>(&self, f: impl FnOnce(&crate::db::Database) -> R) -> Option<R> {
        let guard = self.imp().db.try_lock().ok()?;
        guard.as_ref().map(f)
    }

    /// `with_db` on the GIO blocking pool, for fsync-heavy writes, so
    /// the main thread keeps drawing while it waits.
    #[must_use]
    pub async fn with_db_blocking<F, R>(&self, f: F) -> Option<R>
    where
        F: FnOnce(&crate::db::Database) -> R + Send + 'static,
        R: Send + 'static,
    {
        let db_arc = std::sync::Arc::clone(&self.imp().db);
        let (r, changed) = gtk::gio::spawn_blocking(move || {
            let guard = db_arc.lock().unwrap();
            guard.as_ref().map(|db| (f(db), db.take_committed()))
        })
        .await
        .ok()
        .flatten()?;
        self.wrote(changed);
        Some(r)
    }

    /// After a local write: push it, mark Log and Stats, re-mark the
    /// starred presets when Setup changed.
    fn wrote(&self, changed: Refresh) {
        if !changed.any() {
            return;
        }
        self.mark_stale(changed);
        if changed.setup {
            if let Some(win) = self.main_window() {
                win.imp().timer_view.imp().queue_presets_rebuild();
            }
        }
        self.trigger_sync();
    }

    /// Data changed: mark the views `refresh` touches stale and re-read
    /// the shown page; a hidden one re-reads when it shows.
    pub fn data_changed(&self, refresh: Refresh) {
        self.mark_stale(refresh);
        if let Some(win) = self.main_window() {
            win.imp().refresh_shown(refresh);
        }
    }

    /// The app of the window `widget` is in.
    pub fn of(widget: &impl IsA<gtk::Widget>) -> Option<Self> {
        widget.root().and_downcast::<gtk::Window>()?.application().and_downcast()
    }

    /// The running app, from code that has no widget to ask.
    pub fn get() -> Option<Self> {
        gio::Application::default().and_downcast()
    }

    /// The main window, also while a help window has the focus
    /// (`active_window()` is then that one).
    pub fn main_window(&self) -> Option<crate::window::MeditateWindow> {
        self.windows().into_iter().find_map(|w| w.downcast::<crate::window::MeditateWindow>().ok())
    }

    /// Only mark Log, Stats or Setup to re-read when next shown, for a
    /// caller that refreshes itself (or later, once).
    pub fn mark_stale(&self, refresh: Refresh) {
        let imp = self.imp();
        if refresh.stats { imp.stats_dirty.set(true); }
        if refresh.log   { imp.log_dirty.set(true); }
        if refresh.setup { imp.setup_dirty.set(true); }
    }

    /// Whether Setup must re-read; clears the mark.
    pub fn take_setup_dirty(&self) -> bool {
        self.imp().setup_dirty.replace(false)
    }

    /// Setup must re-read at its next show (a load that couldn't read).
    pub fn mark_setup_dirty(&self) {
        self.imp().setup_dirty.set(true);
    }

    /// Whether Stats must re-read; clears the mark.
    pub fn take_stats_dirty(&self) -> bool {
        self.imp().stats_dirty.replace(false)
    }

    /// Whether the Log must re-read; clears the mark.
    pub fn take_log_dirty(&self) -> bool {
        self.imp().log_dirty.replace(false)
    }


    /// True while a sync attempt is in flight on a worker thread. Used
    /// by the headerbar status indicator so it can show a spinner /
    /// syncing icon during the run.
    pub fn is_syncing(&self) -> bool {
        self.imp().sync_coordinator.is_in_flight()
    }

    /// Spawn a Nextcloud sync attempt on a worker thread. Returns
    /// immediately. While a sync is in flight, additional triggers
    /// just set the re-trigger flag — the running worker spots it on
    /// completion and runs another pass. This collapses bursts of
    /// rapid mutations (bulk delete, log import) into at most two
    /// sync rounds total.
    ///
    /// On completion the worker hands what the passes changed to the
    /// GTK main loop, which re-reads those views (`data_changed`) and
    /// asks about a label conflict. Errors are recorded to `sync_state` so the (future)
    /// status indicator can surface them; callers see fire-and-forget
    /// semantics here.
    pub fn trigger_sync(&self) {
        use meditate_core::sync::coordinator::CoordinatorAction;

        // Fast-path: if sync isn't set up, skip everything below.
        // Saves spawning a worker (and pulling in the keychain D-Bus
        // round-trip) just to find out we have no account configured.
        let configured = self
            .with_db(meditate_core::sync::should_attempt)
            .unwrap_or(false);
        if !configured {
            return;
        }

        let imp = self.imp();
        // Core coordinator handles the at-most-one-in-flight
        // choreography. Caller-side: if we don't get the Spawn
        // action, another worker is running and will see the
        // re-trigger we just set.
        match imp.sync_coordinator.request() {
            CoordinatorAction::Spawn => {}
            CoordinatorAction::AlreadyRunning => return,
        }

        let Some(db_path) = imp.db_path.lock().unwrap().clone() else {
            // No DB path → startup never ran or failed; release the
            // slot we just took and bail.
            imp.sync_coordinator.abort();
            return;
        };

        let coord = Arc::clone(&imp.sync_coordinator);

        std::thread::spawn(move || {
            // Core drives the loop: one more pass for every request
            // that lands while a pass runs, then the slot is freed.
            // Back on the GTK main loop, where the app is looked up, so
            // nothing !Send crosses threads.
            let on_main = |f: Box<dyn FnOnce(&MeditateApplication) + Send>| {
                glib::MainContext::default().invoke(move || {
                    if let Some(app) = MeditateApplication::get() {
                        f(&app);
                    }
                });
            };
            coord.drain(|new_sync| {
                // Per try, not after a retry's wait or the follow-up passes.
                let result = crate::sync_runner::run_sync_attempt(&db_path, new_sync, |changed| {
                    if changed.any() {
                        on_main(Box::new(move |app| app.data_changed(changed)));
                    }
                });
                if let Err(e) = &result {
                    meditate_core::log("sync.attempt", &format!("err={e}"));
                }
            });
            on_main(Box::new(|app| {
                if let Some(win) = app.main_window() {
                    crate::labels::ask_about_label_conflict(app, &win);
                }
            }));
        });
    }
}

#[cfg(test)]
mod tests {
    /// #344: the window said to look in About → Troubleshooting, which
    /// it can't reach, and offered only the data folder.
    #[test]
    fn the_database_open_window_says_what_to_do() {
        crate::gtk_test::run(|| {
            use adw::prelude::*;
            use meditate_core::format::DbOpenFailureKey;
            let app = crate::gtk_test::seeded_app();
            crate::gtk_test::start(&app);
            let shown = |key| {
                let window = super::imp::db_open_error_window(&app, &key);
                let text = crate::gtk_test::shown_text(&window);
                let buttons: Vec<String> = crate::gtk_test::widgets_in(&window).into_iter()
                    .filter_map(|w| w.downcast::<gtk::Button>().ok()).filter_map(|b| b.label()).map(|l| l.to_string()).collect();
                window.destroy();
                (text, buttons)
            };
            // Diagnostics opens the dialog that holds the log.
            let window = super::imp::db_open_error_window(&app, &DbOpenFailureKey::Other);
            let diagnostics = crate::gtk_test::widgets_in(&window).into_iter()
                .filter_map(|w| w.downcast::<gtk::Button>().ok()).find(|b| b.label().as_deref() == Some("Diagnostics")).expect("Diagnostics");
            diagnostics.emit_clicked();
            assert!(window.visible_dialog().is_some_and(|d| d.is::<adw::AboutDialog>()), "the About dialog, its log under Troubleshooting");
            window.destroy();
            let (text, buttons) = shown(DbOpenFailureKey::Other);
            assert!(text.contains("Check that this device has free storage, then restart Meditate. If it still fails, report it and attach the diagnostics."), "{text}");
            assert_eq!(buttons, ["Diagnostics", "Quit"]);
            let (text, _) = shown(DbOpenFailureKey::SchemaTooNew { db: 9, build: 8 });
            assert!(text.contains("Install the newest Meditate; your data stays as it is."), "{text}");
            assert!(!text.contains("move the file aside"), "never the advice to start over");
        });
    }

    /// The shortcuts window names each accelerator once: through the
    /// action it triggers, so a row can't show a key the app doesn't bind.
    #[test]
    fn every_shortcut_row_shows_a_bound_key() {
        crate::gtk_test::run(|| {
            use gtk::prelude::*;
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            let _ = gtk::gio::resources_register_include!("compiled.gresource");
            let app = super::MeditateApplication::new();
            app.imp().setup_accels();
            let ui = gtk::Builder::from_resource("/io/github/janekbt/Meditate/ui/shortcuts.ui");
            let rows: Vec<_> = ui.objects().into_iter().filter(|o| o.type_().name() == "GtkShortcutsShortcut").collect();
            assert_eq!(rows.len(), 5);
            for row in rows {
                let action: Option<String> = row.property("action-name");
                let key: Option<String> = row.property("accelerator");
                match action {
                    Some(action) => assert!(!app.accels_for_action(&action).is_empty(), "{action} has no key"),
                    None => assert!(key.is_some(), "a row with neither"),
                }
            }
        });
    }

    /// A started app keeps a database it already has (the tests' seeded
    /// one): nothing else is opened, and no sync can reach a file.
    #[test]
    fn a_started_app_keeps_the_database_it_has() {
        crate::gtk_test::run(|| {
            use gtk::glib::subclass::prelude::ObjectSubclassIsExt;
            let app = crate::gtk_test::seeded_app();
            let id = crate::gtk_test::add_session(&app, "2025-06-01T08:00:00", 600, Some("seeded"), None);
            crate::gtk_test::start(&app);
            assert_eq!(crate::gtk_test::stored(&app, id).notes.as_deref(), Some("seeded"));
            assert!(app.imp().db_path.lock().unwrap().is_none());
        });
    }

    /// The status poll reads without waiting while a CSV job holds the
    /// database (#359), and reads as usual otherwise.
    #[test]
    fn a_held_database_is_not_waited_for() {
        crate::gtk_test::run(|| {
            use gtk::glib::subclass::prelude::ObjectSubclassIsExt;
            let (app, _window, _nav) = crate::gtk_test::chooser_host();
            assert_eq!(app.try_with_db(|_| 1), Some(1));
            let held = app.imp().db.lock().unwrap();
            assert_eq!(app.try_with_db(|_| 1), None, "no wait");
            drop(held);
        });
    }

    /// Startup, before activate's first sync, opens through core,
    /// which removes what an interrupted import or download left behind.
    #[test]
    fn startup_clears_orphaned_audio_before_the_first_sync() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let src = std::fs::read_to_string(root.join("src/application.rs")).unwrap();
        let startup = &src[src.find("        fn startup(&self) {").unwrap()..];
        let startup = &startup[..startup.find("\n        }\n").unwrap()];
        assert!(startup.contains("meditate_core::startup::open_for_app("));
        assert!(!startup.contains("trigger_sync"));
    }

    /// A guided session's card names its file between the label and
    /// the note, dimmed; core resolves the name, so a file deleted from
    /// the library keeps its last one.
    #[test]
    fn log_cards_name_the_guided_file() {
        crate::gtk_test::run(|| {
            use gtk::prelude::*;
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            let (app, window) = crate::gtk_test::log_host();
            let log = window.log_view();
            let label = app.with_db(|db| db.insert_label("Dawn")).unwrap().unwrap();
            app.with_db(|db| db.insert_session(&meditate_core::db::Session {
                start_iso: "2025-06-01T08:00:00".into(),
                duration_secs: 600,
                label_id: Some(label.id),
                notes: Some("calm".into()),
                mode: meditate_core::db::SessionMode::Guided,
                uuid: meditate_core::db::SessionUuid::new(""),
                guided_file_uuid: Some("guided-a".into()),
                guided_file_name: None,
            })).unwrap().unwrap();
            let file_line = |log: &crate::log::LogView| crate::gtk_test::widgets_in(&*log.imp().feed_box).into_iter()
                .filter_map(|w| w.downcast::<gtk::Label>().ok())
                .find(|l| l.text() == "Body Scan");
            log.refresh();
            let file = file_line(&log).expect("the file's line");
            assert!(file.has_css_class("dimmed"));
            assert!(crate::gtk_test::shown_text(&file.prev_sibling().unwrap()).contains("Dawn"), "after the label chip");
            assert_eq!(file.next_sibling().and_downcast::<gtk::Label>().unwrap().text(), "calm", "before the note");

            app.with_db(|db| db.delete_guided_file("guided-a")).unwrap().unwrap();
            log.refresh();
            assert!(file_line(&log).is_some(), "kept its last name");
        });
    }

    /// A note-only edit turned 20m34s into 20m00s, and Add saved a
    /// 0-second session. Both go through core's duration rule.
    #[test]
    fn log_edit_duration_comes_from_core() {
        crate::gtk_test::run(|| {
            use adw::prelude::*;
            let (app, window) = crate::gtk_test::log_host();
            let log = window.log_view();
            let id = crate::gtk_test::add_session(&app, "2025-06-01T08:00:00", 1234, None, None);
            log.refresh();
            crate::gtk_test::save_note(&window, id, "edited");
            assert_eq!(crate::gtk_test::stored(&app, id).duration_secs, 1234);

            log.show_add_dialog();
            let dialog = window.visible_dialog().expect("the editor");
            assert!(!crate::gtk_test::button_in(&dialog, "_Add").is_sensitive(), "no 0-second session");
            dialog.close();
        });
    }

    /// A failed write closed the dialog as if saved (#4), and the
    /// Hours spin's 23 cap cut a 25 h session on any edit (#5).
    #[test]
    fn log_edit_keeps_failed_saves_and_long_sessions() {
        crate::gtk_test::run(|| {
            use adw::prelude::*;
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            let (app, window) = crate::gtk_test::log_host();
            let log = window.log_view();
            let id = crate::gtk_test::add_session(&app, "2025-06-01T08:00:00", 25 * 3600, None, None);
            log.refresh();
            crate::gtk_test::save_note(&window, id, "edited");
            assert_eq!(crate::gtk_test::stored(&app, id).duration_secs, 25 * 3600);

            log.refresh();
            log.imp().show_edit_dialog(id);
            let dialog = window.visible_dialog().expect("the editor");
            crate::gtk_test::without_db(&app, || {
                crate::gtk_test::button_in(&dialog, "_Save").emit_clicked();
                crate::gtk_test::settle();
            });
            assert!(window.visible_dialog().is_some(), "the dialog stays open");
            let overlay = crate::db::first_overlay(dialog.upcast_ref()).unwrap();
            assert!(crate::db::shows_toast(&overlay, "Couldn't save. Try again in a moment; if it keeps failing, free up storage."), "and says so");
            dialog.close();
        });
    }

    /// Stats shows core's figures (#18) and says what the trend compares;
    /// the day captions are the Log's test
    /// (`the_log_captions_come_from_core_days`), the trend's translation
    /// `i18n.rs` `every_language_translates_every_text`.
    #[test]
    fn stats_inputs_and_day_caption_come_from_core() {
        crate::gtk_test::run(|| {
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            let (app, window) = crate::gtk_test::log_host();
            for (day, secs) in [(1, 600), (2, 1200), (2, 300)] {
                crate::gtk_test::add_session(&app, &format!("2025-06-{day:02}T08:00:00"), secs, None, None);
            }
            let stats = window.imp().stats_view.get();
            stats.refresh();
            let s = stats.imp();
            assert_eq!(s.mini_sessions_value.label(), "3");
            assert_eq!(s.mini_total_value.label(), "35m");
            assert_eq!(s.mini_streak_value.label(), "2d");
            // The trend compares rolling 30-day windows, and says so (it
            // shows only after 60 days of sessions).
            assert!(crate::test_src::production("src/stats/imp.rs").contains("gettext(\"{pct}% vs the 30 days before ({this} vs {last})\")"));
            gtk::prelude::GtkWindowExt::destroy(&window);
        });
    }

    /// Deleting a custom bell left its audio on disk.
    #[test]
    fn a_deleted_bell_takes_its_file() {
        crate::gtk_test::run(|| {
            use gtk::prelude::*;
            use crate::gtk_test::{row_button, respond, DELETE};
            let (app, window, nav) = crate::gtk_test::chooser_host();
            let path = crate::gtk_test::my_chime_file(&app);
            crate::gtk_test::write_file(&path, b"chime");
            crate::sounds::push_sounds_chooser(&nav, &app, meditate_core::db::BellSoundCategory::General, None, Default::default(), |_| {});
            row_button(&nav, "My Chime", DELETE).emit_clicked();
            respond(&window, "delete");
            assert!(!path.exists(), "its audio went with it");
        });
    }

    /// The sync Test toast showed core's English text; Russian Discard
    /// read as Cancel (#11); German mixed "Label" and "Kategorie" (#32).
    #[test]
    fn test_toast_and_wording_are_translated() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let prefs = std::fs::read_to_string(root.join("src/preferences.rs")).unwrap();
        assert!(prefs.contains("gettext(\"Connection OK\")"));
        // A failure reads as the sync status names it.
        assert!(prefs.contains(".map_err(crate::window::failure_reason_text)"));
        let status = crate::test_src::source("src/window/imp.rs");
        let ids = ["Connection OK", "The server refused the login. Check the username and app password in Preferences.", "Not a WebDAV folder. Check the WebDAV URL.", "No connection to the server. Check the internet connection, then sync again.", "The server had a problem. Sync again later."];
        for id in &ids[1..] {
            assert!(status.contains(&format!("gettext(\"{id}\")")), "{id}");
        }
        for lang in ["de", "es", "fr", "it", "nl", "pl", "pt_BR", "ru", "zh_CN"] {
            // Long entries wrap: join their lines first.
            let po = std::fs::read_to_string(root.join(format!("po/{lang}.po"))).unwrap().replace("\"\n\"", "");
            for id in ids {
                let id = format!("msgid \"{id}\"\nmsgstr \"");
                let at = po.find(&id).unwrap_or_else(|| panic!("{lang}: {id}"));
                assert!(!po[at + id.len()..].starts_with('"'), "{lang}: {id} translated");
            }
        }
        let ru = std::fs::read_to_string(root.join("po/ru.po")).unwrap();
        assert!(ru.contains("msgid \"Discard\"\nmsgstr \"Удалить\""));
        assert!(ru.contains("msgid \"Discard Session?\"\nmsgstr \"Удалить сессию?\""));
        let de = std::fs::read_to_string(root.join("po/de.po")).unwrap();
        let live = de.split("\n#~").next().unwrap();
        assert_eq!(live.matches("Kategorie").count(), 1, "only the sound category keeps the word");
    }

    /// Nothing showed which preset Setup currently matches. Its row
    /// gets the selection check and the accent title, and every local
    /// Setup write re-checks it.
    #[test]
    fn the_active_preset_is_marked() {
        crate::gtk_test::run(|| {
            use adw::prelude::*;
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            let (app, _window, view) = crate::gtk_test::timer_host();
            let imp = view.imp();
            let marked = || {
                let row = crate::gtk_test::widgets_in(&*imp.presets_group).into_iter().find(|w| w.widget_name() == "p-25").expect("its row");
                row.has_css_class("accent") && crate::gtk_test::widgets_in(&row).iter().any(|w| w.has_css_class("selected-check"))
            };
            assert!(marked(), "Setup matches it");
            // A Setup write re-marks the presets, once its rebuild runs.
            app.take_setup_dirty();
            imp.stopwatch_mode_row.set_active(true);
            assert!(marked(), "the rebuild waits for more writes");
            assert!(crate::gtk_test::pump_until(|| !marked()), "Setup no longer matches");
            assert!(app.take_setup_dirty(), "the write marks what it changed");
            // A write that changed nothing marks nothing.
            app.take_log_dirty();
            app.take_stats_dirty();
            app.with_db(|db| db.set_setting(meditate_core::settings_keys::stopwatch_key_for_mode(meditate_core::SessionMode::Timer), "true")).unwrap().unwrap();
            assert!(!app.take_setup_dirty() && !app.take_log_dirty() && !app.take_stats_dirty());
            // Its sync needs an account.
            let src = crate::test_src::production("src/application.rs");
            let wrote = crate::test_src::method(&src, "    fn wrote(&self, changed: Refresh) {");
            assert!(wrote.contains("if !changed.any() {\n            return;") && wrote.contains("self.trigger_sync();"));
        });
    }

    /// The guided track stops when core says so (`StopGuidedAudio`,
    /// ahead of the end bell in the same batch), not in the overtime
    /// ceremony that runs after the bell already fired.
    #[test]
    fn guided_track_stops_on_cores_signal() {
        crate::gtk_test::run(|| {
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            let (_app, _window, view) = crate::gtk_test::timer_host();
            let imp = view.imp();
            imp.mode_toggle_group.set_active_name(Some("guided"));
            crate::gtk_test::pick_silent_track(&view, "Quiet", 3);
            imp.on_start();
            assert!(imp.guided_track(), "the track plays");
            // Core's end of a 3 s file, before the file itself ends.
            imp.advance(std::time::Duration::from_secs(3));
            assert!(!imp.guided_track(), "stopped at core's end");
            assert!(crate::sound::slots().end.is_some(), "with the end bell");
        });
    }

    /// The Overtime hero shows core's planned length (the file length
    /// for guided), not the Timer setup's target.
    #[test]
    fn overtime_hero_reads_core() {
        crate::gtk_test::run(|| {
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            let (_app, window, view) = crate::gtk_test::timer_host();
            let imp = view.imp();
            imp.mode_toggle_group.set_active_name(Some("guided"));
            crate::gtk_test::pick_silent_track(&view, "Short", 3);
            imp.on_start();
            imp.advance(std::time::Duration::from_secs(10));
            assert_eq!(imp.ui_state(), meditate_core::session::UiState::Overtime);
            let page = crate::gtk_test::running(&window).unwrap();
            let shown = crate::gtk_test::shown_text(&page);
            assert!(shown.contains("00:03") && !shown.contains("25:00"), "the file's length, not the Timer's: {shown}");
        });
    }

    /// The About dialog shows the metainfo's release history through
    /// core, not a hand-kept copy (that copy had stayed on the Box
    /// Breath release for many versions).
    #[test]
    fn about_release_notes_come_from_the_metainfo() {
        crate::gtk_test::run(|| {
            let metainfo = include_str!("../data/io.github.janekbt.Meditate.metainfo.xml.in");
            let notes = super::about_dialog().release_notes();
            assert!(!notes.is_empty());
            assert_eq!(notes, meditate_core::release_notes::about_markup(metainfo, crate::i18n::gettext::<String>));
        });
    }

    /// Each release links the screenshots at its own tag, so moving a file
    /// later can't empty the store page of a shipped release (26.10.2 lost
    /// its screenshots that way).
    #[test]
    fn metainfo_screenshots_exist_in_the_repo() {
        let metainfo = include_str!("../data/io.github.janekbt.Meditate.metainfo.xml.in");
        let tag = screenshot_tag(metainfo);
        let prefix = format!("https://raw.githubusercontent.com/janekbt/MeditationApp/{tag}/");
        let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let images: Vec<&str> = metainfo
            .split("<image>")
            .skip(1)
            .map(|rest| &rest[..rest.find("</image>").unwrap()])
            .collect();
        assert!(!images.is_empty(), "no <image> found");
        for url in images {
            let path = url.strip_prefix(&prefix).unwrap_or_else(|| panic!("{url} is not at {tag}"));
            assert!(repo.join(path).is_file(), "{path} is missing");
        }
    }

    /// The git tag of the newest `<release>`: a beta has its own `-beta` tag.
    fn screenshot_tag(metainfo: &str) -> String {
        let newest = &metainfo[metainfo.find("<release ").unwrap()..];
        let newest = &newest[..newest.find('>').unwrap()];
        let version = newest.split("version=\"").nth(1).unwrap().split('"').next().unwrap();
        if newest.contains("type=\"development\"") {
            format!("v{version}-beta")
        } else {
            format!("v{version}")
        }
    }

    #[test]
    fn a_beta_links_its_beta_tag() {
        let beta = r#"<releases>
    <release version="26.11.0" date="2026-11-01" type="development"></release>
    <release version="26.10.2" date="2026-10-18"></release>"#;
        assert_eq!(screenshot_tag(beta), "v26.11.0-beta");
        assert_eq!(screenshot_tag(&beta.replace(r#" type="development""#, "")), "v26.11.0");
    }
}
