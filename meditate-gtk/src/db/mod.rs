//! The Linux app's database: core's `Database`, plus what only Linux
//! needs: `open` with the bundled bells from GResource, the unix-time
//! `Session` shim, and the shared toast path.

use gtk::prelude::*;

use meditate_core::db::{DbError, Result};
pub use meditate_core::Database;

use crate::i18n::gettext;

/// Which message a failed write shows.
#[derive(Clone, Copy)]
pub enum Failed {
    Save,
    Delete,
}

/// `true` when the write landed. Otherwise logs it under `tag` and
/// says the save or delete text (a name clash names the name) on the
/// toast overlay nearest to `anchor`. No database at all counts as a
/// failure.
pub fn write_ok<T, E: std::fmt::Debug + 'static>(
    anchor: &impl gtk::glib::object::IsA<gtk::Widget>,
    tag: &str,
    result: Option<std::result::Result<T, E>>,
    failed: Failed,
) -> bool {
    write_failure(tag, &result, failed).map(|text| show_failure(anchor, text)).is_none()
}

/// Save a switch's `active` on each change with `save`, then `saved`; a
/// failed save is said and springs the switch back to what is stored,
/// `stored` at first.
pub fn save_switch<W: gtk::glib::object::IsA<gtk::Widget>, E: std::fmt::Debug + 'static>(
    switch: &W,
    stored: bool,
    tag: &'static str,
    save: impl Fn(bool) -> Option<std::result::Result<(), E>> + 'static,
    saved: impl Fn() + 'static,
) {
    use gtk::prelude::ObjectExt;
    // What is stored, so a failed save shows it again however often
    // the switch moved meanwhile.
    let stored = std::rc::Rc::new(std::cell::Cell::new(stored));
    switch.connect_notify_local(Some("active"), move |s, _| {
        let on = s.property::<bool>("active");
        // Already stored, the spring-back too: nothing to save.
        if on == stored.get() {
            return;
        }
        if !write_ok(s, tag, save(on), Failed::Save) {
            // On the next turn, as GTK is still in its own toggle.
            let (s, stored) = (s.clone(), stored.clone());
            gtk::glib::idle_add_local_once(move || s.set_property("active", stored.get()));
            return;
        }
        stored.set(on);
        saved();
    });
}

/// `write_ok` for a write with no page at hand: the notice shows in
/// the window's view.
pub fn write_ok_in_view<T, E: std::fmt::Debug + 'static>(
    tag: &str,
    result: &Option<std::result::Result<T, E>>,
    failed: Failed,
) -> bool {
    write_failure(tag, result, failed).map(show_failure_in_view).is_none()
}

/// `None` when the write landed; otherwise logs it and gives its notice.
fn write_failure<T, E: std::fmt::Debug + 'static>(
    tag: &str,
    result: &Option<std::result::Result<T, E>>,
    failed: Failed,
) -> Option<String> {
    let err = match result {
        Some(Ok(_)) => return None,
        Some(Err(e)) => e,
        None => {
            meditate_core::log(tag, "failed: no database");
            return Some(failed_text(failed));
        }
    };
    meditate_core::log(tag, &format!("failed: {err:?}"));
    Some(clash_text(err).unwrap_or_else(|| failed_text(failed)))
}

/// "«X» is already taken. Pick another name." on a name clash.
fn clash_text(err: &dyn std::any::Any) -> Option<String> {
    let name = err.downcast_ref::<DbError>()?.taken_name()?;
    Some(gettext("«{name}» is already taken. Pick another name.").replace("{name}", name))
}

/// What a failed save or delete says.
pub fn failed_text(failed: Failed) -> String {
    match failed {
        Failed::Save => gettext("Couldn't save. Try again in a moment; if it keeps failing, free up storage."),
        Failed::Delete => gettext("Couldn't delete. Try again in a moment; if it keeps failing, free up storage."),
    }
}

/// A toast on `anchor`'s page (see `post_toast`). Only the same
/// message replaces it, so a slider step that fails again doesn't
/// queue, and one failure never hides another.
pub fn show_toast(anchor: &impl gtk::glib::object::IsA<gtk::Widget>, text: impl Into<gtk::glib::GString>) {
    let text = text.into();
    post_toast(anchor, Some(&format!("plain:{text}")), plain_toast(text));
}

/// A failure notice on `anchor`'s page: 6 s, as it also says what to do.
pub fn show_failure(anchor: &impl gtk::glib::object::IsA<gtk::Widget>, text: impl Into<gtk::glib::GString>) {
    let text = text.into();
    post_toast(anchor, Some(&format!("plain:{text}")), failure_toast(text));
}

/// `show_failure` on the page in view.
pub fn show_failure_in_view(text: impl Into<gtk::glib::GString>) -> bool {
    let text = text.into();
    post_in_view(Some(&format!("plain:{text}")), failure_toast(text))
}

/// How long a failure shows: it also says what to do.
pub const FAILURE_SECS: u32 = 6;

fn failure_toast(text: gtk::glib::GString) -> adw::Toast {
    let toast = plain_toast(text);
    toast.set_timeout(FAILURE_SECS);
    toast
}

/// What a failed read says. Rare: the page stays as it was.
pub fn read_failed_text() -> String {
    gettext("Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate.")
}

/// `read`'s value; a failed one (or no database) is logged under `tag`,
/// says `read_failed_text` on the page in view, and gives `None`.
pub fn read_or_say<T, E: std::fmt::Debug>(tag: &str, read: Option<std::result::Result<T, E>>) -> Option<T> {
    match read {
        Some(Ok(value)) => return Some(value),
        Some(Err(e)) => meditate_core::log(tag, &format!("failed: {e:?}")),
        None => meditate_core::log(tag, "failed: no database"),
    }
    show_failure_in_view(read_failed_text());
    None
}

/// `read_or_say`, and on success the list's old `rows` off `group`:
/// a failed read keeps what the list shows.
pub fn read_then_clear<T, E: std::fmt::Debug, W: IsA<gtk::Widget>>(
    tag: &str,
    read: Option<std::result::Result<T, E>>,
    group: &adw::PreferencesGroup,
    rows: &std::cell::RefCell<Vec<W>>,
) -> Option<T> {
    use adw::prelude::PreferencesGroupExt;
    let value = read_or_say(tag, read)?;
    for row in rows.borrow_mut().drain(..) {
        group.remove(&row);
    }
    Some(value)
}

/// A message with no page of its own (a bell error, a background save
/// or scan): on the page in view.
/// False when there is no main window to show it on.
pub fn show_in_view(text: impl Into<gtk::glib::GString>) -> bool {
    let text = text.into();
    post_in_view(Some(&format!("plain:{text}")), plain_toast(text))
}

/// A toast whose title wraps: a plain title is one line,
/// cut with "…" on a narrow window.
pub fn plain_toast(text: impl Into<gtk::glib::GString>) -> adw::Toast {
    // WordChar: a name with no space breaks too, instead of widening the page.
    let label = gtk::Label::builder().label(text.into()).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar)
        // libadwaita sizes the bar's height for the title's natural width,
        // then narrows it to the window: that width must fit a 360 px
        // window, also with Large Text.
        .max_width_chars(20)
        // A little off the pill's round left edge, as a one-line title is.
        .xalign(0.0).margin_start(6).css_classes(["heading"]).build();
    adw::Toast::builder().custom_title(&label).build()
}

/// A toast with a button labelled `button`.
pub fn button_toast(text: impl Into<gtk::glib::GString>, button: &str) -> adw::Toast {
    let toast = plain_toast(text);
    // The title takes its one-line width first: capped, it wraps and
    // leaves the button its room at phone width.
    if let Some(label) = toast.custom_title().and_downcast::<gtk::Label>() {
        label.set_max_width_chars(14);
    }
    toast.set_button_label(Some(button));
    toast
}

/// An editor's header: Cancel, the title, Save. The title wraps between
/// words, as it has about a third of a phone-wide window, and Cancel
/// closes, so there are no window buttons.
pub fn editor_header(cancel: &gtk::Button, title: &str, save: &gtk::Button) -> adw::HeaderBar {
    let title = gtk::Label::builder().label(title).wrap(true)
        .justify(gtk::Justification::Center).css_classes(["title"]).build();
    let header = adw::HeaderBar::builder().title_widget(&title).show_back_button(false)
        .show_start_title_buttons(false).show_end_title_buttons(false).build();
    header.pack_start(cancel);
    header.pack_end(save);
    header
}

/// An Undo offer. `on_untaken` runs when it goes without Undo: timed
/// out, closed, or replaced by a newer offer.
pub fn undo_toast(
    text: impl Into<gtk::glib::GString>,
    on_undo: impl Fn() + 'static,
    on_untaken: impl Fn() + 'static,
) -> adw::Toast {
    let toast = button_toast(text, &gettext("Undo"));
    toast.set_timeout(5);
    let undone = std::rc::Rc::new(std::cell::Cell::new(false));
    let undone_btn = undone.clone();
    toast.connect_button_clicked(move |_| {
        undone_btn.set(true);
        on_undo();
    });
    toast.connect_dismissed(move |_| {
        if !undone.get() { on_untaken(); }
    });
    toast
}

thread_local! {
    // The last toast per slot and overlay. Weak: the overlay owns it, and
    // a popped page must not stay alive through it.
    static LAST: std::cell::RefCell<std::collections::HashMap<String, gtk::glib::WeakRef<adw::Toast>>> = std::cell::RefCell::default();
}

/// Show `toast` on `anchor`'s page, replacing the last toast posted
/// there to the same `slot` (`None` queues). That page shows it also
/// when the user only comes back to it, as when an editor pops. An
/// anchor already gone from the window goes to the page in view.
pub fn post_toast(anchor: &impl gtk::glib::object::IsA<gtk::Widget>, slot: Option<&str>, toast: adw::Toast) {
    let anchor = anchor.as_ref();
    // A popped page keeps its overlay, out of the window. A dialog's own
    // overlay (Preferences has one) sits below the dialog itself.
    let own = anchor.root().filter(|_| in_stack(anchor)).and_then(|_| {
        page_overlay(anchor)
            .or_else(|| first_overlay(&anchor.ancestor(adw::Dialog::static_type())?))
    });
    match own {
        Some(overlay) => show_on(&overlay, slot, toast),
        None => {
            post_in_view(slot, toast);
        }
    }
}

/// The toast overlay of `widget`'s page, looked up when needed: a
/// handler on the page that kept it would keep the page.
pub fn page_overlay(widget: &impl gtk::glib::object::IsA<gtk::Widget>) -> Option<adw::ToastOverlay> {
    widget.as_ref().ancestor(adw::ToastOverlay::static_type()).and_downcast()
}

/// `anchor`'s page is still in its navigation view's stack: shown, or
/// under a page pushed over it (it shows the toast on the way back). A
/// popped page is out of the stack at once but stays in the window for
/// its slide, so a save as it closes goes to the page in view.
pub(crate) fn in_stack(anchor: &gtk::Widget) -> bool {
    let Some(page) = anchor.ancestor(adw::NavigationPage::static_type()) else { return true };
    // A page out of its view altogether is popped too.
    let Some(nav) = page.ancestor(adw::NavigationView::static_type()).and_downcast::<adw::NavigationView>() else { return false };
    nav.navigation_stack().iter::<gtk::glib::Object>().flatten().any(|p| p == *page.upcast_ref::<gtk::glib::Object>())
}

/// `post_toast` for a toast with no page of its own.
pub fn post_in_view(slot: Option<&str>, toast: adw::Toast) -> bool {
    let Some(window) = crate::application::MeditateApplication::get().and_then(|app| app.main_window()) else { return false };
    let slot = slot.map(str::to_owned);
    // Picked once the running handler is done: Start pushes the running
    // page only after its own messages.
    gtk::glib::idle_add_local_once(move || show_on(&window.overlay_in_view(), slot.as_deref(), toast));
    true
}

/// The first toast overlay inside `w`; of a navigation view, only in
/// the page it shows.
pub(crate) fn first_overlay(w: &gtk::Widget) -> Option<adw::ToastOverlay> {
    if let Some(nav) = w.downcast_ref::<adw::NavigationView>() {
        return nav.visible_page().and_then(|p| first_overlay(p.upcast_ref()));
    }
    std::iter::successors(w.first_child(), |c| c.next_sibling())
        .find_map(|c| c.clone().downcast().ok().or_else(|| first_overlay(&c)))
}

/// Whether `overlay` shows the plain toast `text` (`show_toast`).
#[cfg(test)]
pub(crate) fn shows_toast(overlay: &adw::ToastOverlay, text: &str) -> bool {
    shows_slot(overlay, &format!("plain:{text}"))
}

/// Whether `overlay` shows the toast posted in `slot`.
#[cfg(test)]
pub(crate) fn shows_slot(overlay: &adw::ToastOverlay, slot: &str) -> bool {
    // A toast goes up on the next main-loop turn (`post_in_view`).
    crate::gtk_test::settle();
    let key = format!("{:p}/{slot}", overlay.as_ptr());
    LAST.with(|l| l.borrow().get(&key).and_then(|w| w.upgrade()).is_some())
}

fn show_on(overlay: &adw::ToastOverlay, slot: Option<&str>, toast: adw::Toast) {
    let old = slot.and_then(|slot| {
        // Per overlay: the same message on another page is another toast.
        let key = format!("{:p}/{slot}", overlay.as_ptr());
        // Recorded first: the old one's dismiss handler may post a toast
        // of its own, which must not replace this one.
        let old = LAST.with(|l| l.borrow_mut().insert(key.clone(), toast.downgrade()));
        toast.connect_dismissed(move |t| LAST.with(|l| {
            let mut l = l.borrow_mut();
            if l.get(&key).and_then(|w| w.upgrade()).as_ref() == Some(t) { l.remove(&key); }
        }));
        old?.upgrade()
    });
    overlay.add_toast(toast);
    if let Some(old) = old { old.dismiss(); }
}

// ── Models ────────────────────────────────────────────────────────────────────

/// Core types the Linux code imports from `crate::db`.
pub use meditate_core::db::{
    mint_uuid, BellSound, BellSoundCategory, Phase, ChartKind, GuidedFile, IntervalBell, IntervalBellKind, Label, Preset, SessionMode, SignalMode, VibrationPattern,
};

/// Where this build keeps its bundled bells.
const BUNDLED_RESOURCE_DIR: &str = "/io/github/janekbt/Meditate/sounds/";

/// The GResource path of a bundled bell this build ships, by uuid.
/// Bundled audio is always found here, never through the row's
/// stored `file_path` (sync can leave another platform's path there).
pub fn bundled_bell_resource(uuid: &str) -> Option<String> {
    meditate_core::seeds::bundled_bell_file(uuid).map(resource_path)
}

/// A bundled file's GResource path: what the seed stores and playback finds.
pub fn resource_path(file: &str) -> String {
    format!("{BUNDLED_RESOURCE_DIR}{file}")
}

pub use meditate_core::seeds::{BUNDLED_BOWL_UUID, BUNDLED_PATTERN_PULSE_UUID, BUNDLED_WOODBLOCK_UUID};

#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    pub id: i64,
    /// Cross-device id; Undo of a save deletes by it.
    pub uuid: String,
    /// Unix timestamp (seconds since epoch) of when the session started.
    pub start_time: i64,
    pub duration_secs: i64,
    pub mode: SessionMode,
    pub label_id: Option<i64>,
    pub note: Option<String>,
    /// Set on guided meditation rows that played a library-stored
    /// file. None for non-Guided modes and transient one-off plays.
    pub guided_file_uuid: Option<String>,
    /// The played file's title, for the Log card (any guided session).
    pub guided_file_name: Option<String>,
}

/// Parameters for creating or updating a session.
pub struct SessionData {
    pub start_time: i64,
    pub duration_secs: i64,
    pub mode: SessionMode,
    pub label_id: Option<i64>,
    pub note: Option<String>,
    pub guided_file_uuid: Option<String>,
    pub guided_file_name: Option<String>,
}

pub use meditate_core::db::SessionFilter;

// ── Translation: GTK-side ↔ meditate_core::db ─────────────────────────────────

/// Build core's `Session` from this shell's `SessionData`. The
/// scalar→ISO + clamp logic lives on `meditate_core::db::Session`
/// via `from_unix` so the Android shell can share the same canonical
/// translation; this helper is just a thin field-name renamer
/// (`note` → `notes`).
fn session_data_to_core(s: &SessionData) -> meditate_core::db::Session {
    meditate_core::db::Session::from_unix(
        s.start_time,
        s.duration_secs,
        s.label_id,
        s.note.clone(),
        s.mode,
        s.guided_file_uuid.clone().map(meditate_core::db::GuidedFileUuid::new),
        s.guided_file_name.clone(),
    )
}

/// Inverse of `session_data_to_core` for retrievals: takes core's
/// `(id, Session)` shape and produces the GTK-side `Session` with
/// embedded id and i64-unix `start_time`. Reads `start_unix()` off
/// core so the ISO-parse logic is shared with future shells.
fn session_from_core(id: i64, core: &meditate_core::db::Session) -> Session {
    Session {
        id,
        uuid: core.uuid.to_string(),
        start_time: core.start_unix(),
        duration_secs: i64::from(core.duration_secs),
        mode: core.mode,
        label_id: core.label_id,
        note: core.notes.clone(),
        guided_file_uuid: core.guided_file_uuid.as_ref().map(ToString::to_string),
        guided_file_name: core.guided_file_name.clone(),
    }
}

pub fn create_session(db: &Database, data: &SessionData) -> Result<Session> {
    let core = session_data_to_core(data);
    let id = db.insert_session(&core)?;
    Ok(session_from_core(id, &core))
}

/// Save a just-ended session and drop its recovery snapshot in
/// one write, counting the play of its Local Folder file (see
/// core's `insert_session_counting_local_play`).
pub fn save_ended_session(db: &Database, started: &meditate_core::session::Started, secs: u64, note: Option<String>) -> Result<Session> {
    let (id, stored) = started.save(db, secs, note)?;
    Ok(session_from_core(id, &stored))
}

/// One Log read and whether older sessions follow (core's `log_page_from_db`).
pub fn list_sessions(db: &Database, filter: &SessionFilter, limit: u32) -> Result<(Vec<Session>, bool)> {
    let (rows, more) = meditate_core::db::log_page_from_db(db, filter, limit)?;
    Ok((rows.into_iter().map(|(id, c)| session_from_core(id, &c)).collect(), more))
}

pub fn update_session(db: &Database, id: i64, data: &SessionData) -> Result<()> {
    db.update_session(id, &session_data_to_core(data))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A list that reads again and fails keeps its rows (#365); one that
    /// reads keeps none of the old ones.
    #[test]
    fn a_failed_list_read_keeps_the_rows() {
        crate::gtk_test::run(|| {
            use adw::prelude::*;
            let group = adw::PreferencesGroup::new();
            let rows = std::cell::RefCell::new(Vec::new());
            for title in ["Gong", "Bowl"] {
                let row = adw::ActionRow::builder().title(title).build();
                group.add(&row);
                rows.borrow_mut().push(row);
            }
            let failed: Option<std::result::Result<(), &str>> = Some(Err("locked"));
            assert!(super::read_then_clear("test.list", failed, &group, &rows).is_none());
            assert_eq!(rows.borrow().iter().map(|r| r.title().to_string()).collect::<Vec<_>>(), ["Gong", "Bowl"], "kept");
            assert!(rows.borrow().iter().all(|r| r.parent().is_some()), "still shown");
            let read: Option<std::result::Result<u8, &str>> = Some(Ok(3));
            assert_eq!(super::read_then_clear("test.list", read, &group, &rows), Some(3));
            assert!(rows.borrow().is_empty(), "the old rows go");
        });
    }

    /// A list whose read failed showed empty, as if there were nothing
    /// (#365): now it says so and shows no "nothing here" row.
    #[test]
    fn a_failed_list_read_says_so() {
        crate::gtk_test::run(|| {
            use meditate_core::db::SessionMode;
            type Push = fn(&adw::NavigationView, &crate::application::MeditateApplication);
            let lists: [(&str, Push); 5] = [
                ("presets", |nav, app| crate::presets::push_presets_chooser(nav, app, SessionMode::Timer, crate::presets::ChooserMode::Manage)),
                ("sounds", |nav, app| crate::sounds::push_sounds_chooser(nav, app, Some(meditate_core::bell_volume::BellSlot::BoxBreathCue(meditate_core::db::Phase::In)), None, meditate_core::bell_volume::BellVolume::default(), |_| {})),
                ("patterns", |nav, app| crate::vibrations::push_vibrations_chooser(nav, app, None, |_| {})),
                ("labels", |nav, app| crate::labels::push_labels_chooser(nav, app, None, |_| {})),
                ("guided", |nav, app| crate::guided::push_guided_files_chooser(nav, app, || {})),
            ];
            for (name, push) in lists {
                // A window each: the same toast on one overlay shows once.
                let (app, window, _view) = crate::gtk_test::timer_host_with(|_| {});
                let nav = crate::gtk_test::nav_view("Setup");
                crate::gtk_test::without_db(&app, || push(&nav, &app));
                let shown = crate::gtk_test::shown_text(&nav.visible_page().expect("the chooser"));
                assert!(!shown.contains("No guided files imported"), "{name}: {shown}");
                assert!(crate::gtk_test::says(&window, "Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate."), "{name} says so");
                window.destroy();
            }
        });
    }

    /// A save as a page closes toasted on the leaving page; one under a
    /// chooser must still go to that page, and the rest stay as they were.
    #[test]
    fn a_toast_follows_its_page_only_while_the_page_is_open() {
        crate::gtk_test::run(|| {
            let nav = adw::NavigationView::new();
            let row = gtk::Label::new(None);
            let page = |tag: &str, child: &gtk::Widget| adw::NavigationPage::builder().tag(tag).title(tag).child(child).build();
            nav.add(&page("main", gtk::Label::new(None).upcast_ref()));
            let bells = page("bells", row.upcast_ref());
            assert!(in_stack(gtk::Label::new(None).upcast_ref()), "not on a page");
            nav.push(&bells);
            assert!(in_stack(row.upcast_ref()), "shown");
            nav.push(&page("chooser", gtk::Label::new(None).upcast_ref()));
            assert!(in_stack(row.upcast_ref()), "under a chooser");
            nav.pop();
            nav.pop();
            assert!(!in_stack(row.upcast_ref()), "popped");
        });
    }

    /// #52, #191: a failed write must reach the user. `#[must_use]` on
    /// `with_db` catches a bare statement; this catches the rest.
    #[test]
    fn no_write_result_is_dropped() {
        let setting_writes = ["set_setting(", "bell_volume::write(", "set_box_breath_phase(", "edit_box_breath_phase(", "edit_slot_bell(", "settings_keys::set_", "labels::set_", "labels::persist_"];
        let mut found = Vec::new();
        for (path, full) in crate::test_src::rust_sources() {
            let src = full.split("#[cfg(test)]\nmod").next().unwrap();
            for (n, line) in src.lines().enumerate() {
                let dropped = line.contains("let _ =") && (line.contains("with_db") || line.contains("db."));
                // #191: a setting write whose error only reaches the log.
                let logged = line.trim_start().starts_with("if let ") && line.contains("Err(")
                    && setting_writes.iter().any(|w| line.contains(w));
                if dropped || logged {
                    found.push(format!("{path}:{}: {}", n + 1, line.trim()));
                }
            }
        }
        assert!(found.is_empty(), "dropped write results:\n{}", found.join("\n"));
    }

    #[test]
    fn a_core_name_clash_keeps_its_text() {
        // Every write returns core's error; a name clash names the name, not "Save failed".
        use meditate_core::db::DbError as E;
        for err in [
            E::DuplicateLabel("Zen".into()),
            E::DuplicatePreset("Zen".into()),
            E::DuplicateGuidedFile("Zen".into()),
            E::DuplicateVibrationPattern("Zen".into()),
            E::DuplicateBellSound("Zen".into()),
        ] {
            assert!(clash_text(&err).is_some_and(|t| t.contains("Zen")), "{err:?}");
        }
        assert_eq!(clash_text(&E::EmptyName), None);
    }

    /// Every production file under `src/`, cut at its test module.
    fn production_sources() -> Vec<(String, String)> {
        crate::test_src::rust_sources().iter().map(|(path, src)| {
            // The test module ends at the first `}` in column 0;
            // some files keep production code after it.
            let cut = match src.find("#[cfg(test)]\nmod tests {") {
                Some(at) => {
                    let end = src[at..].find("\n}\n").map_or(src.len(), |e| at + e + 3);
                    format!("{}{}", &src[..at], &src[end..])
                }
                None => src.clone(),
            };
            (path.clone(), cut)
        }).collect()
    }

    /// The app opens through core's startup with the bells' GResource paths; core's plain opener skips the seeds.
    #[test]
    fn the_app_opens_its_database_with_the_bundled_bells() {
        let sources = production_sources();
        let callers: Vec<_> = sources.iter()
            .filter(|(_, s)| s.contains("Database::open("))
            .map(|(p, _)| p.clone())
            .collect();
        assert!(callers.is_empty(), "core's opener used directly: {callers:?}");
        assert!(file(&sources, "src/application.rs").contains("open_for_app(&db_path, crate::db::resource_path, true,"));
    }

    /// A toast built or posted past the shared path was cut with "…"
    /// or landed on an overlay a pushed page hid.
    #[test]
    fn every_toast_goes_through_the_shared_path() {
        let sources = production_sources();
        let mut stray = Vec::new();
        for (file, src) in &sources {
            if file == "src/db/mod.rs" { continue; }
            for pat in ["Toast::new(", "Toast::builder(", "add_toast("] {
                if src.contains(pat) { stray.push(format!("{file}: {pat}")); }
            }
        }
        assert_eq!(stray, Vec::<String>::new());
        let db = file(&sources, "src/db/mod.rs");
        // Undo and Refresh share button_toast, which i18n.rs lays out.
        let undo_fn = &db[db.find("pub fn undo_toast(").unwrap()..];
        assert!(undo_fn[..undo_fn.find("\n}\n").unwrap()].contains("button_toast("), "Undo uses it");
        let lf = include_str!("../local_folder.rs");
        let missing = &lf[lf.find("pub fn show_file_missing(").unwrap()..];
        assert!(missing[..missing.find("\n}\n").unwrap()].contains("crate::db::button_toast("), "so does Refresh");
        // The running and Local Folder pages, where a failure also comes
        // while they are in view, have an overlay of their own.
        for name in ["src/window/imp.rs", "src/local_folder.rs"] {
            let src = file(&sources, name);
            assert!(src.contains("let overlay = adw::ToastOverlay::new();\n") && src.contains("overlay.set_child(Some(&toolbar"), "{name}");
            assert!(src.contains(".child(&overlay)"), "{name}: the page shows the overlay");
        }
    }

    /// The root-downcast guard skipped a dialog without a word.
    #[test]
    fn dialogs_open_on_their_anchor() {
        let sources = production_sources();
        let guard: Vec<_> = sources.iter()
            .filter(|(_, src)| [".present(Some(&win))", ".present(Some(&window))"].iter().any(|p| src.contains(p)))
            .map(|(f, _)| f.clone()).collect();
        assert_eq!(guard, Vec::<String>::new());
        let bells = file(&sources, "src/bells.rs");
        assert_eq!(bells.matches("\"Delete Bell?\"").count(), 1, "one delete dialog");
        let edit = &bells[bells.find("fn push_edit_page(").unwrap()..];
        assert!(edit.contains("confirm_and_delete(btn, "), "the edit page uses it too");
    }

    /// "Deleted Body scan with long pa…": a cut name, glued to a word
    /// translators could not move.
    #[test]
    fn no_message_cuts_or_glues_a_name() {
        let sources = production_sources();
        let mut found = Vec::new();
        for (file, src) in &sources {
            for pat in [" ellipsize(", "format!(\"{} {}\", gettext(", "format!(\"{}: {", "format!(\"{} {} ({})\""] {
                if src.contains(pat) { found.push(format!("{file}: {pat}")); }
            }
        }
        assert_eq!(found, Vec::<String>::new());
        assert!(file(&sources, "src/vibrations.rs").contains("gettext(\"'{name}' updated\")"));
        assert!(file(&sources, "src/guided.rs").contains("gettext(\"'{name}' deleted\")"));
    }

    /// A message with no page of its own (the window as anchor) went
    /// under the running page Start pushes next, under a nested page,
    /// or replaced the same text on another page; a lost bell error
    /// never came back.
    #[test]
    fn messages_with_no_page_go_to_the_page_in_view() {
        let sources = production_sources();
        let db = file(&sources, "src/db/mod.rs");
        let post = &db[db.find("pub fn post_toast(").unwrap()..];
        assert!(post.contains("None => {\n            post_in_view(slot, toast);"), "no page of its own");
        assert!(db.contains("idle_add_local_once(move || show_on(&window.overlay_in_view()"), "picked after the handler");
        assert!(db.contains("format!(\"{:p}/{slot}\", overlay.as_ptr())"), "slots per overlay");
        let first = &db[db.find("fn first_overlay(").unwrap()..];
        assert!(first[..first.find("\n}\n").unwrap()].contains("nav.visible_page()"), "only the shown page");
        assert!(file(&sources, "src/window/mod.rs").contains("self.dialogs()"), "every open dialog, top first");
        let timer = file(&sources, "src/timer/imp.rs");
        let start = &timer[timer.find("fn on_start(&self)").unwrap()..];
        assert!(start[..start.find("emit_by_name::<()>(\"timer-started\"").unwrap()].contains("crate::sound::rearm_audio_error_toast();"));
        let log = file(&sources, "src/log/imp.rs");
        let commit = &log[log.find("fn commit_all_pending(").unwrap()..];
        assert!(commit.contains("self.obj().root()") && commit.contains("write_ok(&anchor, \"log.delete\""));
    }

    fn file<'a>(sources: &'a [(String, String)], name: &str) -> &'a str {
        &sources.iter().find(|(f, _)| f == name).unwrap_or_else(|| panic!("{name}")).1
    }
}
