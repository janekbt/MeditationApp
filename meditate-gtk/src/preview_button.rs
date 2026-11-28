//! The Play/Stop button on each row of the sound, guided-file and
//! pattern lists. One preview per list: core's `PreviewToggle` decides
//! start, stop and supersede; this holds the button showing Stop.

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
pub struct PreviewState {
    toggle: PreviewToggle,
    active: Option<(gtk::Button, String)>,
}

pub type Preview = Rc<RefCell<PreviewState>>;

impl PreviewState {
    fn revert(&mut self) {
        if let Some((btn, tooltip)) = self.active.take() {
            show_play(&btn, &tooltip);
        }
    }

    /// Forget the preview of `id` if it is the one playing (a deleted
    /// item's) and turn its button back; true when the caller must stop it.
    pub fn stop_if(&mut self, id: &str) -> bool {
        let stopped = self.toggle.stop_if(id) == PreviewAction::StopOnly;
        if stopped {
            self.revert();
        }
        stopped
    }
}

fn show_play(btn: &gtk::Button, tooltip: &str) {
    btn.set_icon_name("media-playback-start-symbolic");
    btn.set_tooltip_text(Some(tooltip));
}

fn show_stop(btn: &gtk::Button) {
    btn.set_icon_name("media-playback-stop-symbolic");
    btn.set_tooltip_text(Some(&gettext("Stop preview")));
}

/// Add the row's Play/Stop button: a tap on a playing row calls `stop`,
/// any other tap stops the list's preview and calls `play`.
pub fn add_preview_button(
    row: &adw::ActionRow,
    id: &str,
    tooltip: String,
    preview: &Preview,
    stop: impl Fn() + 'static,
    play: impl Fn() -> RevertWhen + 'static,
) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name("media-playback-start-symbolic")
        .tooltip_text(&tooltip)
        .css_classes(["flat", "circular"])
        .valign(gtk::Align::Center)
        .build();
    // A list rebuilt while this row's preview plays: the new button shows Stop.
    if preview.borrow().toggle.active_id() == Some(id) {
        show_stop(&button);
        preview.borrow_mut().active = Some((button.clone(), tooltip.clone()));
    }
    let id = id.to_owned();
    let preview = preview.clone();
    button.connect_clicked(move |btn| {
        let action = preview.borrow_mut().toggle.request(&id);
        preview.borrow_mut().revert();
        let PreviewAction::StopAndStart { generation, .. } = action else {
            if action == PreviewAction::StopOnly {
                stop();
            }
            return;
        };
        let when = play();
        show_stop(btn);
        preview.borrow_mut().active = Some((btn.clone(), tooltip.clone()));
        // Only this play's own end reverts: a Stop or another row moved the generation on.
        let preview = preview.clone();
        let revert = move || {
            let mut state = preview.borrow_mut();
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
    row.add_suffix(&button);
    button
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A list rebuilt while its preview plays (a rename, an import)
    /// shows Stop on the new row, and a tap there stops it.
    #[test]
    fn a_rebuilt_row_of_the_playing_preview_shows_stop() {
        crate::gtk_test::run(|| {
            let preview = Preview::default();
            let stops = Rc::new(Cell::new(0));
            let add = |row: &adw::ActionRow| {
                let stops = stops.clone();
                add_preview_button(row, "a", "Preview".into(), &preview, move || stops.set(stops.get() + 1), || {
                    RevertWhen::After(Duration::from_secs(60))
                })
            };
            add(&adw::ActionRow::new()).emit_clicked();
            let rebuilt = add(&adw::ActionRow::new());
            assert_eq!(rebuilt.icon_name().as_deref(), Some("media-playback-stop-symbolic"));
            assert_eq!(rebuilt.tooltip_text().as_deref(), Some("Stop preview"));
            rebuilt.emit_clicked();
            assert_eq!(stops.get(), 1);
            assert_eq!(rebuilt.icon_name().as_deref(), Some("media-playback-start-symbolic"));
            assert_eq!(rebuilt.tooltip_text().as_deref(), Some("Preview"));
        });
    }
}
