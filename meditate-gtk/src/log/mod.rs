mod imp;

use gtk::glib;
use gtk::glib::subclass::prelude::ObjectSubclassIsExt;

glib::wrapper! {
    pub struct LogView(ObjectSubclass<imp::LogView>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl LogView {
    /// Rebuild the session feed, but only when the app-level log flag is
    /// set. Tab switches trigger this on every visibility change; the flag
    /// prevents re-issuing the `list_sessions` query each time.
    pub fn refresh(&self) {
        if self.imp().get_app().is_some_and(|app| app.take_log_dirty()) {
            self.imp().refresh();
        }
    }

    /// Delete the rows still waiting for Undo, for a window close: the
    /// toast's own dismiss then finds no app and would drop them.
    /// False when the delete failed (said, the cards are back).
    pub fn commit_all_pending(&self) -> bool {
        self.imp().commit_all_pending()
    }

    pub fn show_add_dialog(&self) {
        self.imp().show_add_dialog();
    }

    pub fn set_filter_notes_only(&self, value: bool) {
        let imp = self.imp();
        imp.filter.set(meditate_core::db::LogFilter { notes_only: value, ..imp.filter.get() });
        self.reload();
    }

    /// Filter by the label at the dropdown's `index`; true when that
    /// changed the filter (not while the dropdown is rebuilt).
    pub fn pick_filter_label(&self, index: u32) -> bool {
        let imp = self.imp();
        if imp.building_filter.get() {
            return false;
        }
        let mut filter = imp.filter.get();
        if !filter.pick(index, &imp.filter_label_ids.borrow()) {
            return false;
        }
        imp.filter.set(filter);
        self.reload();
        true
    }

    /// A filter change touches no data, so it reads the Log now instead
    /// of marking it; that read also covers a mark a sync left.
    fn reload(&self) {
        if let Some(app) = self.imp().get_app() {
            app.take_log_dirty();
            self.imp().refresh();
        }
    }

    /// Populate the filter popover's label combo with current DB labels.
    pub fn refresh_filter_labels(&self, combo: &adw::ComboRow) {
        self.imp().refresh_filter_labels(combo);
    }
}

#[cfg(test)]
mod tests {
    use crate::gtk_test::{add_session, log_host, settle, shown_text, widgets_in};
    use adw::prelude::*;
    use gtk::subclass::prelude::ObjectSubclassIsExt;
    use meditate_core::db::Refresh;

    /// What the Log's feed shows.
    fn feed(log: &super::LogView) -> String {
        shown_text(&*log.imp().feed_box)
    }

    /// The cards on the feed.
    fn cards(log: &super::LogView) -> Vec<gtk::Widget> {
        widgets_in(&*log.imp().feed_box).into_iter().filter(|w| w.has_css_class("log-card")).collect()
    }

    /// A label `name`; its id.
    fn label(app: &crate::application::MeditateApplication, name: &str) -> i64 {
        app.with_db(|db| db.insert_label(name)).unwrap().unwrap().id
    }

    /// The dropdown row the filter shows `id` at.
    fn row_of(log: &super::LogView, id: i64) -> u32 {
        log.imp().filter_label_ids.borrow().iter().position(|&i| i == id).expect("shown") as u32 + 1
    }

    /// #545: a failed read showed an empty page with "No sessions
    /// yet", as if every session were gone.
    #[test]
    fn a_failed_log_read_keeps_the_rows_and_says_so() {
        crate::gtk_test::run(|| {
            let (app, window) = log_host();
            let log = window.log_view();
            add_session(&app, "2025-06-01T08:00:00", 600, Some("one"), None);
            add_session(&app, "2025-06-02T08:00:00", 600, Some("two"), None);
            log.refresh();
            let shown = cards(&log);
            assert_eq!(shown.len(), 2);
            app.mark_stale(Refresh::LOG);
            crate::gtk_test::without_db(&app, || log.refresh());
            assert_eq!(cards(&log), shown, "the rows stay");
            assert!(crate::gtk_test::says(&window, "Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate."));
            // Try again, as it says: the next show reads.
            assert!(app.take_log_dirty(), "marked to read again");
            window.destroy();
            // A first read that fails: no "No sessions yet".
            let (app, window) = log_host();
            let log = window.log_view();
            app.mark_stale(Refresh::LOG);
            crate::gtk_test::without_db(&app, || log.refresh());
            assert!(!shown_text(&*log.imp().view_stack).contains("No sessions yet"), "not shown as empty");
            window.destroy();
        });
    }

    /// #505: a filter change reads the Log at once; it doesn't mark
    /// the app-wide "data changed" flag, and its read covers a mark a
    /// sync left.
    #[test]
    fn a_filter_change_reloads_without_marking_the_data_stale() {
        crate::gtk_test::run(|| {
            let (app, window) = log_host();
            let log = window.log_view();
            let dawn = label(&app, "Dawn");
            add_session(&app, "2025-06-01T08:00:00", 600, Some("calm"), None);
            add_session(&app, "2025-06-02T08:00:00", 600, None, Some(dawn));
            log.refresh();
            assert!(feed(&log).contains("calm") && feed(&log).contains("No note added"));

            app.take_stats_dirty();
            app.take_setup_dirty();
            app.mark_stale(Refresh::LOG);
            log.set_filter_notes_only(true);
            assert!(feed(&log).contains("calm") && !feed(&log).contains("No note added"), "read at once");
            assert!(!app.take_log_dirty(), "the read covered the mark");
            assert!(!app.take_stats_dirty() && !app.take_setup_dirty(), "no data changed");

            log.set_filter_notes_only(false);
            log.refresh_filter_labels(&window.imp().filter_label_row);
            app.mark_stale(Refresh::LOG);
            assert!(log.pick_filter_label(row_of(&log, dawn)));
            assert!(!feed(&log).contains("calm") && feed(&log).contains("No note added"), "read at once");
            assert!(!app.take_log_dirty(), "the read covered the mark");
            assert!(!app.take_stats_dirty() && !app.take_setup_dirty(), "no data changed");
            window.destroy();
        });
    }

    /// The only test here that needs a display: GTK parses the
    /// stylesheet, so a colour function it can't read fails here
    /// instead of leaving the Log's stripes uncoloured.
    #[test]
    fn the_label_colours_load_relative_to_the_accent() {
        crate::gtk_test::run(|| {
            let css = std::fs::read_to_string(format!("{}/data/style.css", env!("CARGO_MANIFEST_DIR"))).unwrap();
            for n in 0..16 {
                let line = css.lines().find(|l| l.starts_with(&format!("@define-color log_c{n} ")))
                    .unwrap_or_else(|| panic!("log_c{n} not defined"));
                assert!(line.contains("@accent_color"), "{line}");
                for rule in ["log-stripe", "log-label-chip", "log-label-dot"] {
                    assert!(css.contains(&format!(".{rule}.log-c{n} {{")), ".{rule}.log-c{n} missing");
                }
            }
            let errors = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
            let provider = gtk::CssProvider::new();
            let sink = errors.clone();
            provider.connect_parsing_error(move |_, section, err| {
                sink.borrow_mut().push(format!("{section}: {err}"));
            });
            provider.load_from_string(&css);
            assert_eq!(*errors.borrow(), Vec::<String>::new());
        });
    }

    /// A Log in a window that is never shown, with the app and its
    /// labels, "Work & Study" among them.
    fn log_in_window() -> (adw::Window, super::LogView) {
        use gtk::prelude::*;
        use gtk::subclass::prelude::ObjectSubclassIsExt;
        let (app, _, _) = crate::gtk_test::chooser_host();
        let labels = app.with_db(|db| {
            db.insert_label("Work & Study").unwrap();
            meditate_core::db::list_labels_from_db(db).unwrap()
        }).unwrap();
        let log: super::LogView = gtk::glib::Object::new();
        *log.imp().labels.borrow_mut() = labels;
        let window = adw::Window::builder().content(&log).build();
        window.set_application(Some(&app));
        (window, log)
    }

    /// The Add Session dialog is freed when it closes (#554).
    #[test]
    fn the_log_dialog_goes_when_it_closes() {
        crate::gtk_test::run(|| {
            let (window, log) = log_in_window();
            crate::gtk_test::assert_dialog_freed_in(window, || log.show_add_dialog());
        });
    }

    /// A label named with "&", picked in the dialog's own chooser, shows
    /// on its Label row (#555).
    #[test]
    fn the_log_dialog_shows_a_label_as_written() {
        crate::gtk_test::run(|| {
            use adw::prelude::*;
            let (window, log) = log_in_window();
            log.show_add_dialog();
            let dialog = window.visible_dialog().expect("a dialog");
            crate::gtk_test::row_in(&dialog, "Label").downcast::<adw::ExpanderRow>().unwrap().set_enable_expansion(true);
            let selected = crate::gtk_test::row_in(&dialog, "Selected");
            selected.emit_by_name::<()>("activated", &[]);
            let nav = crate::gtk_test::widgets_in(&dialog).into_iter().find_map(|w| w.downcast::<adw::NavigationView>().ok()).unwrap();
            crate::gtk_test::row(&nav, "Work & Study").emit_by_name::<()>("activated", &[]);
            assert_eq!(nav.navigation_stack().n_items(), 1, "the chooser closed");
            assert!(crate::gtk_test::shown_text(&selected).contains("Work & Study"));
            dialog.close();
            window.destroy();
        });
    }

    /// A label created from the edit dialog's chooser only marks the
    /// Log; the dialog's close re-reads the Log it covered.
    #[test]
    fn the_edit_dialog_re_reads_the_log_when_it_closes() {
        crate::gtk_test::run(|| {
            let (app, window) = log_host();
            let log = window.log_view();
            let id = add_session(&app, "2025-06-01T08:00:00", 600, None, None);
            log.refresh();
            log.imp().show_edit_dialog(id);
            let dialog = window.visible_dialog().expect("the editor");
            add_session(&app, "2025-06-02T08:00:00", 600, Some("behind the dialog"), None);
            app.mark_stale(Refresh::LOG);
            assert!(!feed(&log).contains("behind the dialog"));
            dialog.close();
            settle();
            assert!(feed(&log).contains("behind the dialog"));
            window.destroy();
        });
    }

    /// The dropdown came back at "All labels" while still filtering,
    /// and after a rename picked the wrong label. Core's `LogFilter`
    /// holds the rules; this drives the Log's side. The popover's
    /// rebuild on open is the one-line grep below.
    #[test]
    fn the_filter_shows_and_maps_the_labels_it_was_built_from() {
        crate::gtk_test::run(|| {
            let (app, window) = log_host();
            let log = window.log_view();
            let (dawn, dusk) = (label(&app, "Dawn"), label(&app, "Dusk"));
            add_session(&app, "2025-06-01T08:00:00", 600, Some("at dawn"), Some(dawn));
            add_session(&app, "2025-06-02T08:00:00", 600, Some("at dusk"), Some(dusk));
            log.refresh();
            let combo = &*window.imp().filter_label_row;
            log.refresh_filter_labels(combo);
            assert_eq!(combo.selected(), 0, "All labels");

            // The user's pick goes through the window's handler.
            combo.set_selected(row_of(&log, dusk));
            assert!(feed(&log).contains("at dusk") && !feed(&log).contains("at dawn"));
            log.refresh_filter_labels(combo);
            assert_eq!(combo.selected(), row_of(&log, dusk), "a rebuild shows the active filter");
            assert!(feed(&log).contains("at dusk") && !feed(&log).contains("at dawn"), "and keeps it");
            assert!(!log.pick_filter_label(combo.selected()), "the active row again changes nothing");
            combo.set_selected(0);
            assert!(feed(&log).contains("at dusk") && feed(&log).contains("at dawn"), "All labels");
            combo.set_selected(row_of(&log, dusk));

            // A label gone after the dropdown was built: a pick still
            // means the label shown at that row.
            let shown = row_of(&log, dawn);
            let gone = app.with_db(|db| meditate_core::db::list_labels_from_db(db).unwrap()).unwrap()
                .into_iter().find(|l| row_of(&log, l.id) < shown).expect("a label above Dawn").id;
            app.with_db(|db| db.delete_label(gone)).unwrap().unwrap();
            log.refresh();
            combo.set_selected(shown);
            assert!(feed(&log).contains("at dawn") && !feed(&log).contains("at dusk"));
            // Rebuilt over the shifted labels: the filter stays, read once
            // (the dropdown's own selection changes are no pick).
            let shown_cards = cards(&log);
            log.refresh_filter_labels(combo);
            assert_eq!(combo.selected(), row_of(&log, dawn));
            assert!(feed(&log).contains("at dawn") && !feed(&log).contains("at dusk"));
            assert_eq!(cards(&log), shown_cards, "no reload");
            assert!(crate::test_src::production("src/window/imp.rs").contains("popover.connect_show("), "rebuilt each time the filter opens");
            window.destroy();
        });
    }

    /// Android clears a filter whose label is gone; GTK kept filtering
    /// by an id no entry named.
    #[test]
    fn a_deleted_filter_label_clears_the_filter() {
        crate::gtk_test::run(|| {
            let (app, window) = log_host();
            let log = window.log_view();
            let (dawn, dusk) = (label(&app, "Dawn"), label(&app, "Dusk"));
            add_session(&app, "2025-06-01T08:00:00", 600, Some("at dawn"), Some(dawn));
            add_session(&app, "2025-06-02T08:00:00", 600, Some("at dusk"), Some(dusk));
            log.refresh();
            let combo = &*window.imp().filter_label_row;
            log.refresh_filter_labels(combo);
            combo.set_selected(row_of(&log, dusk));
            app.with_db(|db| db.delete_label(dusk)).unwrap().unwrap();

            // A failed read is no deleted label.
            crate::gtk_test::without_db(&app, || log.refresh());
            assert!(log.imp().filter.get().has_active(), "kept");
            assert!(feed(&log).contains("at dusk"), "a failed read keeps the rows (#545)");
            assert!(crate::test_src::production("src/log/imp.rs").contains("read_or_say(\"log.labels\""), "and said (#545)");

            // A sync while the popover is open: the list it shows follows.
            window.imp().log_filter_btn.set_active(true);
            app.data_changed(Refresh::ALL);
            assert!(!log.imp().filter.get().has_active(), "cleared");
            assert!(feed(&log).contains("at dawn") && feed(&log).contains("at dusk"));
            let model = combo.model().and_downcast::<gtk::StringList>().unwrap();
            assert!((0..model.n_items()).all(|i| model.string(i).unwrap() != "Dusk"), "the dropdown follows");
            window.imp().log_filter_btn.set_active(false);
            window.destroy();
        });
    }

    /// A note-only edit moved 07:12:45 to 07:12:00 and synced it.
    #[test]
    fn an_edit_keeps_the_start_seconds() {
        crate::gtk_test::run(|| {
            let (app, window) = log_host();
            let log = window.log_view();
            let id = add_session(&app, "2025-06-01T07:12:45", 600, None, None);
            log.refresh();
            crate::gtk_test::save_note(&window, id, "edited");
            let session = crate::gtk_test::stored(&app, id);
            assert_eq!(session.notes.as_deref(), Some("edited"));
            assert_eq!(&session.start_iso[17..19], "45", "{}", session.start_iso);
            window.destroy();
        });
    }

    /// A save re-reads the rows already loaded and rebuilds only the
    /// changed cards (#334); a rename in the chooser still reloads on close.
    #[test]
    fn a_save_keeps_the_loaded_log() {
        crate::gtk_test::run(|| {
            let (app, window) = log_host();
            let log = window.log_view();
            // Newest first: two pages are the 30 newest, one older is left.
            let ids: Vec<i64> = (1..=31).map(|day| add_session(&app, &format!("2025-05-{day:02}T08:00:00"), 600, None, None)).collect();
            log.refresh();
            log.imp().load_more();
            let before = cards(&log);
            assert_eq!(before.len(), 30, "a page and Load more");

            crate::gtk_test::save_note(&window, ids[30], "edited");
            let after = cards(&log);
            assert_eq!(after.len(), 30, "both pages stay loaded");
            assert_eq!(before.iter().filter(|c| after.contains(c)).count(), 29, "only the edited card is new");
            assert!(feed(&log).contains("edited"));
            assert!(log.imp().load_more_btn.get_visible(), "with Load more as before");
            log.imp().load_more();
            crate::gtk_test::save_note(&window, ids[29], "edited too");
            assert_eq!(cards(&log).len(), 31);
            assert!(!log.imp().load_more_btn.get_visible(), "every session loaded: Load more stays hidden");
            // A re-read that fails after the write keeps the mark: only the
            // read can't fail alone in a test.
            assert!(crate::test_src::production("src/log/imp.rs").contains("(loaded as u32).max(meditate_core::db::LOG_PAGE_SIZE), false) {\n                        app.mark_stale(Refresh::LOG);"));

            // A mark set before the save (a rename in the chooser, a
            // sync) re-reads everything on close.
            app.mark_stale(Refresh::LOG);
            crate::gtk_test::save_note(&window, ids[28], "again");
            let now = cards(&log);
            assert!(before.iter().all(|c| !now.contains(c)), "every card again");

            // Add writes a new row.
            log.show_add_dialog();
            let dialog = window.visible_dialog().expect("the editor");
            crate::gtk_test::row_in(&dialog, "Minutes").downcast::<adw::SpinRow>().unwrap().set_value(10.0);
            crate::gtk_test::button_in(&dialog, "_Add").emit_clicked();
            settle();
            assert_eq!(crate::gtk_test::stored_count(&app), 32);
            window.destroy();
        });
    }

    /// The day headers on the feed.
    fn sections(log: &super::LogView) -> Vec<gtk::Widget> {
        super::imp::children(&log.imp().feed_box).into_iter().filter(|w| !w.has_css_class("log-card")).collect()
    }

    /// Each day as its caption and its cards' notes, in feed order.
    fn days(log: &super::LogView) -> Vec<String> {
        let mut days: Vec<String> = Vec::new();
        for w in super::imp::children(&log.imp().feed_box) {
            let text = shown_text(&w);
            if w.has_css_class("log-card") {
                let day = days.last_mut().expect("a card under its day");
                text.lines().filter(|l| l.starts_with('d')).for_each(|note| *day += &format!(" {note}"));
            } else {
                days.push(text.lines().nth(1).unwrap_or_default().to_owned());
            }
        }
        days
    }

    /// How often `widgets` were taken out or put in: the freeze.
    fn moves(widgets: &[gtk::Widget]) -> std::rc::Rc<std::cell::Cell<usize>> {
        let moved = std::rc::Rc::<std::cell::Cell<usize>>::default();
        for w in widgets {
            let moved = moved.clone();
            w.connect_notify_local(Some("parent"), move |_, _| moved.set(moved.get() + 1));
        }
        moved
    }

    /// Librem 5, ten pages: every change took all cards out and put them
    /// under new day headers, a 0.7 s freeze. Only what changes moves now.
    #[test]
    fn a_log_change_keeps_the_cards_it_does_not_touch() {
        crate::gtk_test::run(|| {
            let (app, window) = log_host();
            let log = window.log_view();
            // Day 7 has one session, day 3 three: the first page (15) ends inside day 3.
            let mut ids = std::collections::HashMap::new();
            for day in 1..=10 {
                let hours: &[u32] = match day { 7 => &[8], 3 => &[8, 18, 20], _ => &[8, 18] };
                for h in hours {
                    let note = format!("d{day}h{h}");
                    ids.insert(note.clone(), add_session(&app, &format!("2025-05-{day:02}T{h:02}:00:00"), 600, Some(&note), None));
                }
            }
            log.refresh();
            let two = |d: u32| format!("2 sessions · 20m d{d}h18 d{d}h8");
            let mut first: Vec<String> = [10, 9, 8].map(two).into();
            first.push("1 session · 10m d7h8".into());
            first.extend([6, 5, 4].map(two));
            first.push("2 sessions · 20m d3h20 d3h18".into());
            assert_eq!(days(&log), first);
            let (s0, c0) = (sections(&log), cards(&log));
            let without = |v: &[gtk::Widget], i: usize| { let mut v = v.to_vec(); v.remove(i); v };
            // Every header and card but the ones deleted or edited below.
            let moved = moves(&[without(&s0, 3), without(&without(&without(&c0, 6), 3), 1)].concat());

            // A delete takes its card out; a day left empty goes. A kept
            // day reads its header again ("Today" turns "Yesterday" at midnight).
            let header = widgets_in(&s0[1]).into_iter().find_map(|w| w.downcast::<gtk::Label>().ok()).unwrap();
            let date = header.text();
            header.set_text("stale");
            log.imp().on_delete_clicked(ids["d10h8"]);
            assert_eq!(header.text(), date);
            log.imp().on_delete_clicked(ids["d7h8"]);
            assert_eq!(days(&log)[0], "1 session · 10m d10h18");
            assert_eq!(sections(&log), without(&s0, 3));
            assert_eq!(cards(&log), without(&without(&c0, 6), 1));

            // Undo puts them back; only the emptied day is built again.
            crate::gtk_test::button_in(&window, "Undo").emit_clicked();
            assert_eq!(days(&log), first);
            let s1 = sections(&log);
            assert_eq!(without(&s1, 3), without(&s0, 3));
            assert_eq!(cards(&log), c0);

            // A delete that goes through.
            log.imp().on_delete_clicked(ids["d10h8"]);
            log.commit_all_pending();
            assert_eq!(days(&log)[0], "1 session · 10m d10h18");
            assert_eq!(sections(&log), s1);
            assert_eq!(cards(&log), without(&c0, 1));

            // Load more: the split day grows under its one header.
            log.imp().load_more();
            assert_eq!(days(&log)[7..], ["3 sessions · 30m d3h20 d3h18 d3h8".to_owned(), two(2), two(1)]);
            assert_eq!(sections(&log)[..8], s1[..]);
            let c2 = cards(&log);
            assert_eq!(c2[..14], without(&c0, 1)[..]);

            // A save swaps the edited card only.
            crate::gtk_test::save_note(&window, ids["d9h8"], "d9h8x");
            assert_eq!(days(&log)[1], "2 sessions · 20m d9h18 d9h8x");
            assert_eq!(sections(&log)[..8], s1[..]);
            let c3 = cards(&log);
            assert_eq!(without(&c3, 2), without(&c2, 2));
            assert_ne!(c3[2], c2[2]);

            // Add: a new day on top, the others stay.
            log.show_add_dialog();
            let dialog = window.visible_dialog().expect("the editor");
            crate::gtk_test::row_in(&dialog, "Minutes").downcast::<adw::SpinRow>().unwrap().set_value(10.0);
            crate::gtk_test::button_in(&dialog, "_Add").emit_clicked();
            settle();
            assert_eq!(sections(&log)[1..9], s1[..]);
            assert_eq!(cards(&log)[1..], c3[..c3.len() - 1], "as many loaded as before: the oldest drops off");
            assert_eq!(moved.get(), 0, "none of the others left the feed");

            window.destroy();
        });
    }

    /// The sections are core's days, which leave out a session waiting
    /// for Undo (#35, #329); every change to the cards lays them out again.
    #[test]
    fn the_log_captions_come_from_core_days() {
        crate::gtk_test::run(|| {
            let (app, window) = log_host();
            let log = window.log_view();
            let a = add_session(&app, "2025-06-01T08:00:00", 600, None, None);
            add_session(&app, "2025-06-01T18:00:00", 300, None, None);
            let c = add_session(&app, "2025-06-02T08:00:00", 300, None, None);
            log.refresh();
            let shown = feed(&log);
            assert!(shown.contains("2 sessions · 15m") && shown.contains("1 session · 5m"), "{shown}");

            // During the Undo time, also across a rebuild (a sync).
            log.imp().on_delete_clicked(a);
            log.imp().on_delete_clicked(c);
            for _ in 0..2 {
                let shown = feed(&log);
                assert!(shown.contains("1 session · 5m") && !shown.contains("Jun 2"), "{shown}");
                assert_eq!(cards(&log).len(), 1);
                app.mark_stale(Refresh::LOG);
                log.refresh();
            }
            crate::gtk_test::button_in(&window, "Undo").emit_clicked();
            let shown = feed(&log);
            assert!(shown.contains("2 sessions · 15m") && shown.contains("1 session · 5m"), "Undo brings both back: {shown}");

            // Without Undo the caption drops it once.
            log.imp().on_delete_clicked(a);
            log.commit_all_pending();
            let shown = feed(&log);
            assert!(shown.contains("1 session · 5m") && !shown.contains("15m"), "{shown}");
            assert_eq!(cards(&log).len(), 2);
            assert!(!app.take_log_dirty(), "the cards came off in place: no re-read (#342)");

            log.set_filter_notes_only(true);
            assert_eq!(log.imp().view_stack.visible_child_name().as_deref(), Some("filtered-empty"));
            window.destroy();
        });
        // Every loaded card deleted with older sessions left: the list
        // stays with Load more; "No sessions" once none is left.
        crate::gtk_test::run(|| {
            let (app, window) = log_host();
            let log = window.log_view();
            let ids: Vec<i64> = (1..=16).map(|day| add_session(&app, &format!("2025-06-{day:02}T08:00:00"), 600, None, None)).collect();
            log.refresh();
            let page = |log: &super::LogView| (log.imp().view_stack.visible_child_name().unwrap().to_string(), log.imp().load_more_btn.get_visible());
            for id in &ids[1..] {
                log.imp().on_delete_clicked(*id);
            }
            assert_eq!(page(&log), ("list".into(), true), "during the Undo time");
            log.commit_all_pending();
            assert_eq!(page(&log), ("list".into(), true), "after it");
            log.imp().load_more();
            assert_eq!(cards(&log).len(), 1, "Load more brings the older one");
            log.imp().on_delete_clicked(ids[0]);
            assert_eq!(page(&log), ("empty".into(), false), "during the Undo time");
            log.commit_all_pending();
            assert_eq!(page(&log), ("empty".into(), false));
            window.destroy();
        });
    }

    /// #52: a delete that fails after the Undo time says so and keeps
    /// the card, instead of removing a card whose row stays.
    #[test]
    fn a_failed_delete_brings_the_card_back() {
        crate::gtk_test::run(|| {
            let (app, window) = log_host();
            let log = window.log_view();
            let id = add_session(&app, "2025-06-01T08:00:00", 600, Some("still here"), None);
            log.refresh();
            // Elsewhere in the window: the Log only gets marked.
            window.imp().view_stack.set_visible_child_name("timer");
            log.imp().on_delete_clicked(id);
            assert!(!feed(&log).contains("still here"));

            crate::gtk_test::without_db(&app, || {
                log.commit_all_pending();
                settle();
            });
            assert!(crate::db::shows_toast(&window.overlay_in_view(), "Couldn't delete. Try again in a moment; if it keeps failing, free up storage."), "said");
            assert!(feed(&log).contains("still here"), "the card is back");
            assert!(crate::test_src::production("src/log/imp.rs").contains("app.with_db_in_log(|db| db.delete_sessions(&pending))"), "all in one write (#335)");
            assert!(app.take_log_dirty(), "and the Log reads again");
            window.destroy();
        });
    }
}
