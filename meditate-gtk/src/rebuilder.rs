//! The rebuild of a chooser page's rows (bells, sounds, presets,
//! labels, patterns, guided files).

use std::rc::{Rc, Weak};

use gtk::prelude::*;

/// Rebuilds one page's rows. Every copy is weak, so rows, dialogs and
/// the Timer may hold one: the page holds the only strong reference,
/// and closing the page frees it with its rows.
#[derive(Clone, Debug, Default)]
pub(crate) struct Rebuilder(Weak<Box<dyn Fn()>>);

impl Rebuilder {
    /// `build` rebuilds the rows; it gets the page's `Rebuilder` to
    /// hand to the rows it makes.
    pub(crate) fn new(page: &impl IsA<gtk::Widget>, build: impl Fn(&Rebuilder) + 'static) -> Self {
        let build: Rc<Box<dyn Fn()>> = Rc::new_cyclic(|me| {
            let me = Self(me.clone());
            Box::new(move || build(&me))
        });
        let me = Self(Rc::downgrade(&build));
        // The page's own handler keeps the rebuild as long as the page lives.
        page.as_ref().connect_destroy(move |_| {
            let _ = &build;
        });
        me
    }

    /// Rebuild the rows; nothing once the page is gone.
    pub(crate) fn rebuild(&self) {
        if let Some(build) = self.0.upgrade() {
            build();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use adw::prelude::*;
    use std::cell::Cell;

    /// The rebuild runs while its page lives, also from inside itself,
    /// holds no part of the page, and does nothing once the page is gone.
    #[test]
    fn a_rebuilder_lives_as_long_as_its_page() {
        crate::gtk_test::run(|| {
            let group = adw::PreferencesGroup::new();
            let page = adw::NavigationPage::new(&group, "Chooser");
            let runs = Rc::new(Cell::new(0));
            let counted = runs.clone();
            let rebuilder = Rebuilder::new(&page, move |me| {
                group.set_title("rows");
                counted.set(counted.get() + 1);
                if counted.get() == 2 {
                    me.rebuild();
                }
            });
            rebuilder.rebuild();
            assert_eq!(runs.get(), 1);
            rebuilder.rebuild();
            assert_eq!(runs.get(), 3, "a rebuild from inside a rebuild runs");
            let weak = page.downgrade();
            drop(page);
            assert!(weak.upgrade().is_none(), "the page is freed");
            rebuilder.rebuild();
            assert_eq!(runs.get(), 3, "gone with its page");
        });
    }
}
