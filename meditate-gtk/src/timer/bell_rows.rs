//! One bell's Type, Sound, Volume and Pattern rows (`bell_rows.blp`),
//! for the Setup bells and the interval-bell editor.

use adw::prelude::*;
use gtk::glib;
use meditate_core::db::SignalMode;
use std::cell::Cell;
use std::rc::Rc;

#[derive(Debug)]
pub(crate) struct BellRows {
    pub type_row: adw::ActionRow,
    pub toggle: adw::ToggleGroup,
    pub sound_revealer: gtk::Revealer,
    pub sound_row: adw::ActionRow,
    pub volume_revealer: gtk::Revealer,
    pub volume_row: adw::PreferencesRow,
    pub pattern_revealer: gtk::Revealer,
    pub pattern_row: adw::ActionRow,
    showing: Rc<Cell<bool>>,
}

impl BellRows {
    pub fn new(sound_title: &str) -> Self {
        let b = gtk::Builder::from_resource("/io/github/janekbt/Meditate/ui/bell_rows.ui");
        fn get<T: IsA<glib::Object>>(b: &gtk::Builder, id: &str) -> T {
            b.object(id).unwrap_or_else(|| panic!("bell_rows.ui: {id}"))
        }
        let rows = Self {
            type_row: get(&b, "type_row"),
            toggle: get(&b, "toggle"),
            sound_revealer: get(&b, "sound_revealer"),
            sound_row: get(&b, "sound_row"),
            volume_revealer: get(&b, "volume_revealer"),
            volume_row: get(&b, "volume_row"),
            pattern_revealer: get(&b, "pattern_revealer"),
            pattern_row: get(&b, "pattern_row"),
            showing: Rc::default(),
        };
        rows.sound_row.set_title(sound_title);
        for revealer in [&rows.sound_revealer, &rows.volume_revealer, &rows.pattern_revealer] {
            revealer.connect_child_revealed_notify(hide_if_shut);
        }
        let (sound, volume, pattern) = (rows.sound_revealer.clone(), rows.volume_revealer.clone(), rows.pattern_revealer.clone());
        rows.toggle.connect_active_name_notify(move |tg| {
            let mode = choice(tg);
            reveal(&sound, mode.includes_sound());
            reveal(&volume, mode.includes_sound());
            reveal(&pattern, mode.includes_vibration());
            super::show_no_vibration_note(tg);
        });
        rows
    }

    /// Add the four rows, in order, with `add` (a list's append).
    pub fn add_to(&self, add: impl Fn(&gtk::Widget)) {
        add(self.type_row.upcast_ref());
        for (revealer, inner) in [
            (&self.sound_revealer, self.sound_row.upcast_ref()),
            (&self.volume_revealer, &self.volume_row),
            (&self.pattern_revealer, self.pattern_row.upcast_ref()),
        ] {
            add(revealer.upcast_ref());
            fit_list_row(revealer, inner);
        }
    }

    /// Show the stored choice; saves nothing.
    pub fn show(&self, mode: SignalMode) {
        self.showing.set(true);
        self.toggle.set_active_name(Some(mode.as_db_str()));
        self.showing.set(false);
        super::show_no_vibration_note(&self.toggle);
    }

    /// `f` gets each choice the user makes.
    pub fn connect_signal(&self, f: impl Fn(SignalMode) + 'static) {
        let showing = self.showing.clone();
        self.toggle.connect_active_name_notify(move |tg| {
            // No choice at all (nothing the user can do) saves nothing.
            if !showing.get() && tg.active_name().is_some() { f(choice(tg)); }
        });
    }
}

/// A list wraps each revealer in a row of its own, and that row takes
/// the keyboard focus and speaks for the row inside: Enter and Space on
/// it open that row, which keeps the hover and gives up its Tab stop.
fn fit_list_row(revealer: &gtk::Revealer, inner: &adw::PreferencesRow) {
    let Some(wrapper) = list_row(revealer) else { return; };
    wrapper.set_activatable(false);
    hide_if_shut(revealer);
    inner.set_focusable(false);
    speak_for(&wrapper, inner);
    let props: &[&str] = if inner.is::<adw::ActionRow>() { &["title", "subtitle"] } else { &["title"] };
    for prop in props {
        let wrapper = wrapper.downgrade();
        inner.connect_notify_local(Some(prop), move |inner, _| {
            if let Some(wrapper) = wrapper.upgrade() { speak_for(&wrapper, inner); }
        });
    }
    let Some(inner) = inner.downcast_ref::<adw::ActionRow>().cloned() else { return; };
    let keys = gtk::ShortcutController::new();
    keys.add_shortcut(gtk::Shortcut::new(
        gtk::ShortcutTrigger::parse_string("Return|KP_Enter|space|KP_Space"),
        Some(gtk::CallbackAction::new(move |_, _| {
            adw::prelude::ActionRowExt::activate(&inner);
            glib::Propagation::Stop
        })),
    ));
    wrapper.add_controller(keys);
}

fn speak_for(wrapper: &gtk::ListBoxRow, inner: &adw::PreferencesRow) {
    use gtk::accessible::Property;
    wrapper.update_property(&[Property::Label(&inner.title())]);
    match inner.downcast_ref::<adw::ActionRow>().and_then(adw::ActionRow::subtitle).filter(|s| !s.is_empty()) {
        Some(subtitle) => wrapper.update_property(&[Property::Description(&subtitle)]),
        None => wrapper.reset_property(gtk::AccessibleProperty::Description),
    }
}

fn list_row(revealer: &gtk::Revealer) -> Option<gtk::ListBoxRow> {
    revealer.parent().and_downcast()
}

/// Its list row shows first, or an unmapped revealer opens without the slide.
fn reveal(revealer: &gtk::Revealer, open: bool) {
    if let (true, Some(wrapper)) = (open, list_row(revealer)) {
        wrapper.set_visible(true);
    }
    revealer.set_reveal_child(open);
}

/// A shut revealer's list row is gone, so it leaves no empty strip with a line.
fn hide_if_shut(revealer: &gtk::Revealer) {
    if let Some(wrapper) = list_row(revealer) {
        wrapper.set_visible(revealer.reveals_child() || revealer.is_child_revealed());
    }
}

/// The Type chosen; Sound when none is.
pub(super) fn choice(tg: &adw::ToggleGroup) -> SignalMode {
    tg.active_name().and_then(|n| SignalMode::from_db_str(&n)).unwrap_or(SignalMode::Sound)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn init() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| gtk::gio::resources_register_include!("compiled.gresource").unwrap());
    }

    /// Sound, Volume and Pattern on screen: open, and their list row
    /// there (a shut one left an empty strip with a line and a Tab stop).
    fn shown(rows: &BellRows) -> (bool, bool, bool) {
        let on = |r: &gtk::Revealer| r.reveals_child() && list_row(r).unwrap().is_visible();
        let hidden_row_gone = |r: &gtk::Revealer| on(r) || !list_row(r).unwrap().is_visible();
        assert!([&rows.sound_revealer, &rows.volume_revealer, &rows.pattern_revealer].into_iter().all(hidden_row_gone));
        (on(&rows.sound_revealer), on(&rows.volume_revealer), on(&rows.pattern_revealer))
    }

    #[test]
    fn a_bells_type_shows_the_rows_it_plays() {
        crate::gtk_test::run(|| {
            init();
            let rows = BellRows::new("Sound");
            let list = gtk::ListBox::new();
            rows.add_to(|row| list.append(row));
            assert_eq!(shown(&rows), (true, true, false), "a new block");
            rows.toggle.set_active_name(Some("vibration"));
            assert_eq!(shown(&rows), (false, false, true), "vibration");
            rows.toggle.set_active_name(Some("both"));
            assert_eq!(shown(&rows), (true, true, true), "both");
            rows.toggle.set_active_name(Some("sound"));
            assert_eq!(shown(&rows), (true, true, false), "sound");
            rows.show(SignalMode::Vibration);
            assert_eq!(shown(&rows), (false, false, true), "stored vibration");
        });
    }

    /// A sound or pattern named with "&" or "<" shows (#555); Setup and
    /// Edit Bell both set it as the row's subtitle.
    #[test]
    fn bell_rows_show_names_as_written() {
        crate::gtk_test::run(|| {
            init();
            let rows = BellRows::new("Sound");
            rows.sound_row.set_subtitle("Rain & Thunder");
            rows.pattern_row.set_subtitle("Pulse <2>");
            assert!(crate::gtk_test::shown_text(&rows.sound_row).contains("Rain & Thunder"));
            assert!(crate::gtk_test::shown_text(&rows.pattern_row).contains("Pulse <2>"));
        });
    }

    /// Each revealed row sits in a list of its own inside its revealer
    /// (GNOME 51 warns about a row placed straight into a revealer),
    /// and that list activates it, as a click does.
    #[test]
    fn a_bells_rows_sit_in_lists_inside_their_revealers() {
        crate::gtk_test::run(|| {
            init();
            let rows = BellRows::new("Sound");
            let list = gtk::ListBox::new();
            rows.add_to(|row| list.append(row));
            let revealed: [(&gtk::Revealer, gtk::ListBoxRow); 3] = [
                (&rows.sound_revealer, rows.sound_row.clone().upcast()),
                (&rows.volume_revealer, rows.volume_row.clone().upcast()),
                (&rows.pattern_revealer, rows.pattern_row.clone().upcast()),
            ];
            for (revealer, row) in &revealed {
                let inner = row.parent().and_downcast::<gtk::ListBox>().unwrap_or_else(|| panic!("{}: not in a list", row.widget_name()));
                assert_eq!(inner.parent().as_ref(), Some(revealer.upcast_ref::<gtk::Widget>()));
                assert_eq!(inner.selection_mode(), gtk::SelectionMode::None);
                assert!(inner.has_css_class("bell-reveal"), "the card shows through (dark style)");
            }
            for row in [&rows.sound_row, &rows.pattern_row] {
                let opened = Rc::new(Cell::new(0));
                row.connect_activated({
                    let opened = opened.clone();
                    move |_| opened.set(opened.get() + 1)
                });
                // The list's activation, where a click ends.
                WidgetExt::activate(row);
                assert_eq!(opened.get(), 1, "{} opens", row.title());
            }
        });
    }

    /// A revealer cuts the row off its list: Enter on a focused Sound
    /// or Pattern row reached the list's own wrapper row and opened nothing.
    #[test]
    fn enter_on_a_bells_sound_or_pattern_row_opens_it() {
        crate::gtk_test::run(|| {
            init();
            let rows = BellRows::new("Sound");
            let list = gtk::ListBox::new();
            rows.add_to(|row| list.append(row));
            for revealer in [&rows.sound_revealer, &rows.pattern_revealer] {
                assert!(!gtk::test_accessible_has_property(&list_row(revealer).unwrap(), gtk::AccessibleProperty::Description), "no empty description");
            }
            // Set later, as Setup does: the focused row follows.
            rows.sound_row.set_subtitle("Gong");
            rows.pattern_row.set_subtitle("Pulse");
            for (revealer, row) in [(&rows.sound_revealer, &rows.sound_row), (&rows.pattern_revealer, &rows.pattern_row)] {
                let opened = Rc::new(Cell::new(0));
                row.connect_activated({
                    let opened = opened.clone();
                    move |_| opened.set(opened.get() + 1)
                });
                // The list's row around the revealer is what Tab focuses.
                let focused = revealer.parent().unwrap();
                let enter = focused
                    .observe_controllers()
                    .iter::<glib::Object>()
                    .filter_map(|c| c.ok()?.downcast::<gtk::ShortcutController>().ok())
                    .flat_map(|c| c.iter::<glib::Object>().filter_map(|s| s.ok()?.downcast::<gtk::Shortcut>().ok()).collect::<Vec<_>>())
                    .find(|s| s.trigger().is_some_and(|t| ["Return", "KP_Enter", "space"].iter().all(|k| t.to_str().contains(k))))
                    .unwrap_or_else(|| panic!("{}: no Enter shortcut", row.title()));
                enter.action().unwrap().activate(gtk::ShortcutActionFlags::empty(), &focused, None);
                assert_eq!(opened.get(), 1, "{}", row.title());
                let focused = focused.downcast::<gtk::ListBoxRow>().unwrap();
                assert!(focused.is_focusable() && !focused.is_activatable() && !row.is_focusable(), "one Tab stop, the hover inside");
                for p in [gtk::AccessibleProperty::Label, gtk::AccessibleProperty::Description] {
                    assert!(gtk::test_accessible_has_property(&focused, p), "{}: a screen reader hears {p:?}", row.title());
                }
                // A name gone from the row is gone for the screen reader too.
                row.set_subtitle("");
                assert!(!gtk::test_accessible_has_property(&focused, gtk::AccessibleProperty::Description), "{}: an old name stays", row.title());
            }
        });
    }

    #[test]
    fn showing_a_stored_type_saves_nothing() {
        crate::gtk_test::run(|| {
            init();
            let rows = BellRows::new("Sound");
            let saved = Rc::new(std::cell::RefCell::new(Vec::new()));
            rows.connect_signal({
                let saved = saved.clone();
                move |mode| saved.borrow_mut().push(mode)
            });
            rows.show(SignalMode::Vibration);
            assert_eq!(rows.toggle.active_name().as_deref(), Some("vibration"));
            assert!(saved.borrow().is_empty(), "loading saved {:?}", saved.borrow());
            rows.toggle.set_active_name(Some("both"));
            assert_eq!(*saved.borrow(), vec![SignalMode::Both]);
            rows.toggle.set_active_name(None);
            assert_eq!(*saved.borrow(), vec![SignalMode::Both], "no choice saves nothing");
        });
    }
}
