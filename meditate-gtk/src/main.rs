mod application;
pub mod bells;
mod config;
mod data_io;
pub mod db;
pub mod format;
pub mod guided;
pub mod i18n;
pub mod keychain;
pub mod labels;
pub mod local_folder;
pub mod log;
mod name_dialog;
mod mpris;
mod preferences;
pub mod preset_subtitle;
pub mod presets;
mod preview_button;
mod rebuilder;
mod recovery_dialog;
pub mod sound;
pub mod sounds;
pub mod stats;
pub mod sync_runner;
pub mod time;
pub mod timer;
pub mod vibration;
pub mod vibration_editor;
pub mod vibrations;
mod volume_row;
mod window;

use gtk::gio;
use std::sync::atomic::Ordering;
use gtk::prelude::*;

pub(crate) use rebuilder::Rebuilder;

/// The app's own data folder: database, log, audio files, key file.
#[cfg(not(test))]
pub fn data_dir() -> std::path::PathBuf {
    glib::user_data_dir().join("meditate")
}

/// Tests never reach the user's data (database, sounds, guided files,
/// the old key files): a folder of their own.
#[cfg(test)]
pub fn data_dir() -> std::path::PathBuf {
    std::env::temp_dir().join("meditate-gtk-tests")
}

fn main() -> glib::ExitCode {
    // Diag comes up first so a panic anywhere below still lands in the log.
    // `glib::user_data_dir()` is a pure XDG lookup and does not require
    // gtk::init, so this is safe before the renderer/gettext setup.
    meditate_core::diag::init(&data_dir());
    meditate_core::log("startup", &format!("meditate {}", config::VERSION));

    // Renderer must be selected before gtk::init runs, otherwise GTK has
    // already picked one and GSK_RENDERER is ignored.
    select_gsk_renderer();

    // gettext must come up before any user-visible string is generated,
    // otherwise lookups fall back to msgid for the whole first frame.
    apply_language();
    setup_gettext();

    gio::resources_register_include!("compiled.gresource")
        .expect("Could not register resources");

    let app = application::MeditateApplication::new();
    let code = app.run();
    if RESTART.load(Ordering::Relaxed) {
        // `run` has given up the bus name; the app goes before exec.
        drop(app);
        use std::os::unix::process::CommandExt;
        let system = LANGUAGES.get().and_then(|(_, system)| system.clone());
        let err = std::env::current_exe().map(|exe| restart_command(exe, std::env::args_os(), system.as_deref()).exec());
        meditate_core::log("restart", &format!("failed: {err:?}"));
    }
    code
}

/// Set by `restart`: `main` starts the app again once it has quit.
pub(crate) static RESTART: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Meditate started again: plainly (a D-Bus activated start would wait
/// for an activation that never comes), with the system's own LANGUAGE
/// (`system`), so the language picked now applies, System too.
fn restart_command(exe: std::path::PathBuf, args: impl Iterator<Item = std::ffi::OsString>, system: Option<&std::ffi::OsStr>) -> std::process::Command {
    let mut command = std::process::Command::new(exe);
    command.args(args.skip(1).filter(|a| a != "--gapplication-service"));
    match system {
        Some(language) => command.env("LANGUAGE", language),
        None => command.env_remove("LANGUAGE"),
    };
    command
}

/// Quit as Ctrl+Q does (pending deletes are saved) and start again, as
/// for a new language. Preferences can't restart during a session or a
/// data job (the window is grey then), so nothing refuses the close.
pub fn restart(app: &application::MeditateApplication) {
    RESTART.store(true, Ordering::Relaxed);
    app.activate_action("quit", None);
}

/// The language this process started in (`None`: System).
pub fn started_language() -> Option<&'static str> {
    LANGUAGES.get().and_then(|(started, _)| *started)
}

/// The language this process started in, and the system's own LANGUAGE
/// before the pick replaced it (a restart hands that back).
static LANGUAGES: std::sync::OnceLock<(Option<&'static str>, Option<std::ffi::OsString>)> = std::sync::OnceLock::new();

/// On mobile GNOME (Phosh), GTK's default renderer path usually ends up as
/// `GskVulkanRenderer` on lavapipe — software Vulkan — because the Vivante/
/// Mali GPUs on devices like the Librem 5 and PinePhone don't have a real
/// Mesa Vulkan driver, and etnaviv EGL config selection fails. On those
/// devices, forcing Cairo is ~30× faster for first-frame paint than
/// lavapipe. Respects an explicit user-set GSK_RENDERER.
fn select_gsk_renderer() {
    if std::env::var_os("GSK_RENDERER").is_some() { return; }

    let is_phosh = ["XDG_SESSION_DESKTOP", "XDG_CURRENT_DESKTOP"]
        .iter()
        .filter_map(|k| std::env::var(k).ok())
        .any(|v| v.to_ascii_lowercase().contains("phosh"));

    if is_phosh {
        std::env::set_var("GSK_RENDERER", "cairo");
    }
}

/// Put the language picked in Preferences ahead of gettext's lookup.
/// Before any thread starts: it sets an environment variable.
fn apply_language() {
    let choice = meditate_core::startup::language(&data_dir().join("meditate.db"));
    let _ = LANGUAGES.set((choice, std::env::var_os("LANGUAGE")));
    if let Some(code) = choice {
        std::env::set_var("LANGUAGE", code);
    }
}

/// Bind the `meditate` gettext text domain so every `gettext("…")` call
/// at runtime resolves via LC_MESSAGES catalogs. Honours a LOCALEDIR
/// env-var override so dev runs can point at `build/po` without having
/// to reinstall the app. Failures are non-fatal — the app still works
/// untranslated if the catalog dir can't be bound.
fn setup_gettext() {
    use gettextrs::{bind_textdomain_codeset, bindtextdomain, setlocale, textdomain, LocaleCategory};

    // SAFETY: main calls this before gtk::init and before any thread starts,
    // so nothing reads the locale while it changes.
    unsafe { setlocale(LocaleCategory::LcAll, "") };
    let bound = bindtextdomain(config::GETTEXT_DOMAIN, config::locale_dir())
        .map_err(|e| ("bindtextdomain", e))
        .and_then(|_| {
            let _ = bind_textdomain_codeset(config::GETTEXT_DOMAIN, "UTF-8");
            textdomain(config::GETTEXT_DOMAIN).map_err(|e| ("textdomain", e))
        });
    if let Err((step, e)) = bound {
        let msg = format!("{step} failed ({e}); strings will stay in source language.");
        eprintln!("note: {msg}");
        meditate_core::log("gettext", &msg);
    }
}

/// Source-text checks for what can't run on the host (audio, dialogs,
/// translation rules).
#[cfg(test)]
mod test_src {
    use std::sync::OnceLock;

    /// A file of this crate, e.g. `"src/sound.rs"` (a source from `rust_sources`).
    pub fn source(rel: &str) -> String {
        rust_sources().iter().find(|(p, _)| p == rel).map_or_else(
            || std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)).unwrap(),
            |(_, text)| text.clone(),
        )
    }

    /// A file of this crate up to its first test module.
    pub fn production(rel: &str) -> String {
        let src = source(rel);
        src[..src.find("#[cfg(test)]\nmod ").unwrap_or(src.len())].to_string()
    }

    /// From `head` (e.g. `"fn start("`) up to the next top-level `}`.
    pub fn fn_body<'a>(src: &'a str, head: &str) -> &'a str {
        let start = src.find(head).unwrap_or_else(|| panic!("no {head}"));
        let end = src[start..].find("\n}\n").map_or(src.len(), |e| start + e);
        &src[start..end]
    }

    /// A method, from `head` up to its own closing brace.
    pub fn method<'a>(src: &'a str, head: &str) -> &'a str {
        let start = src.find(head).unwrap_or_else(|| panic!("no {head}"));
        &src[start..start + src[start..].find("\n    }\n").unwrap()]
    }

    /// Every `src/**/*.rs` file, sorted: (path like `"src/sound.rs"`, text). Read once.
    pub fn rust_sources() -> &'static [(String, String)] {
        static FILES: OnceLock<Vec<(String, String)>> = OnceLock::new();
        FILES.get_or_init(|| {
            let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
            let mut out = Vec::new();
            let mut dirs = vec![root.join("src")];
            while let Some(dir) = dirs.pop() {
                for path in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
                    if path.is_dir() {
                        dirs.push(path);
                    } else if path.extension().is_some_and(|e| e == "rs") {
                        let rel = path.strip_prefix(root).unwrap().to_string_lossy().into_owned();
                        out.push((rel, std::fs::read_to_string(&path).unwrap()));
                    }
                }
            }
            out.sort();
            out
        })
    }
}

/// GTK lives on the thread that first initialised it, and the tests
/// run on many: every test that needs GTK runs its body here.
#[cfg(test)]
mod gtk_test {
    use std::sync::{mpsc, Mutex, OnceLock};

    type Job = Box<dyn FnOnce() + Send>;
    type Done = mpsc::Sender<std::thread::Result<()>>;

    /// Run the main loop until `done` holds, for at most 10 s; whether it did.
    pub fn pump_until(done: impl Fn() -> bool) -> bool {
        let ctx = gtk::glib::MainContext::default();
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !done() {
            if std::time::Instant::now() >= until {
                return false;
            }
            if !ctx.iteration(false) {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
        true
    }

    /// An app with a seeded in-memory database (sounds and one of the
    /// user's own, patterns and two of the user's own, labels, presets,
    /// one interval bell, two guided files; no audio file is there) and a navigation view in a window that is never shown.
    pub fn chooser_host() -> (crate::application::MeditateApplication, adw::Window, adw::NavigationView) {
        let app = seeded_app();
        let nav = nav_view("Setup");
        let window = adw::Window::builder().content(&nav).build();
        (app, window, nav)
    }

    /// The app of `chooser_host`, with no window.
    pub fn seeded_app() -> crate::application::MeditateApplication {
        use gtk::subclass::prelude::ObjectSubclassIsExt;
        use meditate_core::db::ChartKind;
        let _ = gtk::gio::resources_register_include!("compiled.gresource");
        let app = crate::application::MeditateApplication::new();
        let db = meditate_core::db::Database::open_in_memory().unwrap();
        db.seed_all_non_audio().unwrap();
        db.seed_bundled_bell_sounds(|name| name.to_string()).unwrap();
        db.insert_interval_bell(&meditate_core::db::IntervalBell::new_default()).unwrap();
        for (uuid, name) in [("guided-a", "Body Scan"), ("guided-b", "Breath")] {
            db.insert_guided_file_with_uuid(uuid, name, "/nonexistent/a.ogg", 600, true).unwrap();
        }
        db.insert_bell_sound("My Chime", "/nonexistent/chime.ogg", false, "audio/ogg", meditate_core::db::BellSoundCategory::General).unwrap();
        for name in ["Mine A", "Mine B"] {
            db.insert_vibration_pattern(name, 1000, &[0.3, 0.6], ChartKind::Line, false).unwrap();
        }
        *app.imp().db.lock().unwrap() = Some(db);
        app
    }

    /// A navigation view without transitions, on a first page `title`.
    pub fn nav_view(title: &str) -> adw::NavigationView {
        let nav = adw::NavigationView::builder().animate_transitions(false).build();
        nav.add(&adw::NavigationPage::new(&gtk::Box::new(gtk::Orientation::Vertical, 0), title));
        nav
    }

    /// What `root` shows: its labels' text. A label whose markup fails
    /// shows none, though its source text stays.
    pub fn shown_text(root: &impl gtk::prelude::IsA<gtk::Widget>) -> String {
        use gtk::prelude::*;
        widgets_in(root).into_iter()
            .filter_map(|w| w.downcast::<gtk::Label>().ok())
            .map(|l| l.text().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// `root` and every widget in it.
    pub fn widgets_in(root: &impl gtk::prelude::IsA<gtk::Widget>) -> Vec<gtk::Widget> {
        use gtk::prelude::*;
        let mut widgets = vec![root.clone().upcast::<gtk::Widget>()];
        let mut i = 0;
        while i < widgets.len() {
            let mut child = widgets[i].first_child();
            while let Some(c) = child {
                child = c.next_sibling();
                widgets.push(c);
            }
            i += 1;
        }
        widgets
    }

    /// Run `close`, then every widget in `root` is freed.
    fn assert_freed_after(root: gtk::Widget, close: impl FnOnce()) {
        use gtk::prelude::*;
        let weak: Vec<_> = widgets_in(&root).iter().map(|w| (w.type_().name(), w.downgrade())).collect();
        drop(root);
        close();
        settle();
        let alive: Vec<_> = weak.iter().filter(|(_, w)| w.upgrade().is_some()).map(|(name, _)| *name).collect();
        assert!(alive.is_empty(), "still alive: {alive:?}");
    }

    /// The page `push` put on `nav`, popped again: it and every widget
    /// in it are freed. Nothing runs in between, so a preview `push`
    /// starts still plays as the page goes.
    pub fn assert_freed_when_popped(nav: &adw::NavigationView, push: impl FnOnce()) {
        use gtk::prelude::*;
        push();
        let page = nav.visible_page().expect("a pushed page");
        assert_freed_after(page.upcast(), || {
            nav.pop();
        });
    }

    /// The dialog `open` shows over an anchor row in a window that is
    /// never shown, closed again (Escape): it and every widget in it are freed.
    pub fn assert_dialog_freed(open: impl FnOnce(&adw::ActionRow)) {
        let anchor = adw::ActionRow::new();
        let window = adw::Window::builder().content(&anchor).build();
        assert_dialog_freed_in(window, || open(&anchor));
    }

    /// The same, for the dialog `open` shows in `window`.
    pub fn assert_dialog_freed_in(window: adw::Window, open: impl FnOnce()) {
        use adw::prelude::*;
        open();
        settle();
        let dialog = window.visible_dialog().expect("a dialog");
        assert_freed_after(dialog.clone().upcast(), move || {
            dialog.close();
            // An unshown window keeps the focus it gave the dialog's
            // field, and so the dialog: gone with it, only a cycle stays.
            window.destroy();
        });
    }

    /// Run `f` with the Flatpak's font (Adwaita Sans) at `points`, then
    /// the old font again. A machine without it fails: run with
    /// FONTCONFIG_FILE adding the GNOME runtime's fonts (BUILDING.md).
    pub fn with_font(points: &str, f: impl FnOnce()) {
        use gtk::prelude::*;
        let font = format!("Adwaita Sans {points}");
        // A fallback font is narrower: the tests would pass falsely.
        let found = gtk::Label::new(None).pango_context()
            .load_font(&gtk::pango::FontDescription::from_string(&font))
            .and_then(|f| f.describe().family().map(|s| s.to_string()));
        assert_eq!(found.as_deref(), Some("Adwaita Sans"), "Adwaita Sans is not installed: see BUILDING.md, Tests and lints");
        let settings = gtk::Settings::default().expect("a display");
        let old = settings.gtk_font_name();
        settings.set_gtk_font_name(Some(&font));
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
        settings.set_gtk_font_name(old.as_deref());
        if let Err(panic) = result { std::panic::resume_unwind(panic); }
    }

    /// `widget` laid out `width` px wide, as in a window of that width
    /// (nothing is shown).
    pub fn lay_out(widget: &impl gtk::prelude::IsA<gtk::Widget>, width: i32) {
        use gtk::prelude::*;
        settle();
        let height = widget.measure(gtk::Orientation::Vertical, width).1.max(400);
        widget.allocate(width, height, -1, None);
    }

    /// Whether `label` shows all its text: not cut with "…" and no
    /// line below its bottom edge.
    pub fn shows_whole(label: &gtk::Label) -> bool {
        use gtk::prelude::*;
        let layout = label.layout();
        let (width, height) = layout.pixel_size();
        !layout.is_ellipsized() && width <= label.width() && height <= label.height()
    }

    /// Where `widget` ends on the right, in `root` (both laid out).
    pub fn right_edge(widget: &impl gtk::prelude::IsA<gtk::Widget>, root: &impl gtk::prelude::IsA<gtk::Widget>) -> f32 {
        use gtk::prelude::*;
        let bounds = widget.compute_bounds(root).expect("laid out");
        bounds.x() + bounds.width()
    }

    pub use crate::preview_button::{PLAY_ICON as PLAY, STOP_ICON as STOP};
    pub const DELETE: &str = "user-trash-symbolic";

    /// A Play button of `id`'s preview, tapped: it plays until stopped
    /// (nothing sounds or vibrates).
    pub fn start_preview(preview: &crate::preview_button::Preview, id: &str) -> gtk::Button {
        use gtk::prelude::*;
        let button = gtk::Button::new();
        crate::preview_button::preview_button_for(&button, id, "Preview".into(), preview, || {
            Ok(crate::preview_button::RevertWhen::After(std::time::Duration::from_secs(60)))
        });
        button.emit_clicked();
        button
    }

    /// A preview whose stop records what `stored` says then (whether
    /// the item about to go is still stored), and those records.
    pub fn recording_preview(stored: impl Fn() -> bool + 'static) -> (crate::preview_button::Preview, std::rc::Rc<std::cell::RefCell<Vec<bool>>>) {
        let records = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen = records.clone();
        (crate::preview_button::Preview::new(move || seen.borrow_mut().push(stored())), records)
    }

    /// A button on the page in view, to show a dialog over.
    pub fn page_anchor(nav: &adw::NavigationView) -> gtk::Button {
        use adw::prelude::*;
        let anchor = gtk::Button::new();
        nav.visible_page().expect("a page").set_child(Some(&anchor));
        anchor
    }

    /// The button with `icon` on the row titled `title` of the page in view.
    pub fn row_button(nav: &adw::NavigationView, title: &str, icon: &str) -> gtk::Button {
        use gtk::prelude::*;
        widgets_in(&row(nav, title)).into_iter()
            .find_map(|w| w.downcast::<gtk::Button>().ok().filter(|b| b.icon_name().as_deref() == Some(icon)))
            .unwrap_or_else(|| panic!("no {icon} on {title:?}"))
    }

    /// The row titled `title` on the page in view.
    pub fn row(nav: &adw::NavigationView, title: &str) -> adw::ActionRow {
        use gtk::prelude::*;
        row_in(&nav.visible_page().expect("a page"), title).downcast().expect("an action row")
    }

    /// The row titled `title` in `root`.
    pub fn row_in(root: &impl gtk::prelude::IsA<gtk::Widget>, title: &str) -> adw::PreferencesRow {
        use adw::prelude::*;
        widgets_in(root).into_iter()
            .find_map(|w| w.downcast::<adw::PreferencesRow>().ok().filter(|r| r.title() == title))
            .unwrap_or_else(|| panic!("no row {title:?}"))
    }

    /// A main window that is never shown, on its Log, of the seeded and
    /// started app (`seeded_app`, `start`).
    pub fn log_host() -> (crate::application::MeditateApplication, crate::window::MeditateWindow) {
        use gtk::subclass::prelude::ObjectSubclassIsExt;
        let app = seeded_app();
        start(&app);
        let window = crate::window::MeditateWindow::new(&app);
        window.imp().view_stack.set_visible_child_name("log");
        (app, window)
    }

    /// `app` started (its `startup` run, keeping its seeded database) as an
    /// instance of its own, beside a Meditate that may be running, and
    /// made the running app: its windows are then the app's, so
    /// `data_changed` and messages with no page of their own reach them.
    pub fn start(app: &crate::application::MeditateApplication) {
        use gtk::gio::prelude::*;
        use gtk::subclass::prelude::ObjectSubclassIsExt;
        assert!(app.imp().db.lock().unwrap().is_some(), "seed first: startup keeps a database it has");
        // One name each: every app of the test run is on the session bus.
        static STARTED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = STARTED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        app.set_application_id(Some(&format!("{}.Test{n}", crate::config::APP_ID)));
        app.set_flags(app.flags() | gtk::gio::ApplicationFlags::NON_UNIQUE);
        app.register(None::<&gtk::gio::Cancellable>).expect("registered");
        app.set_default();
    }

    /// Run `body` with `app`'s database gone, then put it back.
    pub fn without_db<R>(app: &crate::application::MeditateApplication, body: impl FnOnce() -> R) -> R {
        use gtk::subclass::prelude::ObjectSubclassIsExt;
        let db = app.imp().db.lock().unwrap().take();
        let r = body();
        *app.imp().db.lock().unwrap() = db;
        r
    }

    /// Timer at 25 min, Stopwatch `stopwatch`, and a starred preset
    /// "Twenty-five" of that setup.
    pub fn seed_twenty_five(db: &meditate_core::db::Database, stopwatch: bool) {
        use meditate_core::SessionMode;
        meditate_core::settings_keys::set_timer_session_secs(db, 1500).unwrap();
        db.set_setting(meditate_core::settings_keys::stopwatch_key_for_mode(SessionMode::Timer), meditate_core::format_bool(stopwatch)).unwrap();
        let setup = meditate_core::preset_config::current_setup(db, SessionMode::Timer).unwrap();
        db.insert_preset_with_uuid("p-25", "Twenty-five", SessionMode::Timer, true, &setup.to_json()).unwrap();
    }

    type Host = (crate::application::MeditateApplication, crate::window::MeditateWindow, crate::timer::TimerView);

    /// The main window of the seeded and started app (`seeded_app`,
    /// `start`), never shown, on Setup (`seed_twenty_five`, no Stopwatch),
    /// then `seed`, then Setup read once.
    pub fn timer_host_with(seed: impl FnOnce(&meditate_core::db::Database)) -> Host {
        use gtk::subclass::prelude::ObjectSubclassIsExt;
        let app = seeded_app();
        app.with_db(|db| {
            seed_twenty_five(db, false);
            seed(db);
        }).unwrap();
        start(&app);
        let window = crate::window::MeditateWindow::new(&app);
        let view = window.timer_view();
        view.imp().load_setup();
        (app, window, view)
    }

    pub fn timer_host() -> Host {
        timer_host_with(|_| {})
    }

    /// `timer_host` with a Timer started and `secs` in.
    pub fn started_timer(secs: u64) -> Host {
        use gtk::subclass::prelude::ObjectSubclassIsExt;
        let host = timer_host();
        host.2.imp().on_start();
        assert_eq!(host.2.imp().ui_state(), meditate_core::session::UiState::Running);
        host.2.imp().advance(std::time::Duration::from_secs(secs));
        host
    }

    /// The setting `key` stored as `value`.
    pub fn set(app: &crate::application::MeditateApplication, key: &str, value: &str) {
        app.with_db(|db| db.set_setting(key, value)).unwrap().unwrap();
    }

    /// The setting `key` as stored; `None` when never set.
    pub fn setting(app: &crate::application::MeditateApplication, key: &str) -> Option<String> {
        Some(app.with_db(|db| db.get_setting(key, "")).unwrap().unwrap()).filter(|v| !v.is_empty())
    }

    /// The Starting bell on, at `percent`.
    pub fn starting_bell(db: &meditate_core::db::Database, percent: f64) {
        let edit = meditate_core::bells::SlotEdit { on: Some(true), volume: Some(meditate_core::bell_volume::BellVolume::from_percent(percent)), ..Default::default() };
        meditate_core::bells::edit_slot_bell(db, meditate_core::bell_volume::BellSlot::Starting, &edit).unwrap();
    }

    /// The running page, while a session has one.
    pub fn running(window: &crate::window::MeditateWindow) -> Option<adw::NavigationPage> {
        use gtk::subclass::prelude::ObjectSubclassIsExt;
        window.imp().nav_view.find_page("running")
    }

    /// Whether the page in view shows the plain toast `text`.
    pub fn says(window: &crate::window::MeditateWindow, text: &str) -> bool {
        crate::db::shows_toast(&window.overlay_in_view(), text)
    }

    /// Whether `media` is set to `percent`'s bell level.
    pub fn plays_at(media: &gtk::MediaFile, percent: f64) -> bool {
        use gtk::prelude::MediaStreamExt;
        (media.volume() - meditate_core::bell_volume::BellVolume::from_percent(percent).relative_gain()).abs() < 1e-9
    }

    /// The seeded sound named `name`; with `None`, a bundled bell (not
    /// a breath sound, which is made at a cue).
    pub fn bell_sound(app: &crate::application::MeditateApplication, name: Option<&str>) -> meditate_core::db::BellSound {
        app.with_db(|db| db.list_bell_sounds().unwrap()).unwrap().into_iter()
            .find(|s| name.map_or(s.is_bundled && s.category == meditate_core::db::BellSoundCategory::General, |n| s.name == n)).expect("seeded")
    }

    /// Where "My Chime", the seeded custom bell, keeps its audio.
    pub fn my_chime_file(app: &crate::application::MeditateApplication) -> std::path::PathBuf {
        match meditate_core::audio_files::bell_sound_file(&bell_sound(app, Some("My Chime")), &crate::sync_runner::local_sounds_dir(), crate::db::bundled_bell_resource) {
            Some(meditate_core::audio_files::BellSoundFile::Local(path)) => path,
            _ => panic!("a custom bell's file"),
        }
    }

    /// `bytes` written to `path`, its folders made.
    pub fn write_file(path: &std::path::Path, bytes: &[u8]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    /// A silent WAV of `secs`.
    pub fn silent_wav(secs: u32) -> Vec<u8> {
        use meditate_core::lead_in::{wav, RATE};
        wav(&vec![0; (RATE * secs) as usize], RATE, 2)
    }

    /// A silent track of `secs` in the test data folder, picked on
    /// `view`'s Setup as an opened guided file named `name`.
    pub fn pick_silent_track(view: &crate::timer::TimerView, name: &str, secs: u32) {
        use gtk::subclass::prelude::ObjectSubclassIsExt;
        let path = crate::data_dir().join(format!("{name}.wav"));
        write_file(&path, &silent_wav(secs));
        view.imp().select_local_pick(crate::guided::GuidedPick::from_open_file(name.into(), path.to_string_lossy().into_owned(), secs));
    }


    /// Session `id` as stored.
    pub fn stored(app: &crate::application::MeditateApplication, id: i64) -> meditate_core::db::Session {
        app.with_db(|db| meditate_core::db::list_sessions_from_db(db).unwrap()).unwrap()
            .into_iter().find(|(i, _)| *i == id).expect("stored").1
    }

    /// How many sessions are stored.
    pub fn stored_count(app: &crate::application::MeditateApplication) -> usize {
        app.with_db(|db| meditate_core::db::list_sessions_from_db(db).unwrap().len()).unwrap()
    }

    /// Click `dialog`'s `response` button (one response, then it closes).
    pub fn answer(dialog: &adw::AlertDialog, response: &str) {
        use adw::prelude::*;
        button_in(dialog, &dialog.response_label(response)).emit_clicked();
        settle();
    }

    /// A Timer session stored at `start` (local time, no offset); its id.
    pub fn add_session(app: &crate::application::MeditateApplication, start: &str, secs: u32, note: Option<&str>, label_id: Option<i64>) -> i64 {
        use meditate_core::db::{Session, SessionMode, SessionUuid};
        app.with_db(|db| db.insert_session(&Session {
            start_iso: start.into(),
            duration_secs: secs,
            label_id,
            notes: note.map(Into::into),
            mode: SessionMode::Timer,
            uuid: SessionUuid::new(""),
            guided_file_uuid: None,
            guided_file_name: None,
        })).unwrap().unwrap()
    }

    /// Session `id`'s edit dialog from the Log, with `note` typed in, saved.
    pub fn save_note(window: &crate::window::MeditateWindow, id: i64, note: &str) {
        use adw::prelude::*;
        use gtk::subclass::prelude::ObjectSubclassIsExt;
        window.log_view().imp().show_edit_dialog(id);
        let dialog = window.visible_dialog().expect("the editor");
        let view = widgets_in(&dialog).into_iter().find_map(|w| w.downcast::<gtk::TextView>().ok()).unwrap();
        view.buffer().set_text(note);
        button_in(&dialog, "_Save").emit_clicked();
        settle();
    }

    /// The button labelled `label` (mnemonic included) in `root`.
    pub fn button_in(root: &impl gtk::prelude::IsA<gtk::Widget>, label: &str) -> gtk::Button {
        use gtk::prelude::*;
        widgets_in(root).into_iter()
            .find_map(|w| w.downcast::<gtk::Button>().ok().filter(|b| b.label().as_deref() == Some(label)))
            .unwrap_or_else(|| panic!("no button {label:?}"))
    }

    /// Answer the dialog in view with `response`, running what is pending
    /// before and after.
    pub fn respond(window: &adw::Window, response: &str) {
        settle();
        respond_now(window, response);
        settle();
    }

    /// Answer the dialog in view with `response` (its button clicked),
    /// running nothing else.
    pub fn respond_now(window: &adw::Window, response: &str) {
        use adw::prelude::*;
        let dialog = window.visible_dialog().and_downcast::<adw::AlertDialog>().expect("an alert");
        button_in(&dialog, &dialog.response_label(response)).emit_clicked();
    }

    /// In the list in view: Play on `title`, then Delete it, with nothing
    /// run in between (a missing file's preview would end by itself).
    /// The button that showed Stop.
    pub fn delete_while_previewing(window: &adw::Window, nav: &adw::NavigationView, title: &str) -> gtk::Button {
        use gtk::prelude::*;
        row_button(nav, title, PLAY).emit_clicked();
        let playing = row_button(nav, title, STOP);
        row_button(nav, title, DELETE).emit_clicked();
        respond_now(window, "delete");
        playing
    }

    /// Run the main loop until nothing is pending.
    pub fn settle() {
        while gtk::glib::MainContext::default().iteration(false) {}
    }

    /// Run `body` on the one GTK thread (libadwaita initialised) and
    /// pass on its panic.
    pub fn run(body: impl FnOnce() + Send + 'static) {
        static GTK: OnceLock<Mutex<mpsc::Sender<(Job, Done)>>> = OnceLock::new();
        let jobs = GTK.get_or_init(|| {
            let (tx, rx) = mpsc::channel::<(Job, Done)>();
            std::thread::spawn(move || {
                adw::init().expect("needs a display");
                // The desktop's 12 h setting must not reach the tests.
                crate::format::use_24_hours();
                for (job, done) in rx {
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
                    // No session, window, bell in a slot nor file reaches the next test.
                    for window in gtk::Window::list_toplevels().into_iter().filter_map(|w| gtk::prelude::Cast::downcast::<gtk::Window>(w).ok()) {
                        if let Some(main) = gtk::prelude::Cast::downcast_ref::<crate::window::MeditateWindow>(&window) {
                            gtk::subclass::prelude::ObjectSubclassIsExt::imp(&main.timer_view()).end_session();
                        }
                        gtk::prelude::GtkWindowExt::destroy(&window);
                    }
                    crate::sound::stop_all();
                    let _ = std::fs::remove_dir_all(crate::data_dir());
                    // No test's started app (`start`) is the next one's.
                    // SAFETY: gio's documented way to unset the default; no safe binding exists.
                    unsafe { gtk::gio::ffi::g_application_set_default(std::ptr::null_mut()) };
                    let _ = done.send(result);
                }
            });
            Mutex::new(tx)
        });
        let (done, result) = mpsc::channel();
        jobs.lock().unwrap().send((Box::new(body), done)).unwrap();
        if let Err(panic) = result.recv().unwrap() {
            std::panic::resume_unwind(panic);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_restart_starts_plainly() {
        let args = ["/app/bin/meditate", "--gapplication-service", "--verbose"].map(std::ffi::OsString::from);
        let command = super::restart_command("/app/bin/meditate".into(), args.into_iter(), None);
        assert_eq!(command.get_args().collect::<Vec<_>>(), ["--verbose"]);
    }

    #[test]
    fn a_restart_hands_back_the_system_language() {
        let language = |system: Option<&str>| {
            let command = super::restart_command("meditate".into(), std::iter::empty(), system.map(std::ffi::OsStr::new));
            command.get_envs().find(|(key, _)| *key == "LANGUAGE").map(|(_, value)| value.map(|v| v.to_str().unwrap().to_string()))
        };
        assert_eq!(language(Some("de_DE:en")), Some(Some("de_DE:en".to_string())), "not the pick it ran with");
        assert_eq!(language(None), Some(None), "no LANGUAGE stays none");
    }

    /// A name with "&" or "<" shows in every chooser (#555).
    #[test]
    fn every_chooser_shows_names_as_written() {
        crate::gtk_test::run(|| {
            use meditate_core::db::{BellSoundCategory, ChartKind, IntervalBell, SessionMode};
            use meditate_core::preset_config::PresetConfig;
            let (app, _window, nav) = crate::gtk_test::chooser_host();
            app.with_db(|db| {
                db.insert_guided_file_with_uuid("guided-rt", "Rain & Thunder", "/nonexistent/r.ogg", 600, true).unwrap();
                db.insert_bell_sound_with_uuid("sound-rt", "Rain & Thunder", "/nonexistent/r.ogg", false, "audio/ogg", BellSoundCategory::General).unwrap();
                db.insert_vibration_pattern("Pulse <2>", 1000, &[0.3, 0.6], ChartKind::Line, false).unwrap();
                let label = db.insert_label("Work & Study").unwrap();
                let mut config = PresetConfig::default();
                config.label.enabled = true;
                config.label.uuid = Some(label.uuid);
                db.insert_preset("Calm & Quiet", SessionMode::Timer, &config.to_json()).unwrap();
                db.insert_interval_bell(&IntervalBell { sound_uuid: "sound-rt".into(), ..IntervalBell::new_default() }).unwrap();
            }).unwrap();
            let timer: crate::timer::TimerView = gtk::glib::Object::new();
            // The chooser `push` opened shows `names`, then closes.
            let shows = |chooser: &str, names: &[&str], push: &dyn Fn()| {
                push();
                let shown = crate::gtk_test::shown_text(&nav.visible_page().unwrap());
                for name in names {
                    assert!(shown.contains(name), "{chooser}: {name:?} not shown in {shown:?}");
                }
                nav.pop();
            };
            shows("guided", &["Rain & Thunder"], &|| crate::guided::push_guided_files_chooser(&nav, &app, || {}));
            shows("sounds", &["Rain & Thunder"], &|| crate::sounds::push_sounds_chooser(&nav, &app, None, None, Default::default(), |_| {}));
            shows("labels", &["Work & Study"], &|| crate::labels::push_labels_chooser(&nav, &app, None, |_| {}));
            shows("patterns", &["Pulse <2>"], &|| crate::vibrations::push_vibrations_chooser(&nav, &app, None, |_| {}));
            shows("presets", &["Calm & Quiet", "Work & Study"], &|| crate::presets::push_presets_chooser(&nav, &app, SessionMode::Timer, crate::presets::ChooserMode::Manage));
            shows("bells", &["Rain & Thunder"], &|| { crate::bells::push_bells_page(&nav, &app, &timer.build_start_bar(), || {}); });
        });
    }
}

