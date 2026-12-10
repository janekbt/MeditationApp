//! A bell's Volume row (issue #1): every bell has one, under its Bell
//! Sound row. libadwaita has no slider row, so it's a plain
//! `AdwPreferencesRow` with the title on top and the `GtkScale` below
//! at the row's full width — a suffix slider would be a few
//! centimetres on a phone, too short to set precisely (GNOME
//! Settings' volume rows use the same layout).
//!
//! Moving the slider changes a ringing preview at once. Once it is let
//! go (or rests, from the keyboard), the level is saved and the bell
//! plays at it, with a Stop button
//! while it rings — a long bell (a bonshō rings ~30 s) shouldn't have
//! to play out. The level is relative to the system volume
//! (`meditate_core::bell_volume`).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;
use meditate_core::bell_volume::{self, BellVolume};

use crate::application::MeditateApplication;
use crate::i18n::gettext;

/// How long the slider must rest before its level is saved and played.
const SETTLE: std::time::Duration = std::time::Duration::from_millis(400);
/// The same while a pointer holds the slider, which plays on release;
/// this only catches a release a swipe gesture took.
const HELD_FALLBACK: std::time::Duration = std::time::Duration::from_secs(2);

/// A save that waits until a value has rested for `SETTLE`, so holding
/// a + button writes once (#363). `flush` runs a waiting one now (the
/// page closes).
#[derive(Clone)]
pub(crate) struct Settle {
    waiting: Rc<RefCell<Waiting>>,
    /// Kept for `flush_all`, which holds it weakly.
    _flusher: Rc<dyn Fn()>,
}

/// A save waiting for its value to rest: its timer and the save.
type Waiting = Option<(glib::SourceId, Box<dyn FnOnce()>)>;

thread_local! {
    /// What saves a waiting value now: every `Settle` and volume slider.
    static FLUSHERS: RefCell<Vec<std::rc::Weak<dyn Fn()>>> = const { RefCell::new(Vec::new()) };
}

/// `flush` runs in `flush_all` for as long as it lives.
fn register_flusher(flush: &Rc<dyn Fn()>) {
    FLUSHERS.with_borrow_mut(|all| {
        all.retain(|w| w.strong_count() > 0);
        all.push(Rc::downgrade(flush));
    });
}

fn flush_waiting(waiting: &RefCell<Waiting>) {
    let due = waiting.borrow_mut().take();
    if let Some((id, save)) = due {
        id.remove();
        save();
    }
}

impl Default for Settle {
    fn default() -> Self {
        let waiting: Rc<RefCell<Waiting>> = Rc::default();
        let flusher: Rc<dyn Fn()> = Rc::new({
            let waiting = waiting.clone();
            move || flush_waiting(&waiting)
        });
        register_flusher(&flusher);
        Settle { waiting, _flusher: flusher }
    }
}

impl Settle {
    /// Replace any waiting save with `save`, run once the value rests.
    pub(crate) fn later(&self, save: impl FnOnce() + 'static) {
        let replaced = self.waiting.borrow_mut().take();
        if let Some((id, _)) = replaced {
            id.remove();
        }
        let waiting = self.waiting.clone();
        let id = glib::timeout_add_local_once(SETTLE, move || {
            let due = waiting.borrow_mut().take();
            if let Some((_, save)) = due {
                save();
            }
        });
        *self.waiting.borrow_mut() = Some((id, Box::new(save)));
    }

    /// Save every waiting value now, volume sliders' too: the window
    /// closes, the app quits, or a data job is about to hold the database.
    pub(crate) fn flush_all() {
        let all: Vec<Rc<dyn Fn()>> = FLUSHERS.with_borrow(|all| all.iter().filter_map(std::rc::Weak::upgrade).collect());
        for flush in all {
            flush();
        }
    }

    pub(crate) fn flush(&self) {
        flush_waiting(&self.waiting);
    }
}

/// When a slider's level is saved and played: a pointer's release
/// plays it at once, as on Android; a resting slider after `SETTLE`, a
/// held one only after `HELD_FALLBACK` (a swipe took the release).
struct Slider<T, Id = glib::SourceId> {
    /// A pointer holds the slider.
    pressed: bool,
    /// The level waiting: its timer, the bell (and mode) it is for.
    pending: Option<(Id, T, BellVolume)>,
}

impl<T, Id> Slider<T, Id> {
    /// A new level waits, on a timer `arm` sets for how long; it
    /// replaces the waiting one, whose timer is returned to cancel.
    #[must_use]
    fn changed(&mut self, target: T, volume: BellVolume, arm: impl FnOnce(std::time::Duration) -> Id) -> Option<Id> {
        let id = arm(if self.pressed { HELD_FALLBACK } else { SETTLE });
        self.pending.replace((id, target, volume)).map(|(old, ..)| old)
    }

    /// Let go (released): what waits, with its timer.
    fn let_go(&mut self) -> Option<(Id, T, BellVolume)> {
        self.pressed = false;
        self.pending.take()
    }
}

/// A Volume row's slider, to set its level.
#[derive(Clone)]
pub struct VolumeRow {
    scale: gtk::Scale,
    /// Set while the level is set from stored state, so it isn't saved
    /// back or played.
    loading: Rc<Cell<bool>>,
    /// Saves a level still waiting for the slider to rest, unplayed.
    flush: Rc<dyn Fn()>,
}

impl std::fmt::Debug for VolumeRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VolumeRow").field("scale", &self.scale).finish_non_exhaustive()
    }
}

impl VolumeRow {
    /// Build the slider into `row`. `target` names the bell (and mode)
    /// when the slider moves; `save` stores the level for it once the
    /// slider rests and returns the bell's sound to preview it with.
    pub fn install<T: 'static>(
        row: &adw::PreferencesRow,
        target: impl Fn() -> Option<T> + 'static,
        save: impl Fn(&T, BellVolume) -> Option<(String, crate::sound::Breath)> + 'static,
    ) -> Self {
        let scale = gtk::Scale::with_range(
            gtk::Orientation::Horizontal,
            bell_volume::MIN.into(),
            bell_volume::MAX.into(),
            bell_volume::STEP.into(),
        );
        scale.set_value(BellVolume::default().percent().into());
        scale.set_draw_value(false);
        scale.set_hexpand(true);
        scale.update_property(&[gtk::accessible::Property::Label(&gettext("Volume"))]);
        let title = gtk::Label::builder()
            .label(gettext("Volume"))
            .xalign(0.0)
            .hexpand(true)
            .build();
        let stop = gtk::Button::builder()
            .icon_name("media-playback-stop-symbolic")
            .tooltip_text(gettext("Stop preview"))
            .css_classes(["flat", "circular"])
            .valign(gtk::Align::Center)
            .visible(false)
            .build();
        stop.connect_clicked(|btn| {
            crate::sound::stop_preview();
            btn.set_visible(false);
        });
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        header.append(&title);
        header.append(&stop);
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .margin_top(12)
            .margin_bottom(6)
            .margin_start(12)
            .margin_end(12)
            .build();
        content.append(&header);
        content.append(&scale);
        row.set_title(&gettext("Volume"));
        row.set_activatable(false);
        row.set_child(Some(&content));

        let slider = Rc::new(RefCell::new(Slider::<T> { pressed: false, pending: None }));
        let save = Rc::new(save);
        let flush: Rc<dyn Fn()> = Rc::new(glib::clone!(
            #[strong] slider,
            #[strong] save,
            move || {
                let waiting = slider.borrow_mut().pending.take();
                if let Some((id, target, volume)) = waiting {
                    id.remove();
                    save(&target, volume);
                }
            }
        ));
        register_flusher(&flush);
        // Leaving the screen (page closed, window closed) saves at once.
        scale.connect_unmap(glib::clone!(
            #[strong] slider,
            #[strong] flush,
            move |_| {
                slider.borrow_mut().pressed = false;
                flush();
            }
        ));
        // Greyed under the finger (a read failed), no release comes: let go.
        scale.connect_sensitive_notify(glib::clone!(
            #[strong] slider,
            move |scale| {
                if !scale.is_sensitive() {
                    slider.borrow_mut().pressed = false;
                }
            }
        ));
        let this = Self { scale, loading: Rc::new(Cell::new(false)), flush };
        let loading = this.loading.clone();
        let stop = stop.downgrade();
        // This row's last preview, by bell uuid and breath length, to
        // restart while it is still the preview: dropping players in quick
        // succession crashes GStreamer's player thread.
        let last: Rc<RefCell<Option<(String, crate::sound::Breath, gtk::MediaFile)>>> = Rc::default();
        // Save a level and play the bell at it.
        let preview: Rc<dyn Fn(T, BellVolume)> = Rc::new(move |target, volume| {
            let Some((sound, breath)) = save(&target, volume) else { return };
            // Saved even when the page has closed; only the preview needs it.
            let Some(stop) = stop.upgrade() else { return };
            if last.borrow().as_ref().is_some_and(|(uuid, made_for, media)| {
                (uuid, made_for) == (&sound, &breath) && crate::sound::restart_preview(media, volume)
            }) {
                stop.set_visible(true);
                return;
            }
            let Some(app) = MeditateApplication::get() else { return };
            let Some(media) = crate::sound::play_bell_preview(&app, &sound, volume, breath) else {
                return;
            };
            stop.set_visible(true);
            media.connect_notify_local(Some("playing"), move |m, _| {
                if !m.is_playing() {
                    stop.set_visible(false);
                }
            });
            last.replace(Some((sound, breath, media)));
        });
        // Letting go plays at once; the keyboard waits for SETTLE.
        // GtkRange claims its pointer gestures, so a legacy controller
        // watches press and release.
        let release = gtk::EventControllerLegacy::new();
        release.set_propagation_phase(gtk::PropagationPhase::Capture);
        release.connect_event(glib::clone!(
            #[strong] slider,
            #[strong] preview,
            move |_, event| {
                use gtk::gdk::EventType;
                match event.event_type() {
                    EventType::ButtonPress | EventType::TouchBegin => slider.borrow_mut().pressed = true,
                    EventType::ButtonRelease | EventType::TouchEnd | EventType::TouchCancel => {
                        let waiting = slider.borrow_mut().let_go();
                        if let Some((id, target, volume)) = waiting {
                            id.remove();
                            preview(target, volume);
                        }
                    }
                    _ => {}
                }
                glib::Propagation::Proceed
            }
        ));
        this.scale.add_controller(release);
        this.scale.connect_value_changed(move |scale| {
            let volume = BellVolume::from_percent(scale.value());
            if scale.value() != f64::from(volume.percent()) {
                scale.set_value(volume.percent().into());
                return;
            }
            if loading.get() {
                return;
            }
            crate::sound::set_preview_volume(volume);
            let Some(target) = target() else { return };
            let settled = slider.clone();
            let preview = preview.clone();
            let replaced = slider.borrow_mut().changed(target, volume, |delay| {
                glib::timeout_add_local_once(delay, move || {
                    let waiting = settled.borrow_mut().pending.take();
                    if let Some((_, target, volume)) = waiting {
                        preview(target, volume);
                    }
                })
            });
            if let Some(id) = replaced {
                id.remove();
            }
        });
        this
    }

    /// Save a level whose slider hasn't rested yet, before the row
    /// shows another bell's or mode's level.
    pub fn flush(&self) {
        (self.flush)();
    }

    /// Whether the level can be changed: not while it couldn't be read.
    pub fn set_sensitive(&self, on: bool) {
        self.scale.set_sensitive(on);
    }

    #[cfg(test)]
    pub fn is_sensitive(&self) -> bool {
        self.scale.property("sensitive")
    }

    /// The slider, as the user moves it.
    #[cfg(test)]
    pub fn scale(&self) -> &gtk::Scale {
        &self.scale
    }

    /// Show a stored level without saving or playing it.
    pub fn set_volume(&self, volume: BellVolume) {
        self.loading.set(true);
        self.scale.set_value(volume.percent().into());
        self.loading.set(false);
    }
}

#[cfg(test)]
mod tests {
    /// What waits is saved at once by `flush_all` (the app quits), once.
    #[test]
    fn flush_all_saves_what_waits() {
        crate::gtk_test::run(|| {
            let saved = std::rc::Rc::new(std::cell::Cell::new(0));
            let settle = super::Settle::default();
            let counted = saved.clone();
            settle.later(move || counted.set(counted.get() + 1));
            super::Settle::flush_all();
            assert_eq!(saved.get(), 1, "saved at once");
            let later = std::time::Instant::now() + std::time::Duration::from_millis(600);
            crate::gtk_test::pump_until(|| std::time::Instant::now() > later);
            assert_eq!(saved.get(), 1, "and not again");
            // A volume slider's waiting level too, saved without playing.
            let row = adw::PreferencesRow::new();
            let levels = std::rc::Rc::new(std::cell::Cell::new(0));
            let counted = levels.clone();
            let slider = super::VolumeRow::install(&row, || Some(()), move |(), _| {
                counted.set(counted.get() + 1);
                None
            });
            gtk::prelude::RangeExt::set_value(&slider.scale, 30.0);
            super::Settle::flush_all();
            assert_eq!(levels.get(), 1, "the slider's level is saved at once");
        });
    }

    fn slider() -> super::Slider<&'static str, std::time::Duration> {
        super::Slider { pressed: false, pending: None }
    }

    fn level(p: f64) -> super::BellVolume {
        super::BellVolume::from_percent(p)
    }

    /// Letting go of the slider (mouse or finger) saves and plays at
    /// once, as on Android, instead of after the settle delay; the
    /// keyboard still waits for it. Nothing plays while the slider is
    /// held, however long it rests mid-drag. GtkRange claims its own
    /// pointer gestures, so the release is watched by a capture-phase
    /// legacy controller, which no claim can cancel (GTK can't send it
    /// a pointer event in a test, so that wiring is read).
    #[test]
    fn letting_go_of_the_slider_plays_at_once() {
        // The timer here is the wait it was armed with.
        let mut s = slider();
        assert_eq!(s.changed("end", level(40.0), |wait| wait), None);
        s.pressed = true;
        // Each step cancels the last timer, or a drag would play 2 s after its first step.
        assert_eq!(s.changed("end", level(50.0), |wait| wait), Some(super::SETTLE), "the keyboard waits for the level to rest");
        assert_eq!(s.changed("end", level(60.0), |wait| wait), Some(super::HELD_FALLBACK), "a held slider waits for its release");
        assert_eq!(s.let_go(), Some((super::HELD_FALLBACK, "end", level(60.0))), "the release takes the last level only");
        assert!(!s.pressed && s.let_go().is_none(), "once");

        let code = crate::test_src::production("src/volume_row.rs");
        let at = code.find("gtk::EventControllerLegacy::new()").expect("the release is watched");
        let release = &code[at..code.find("this.scale.connect_value_changed").unwrap()];
        assert!(release.contains("this.scale.add_controller(release)"), "the controller is attached");
        assert!(release.contains("PropagationPhase::Capture"));
        assert!(release.contains("Propagation::Proceed"), "the slider still gets the event");
        assert!(release.contains("EventType::ButtonPress | EventType::TouchBegin => slider.borrow_mut().pressed = true"));
        let let_go = &release[release.find("EventType::ButtonRelease | EventType::TouchEnd | EventType::TouchCancel => {").expect("mouse, finger, a cancelled touch")..];
        assert!(let_go.find("let_go()").unwrap() < let_go.find("id.remove()").unwrap() && let_go.find("id.remove()").unwrap() < let_go.find("preview(").unwrap());
        let greyed = &code[code.find("scale.connect_sensitive_notify(").expect("greyed under the finger")..];
        assert!(greyed[..greyed.find("));").unwrap()].contains("slider.borrow_mut().pressed = false"));
        let changed = &code[code.find("this.scale.connect_value_changed").unwrap()..];
        assert!(changed.contains("if let Some(id) = replaced {\n                id.remove();"), "the replaced timer is cancelled");
    }

    #[test]
    fn a_volume_is_saved_even_when_the_page_has_closed() {
        // The settle timer skipped its whole body, the save included,
        // once the bell page was gone (#53). Clicking levels quickly
        // dropped one player per click, and GStreamer's player thread
        // crashed the app on such a drop: the row restarts its own bell,
        // with its Stop button; another bell sound gets its own player.
        use std::{cell::{Cell, RefCell}, rc::Rc};
        crate::gtk_test::run(|| {
            use adw::prelude::*;
            let app = crate::gtk_test::seeded_app();
            // The preview finds its bell through the running app.
            crate::gtk_test::start(&app);
            let bundled: Vec<String> = app.with_db(|db| db.list_bell_sounds().unwrap()).unwrap().into_iter().filter(|s| s.is_bundled).map(|s| s.uuid.into_string()).collect();
            let saved = Rc::new(RefCell::new(Vec::new()));
            let bell = Rc::new(RefCell::new(bundled[0].clone()));
            let aimed = Rc::new(Cell::new(true));
            let breath: Rc<Cell<crate::sound::Breath>> = Rc::default();
            let install = |page: &adw::PreferencesGroup| {
                let row = adw::PreferencesRow::new();
                page.add(&row);
                let (saved, bell, aimed, breath) = (saved.clone(), bell.clone(), aimed.clone(), breath.clone());
                super::VolumeRow::install(&row, move || aimed.get().then_some("end"), move |_, v| { saved.borrow_mut().push(v.percent()); Some((bell.borrow().clone(), breath.get())) })
            };
            // Closed before the level rests: still saved.
            let page = adw::PreferencesGroup::new();
            let row = install(&page);
            row.scale().set_value(30.0);
            drop(page);
            assert!(crate::gtk_test::pump_until(|| !saved.borrow().is_empty()), "saved after the page closed");
            assert_eq!(*saved.borrow(), [30]);
            // Two levels in a row ring the same player, Stop showing.
            let page = adw::PreferencesGroup::new();
            let row = install(&page);
            let stop = crate::gtk_test::widgets_in(&page).into_iter().find_map(|w| w.downcast::<gtk::Button>().ok()).unwrap();
            row.scale().set_value(40.0);
            assert!(crate::gtk_test::pump_until(crate::sound::previewing));
            let first = crate::sound::slots().preview.unwrap();
            row.scale().set_value(60.0);
            assert!(crate::gtk_test::pump_until(|| saved.borrow().last() == Some(&60)));
            assert_eq!(crate::sound::slots().preview, Some(first.clone()), "restarted, not a new player");
            assert!(crate::gtk_test::plays_at(&first, 60.0));
            assert!(stop.get_visible(), "a restarted bell shows Stop");
            // Another bell sound: a player of its own.
            *bell.borrow_mut() = bundled[1].clone();
            row.scale().set_value(70.0);
            assert!(crate::gtk_test::pump_until(|| crate::sound::slots().preview.is_some_and(|m| m != first)), "its own player");
            // A breath sound whose phase got longer meanwhile: made again, not replayed.
            *bell.borrow_mut() = meditate_core::seeds::BUNDLED_AIR_UUID.to_string();
            breath.set(Some((meditate_core::db::Phase::In, std::time::Duration::from_secs(4))));
            row.scale().set_value(75.0);
            assert!(crate::gtk_test::pump_until(|| saved.borrow().last() == Some(&75)));
            let four = crate::sound::slots().preview.unwrap();
            breath.set(Some((meditate_core::db::Phase::In, std::time::Duration::from_secs(8))));
            row.scale().set_value(90.0);
            assert!(crate::gtk_test::pump_until(|| crate::sound::slots().preview.is_some_and(|m| m != four)), "the 8 s sound, a player of its own");
            // A step with nothing to aim at (a failed read) keeps the level waiting.
            row.scale().set_value(80.0);
            aimed.set(false);
            row.scale().set_value(85.0);
            row.flush();
            assert_eq!(saved.borrow().last(), Some(&80), "the waiting level is saved");
            // Saved as the row leaves the screen, let go (a mapped row, so read).
            let source = crate::test_src::production("src/volume_row.rs");
            let unmap = &source[source.find(".connect_unmap(").unwrap()..];
            let unmap = &unmap[..unmap.find("));").unwrap()];
            assert!(unmap.contains("pressed = false") && unmap.contains("flush();"));
        });
    }
}
