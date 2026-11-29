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
    pub fn commit_all_pending(&self) {
        self.imp().commit_all_pending();
    }

    pub fn show_add_dialog(&self) {
        self.imp().show_add_dialog();
    }

    pub fn set_filter_notes_only(&self, value: bool) {
        self.imp().filter_notes_only.set(value);
        self.reload();
    }

    pub fn set_filter_label_id(&self, id: Option<i64>) {
        self.imp().filter_label_id.set(id);
        self.reload();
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
    //! The Log needs a display, which the test host may lack, so
    //! these read the production source (all but the stylesheet test).
    fn production(file: &str) -> String {
        let src = std::fs::read_to_string(format!("{}/src/{file}", env!("CARGO_MANIFEST_DIR"))).unwrap();
        src[..src.find("#[cfg(test)]").unwrap_or(src.len())].to_string()
    }

    fn body<'a>(src: &'a str, sig: &str) -> &'a str {
        let at = src.find(sig).unwrap_or_else(|| panic!("{sig} not found"));
        let end = src[at + 1..].find("\n    pub fn ").into_iter()
            .chain(src[at + 1..].find("\n    fn "))
            .chain(src[at + 1..].find("\n    pub(super) fn "))
            .min().map_or(src.len(), |e| at + 1 + e);
        &src[at..end]
    }

    /// #505: a filter change reads the Log at once; it doesn't mark
    /// the app-wide "data changed" flag, and its read covers a mark a
    /// sync left.
    #[test]
    fn a_filter_change_reloads_without_marking_the_data_stale() {
        let m = production("log/mod.rs");
        for sig in ["pub fn set_filter_notes_only(", "pub fn set_filter_label_id("] {
            assert!(body(&m, sig).contains("self.reload();"), "{sig}");
        }
        let reload = body(&m, "fn reload(");
        assert!(reload.contains("app.take_log_dirty();") && reload.contains("self.imp().refresh();"));
        assert!(!m.contains("mark_stale"));
        let app = production("application.rs");
        assert!(!app.contains("pub stats_dirty") && !app.contains("pub log_dirty"), "only behind mark_stale and take_*");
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

    /// A label created from the edit dialog's chooser only marks the
    /// Log; the dialog's close re-reads the Log it covered.
    #[test]
    fn the_edit_dialog_re_reads_the_log_when_it_closes() {
        assert!(production("log/imp.rs").contains("dialog.connect_closed(move |_| obj.refresh());"));
    }

    /// The dropdown came back at "All labels" while still filtering,
    /// and after a rename picked the wrong label.
    #[test]
    fn the_filter_shows_and_maps_the_labels_it_was_built_from() {
        let imp = production("log/imp.rs");
        let b = body(&imp, "pub fn refresh_filter_labels(");
        assert!(b.contains("*self.filter_label_ids.borrow_mut() ="), "remembers what it shows");
        assert!(b.contains("combo.set_selected(filter_position(&ids, self.filter_label_id.get()))"), "selects the active filter");
        let on = b.find("self.building_filter.set(true)").expect("guards its own rebuild");
        let model = b.find("combo.set_model(").unwrap();
        let off = b.find("self.building_filter.set(false)").unwrap();
        assert!(on < model && model < off);
        assert!(b.contains("list_labels"), "current names, not the ones of the last reload");

        let win = production("window/imp.rs");
        let h = &win[win.find("self.filter_label_row.connect_notify_local(").unwrap()..];
        let h = &h[..h.find("\n        );").unwrap()];
        assert!(h.contains("filter_label_ids.borrow().get(selected - 1)"), "maps through the shown ids");
        assert!(!h.contains("labels.borrow()"));
        assert!(h.contains("building_filter.get()"));
        assert!(h.contains("label_id == log.filter_label_id.get()"), "no reload when nothing changed");
        assert!(win.contains("popover.connect_show("), "rebuilt each time the filter opens");
    }

    /// Android clears a filter whose label is gone; GTK kept filtering
    /// by an id no entry named.
    #[test]
    fn a_deleted_filter_label_clears_the_filter() {
        let imp = production("log/imp.rs");
        let b = body(&imp, "pub fn refresh_filter_labels(");
        let gone = b.find("!labels.iter().any(|l| l.id == id)").expect("checks the label still exists");
        let clear = b.find("self.obj().set_filter_label_id(None)").expect("clears the filter, which reloads the Log");
        assert!(gone < clear);
        // A sync that deletes the label reloads the Log on screen.
        let r = body(&imp, "pub fn refresh(&self)");
        let gone = r.find("!labels.iter().any(|l| l.id == id)").expect("every reload checks the label");
        assert!(r[..gone].contains("if let (Some(labels), Some(id)) = (&read, self.filter_label_id.get())"),
            "a failed read is no deleted label");
        let cleared = r.find("self.filter_label_id.set(None)").unwrap();
        assert!(gone < cleared && cleared < r.find("self.read_sessions(&app, 0,").unwrap());
    }

    #[test]
    fn the_dropdown_selects_the_active_label() {
        let ids = [7, 3, 9];
        assert_eq!(super::imp::filter_position(&ids, None), 0, "All labels");
        assert_eq!(super::imp::filter_position(&ids, Some(3)), 2, "after All labels");
        assert_eq!(super::imp::filter_position(&ids, Some(4)), 0, "unknown id");
    }

    /// A note-only edit moved 07:12:45 to 07:12:00 and synced it.
    #[test]
    fn an_edit_keeps_the_start_seconds() {
        let imp = production("log/imp.rs");
        let b = body(&imp, "fn show_session_dialog(");
        assert!(b.contains("let original_second = session"), "taken from the session being edited");
        let start = &b[b.find("let start_time =").unwrap()..];
        let start = &start[..start.find(";\n").unwrap()];
        assert!(start.contains("original_second as u32)"), "used for the start");
        assert!(start.contains("meditate_core::time::local_naive_to_unix"), "converted like Android");
        assert!(!start.contains("0.0"), "no longer built at second 0");
    }

    /// A save re-reads the rows already loaded and rebuilds only the
    /// changed cards (#334); a rename in the chooser still reloads on close.
    #[test]
    fn a_save_keeps_the_loaded_log() {
        let imp = production("log/imp.rs");
        assert_eq!(imp.matches("fn read_sessions(").count(), 1, "one reader for refresh, Load more and Save");
        let read = body(&imp, "fn read_sessions(");
        assert!(read.contains("if offset == 0"), "from the top it replaces the loaded sessions");
        assert!(read.contains("if new.get(&old.id) != Some(&&old) {\n                    cards.remove(&old.id);"), "an unchanged session keeps its card");
        assert!(body(&imp, "pub fn refresh(&self)").contains("self.cards_by_id.borrow_mut().clear();"), "a refresh rebuilds every card");
        let dialog = body(&imp, "fn show_session_dialog(");
        let save = &dialog[dialog.find("save_btn.connect_clicked(").unwrap()..];
        // The write leaves the Log unmarked, so a mark set before (a
        // chooser rename, a sync) survives; a failed re-read marks it.
        let write = save.find("app.with_db_in_log(|db| crate::db::update_session(").expect("the edit, read back here");
        assert!(save.contains("app.with_db_in_log(|db| crate::db::create_session("));
        let reread = save.find("if !imp.read_sessions(&app, 0, (loaded as u32).max(meditate_core::db::LOG_PAGE_SIZE)) {").expect("the loaded rows again");
        assert!(write < reread);
        assert!(save[reread..].contains("app.mark_stale(Refresh::LOG);"), "the close reads again");
        let app_rs = production("application.rs");
        let in_log = body(&app_rs, "pub fn with_db_in_log<");
        assert!(in_log.contains("let marked = self.imp().log_dirty.get();") && in_log.contains("self.imp().log_dirty.set(marked);"));
        // Load more as core says (one row past the limit); a failed read
        // is an empty page that says so.
        assert!(read.contains("self.load_more_btn.set_visible(more);"));
        assert!(read.contains("(Vec::new(), false, false)") && read.contains("self.layout();\n        read\n"));
        assert!(read.contains("        if offset == 0 {\n            // A card stays"), "a failed read replaces the rows too: none of another filter stay");
        assert!(dialog.contains("dialog.connect_closed(move |_| obj.refresh());"), "the dirty-checked refresh on close");
    }

    /// The sections are core's days, which leave out a session waiting
    /// for Undo (#35, #329); every change to the cards lays them out again.
    #[test]
    fn the_log_captions_come_from_core_days() {
        let imp = production("log/imp.rs");
        let l = body(&imp, "fn layout(");
        assert!(l.contains("meditate_core::format::log_days(") && l.contains("pending.contains(&s.id)"));
        assert!(l.contains("self.load_more_btn.is_visible()") && l.contains("\"filtered-empty\""), "nothing left showing and no Load more: the empty state, as on the phone");
        for sig in ["fn read_sessions(", "pub(super) fn commit_all_pending("] {
            assert!(body(&imp, sig).contains("self.layout();"), "{sig}");
        }
        assert_eq!(body(&imp, "pub fn on_delete_clicked(").matches("layout();").count(), 2, "delete and Undo");
        // Load more continues after the loaded rows, a committed delete drops its row.
        let page = body(&imp, "fn read_sessions(");
        assert!(!page.contains("return"), "every page, an empty one too, is laid out");
        assert!(body(&imp, "pub fn load_more(").contains("let loaded = self.sessions.borrow().len();"));
        assert!(page.find("self.load_more_btn.set_visible(").unwrap() < page.find("self.layout();").unwrap(), "the empty state sees this page's Load more");
        assert!(body(&imp, "pub(super) fn commit_all_pending(").contains("self.sessions.borrow_mut().retain(|s| !pending.contains(&s.id));"));
    }

    #[test]
    fn a_failed_delete_brings_the_card_back() {
        // #52: a delete that fails after the Undo time says so and
        // reloads the Log, instead of removing a card whose row stays.
        let imp = production("log/imp.rs");
        let b = body(&imp, "fn commit_all_pending(");
        assert_eq!(b.matches("delete_sessions(&pending)").count(), 1, "all in one write (#335)");
        assert!(!b.contains("delete_sessions(&["), "no delete per row");
        let ok = b.find("if deleted {").expect("the delete result decides");
        let gone = b.find("cards.remove(id);").expect("the cards are removed");
        assert!(ok < gone, "the cards go only after a successful delete");
        assert!(b.contains("Failed::Delete"));
        assert!(b.contains("log: !deleted"), "a failure reloads the Log");
        assert!(b.contains("app.with_db_in_log(|db| db.delete_sessions(&pending))") && !b.contains("log_dirty"), "the cards come off here (#342); a mark set before stays");
    }
}
