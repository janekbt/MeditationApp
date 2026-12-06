//! Recovery dialog for the "remote data lost" detection.
//!
//! When `Sync::pull` notices that every batch this device previously
//! pushed is gone from the Nextcloud folder, it surfaces
//! `SyncError::RemoteDataLost` instead of silently re-uploading.
//! The status indicator's click handler then opens this dialog so the
//! user explicitly chooses how to recover.
//!
//! The dialog body is the substantive UX surface — the actions
//! themselves delegate to `meditate_core::sync::settings::prepare_push_local_recovery`
//! plus `app.trigger_sync()`. Those primitives are unit-tested
//! separately; this module is a thin GTK shell on top.

use adw::prelude::*;
use gtk::glib;
use glib::clone;

use crate::application::MeditateApplication;
use crate::i18n::gettext;

/// Open the recovery dialog. The user picks one of:
/// - "Push My Data" — re-uploads local state. Wipes the dedup
///   tracker, flags every event un-synced, clears the error display,
///   kicks a fresh sync.
/// - "Wipe Local" — discards local state to match the (empty)
///   remote. Goes through a second confirmation dialog because the
///   action is irreversible.
/// - "Cancel" — closes without changing anything; the indicator
///   remains in warning state until the user picks again.
pub fn show(app: &MeditateApplication) {
    let dialog = adw::AlertDialog::builder()
        .heading(gettext("Remote data appears wiped"))
        .body(gettext(
            "The Nextcloud folder no longer contains any of the batches \
             this device previously synced. Has the Meditate folder been \
             deleted on the server?\n\n\
             Choose how to recover:"))
        .default_response("cancel")
        .close_response("cancel")
        .build();

    dialog.add_response("cancel", &gettext("Cancel"));
    dialog.add_response("wipe", &gettext("Wipe Local"));
    dialog.add_response("push", &gettext("Push My Data"));
    // Push is suggested — typical recovery, the user kept their local
    // data and wants the remote to match. Wipe is destructive — its
    // own confirmation step (see `confirm_wipe_local`) catches stray
    // taps. Cancel is the safe default if the user is unsure.
    dialog.set_response_appearance("push", adw::ResponseAppearance::Suggested);
    dialog.set_response_appearance("wipe", adw::ResponseAppearance::Destructive);

    dialog.connect_response(Some("push"), clone!(
        #[weak] app,
        move |_, _| {
            run_recovery(&app, "recovery.push_local", meditate_core::sync::settings::prepare_push_local_recovery, || app.trigger_sync());
        },
    ));
    dialog.connect_response(Some("wipe"), clone!(
        #[weak] app,
        move |_, _| confirm_wipe_local(&app),
    ));

    let parent = app.active_window();
    dialog.present(parent.as_ref());
}

/// A recovery's one write (`prepare`, unit-tested in core's
/// `sync::settings`), then `then` (its refresh and sync). A failure
/// changed nothing, so it can be tried again; it says so.
fn run_recovery<E: std::fmt::Debug + 'static>(
    app: &MeditateApplication,
    tag: &str,
    prepare: impl FnOnce(&meditate_core::Database) -> Result<(), E>,
    then: impl FnOnce(),
) {
    if crate::db::write_ok_in_view(tag, &app.with_db(prepare), crate::db::Failed::Save) {
        meditate_core::log(tag, "prepared, syncing");
        then();
    }
}

/// Second confirmation step for "Wipe Local". The first dialog was
/// "remote data lost — what now?"; users who picked "Wipe Local"
/// there might still misclick. This step is explicit about
/// irreversibility before any destructive write happens.
fn confirm_wipe_local(app: &MeditateApplication) {
    let dialog = adw::AlertDialog::builder()
        .heading(gettext("Wipe local data?"))
        .body(gettext(
            "This permanently deletes every session, label, and event \
             stored on this device. Your Nextcloud account, sync settings, \
             and app preferences are kept.\n\n\
             This cannot be undone."))
        .default_response("cancel")
        .close_response("cancel")
        .build();

    dialog.add_response("cancel", &gettext("Cancel"));
    dialog.add_response("wipe", &gettext("Wipe Local Data"));
    dialog.set_response_appearance("wipe", adw::ResponseAppearance::Destructive);

    dialog.connect_response(Some("wipe"), clone!(
        #[weak] app,
        move |_, _| {
            run_recovery(&app, "recovery.wipe_local", meditate_core::sync::settings::prepare_wipe_local_recovery, || {
                // Every authored row is gone: every view re-reads.
                app.data_changed(meditate_core::db::Refresh::ALL);
                app.trigger_sync();
            });
        },
    ));

    let parent = app.active_window();
    dialog.present(parent.as_ref());
}

#[cfg(test)]
mod tests {
    /// A recovery whose write failed used to look as if it ran.
    #[test]
    fn a_recovery_that_cant_prepare_starts_no_sync() {
        crate::gtk_test::run(|| {
            use std::cell::Cell;
            let synced = Cell::new(0);
            let prepare = |_: &meditate_core::Database| Err::<(), _>("disk full");
            let app = crate::application::MeditateApplication::new();
            super::run_recovery(&app, "recovery.test", prepare, || synced.set(synced.get() + 1));
            assert_eq!(synced.get(), 0, "no database");
            let (app, _window, _nav) = crate::gtk_test::chooser_host();
            super::run_recovery(&app, "recovery.test", prepare, || synced.set(synced.get() + 1));
            assert_eq!(synced.get(), 0, "a failed write");
            super::run_recovery(&app, "recovery.test", |_| Ok::<(), ()>(()), || synced.set(synced.get() + 1));
            assert_eq!(synced.get(), 1, "a write that landed syncs");
        });
    }
}
