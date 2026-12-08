//! The Play/Stop button on each row of the sound, guided-file and
//! pattern lists, and of the pattern editor. One preview per list:
//! core's `PreviewToggle` decides start, stop and supersede; this holds
//! the button showing Stop.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::glib;
use meditate_core::preview::{PreviewAction, PreviewToggle};

use crate::i18n::gettext;

/// When a started preview's button turns back to Play.
pub enum RevertWhen {
    /// When this player stops playing (its end, a Stop, another preview).
    NotPlaying(gtk::MediaFile),
    /// After the pattern's length: a vibration has no player to watch.
    After(Duration),
}

/// Which row of one list previews now, and its button with its Play tooltip.
#[derive(Default)]
struct PreviewState {
    toggle: PreviewToggle,
    active: Option<(gtk::Button, String)>,
}

impl PreviewState {
    fn revert(&mut self) {
        if let Some((btn, tooltip)) = self.active.take() {
            show_play(&btn, &tooltip);
        }
    }
}

/// One list's preview: which row plays, and how to stop it.
#[derive(Clone)]
pub struct Preview(Rc<Shared>);

struct Shared {
    state: RefCell<PreviewState>,
    stop: Box<dyn Fn()>,
}

impl Preview {
    /// `stop` ends the sound or pattern.
    pub fn new(stop: impl Fn() + 'static) -> Self {
        Self(Rc::new(Shared { state: RefCell::default(), stop: Box::new(stop) }))
    }

    fn state(&self) -> std::cell::RefMut<'_, PreviewState> {
        self.0.state.borrow_mut()
    }

    /// Stop the playing preview, if any, and turn its button back.
    pub fn stop(&self) {
        let stopped = self.state().toggle.stop() == PreviewAction::StopOnly;
        self.stopped(stopped);
    }

    /// Stop the preview of `id` if it is the one playing (a deleted
    /// item's) and turn its button back.
    pub fn stop_if(&self, id: &str) {
        let stopped = self.state().toggle.stop_if(id) == PreviewAction::StopOnly;
        self.stopped(stopped);
    }

    // The stop runs unborrowed: it may report the player's end, which reverts.
    fn stopped(&self, stopped: bool) {
        if stopped {
            self.state().revert();
            self.run_stop();
        }
    }

    fn run_stop(&self) {
        (self.0.stop)();
    }
}

pub const PLAY_ICON: &str = "media-playback-start-symbolic";
pub const STOP_ICON: &str = "media-playback-stop-symbolic";

fn show_play(btn: &gtk::Button, tooltip: &str) {
    btn.set_icon_name(PLAY_ICON);
    btn.set_tooltip_text(Some(tooltip));
}

fn show_stop(btn: &gtk::Button) {
    btn.set_icon_name(STOP_ICON);
    btn.set_tooltip_text(Some(&gettext("Stop preview")));
}

/// Stop `preview` when `page` is hidden (Back, Save, a pick, a page
/// pushed over it).
pub fn stop_when_hidden(page: &adw::NavigationPage, preview: &Preview) {
    let preview = preview.clone();
    page.connect_hidden(move |_| preview.stop());
}

/// Add the row's Play/Stop button (`preview_button_for`).
pub fn add_preview_button(
    row: &adw::ActionRow,
    id: &str,
    tooltip: String,
    preview: &Preview,
    play: impl Fn() -> Result<RevertWhen, String> + 'static,
) -> gtk::Button {
    let button = gtk::Button::builder()
        .css_classes(["flat", "circular"])
        .valign(gtk::Align::Center)
        .build();
    preview_button_for(&button, id, tooltip, preview, play);
    row.add_suffix(&button);
    button
}

/// Make `button` the Play/Stop button of `id`: a tap on the playing
/// one stops it, any other tap stops the list's preview and calls `play`.
pub fn preview_button_for(
    button: &gtk::Button,
    id: &str,
    tooltip: String,
    preview: &Preview,
    play: impl Fn() -> Result<RevertWhen, String> + 'static,
) {
    show_play(button, &tooltip);
    // A list rebuilt while this row's preview plays: the new button shows Stop.
    if preview.state().toggle.active_id() == Some(id) {
        show_stop(button);
        preview.state().active = Some((button.clone(), tooltip.clone()));
    }
    let id = id.to_owned();
    let preview = preview.clone();
    button.connect_clicked(move |btn| {
        let action = preview.state().toggle.request(&id);
        preview.state().revert();
        let PreviewAction::StopAndStart { generation, .. } = action else {
            if action == PreviewAction::StopOnly {
                preview.run_stop();
            }
            return;
        };
        // Nothing plays: Play stays, the preview it replaced stops too
        // (as a play would stop it), and it says why.
        let when = match play() {
            Ok(when) => when,
            Err(why) => {
                preview.run_stop();
                preview.state().toggle.timer_should_revert(generation);
                crate::db::show_failure(btn, why);
                return;
            }
        };
        show_stop(btn);
        preview.state().active = Some((btn.clone(), tooltip.clone()));
        // Only this play's own end reverts: a Stop or another row moved the generation on.
        let preview = preview.clone();
        let revert = move || {
            let mut state = preview.state();
            if state.toggle.timer_should_revert(generation) {
                state.revert();
            }
        };
        match when {
            RevertWhen::NotPlaying(media) => {
                media.connect_notify_local(Some("playing"), move |m, _| {
                    if !m.is_playing() {
                        revert();
                    }
                });
            }
            RevertWhen::After(after) => {
                glib::timeout_add_local_once(after, revert);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A list rebuilt while its preview plays (a rename, an import)
    /// shows Stop on the new row, and a tap there stops it.
    #[test]
    fn a_rebuilt_row_of_the_playing_preview_shows_stop() {
        crate::gtk_test::run(|| {
            let (preview, stops) = crate::gtk_test::recording_preview(|| true);
            let add = |row: &adw::ActionRow| {
                add_preview_button(row, "a", "Preview".into(), &preview, || Ok(RevertWhen::After(Duration::from_secs(60))))
            };
            add(&adw::ActionRow::new()).emit_clicked();
            let rebuilt = add(&adw::ActionRow::new());
            assert_eq!(rebuilt.icon_name().as_deref(), Some(STOP_ICON));
            assert_eq!(rebuilt.tooltip_text().as_deref(), Some("Stop preview"));
            rebuilt.emit_clicked();
            assert_eq!(stops.borrow().len(), 1);
            assert_eq!(rebuilt.icon_name().as_deref(), Some(PLAY_ICON));
            assert_eq!(rebuilt.tooltip_text().as_deref(), Some("Preview"));
        });
    }

    /// Back, Save or a pick hides the page: its preview stops and its
    /// button shows Play; a page hidden with nothing playing stops nothing.
    #[test]
    fn leaving_a_page_stops_its_preview() {
        crate::gtk_test::run(|| {
            let page = adw::NavigationPage::new(&gtk::Box::new(gtk::Orientation::Vertical, 0), "Patterns");
            let (preview, stops) = crate::gtk_test::recording_preview(|| true);
            stop_when_hidden(&page, &preview);
            let button = crate::gtk_test::start_preview(&preview, "a");
            page.emit_by_name::<()>("hidden", &[]);
            assert_eq!(stops.borrow().len(), 1);
            assert_eq!(button.icon_name().as_deref(), Some(PLAY_ICON));
            page.emit_by_name::<()>("hidden", &[]);
            assert_eq!(stops.borrow().len(), 1, "nothing played");
        });
    }

    /// The pattern chooser and the editor both stop on leaving
    /// (vibration can't run on the host).
    #[test]
    fn both_pattern_pages_stop_their_preview_when_left() {
        use crate::test_src::{fn_body, source};
        for (file, page) in [("vibrations", "push_vibrations_chooser"), ("vibration_editor", "push_pattern_editor")] {
            assert!(fn_body(&source(&format!("src/{file}.rs")), &format!("fn {page}(")).contains("stop_when_hidden(&page, &preview);"), "{file}");
        }
    }
}
