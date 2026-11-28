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
use std::cell::RefCell;
use std::rc::Rc;

/// Shared rebuilder slot used by the chooser pages (presets, labels,
/// sounds, vibrations, bells, guided): a closure that drains and
/// rebuilds the row list. Wrapped in Rc<RefCell<Option<…>>> so the
/// closure can capture an Rc clone of itself for callbacks that
/// need to re-trigger after a mutation (e.g. the Save handler in a
/// row's edit dialog rebuilds the list once the DB write lands).
/// Single alias keeps the chooser code from drowning in a 5-deep
/// nested generic at every function signature.
pub(crate) type Rebuilder = Rc<RefCell<Option<Box<dyn Fn()>>>>;
/// A page's `Rebuilder` held without keeping the page alive.
pub(crate) type WeakRebuilder = std::rc::Weak<RefCell<Option<Box<dyn Fn()>>>>;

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
