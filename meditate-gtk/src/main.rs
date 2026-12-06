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
use gtk::prelude::*;

pub(crate) use rebuilder::Rebuilder;

fn main() -> glib::ExitCode {
    // Diag comes up first so a panic anywhere below still lands in the log.
    // `glib::user_data_dir()` is a pure XDG lookup and does not require
    // gtk::init, so this is safe before the renderer/gettext setup.
    let data_dir = glib::user_data_dir().join("meditate");
    meditate_core::diag::init(&data_dir);
    meditate_core::log("startup", &format!("meditate {}", config::VERSION));

    // Renderer must be selected before gtk::init runs, otherwise GTK has
    // already picked one and GSK_RENDERER is ignored.
    select_gsk_renderer();

    // gettext must come up before any user-visible string is generated,
    // otherwise lookups fall back to msgid for the whole first frame.
    setup_gettext();

    gio::resources_register_include!("compiled.gresource")
        .expect("Could not register resources");

    let app = application::MeditateApplication::new();
    app.run()
}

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

/// Bind the `meditate` gettext text domain so every `gettext("…")` call
/// at runtime resolves via LC_MESSAGES catalogs. Honours a LOCALEDIR
/// env-var override so dev runs can point at `build/po` without having
/// to reinstall the app. Failures are non-fatal — the app still works
/// untranslated if the catalog dir can't be bound.
fn setup_gettext() {
    use gettextrs::{bind_textdomain_codeset, bindtextdomain, setlocale, textdomain, LocaleCategory};

    setlocale(LocaleCategory::LcAll, "");
    let locale_dir = config::locale_dir();
    if let Err(e) = bindtextdomain(config::GETTEXT_DOMAIN, locale_dir.as_str()) {
        let msg = format!("bindtextdomain failed ({e}); strings will stay in source language.");
        eprintln!("note: {msg}");
        meditate_core::log("gettext", &msg);
        return;
    }
    let _ = bind_textdomain_codeset(config::GETTEXT_DOMAIN, "UTF-8");
    if let Err(e) = textdomain(config::GETTEXT_DOMAIN) {
        let msg = format!("textdomain failed ({e}); strings will stay in source language.");
        eprintln!("note: {msg}");
        meditate_core::log("gettext", &msg);
    }
}

/// Source-text checks for what can't run on the host (audio, dialogs).
#[cfg(test)]
mod source_test {
    pub fn source(rel: &str) -> String {
        std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)).unwrap()
    }

    /// The body of `fn name` in `src`, up to the next top-level item.
    pub fn fn_body<'a>(src: &'a str, name: &str) -> &'a str {
        let start = src.find(&format!("fn {name}(")).unwrap_or_else(|| panic!("no fn {name}"));
        let end = src[start..].find("\n}\n").map_or(src.len(), |e| start + e);
        &src[start..end]
    }
}

/// GTK lives on the thread that first initialised it, and the tests
/// run on many: every test that needs GTK runs its body here.
#[cfg(test)]
mod gtk_test {
    use std::sync::{mpsc, Mutex, OnceLock};

    type Job = Box<dyn FnOnce() + Send>;
    type Done = mpsc::Sender<std::thread::Result<()>>;

    /// Run the main loop until `done` holds, for at most 10 s.
    pub fn pump_until(done: impl Fn() -> bool) {
        let ctx = gtk::glib::MainContext::default();
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !done() && std::time::Instant::now() < until {
            if !ctx.iteration(false) {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
    }

    /// An app with a seeded in-memory database (sounds and one of the
    /// user's own, patterns and two of the user's own, labels, presets,
    /// one interval bell, two guided files; no audio file is there) and a navigation view in a window that is never shown.
    pub fn chooser_host() -> (crate::application::MeditateApplication, adw::Window, adw::NavigationView) {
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
        let nav = nav_view("Setup");
        let window = adw::Window::builder().content(&nav).build();
        (app, window, nav)
    }

    /// A navigation view without transitions, on a first page `title`.
    pub fn nav_view(title: &str) -> adw::NavigationView {
        let nav = adw::NavigationView::builder().animate_transitions(false).build();
        nav.add(&adw::NavigationPage::new(&gtk::Box::new(gtk::Orientation::Vertical, 0), title));
        nav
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
        use adw::prelude::*;
        let anchor = adw::ActionRow::new();
        let window = adw::Window::builder().content(&anchor).build();
        open(&anchor);
        settle();
        let dialog = window.visible_dialog().expect("a dialog");
        assert_freed_after(dialog.clone().upcast(), move || {
            dialog.close();
            // An unshown window keeps the focus it gave the dialog's
            // field, and so the dialog: gone with it, only a cycle stays.
            window.destroy();
        });
    }

    pub use crate::preview_button::{PLAY_ICON as PLAY, STOP_ICON as STOP};
    pub const DELETE: &str = "user-trash-symbolic";

    /// A Play button of `id`'s preview, tapped: it plays until stopped
    /// (nothing sounds or vibrates).
    pub fn start_preview(preview: &crate::preview_button::Preview, id: &str) -> gtk::Button {
        use gtk::prelude::*;
        let button = gtk::Button::new();
        crate::preview_button::preview_button_for(&button, id, "Preview".into(), preview, || {
            crate::preview_button::RevertWhen::After(std::time::Duration::from_secs(60))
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
        use adw::prelude::*;
        widgets_in(&nav.visible_page().expect("a page")).into_iter()
            .find_map(|w| w.downcast::<adw::ActionRow>().ok().filter(|r| r.title() == title))
            .unwrap_or_else(|| panic!("no row {title:?}"))
    }

    /// Answer the dialog in view with `response`, running what is pending
    /// before and after.
    pub fn respond(window: &adw::Window, response: &str) {
        settle();
        respond_now(window, response);
        settle();
    }

    /// Answer the dialog in view with `response`, running nothing.
    pub fn respond_now(window: &adw::Window, response: &str) {
        use adw::prelude::*;
        let dialog = window.visible_dialog().and_downcast::<adw::AlertDialog>().expect("an alert");
        dialog.emit_by_name::<()>("response", &[&response]);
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
                for (job, done) in rx {
                    let _ = done.send(std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)));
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
