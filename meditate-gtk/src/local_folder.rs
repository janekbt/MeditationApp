//! Guided → Local Folder (GitHub #4): a folder the user manages
//! outside the app, played in place. Core decides what the rows are
//! and runs the refresh (`meditate_core::local_folder`); this module
//! walks the folder and reads lengths on worker threads, and draws
//! the pages.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;

use adw::prelude::*;
use meditate_core::db::{FolderScan, LocalGuidedFile};
use meditate_core::local_folder::{self as lf, FolderRow, ListSort, LocalFolderJob, Read, ScanReport};

use crate::application::MeditateApplication;
use crate::guided::GuidedPick;
use crate::i18n::{gettext, ngettext};

thread_local! {
    /// Called after every scan or length read; a listener returns
    /// false once its widget is gone and is then dropped.
    static LISTENERS: RefCell<Vec<Box<dyn Fn() -> bool>>> = RefCell::new(Vec::new());
    static JOB: RefCell<LocalFolderJob> = RefCell::new(LocalFolderJob::default());
    /// The read loop runs.
    static READING: Cell<bool> = const { Cell::new(false) };
    /// A rebuild after length reads is due.
    static PENDING: Cell<bool> = const { Cell::new(false) };
}

fn busy() -> bool {
    JOB.with(|j| j.borrow().busy())
}

/// Run `f` after every scan or length read while it returns true.
pub fn on_change(f: impl Fn() -> bool + 'static) {
    LISTENERS.with(|l| l.borrow_mut().push(Box::new(f)));
}

fn notify() {
    // Nothing to settle while it runs: no lock on the database then.
    let app = MeditateApplication::get().filter(|_| !busy());
    match app.and_then(|app| app.with_db(|db| JOB.with(|j| j.borrow_mut().settle(db)))).flatten() {
        Some(ScanReport::Refreshed) => {
            crate::db::show_in_view(gettext("Folder refreshed"));
        }
        Some(ScanReport::Unreachable) => {
            crate::db::show_failure_in_view(gettext("Folder not reachable. Check that it still exists, or choose it again."));
        }
        Some(ScanReport::Unreadable { files, folders }) => {
            crate::db::show_failure_in_view(unreadable_text(files, folders));
        }
        None => {}
    }
    let listeners = LISTENERS.with(|l| std::mem::take(&mut *l.borrow_mut()));
    let kept: Vec<_> = listeners.into_iter().filter(|f| f()).collect();
    LISTENERS.with(|l| {
        let mut l = l.borrow_mut();
        let added = std::mem::take(&mut *l);
        *l = kept;
        l.extend(added);
    });
}

/// After a length read: the pages are rebuilt at most once a second
/// while lengths come in, and at once when the reading ended (`done`).
fn lengths_changed(done: bool) {
    if done {
        return notify();
    }
    if !PENDING.with(|p| p.replace(true)) {
        glib::timeout_add_local_once(std::time::Duration::from_secs(1), || {
            PENDING.with(|p| p.set(false));
            notify();
        });
    }
}

/// A Local Folder write. These write no event, so they start no sync;
/// a failure says so.
pub fn save<T, E: std::fmt::Debug + 'static>(app: &MeditateApplication, f: impl FnOnce(&meditate_core::Database) -> Result<T, E>) -> Option<T> {
    let result = app.with_db(f);
    if !crate::db::write_ok_in_view("local_folder.save", &result, crate::db::Failed::Save) {
        JOB.with(|j| j.borrow_mut().write_failed());
    }
    result.and_then(Result::ok)
}

/// Once when the app starts: a refresh that didn't end is walked
/// again (core's rule).
pub fn at_start(app: &MeditateApplication) {
    if app.with_db(meditate_core::local_folder::walk_at_start) == Some(true) {
        scan(app, false);
    }
}

/// What a Local Folder file that is gone says.
pub fn file_not_found_text() -> String {
    gettext("File not found in the local folder. Refresh to look for it again.")
}

/// "File not found in the local folder" with Refresh, which walks the
/// folder as the page's refresh button does.
pub fn show_file_missing(app: &MeditateApplication) {
    let toast = crate::db::button_toast(file_not_found_text(), &gettext("Refresh"));
    toast.set_timeout(crate::db::FAILURE_SECS);
    let app = app.clone();
    toast.connect_button_clicked(move |_| scan(&app, true));
    crate::db::post_in_view(Some("file-missing"), toast);
}

pub fn chosen_folder(app: &MeditateApplication) -> Option<String> {
    app.with_db(meditate_core::db::local_folder_from_db)
        .and_then(Result::ok)
        .flatten()
}

fn files_of(app: &MeditateApplication, root: &str) -> Vec<LocalGuidedFile> {
    app.with_db(|db| meditate_core::db::list_local_files_from_db(db, root))
        .and_then(Result::ok)
        .unwrap_or_default()
}

/// Walk the chosen folder on a worker thread, bring the table in
/// line, then read the lengths still missing. `tapped`: the user
/// asked, so the end says how it went and failed files are tried again.
pub fn scan(app: &MeditateApplication, tapped: bool) {
    let Some(root) = chosen_folder(app) else { return };
    // The refresh is marked open first ("Save failed": nothing begins).
    if save(app, |db| JOB.with(|j| j.borrow_mut().start_walk(db, &root, tapped))) != Some(true) {
        return;
    }
    notify();
    let app = app.clone();
    glib::MainContext::default().spawn_local(async move {
        let walked = gtk::gio::spawn_blocking(move || {
            meditate_core::db::walk_folder(Path::new(&root))
        })
        .await;
        let walk = walked.ok().and_then(Result::ok).unwrap_or(FolderScan::Unreachable);
        // A failed save is not an unreachable folder: it says "Save failed".
        if save(&app, |db| JOB.with(|j| j.borrow_mut().walk_finished(db, &walk))) == Some(true) {
            // Another folder chosen during the walk, or a tap: walk again.
            scan(&app, false);
        }
        notify();
        read_lengths(&app);
    });
}

fn read_lengths(app: &MeditateApplication) {
    if READING.with(|r| r.replace(true)) {
        return;
    }
    let app = app.clone();
    glib::MainContext::default().spawn_local(async move {
        while let Some(file) = JOB.with(|j| j.borrow_mut().next_read()) {
            let path = Path::new(&file.root).join(&file.rel_path);
            let probed = gtk::gio::spawn_blocking(move || crate::guided::probe_duration_secs(&path)).await;
            let secs = match probed {
                Ok(Ok(secs)) => Some(secs),
                _ => None,
            };
            // Core stores it by its rule; a failed save of one that counts says so.
            if save(&app, |db| JOB.with(|j| j.borrow_mut().finish_read(db, file.id, secs))).is_none() {
                JOB.with(|j| j.borrow_mut().length_done(file.id, Read::Dropped));
            }
            lengths_changed(false);
        }
        READING.with(|r| r.set(false));
        lengths_changed(true);
    });
}

/// The pick for a local file of the chosen folder (core's rule).
pub fn pick_for(app: &MeditateApplication, file: &LocalGuidedFile) -> Option<GuidedPick> {
    GuidedPick::from_local(file, chosen_folder(app).as_deref())
}

fn plays_text(plays: u32) -> String {
    match plays {
        0 => gettext("never played"),
        n => ngettext("played once", "played {n} times", n).replace("{n}", &n.to_string()),
    }
}

fn folders_text(n: u32) -> String {
    ngettext("1 folder", "{n} folders", n).replace("{n}", &n.to_string())
}

fn files_text(n: u32) -> String {
    ngettext("1 file", "{n} files", n).replace("{n}", &n.to_string())
}

fn counts_text(folders: u32, files: u32) -> String {
    let (folders, files) = lf::counts(folders, files);
    folders.map(folders_text).into_iter().chain(files.map(files_text)).collect::<Vec<_>>().join(", ")
}

/// Folder line: "~/Music/Meditations · 41 files".
fn folder_line_text(root: &str, files: &[LocalGuidedFile]) -> String {
    format!("{} · {}", home_relative(root), counts_text(0, lf::folder_line(files)))
}

/// The refresh button's face: its icon, or a spinner with how far
/// the length reading is.
fn refresh_face() -> (gtk::Box, Rc<dyn Fn()>) {
    let face = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let icon = gtk::Image::from_icon_name("view-refresh-symbolic");
    let spinner = adw::Spinner::new();
    let percent = gtk::Label::new(None);
    percent.add_css_class("numeric");
    face.append(&spinner);
    face.append(&percent);
    face.append(&icon);
    let show: Rc<dyn Fn()> = Rc::new(move || {
        let running = busy();
        let shown = JOB.with(|j| j.borrow().percent());
        icon.set_visible(!running);
        spinner.set_visible(running);
        percent.set_visible(shown.is_some());
        if let Some(n) = shown {
            percent.set_label(&gettext("{n}%").replace("{n}", &n.to_string()));
        }
    });
    show();
    (face, show)
}

fn home_relative(root: &str) -> String {
    let home = glib::home_dir();
    match Path::new(root).strip_prefix(&home) {
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => root.to_string(),
    }
}

fn star_button(file: &LocalGuidedFile, app: &MeditateApplication) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name(if file.is_starred { "starred-symbolic" } else { "non-starred-symbolic" })
        .tooltip_text(if file.is_starred { gettext("Unstar") } else { gettext("Star") })
        .valign(gtk::Align::Center)
        .css_classes(["flat"])
        .name("star")
        .build();
    if file.is_starred {
        button.add_css_class("preset-star-on");
    }
    let (id, starred, app) = (file.id, file.is_starred, app.clone());
    button.connect_clicked(move |_| {
        save(&app, |db| db.set_local_file_starred(id, !starred));
        notify();
    });
    button
}

fn file_row(
    file: &LocalGuidedFile,
    with_folder: bool,
    app: &MeditateApplication,
    on_pick: &Rc<dyn Fn(GuidedPick)>,
    nav_view: &adw::NavigationView,
) -> adw::ActionRow {
    let lf::FileParts { folder, secs, plays } = lf::file_parts(file, with_folder);
    let parts: Vec<String> =
        folder.into_iter().chain([crate::guided::format_duration_brief(secs), plays_text(plays)]).collect();
    let row = adw::ActionRow::builder()
        .use_markup(false)
        .title(lf::file_name(&file.rel_path))
        .subtitle(parts.join(" · "))
        .activatable(true)
        .name(format!("file-{}", file.id))
        .build();
    row.add_suffix(&star_button(file, app));
    let (file, app, on_pick, nav_view) = (file.clone(), app.clone(), on_pick.clone(), nav_view.clone());
    row.connect_activated(move |_| {
        // Gone or of another folder since the page was built.
        let Some(pick) = pick_for(&app, &file) else {
            crate::db::show_failure(&nav_view, file_not_found_text());
            return;
        };
        on_pick(pick);
        nav_view.pop_to_tag("main");
    });
    row
}

/// Push the Local Folder page. `on_pick` receives the file the user
/// taps.
pub fn push_page(
    nav_view: &adw::NavigationView,
    app: &MeditateApplication,
    on_pick: Rc<dyn Fn(GuidedPick)>,
) {
    nav_view.push(&build_page(nav_view, app, String::new(), on_pick));
}

fn build_page(
    nav_view: &adw::NavigationView,
    app: &MeditateApplication,
    dir: String,
    on_pick: Rc<dyn Fn(GuidedPick)>,
) -> adw::NavigationPage {
    let top = dir.is_empty();
    let header = adw::HeaderBar::new();
    let (title, parent) = lf::folder_title(&dir);
    if top {
        header.set_title_widget(Some(&adw::WindowTitle::new(&gettext("Local Folder"), "")));
    } else {
        header.set_title_widget(Some(&adw::WindowTitle::new(&title, parent.as_deref().unwrap_or(""))));
    }
    let (face, show_refresh) = refresh_face();
    let refresh = gtk::Button::builder()
        .child(&face)
        .tooltip_text(gettext("Refresh"))
        .build();
    header.pack_end(&refresh);
    let banner = adw::Banner::builder()
        .title(gettext("Folder not reachable"))
        .button_label(gettext("Choose Again"))
        .build();
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.add_top_bar(&banner);
    // Kept across rebuilds so a length read doesn't scroll the list back up.
    let clamp = adw::Clamp::new();
    let scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&clamp)
        .build();
    let parts = Page { toolbar: toolbar.clone(), banner: banner.clone(), scroller, clamp };
    // Its own overlay: "Folder refreshed" and a failed save show here.
    let overlay = adw::ToastOverlay::new();
    overlay.set_child(Some(&toolbar));
    let page = adw::NavigationPage::builder()
        .tag(if top { "local-folder".to_string() } else { format!("local-folder/{dir}") })
        .title(if top { gettext("Local Folder") } else { title })
        .child(&overlay)
        .build();

    let alive = Rc::new(Cell::new(true));
    page.connect_destroy({
        let alive = alive.clone();
        move |_| alive.set(false)
    });

    // Weak: the banner is inside the page.
    banner.connect_button_clicked({
        let (app, page) = (app.clone(), page.downgrade());
        move |_| {
            if let Some(page) = page.upgrade() {
                choose_folder(&page, &app);
            }
        }
    });
    refresh.connect_clicked({
        let app = app.clone();
        move |_| scan(&app, true)
    });

    let fill = {
        let (app, nav_view) = (app.clone(), nav_view.clone());
        move || fill_page(&parts, &app, &nav_view, &dir, &on_pick)
    };
    fill();
    on_change(move || {
        if !alive.get() {
            return false;
        }
        show_refresh();
        fill();
        true
    });
    page
}

fn choose_folder(anchor: &impl IsA<gtk::Widget>, app: &MeditateApplication) {
    let window = anchor.root().and_downcast::<gtk::Window>();
    let dialog = gtk::FileDialog::builder().title(gettext("Choose Folder")).modal(true).build();
    let app = app.clone();
    dialog.select_folder(window.as_ref(), gtk::gio::Cancellable::NONE, move |result| {
        let Ok(folder) = result else { return };
        let Some(path) = folder.path() else { return };
        let root = path.to_string_lossy().to_string();
        if save(&app, |db| db.set_local_folder(&root)).is_none() {
            return;
        }
        JOB.with(|j| j.borrow_mut().folder_chosen());
        notify();
        scan(&app, false);
    });
}

/// The parts of a Local Folder page that a rebuild fills.
struct Page {
    toolbar: adw::ToolbarView,
    banner: adw::Banner,
    scroller: gtk::ScrolledWindow,
    clamp: adw::Clamp,
}

fn fill_page(
    page: &Page,
    app: &MeditateApplication,
    nav_view: &adw::NavigationView,
    dir: &str,
    on_pick: &Rc<dyn Fn(GuidedPick)>,
) {
    let Page { toolbar, banner, scroller, clamp } = page;
    // #212: the rebuild drops the focused row or star, and the focus
    // move scrolls the list; the focus goes back to the same row's widget.
    let refocus = scroller
        .root()
        .and_then(|r| r.focus())
        .filter(|w| w.is_ancestor(clamp))
        .and_then(|w| Some((w.ancestor(adw::ActionRow::static_type())?.widget_name(), w.widget_name())))
        // Only file and folder rows carry a name of their own.
        .filter(|(row, _)| row.starts_with("file-") || row.starts_with("folder-"));
    let Some(root) = chosen_folder(app) else {
        banner.set_revealed(false);
        let button = gtk::Button::builder()
            .label(gettext("Choose Folder"))
            .halign(gtk::Align::Center)
            .css_classes(["pill", "suggested-action"])
            .build();
        let anchor = button.clone();
        let app_for_choose = app.clone();
        button.connect_clicked(move |_| choose_folder(&anchor, &app_for_choose));
        let status = adw::StatusPage::builder()
            .icon_name("folder-symbolic")
            .title(gettext("No Local Folder"))
            .description(gettext(
                "Choose a folder of guided meditations. Meditate plays the files where they are and doesn't copy them. They stay on this device and don't sync.",
            ))
            .child(&button)
            .build();
        toolbar.set_content(Some(&status));
        return;
    };
    banner.set_revealed(JOB.with(|j| j.borrow().unreachable()));
    let files = files_of(app, &root);
    let prefs = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(24)
        .margin_top(24)
        .margin_bottom(24)
        .margin_start(12)
        .margin_end(12)
        .build();
    let show = |prefs: &gtk::Box| {
        // A focus change inside the list scrolls it only while this is on.
        let viewport = scroller.child().and_downcast::<gtk::Viewport>();
        if let Some(v) = &viewport {
            v.set_scroll_to_focus(false);
        }
        clamp.set_child(Some(prefs));
        if let Some(w) = refocus.as_ref().and_then(|(row, focus)| named(&named(prefs.upcast_ref(), row)?, focus)) {
            w.grab_focus();
        }
        if let Some(v) = &viewport {
            v.set_scroll_to_focus(true);
        }
        if toolbar.content().as_ref() != Some(scroller.upcast_ref()) {
            toolbar.set_content(Some(scroller));
        }
    };

    if dir.is_empty() {
        let folder_group = adw::PreferencesGroup::new();
        let folder_row = adw::ActionRow::builder()
            .use_markup(false)
            .title(gettext("Folder"))
            .subtitle(folder_line_text(&root, &files))
            .build();
        let change = gtk::Button::builder()
            .label(gettext("Change"))
            .valign(gtk::Align::Center)
            .build();
        let app_for_change = app.clone();
        change.connect_clicked(move |b| choose_folder(b, &app_for_change));
        folder_row.add_suffix(&change);
        folder_group.add(&folder_row);
        prefs.append(&folder_group);

        let list_on = app
            .with_db(lf::list_view_on_from_db)
            .and_then(Result::ok)
            .unwrap_or(false);
        let toggle = adw::ToggleGroup::builder().css_classes(["round"]).build();
        toggle.add(adw::Toggle::builder().name("folders").label(gettext("Folders")).build());
        toggle.add(adw::Toggle::builder().name("list").label(gettext("List")).build());
        toggle.set_active_name(Some(if list_on { "list" } else { "folders" }));
        let toggle_group = adw::PreferencesGroup::new();
        toggle_group.add(&toggle);
        prefs.append(&toggle_group);
        {
            let app = app.clone();
            toggle.connect_active_name_notify(move |t| {
                let on = t.active_name().as_deref() == Some("list");
                save(&app, |db| lf::set_list_view_on(db, on));
                // Every open page, after the toggle's own signal returns.
                glib::idle_add_local_once(notify);
            });
        }

        if list_on {
            let sorts = ListSort::ORDER;
            let labels = [gettext("Name"), gettext("Length"), gettext("Most played"), gettext("Least played")];
            let sort = app.with_db(lf::list_sort_from_db).and_then(Result::ok).unwrap_or(ListSort::Name);
            let model = gtk::StringList::new(&labels.iter().map(String::as_str).collect::<Vec<_>>());
            let sort_row = adw::ComboRow::builder().title(gettext("Sort by")).model(&model).build();
            sort_row.set_selected(sorts.iter().position(|s| *s == sort).unwrap_or(0) as u32);
            {
                let app = app.clone();
                sort_row.connect_selected_notify(move |row| {
                    let chosen = sorts[(row.selected() as usize).min(sorts.len() - 1)];
                    save(&app, |db| lf::set_list_sort(db, chosen));
                    glib::idle_add_local_once(notify);
                });
            }
            let sort_group = adw::PreferencesGroup::new();
            sort_group.add(&sort_row);
            prefs.append(&sort_group);

            let list_group = adw::PreferencesGroup::new();
            let rows = lf::list_view(&files, sort);
            for file in &rows {
                list_group.add(&file_row(file, true, app, on_pick, nav_view));
            }
            if rows.is_empty() {
                list_group.add(&empty_row());
            }
            prefs.append(&list_group);
            show(&prefs);
            return;
        }
    }

    let group = adw::PreferencesGroup::new();
    let rows = lf::folder_view(&files, dir);
    for row in &rows {
        match row {
            FolderRow::Folder { name, path, folders, files } => {
                let folder_row = adw::ActionRow::builder()
                    .use_markup(false)
                    .title(name.as_str())
                    .subtitle(counts_text(*folders, *files))
                    .activatable(true)
                    .name(format!("folder-{path}"))
                    .build();
                folder_row.add_prefix(&gtk::Image::from_icon_name("folder-symbolic"));
                folder_row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
                let (nav_view, app, path, on_pick) =
                    (nav_view.clone(), app.clone(), path.clone(), on_pick.clone());
                folder_row.connect_activated(move |_| {
                    nav_view.push(&build_page(&nav_view, &app, path.clone(), on_pick.clone()));
                });
                group.add(&folder_row);
            }
            FolderRow::File(file) => group.add(&file_row(file, false, app, on_pick, nav_view)),
        }
    }
    if rows.is_empty() {
        group.add(&empty_row());
    }
    prefs.append(&group);
    show(&prefs);
}

/// The first widget below `root` (itself included) named `name`.
fn named(root: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if root.widget_name() == name {
        return Some(root.clone());
    }
    std::iter::successors(root.first_child(), |c| c.next_sibling()).find_map(|c| named(&c, name))
}

fn empty_row() -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(gettext("No audio files in this folder"))
        .activatable(false)
        .build();
    row.add_css_class("dim-label");
    row
}

/// The end of a scan whose files or subfolders couldn't be read.
fn unreadable_text(files: u32, folders: u32) -> String {
    match (files, folders) {
        (files, 0) => ngettext("{n} file couldn't be read. Check it plays in another app, then refresh.", "{n} files couldn't be read. Check they play in another app, then refresh.", files).replace("{n}", &files.to_string()),
        (0, folders) => {
            ngettext("{n} folder couldn't be read. Check Meditate may open it, then refresh.", "{n} folders couldn't be read. Check Meditate may open them, then refresh.", folders).replace("{n}", &folders.to_string())
        }
        (files, folders) => gettext("{files} and {folders} couldn't be read. Check they open in another app, then refresh.")
            .replace("{files}", &files_text(files))
            .replace("{folders}", &folders_text(folders)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scan_messages_count_folders_and_files() {
        assert_eq!(unreadable_text(2, 0), "2 files couldn't be read. Check they play in another app, then refresh.");
        assert_eq!(unreadable_text(0, 1), "1 folder couldn't be read. Check Meditate may open it, then refresh.");
        assert_eq!(unreadable_text(0, 3), "3 folders couldn't be read. Check Meditate may open them, then refresh.");
        assert_eq!(unreadable_text(2, 1), "2 files and 1 folder couldn't be read. Check they open in another app, then refresh.");
    }

    /// Ten lengths in a row rebuild the open pages once, then once more
    /// when the reading ends.
    #[test]
    fn many_lengths_rebuild_the_page_once_a_second() {
        crate::gtk_test::run(|| {
            let rebuilds = Rc::new(Cell::new(0));
            let counted = rebuilds.clone();
            let live = Rc::new(Cell::new(true));
            let listening = live.clone();
            on_change(move || {
                counted.set(counted.get() + 1);
                listening.get()
            });
            for _ in 0..10 {
                lengths_changed(false);
            }
            assert_eq!(rebuilds.get(), 0, "coalesced");
            crate::gtk_test::pump_until(|| rebuilds.get() == 1);
            assert_eq!(rebuilds.get(), 1);
            lengths_changed(true);
            assert_eq!(rebuilds.get(), 2, "at once when the reading ends");
            live.set(false);
        });
    }

    #[test]
    fn a_closed_local_folder_page_is_freed() {
        crate::gtk_test::run(|| {
            let app = MeditateApplication::new();
            let nav_view = adw::NavigationView::new();
            let page = build_page(&nav_view, &app, "Sleep".into(), Rc::new(|_| {}));
            let weak = page.downgrade();
            drop(page);
            crate::gtk_test::pump_until(|| weak.upgrade().is_none());
            assert!(weak.upgrade().is_none());
        });
    }
}
