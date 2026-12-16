use meditate_core::db::Refresh;
use adw::prelude::*;
use gtk::{gio, glib};

use crate::application::MeditateApplication;
use crate::i18n::{gettext, ngettext, pgettext};
use glib::clone;
use meditate_core::goal::{
    daily_goal_mins_from_db, write_daily_goal_mins,
    DAILY_GOAL_DEFAULT, DAILY_GOAL_MAX, DAILY_GOAL_MIN,
};

/// The Nextcloud Sync field the headerbar sync status lands on.
pub enum SyncField { Url, Password }

pub fn show_preferences(app: &MeditateApplication) {
    show_preferences_at(app, None);
}

/// Open Preferences; with a field, on the Nextcloud Sync page with that
/// field focused (the headerbar sync status).
pub fn show_preferences_at(app: &MeditateApplication, sync_field: Option<SyncField>) {
    preferences_dialog(app, sync_field).present(app.active_window().as_ref());
}

/// The Preferences dialog, not yet shown.
fn preferences_dialog(app: &MeditateApplication, sync_field: Option<SyncField>) -> adw::PreferencesDialog {
    let app = app.clone();
    // The Bluetooth Test should hear the current output.
    crate::sound::refresh_bluetooth(&app);

    let dialog = adw::PreferencesDialog::builder()
        .title(gettext("Preferences"))
        .search_enabled(false)
        // Large target: AdwDialog clamps to the available window height, so
        // this effectively asks "take the whole window" without locking a
        // hard minimum that would force scrolling inside a short window.
        .content_height(900)
        .build();

    // The pages the list's rows open.
    let [general, appearance, sound, sync, data] = std::array::from_fn(|_| adw::PreferencesPage::new());

    general.add(&language_group(&app, &general));

    // ── Appearance group ──────────────────────────────────────────────────────

    let appearance_group = adw::PreferencesGroup::new();
    let black = app.with_db(meditate_core::settings_keys::black_session_screen_from_db).and_then(Result::ok);
    let black_switch = adw::SwitchRow::builder()
        .title(gettext("Black Session Screen"))
        .subtitle(gettext("Off: the session screen follows the light or dark theme"))
        .active(black.unwrap_or(true))
        .build();
    if black.is_none() {
        unreadable_row(&black_switch);
    }
    let weak = app.downgrade();
    crate::db::save_switch(&black_switch, black_switch.is_active(), "black_session_screen.write", move |on| {
        weak.upgrade()?.with_db(|db| db.set_setting(meditate_core::settings_keys::BLACK_SESSION_SCREEN_KEY, meditate_core::settings_keys::format_bool(on)))
    }, || {});
    appearance_group.add(&black_switch);
    appearance.add(&appearance_group);

    // ── Statistics group ──────────────────────────────────────────────────────

    let stats_group = adw::PreferencesGroup::builder()
        .title(gettext("Statistics"))
        .build();

    // Daily meditation goal — drives the ring on the Stats tab
    // and the heatmap thresholds.
    let stored_goal = app.with_db(daily_goal_mins_from_db).and_then(Result::ok);
    let current_goal_mins = stored_goal.unwrap_or(DAILY_GOAL_DEFAULT);
    let goal_row = adw::SpinRow::builder()
        .title(gettext("Daily goal"))
        .subtitle(gettext("Minutes per day, shown as the ring on the Stats tab"))
        .adjustment(&gtk::Adjustment::new(
            current_goal_mins as f64,
            DAILY_GOAL_MIN as f64,
            DAILY_GOAL_MAX as f64,
            1.0,
            5.0,
            0.0,
        ))
        // Holding a button speeds up, up to the page step per tick.
        .climb_rate(5.0)
        .digits(0)
        .build();
    if stored_goal.is_none() {
        unreadable_row(&goal_row);
    }
    // Held + saves once the number rests, and on close (#363).
    let settle = crate::volume_row::Settle::default();
    goal_row.connect_notify_local(Some("value"), clone!(
        #[weak] app,
        #[strong] settle,
        move |row, _| {
            let (app, row, val) = (app.clone(), row.clone(), row.value() as i64);
            settle.later(move || {
                let written = app.with_db(|db| write_daily_goal_mins(db, val));
                crate::db::write_ok(&row, "goal.write", written, crate::db::Failed::Save);
            });
        }
    ));
    stats_group.add(&goal_row);

    general.add(&stats_group);

    // ── Bluetooth group ───────────────────────────────────────────────────────
    // The wake-up lead-in: a soft noise before each bell on a Bluetooth
    // output, read as each bell starts (`crate::sound`).

    let bluetooth_group = adw::PreferencesGroup::builder()
        .title(gettext("Bluetooth"))
        .description(gettext("Bluetooth devices fall asleep after 30 to 60 seconds of silence. Waking up, they swallow the start of a bell, short bells even entirely. The lead-in wakes them first with a soft noise; each device needs a different time for this. Wait 30 to 60 seconds before each test:\nNo bell: increase the length.\nNoise, then bell: decrease the length.\nOnly the bell: just right."))
        .build();
    use meditate_core::lead_in;
    let ms = |ms: u32| f64::from(ms) / 1000.0;
    let stored = app
        .with_db(|db| {
            Ok::<_, meditate_core::db::DbError>((
                meditate_core::settings_keys::bluetooth_wake_lead_in_from_db(db)?,
                meditate_core::settings_keys::bluetooth_wake_lead_in_ms_from_db(db)?,
            ))
        })
        .and_then(Result::ok);
    let (lead_on, lead_ms) = stored.unwrap_or((false, lead_in::MIN_MS));
    let lead_switch = adw::SwitchRow::builder()
        .title(gettext("Wake-up Lead-in for Bluetooth"))
        .active(lead_on)
        .build();
    if stored.is_none() {
        unreadable_row(&lead_switch);
    }
    let weak = app.downgrade();
    crate::db::save_switch(&lead_switch, lead_switch.is_active(), "lead_in.write", move |on| {
        weak.upgrade()?.with_db(|db| meditate_core::settings_keys::write_bluetooth_wake_lead_in(db, on))
    }, || {});
    let length_row = adw::SpinRow::builder()
        .title(gettext("Length (Seconds)"))
        .adjustment(&gtk::Adjustment::new(ms(lead_ms), ms(lead_in::MIN_MS), ms(lead_in::MAX_MS), 0.01, 0.10, 0.0))
        .climb_rate(0.01)
        .digits(2)
        .build();
    lead_switch.bind_property("active", &length_row, "sensitive").sync_create().build();
    let length_settle = crate::volume_row::Settle::default();
    length_row.connect_notify_local(Some("value"), clone!(
        #[weak] app,
        #[strong] length_settle,
        move |row, _| {
            let (app, row, secs) = (app.clone(), row.clone(), row.value());
            length_settle.later(move || {
                let written = app.with_db(|db| meditate_core::settings_keys::write_bluetooth_wake_lead_in_secs(db, secs));
                crate::db::write_ok(&row, "lead_in.write", written, crate::db::Failed::Save);
            });
        }
    ));
    // The woodblock as a bell would ring, with the lead-in; Play turns
    // into Stop while it waits and rings.
    let test_button = gtk::Button::builder()
        .label(gettext("Play"))
        .valign(gtk::Align::Center)
        .build();
    let playing = std::rc::Rc::new(std::cell::Cell::new(false));
    test_button.connect_clicked(clone!(
        #[weak] app,
        #[strong] length_settle,
        move |button| {
            if playing.get() {
                crate::sound::stop_preview();
                return;
            }
            // The lead-in is read from the database: a length still
            // waiting to be saved goes first.
            length_settle.flush();
            let Some(media) = crate::sound::play_bell_preview(&app, crate::db::BUNDLED_WOODBLOCK_UUID, meditate_core::bell_volume::BellVolume::default(), None) else {
                return;
            };
            playing.set(true);
            button.set_label(&gettext("Stop"));
            let button = button.downgrade();
            let playing = playing.clone();
            media.connect_notify_local(Some("playing"), move |m, _| {
                if !m.is_playing() {
                    playing.set(false);
                    if let Some(button) = button.upgrade() {
                        button.set_label(&gettext("Play"));
                    }
                }
            });
        }
    ));
    let test_row = adw::ActionRow::builder()
        .title(gettext("Test"))
        .build();
    test_row.add_suffix(&test_button);
    bluetooth_group.add(&lead_switch);
    bluetooth_group.add(&length_row);
    bluetooth_group.add(&test_row);
    sound.add(&bluetooth_group);

    let backup_group = adw::PreferencesGroup::builder()
        .title(gettext("Backup"))
        .description(gettext("Export your session log to a CSV file, or restore from one."))
        .build();

    let export_btn = file_row(&backup_group, &gettext("Export session log"), &gettext("Save every session to a CSV file"), "document-save-symbolic", &gettext("Export"));
    let import_btn = file_row(&backup_group, &gettext("Import from Meditate CSV"), &gettext("Restore sessions from a file exported above"), "document-open-symbolic", &gettext("Import"));

    data.add(&backup_group);

    let migrate_group = adw::PreferencesGroup::builder()
        .title(gettext("Migrate"))
        .description(gettext("Import sessions from another meditation app."))
        .build();

    let it_btn = file_row(&migrate_group, &gettext("Import from Insight Timer"), &gettext("Upload an Insight Timer CSV export"), "document-open-symbolic", &gettext("Import Insight Timer CSV"));
    let ma_btn = file_row(&migrate_group, &gettext("Import from Meditation Assistant"), &gettext("Upload a Meditation Assistant CSV export"), "document-open-symbolic", &gettext("Import Meditation Assistant CSV"));

    data.add(&migrate_group);

    // ── Nextcloud sync group ──────────────────────────────────────────────
    //
    // Opt-in: the rows are blank on a fresh install. Saving here writes
    // URL+username to the sync_state KV (`sync_settings`) and the
    // password to libsecret (`keychain`). The password row stays blank
    // on dialog reopen — leaving it blank on Save means "keep the
    // currently-stored password".

    let sync_group = adw::PreferencesGroup::builder()
        .description(format!(
            "{} {}",
            gettext("Sync sessions, labels, and preferences between your devices via your own Nextcloud server."),
            gettext("Use the WebDAV address from Files → Files settings, and an app password from Personal settings → Security."),
        ))
        .build();

    let url_row = adw::EntryRow::builder()
        .title(gettext("WebDAV URL"))
        .input_purpose(gtk::InputPurpose::Url)
        .build();
    let username_row = adw::EntryRow::builder()
        .title(gettext("Username"))
        .build();
    let password_row = adw::PasswordEntryRow::builder()
        .title(gettext("App password"))
        .build();
    // Helps the user understand that empty password is non-destructive.
    password_row.add_css_class("monospace");

    // Pre-fill from previously-saved values. Password stays blank by
    // design — we don't echo what's in the keychain.
    if let Some(account) = app
        .with_db(meditate_core::sync::settings::nextcloud_account_from_db)
        .and_then(std::result::Result::ok)
        .flatten()
    {
        url_row.set_text(&account.url);
        username_row.set_text(&account.username);
    }

    sync_group.add(&url_row);
    sync_group.add(&username_row);
    sync_group.add(&password_row);

    // Test connection — runs a single PROPFIND against the entered
    // URL+credentials, doesn't persist anything. Useful to verify
    // before saving (the more common case: an app-password got
    // revoked on the Nextcloud server and the user wants to confirm
    // the new one works). Reads from form fields; if the password
    // field is blank, falls back to the saved keychain entry so the
    // "URL and username are right but is the keyring still good?"
    // workflow doesn't require re-typing.
    let test_row = adw::ActionRow::builder()
        .title(gettext("Test connection"))
        .subtitle(gettext("Verify the URL and credentials reach your Nextcloud."))
        .activatable(true)
        .build();
    let test_btn = gtk::Button::builder()
        .label(gettext("_Test"))
        .use_underline(true)
        .valign(gtk::Align::Center)
        .css_classes(["flat"])
        .build();
    test_row.add_suffix(&test_btn);
    test_row.set_activatable_widget(Some(&test_btn));
    // Note: test_row is added to sync_group below, AFTER save_row, so
    // the save action sits closer to the input fields and Test reads
    // as a secondary verification step.

    // The form's text, read as a job starts.
    let form = {
        let (url, username, password) = (url_row.downgrade(), username_row.downgrade(), password_row.downgrade());
        std::rc::Rc::new(move || Some((url.upgrade()?.text().to_string(), username.upgrade()?.text().to_string(), password.upgrade()?.text().to_string())))
    };
    // Test and Save are data jobs: the keyring may ask to be unlocked,
    // so they wait off the main thread, the window drawn but taking no
    // clicks (and, for Save, refusing to close) until they end.
    on_click(&test_btn, &app, &dialog, {
        let (form, test_btn) = (form.clone(), test_btn.downgrade());
        move |app, dialog| {
            let (fields, test_btn) = (form(), test_btn.clone());
            async move {
                use meditate_core::sync::credentials::{prepare_test, test_connection};
                let Some((url, username, typed)) = fields else { return };
                let failed = gettext("The test couldn't run. Restart Meditate.");
                let checked = while_busy(&app, dialog.upcast_ref(), false, off_main("keychain", failed.clone(), move || {
                    prepare_test(&url, &username, &typed, || stored_password(&url, &username)).map_err(settings_error_text)
                }))
                .await;
                // The network check (up to the connect timeout): only Test
                // waits, the window stays usable. Core logs the detail.
                let toast = match checked {
                    Ok(c) => {
                        let sensitive = |on: bool| {
                            if let Some(b) = test_btn.upgrade() {
                                b.set_sensitive(on);
                            }
                        };
                        sensitive(false);
                        let result = off_main("test_connection", failed, move || {
                            test_connection(&c.url, &c.username, &c.password).map_err(crate::window::failure_reason_text)
                        })
                        .await;
                        sensitive(true);
                        result.map(|()| gettext("Connection OK"))
                    }
                    Err(text) => Err(text),
                };
                match toast {
                    Ok(text) => crate::db::show_toast(&dialog, text),
                    Err(text) => crate::db::show_failure(&dialog, text),
                }
            }
        }
    });

    // Save button as a row suffix — clicking it commits the form.
    let save_row = adw::ActionRow::builder()
        .title(gettext("Save sync settings"))
        .subtitle(gettext("Stores URL and username locally; password goes to your keyring."))
        .activatable(true)
        .build();
    let save_btn = gtk::Button::builder()
        .label(gettext("_Save"))
        .use_underline(true)
        .valign(gtk::Align::Center)
        .css_classes(["suggested-action"])
        .build();
    save_row.add_suffix(&save_btn);
    save_row.set_activatable_widget(Some(&save_btn));
    sync_group.add(&save_row);
    sync_group.add(&test_row);

    on_click(&save_btn, &app, &dialog, {
        let password_row = password_row.downgrade();
        move |app, dialog| {
            let (fields, password_row) = (form(), password_row.clone());
            async move {
                let Some((url, username, typed)) = fields else { return };
                match while_busy(&app, dialog.upcast_ref(), true, save_sync_settings(&app, url, username, typed)).await {
                    Ok(stored) => {
                        if let (true, Some(row)) = (stored, password_row.upgrade()) {
                            row.set_text("");
                        }
                        // Password and account are in: the first sync can start.
                        app.trigger_sync();
                        crate::db::show_toast(&dialog, gettext("Sync settings saved"));
                    }
                    Err(text) => crate::db::show_failure(&dialog, text),
                }
            }
        }
    });

    sync.add(&sync_group);

    let danger_group = adw::PreferencesGroup::builder()
        .title(gettext("Danger Zone"))
        .description(gettext("These actions cannot be undone."))
        .build();

    let delete_row = adw::ActionRow::builder()
        .title(gettext("Delete all sessions"))
        .subtitle(gettext("Permanently remove every logged session"))
        .activatable(true)
        .build();
    let delete_btn = gtk::Button::builder()
        .label(gettext("_Delete All"))
        .use_underline(true)
        .valign(gtk::Align::Center)
        .css_classes(["destructive-action"])
        .build();
    delete_row.add_suffix(&delete_btn);
    delete_row.set_activatable_widget(Some(&delete_btn));
    danger_group.add(&delete_row);

    data.add(&danger_group);

    // The list: one row per page, each opening it over the list.
    let list = adw::PreferencesGroup::new();
    page_row(&dialog, &list, &gettext("General"), &general);
    page_row(&dialog, &list, &gettext("Appearance"), &appearance);
    // The Test stops on Back, as on close: its Stop goes with the page.
    page_row(&dialog, &list, &pgettext("preferences page", "Sound"), &sound).connect_hidden(|_| crate::sound::stop_preview());
    let sync_page = page_row(&dialog, &list, &gettext("Nextcloud Sync"), &sync);
    page_row(&dialog, &list, &gettext("Data"), &data);
    let page = adw::PreferencesPage::new();
    page.add(&list);
    dialog.add(&page);

    // Wire the data actions.
    // Export, the imports and Delete All, each a data job.
    on_click(&export_btn, &app, &dialog, |app, dialog| async move { export_session_log(&app, dialog.upcast_ref()).await });
    use meditate_core::data_io::CsvFormat;
    let imports = [
        (&import_btn, gettext("Import Session Log"), CsvFormat::Backup),
        (&it_btn, gettext("Import from Insight Timer"), CsvFormat::InsightTimer),
        (&ma_btn, gettext("Import from Meditation Assistant"), CsvFormat::MeditationAssistant),
    ];
    for (button, title, format) in imports {
        on_click(button, &app, &dialog, move |app, dialog| {
            let title = title.clone();
            async move { import_file(&app, &dialog, &title, format).await }
        });
    }
    on_click(&delete_btn, &app, &dialog, |app, dialog| async move { delete_all(&app, &dialog).await });

    dialog.connect_closed(clone!(
        #[weak] app,
        move |_| {
            crate::volume_row::Settle::flush_all();
            // The Bluetooth Test plays as a preview.
            crate::sound::stop_preview();
            // Any pref can touch Setup; a shown Stats re-reads only if
            // the goal row marked it.
            app.data_changed(Refresh::SETUP);
        }
    ));

    if let Some(field) = sync_field {
        dialog.push_subpage(&sync_page);
        let row = match field { SyncField::Url => url_row, SyncField::Password => password_row.upcast() };
        // Idle: the page must be laid out for its viewport to scroll the
        // focused row into view. The dialog then keeps no cursor in the
        // field (seen on the laptop; the maintainer prefers it), and
        // nothing is selected, so a keystroke can't wipe a saved value.
        glib::idle_add_local_once(move || {
            row.set_position(-1);
            if let Some(text) = row.delegate().and_then(|d| d.downcast::<gtk::Text>().ok()) {
                text.grab_focus_without_selecting();
            }
        });
    }
    dialog
}

/// A row of the Preferences list that opens `page`, titled `title`;
/// the subpage it pushes.
fn page_row(dialog: &adw::PreferencesDialog, list: &adw::PreferencesGroup, title: &str, page: &adw::PreferencesPage) -> adw::NavigationPage {
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    view.set_content(Some(page));
    let subpage = adw::NavigationPage::new(&view, title);
    let row = adw::ActionRow::builder().title(title).activatable(true).build();
    row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
    // A second activation while it slides in would push it twice; one
    // while it slides out opens it again.
    row.connect_activated(clone!(
        #[weak] dialog,
        #[strong] subpage,
        move |_| if !crate::db::in_stack(subpage.upcast_ref()) {
            dialog.push_subpage(&subpage);
        }
    ));
    list.add(&row);
    subpage
}

/// `work` on the blocking pool; a panic there is logged under `scope`
/// and reads as `failed`.
async fn off_main<T: Send + 'static>(
    scope: &str,
    failed: String,
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    gio::spawn_blocking(work).await.unwrap_or_else(|_| {
        meditate_core::log(scope, "worker thread panicked");
        Err(failed)
    })
}

/// Save's work, in the order a sync needs: the typed password into the
/// keyring (an empty field keeps the stored one, which must exist), then
/// the account, which records no event and so starts no sync. Whether
/// a password was stored, or the notice of what failed.
async fn save_sync_settings(app: &MeditateApplication, url: String, username: String, typed: String) -> Result<bool, String> {
    use meditate_core::sync::credentials::{prepare_save, PasswordAction};
    let plan = off_main("keychain", crate::db::failed_text(crate::db::Failed::Save), move || {
        let plan = prepare_save(&url, &username, &typed, || stored_password(&url, &username)).map_err(settings_error_text)?;
        if let PasswordAction::Store(password) = &plan.password {
            crate::keychain::store_password(&plan.url, &plan.username, password).map_err(store_error_text)?;
        }
        Ok(plan)
    })
    .await?;
    let stored = matches!(plan.password, PasswordAction::Store(_));
    match app.with_db_blocking(move |db| meditate_core::sync::settings::set_nextcloud_account(db, &plan.url, &plan.username)).await {
        Some(Ok(())) => Ok(stored),
        failed => {
            meditate_core::log("sync.settings", &format!("save failed: {failed:?}"));
            Err(crate::db::failed_text(crate::db::Failed::Save))
        }
    }
}

/// The stored password for the trimmed fields; a failed read is logged.
fn stored_password(url: &str, username: &str) -> Result<Option<String>, meditate_core::sync::credentials::KeyringError> {
    crate::keychain::read_password(url.trim(), username.trim()).inspect_err(|e| {
        meditate_core::log("keychain", &format!("read failed: {e:?}"));
    })
}

/// What Save says when the password couldn't be stored; the cause is logged.
fn store_error_text(e: meditate_core::sync::credentials::KeyringError) -> String {
    use meditate_core::sync::credentials::KeyringError;
    match e {
        KeyringError::NoKeyring => no_keyring_text(),
        KeyringError::Failed(e) => {
            meditate_core::log("keychain", &format!("store failed: {e}"));
            gettext("The password couldn't be saved in the keyring. Unlock your keyring and try again.")
        }
    }
}

/// What Save, Test and the sync status say when there is no keyring.
pub(crate) fn no_keyring_text() -> String {
    no_keyring_text_in(oo7::ashpd::is_sandboxed())
}

/// Inside Flatpak the app may only use the desktop's secret portal, so
/// that is what is missing, not a keyring.
fn no_keyring_text_in(flatpak: bool) -> String {
    if flatpak {
        gettext("No secret portal found to keep the password safe. Your desktop needs one for Meditate to sync.")
    } else {
        gettext("No keyring found to keep the password safe. Install a keyring service, then try again.")
    }
}

/// What a Test or Save that can't start says.
fn settings_error_text(e: meditate_core::sync::credentials::SyncSettingsError) -> String {
    use meditate_core::sync::credentials::SyncSettingsError;
    match e {
        SyncSettingsError::EmptyUrl | SyncSettingsError::EmptyUsername => gettext("Enter URL and username"),
        SyncSettingsError::NoPassword => gettext("Enter a password"),
        SyncSettingsError::KeyringFailed => gettext("The password couldn't be read from the keyring. Unlock your keyring and try again."),
        SyncSettingsError::NoKeyring => no_keyring_text(),
        // Before sending anything: http would carry the password in the clear.
        SyncSettingsError::InsecureUrl => gettext("URL must start with https://"),
    }
}

// ── Data actions ─────────────────────────────────────────────────────────

/// A data row whose flat icon button does the row's job; returns
/// the button for wiring.
fn file_row(group: &adw::PreferencesGroup, title: &str, subtitle: &str, icon: &str, tooltip: &str) -> gtk::Button {
    let row = adw::ActionRow::builder().title(title).subtitle(subtitle).activatable(true).build();
    let btn = gtk::Button::builder()
        .icon_name(icon)
        .valign(gtk::Align::Center)
        .tooltip_text(tooltip)
        .css_classes(["flat"])
        .build();
    row.add_suffix(&btn);
    row.set_activatable_widget(Some(&btn));
    group.add(&row);
    btn
}

/// The CSV export, from its file dialog to the toast on `anchor`; the
/// writing runs off the main thread.
pub async fn export_session_log(app: &MeditateApplication, anchor: &gtk::Widget) {
    let file_dialog = export_dialog(meditate_core::time::now_local_naive());
    let parent = app.active_window();
    let Ok(file) = file_dialog.save_future(parent.as_ref()).await else { return; };
    let Some(path) = file.path() else { return; };
    match while_busy(app, anchor, true, crate::data_io::export_csv(app, path)).await {
        Ok(n) => crate::db::show_toast(anchor, ngettext(
            "Exported 1 session",
            "Exported {n} sessions",
            n as u32,
        ).replace("{n}", &n.to_string())),
        Err(e) => {
            meditate_core::log("export", &format!("failed: {e}"));
            crate::db::show_failure(anchor, gettext("Couldn't export. Choose another place to save it, or free up storage."));
        }
    }
}

/// The export's file dialog, suggesting core's name for `now`.
fn export_dialog(now: chrono::NaiveDateTime) -> gtk::FileDialog {
    gtk::FileDialog::builder()
        .title(gettext("Export Session Log"))
        .initial_name(meditate_core::data_io::export_file_name(now))
        .default_filter(&csv_filter())
        .build()
}

fn csv_filter() -> gtk::FileFilter {
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(&gettext("CSV files")));
    filter.add_suffix("csv");
    filter
}

thread_local! {
    /// How many data job steps run, how many of them write, and the
    /// window they keep grey.
    static BUSY: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static WRITING: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static GREY: std::cell::RefCell<Option<gtk::Window>> = const { std::cell::RefCell::new(None) };
}

/// Whether a data job writes now: the window then refuses to close, so
/// the write and its message end in view. A read can be left: nothing
/// is written yet.
pub(crate) fn data_job_writing() -> bool {
    WRITING.get() > 0
}

/// One step of a data job: the main window (or the anchor's) stays grey
/// until the last step ends; released when the step's future is dropped.
struct Busy {
    writes: bool,
}

impl Busy {
    fn new(app: &MeditateApplication, anchor: &gtk::Widget, writes: bool) -> Self {
        // A value still settling writes now, not while the job holds the database.
        crate::volume_row::Settle::flush_all();
        if BUSY.get() == 0 {
            let window = app.main_window().map(Cast::upcast).or_else(|| anchor.root().and_downcast::<gtk::Window>());
            if let Some(w) = &window {
                w.set_sensitive(false);
            }
            GREY.set(window);
        }
        BUSY.set(BUSY.get() + 1);
        WRITING.set(WRITING.get() + u32::from(writes));
        Busy { writes }
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        WRITING.set(WRITING.get() - u32::from(self.writes));
        BUSY.set(BUSY.get() - 1);
        if BUSY.get() == 0 {
            if let Some(w) = GREY.take() {
                w.set_sensitive(true);
            }
        }
    }
}

/// The reading (`writes` false) or database work of an export, import or
/// Delete All, off the main thread (#359): the window stays drawn but
/// takes no clicks, so nothing waits on the database and no second job
/// starts. File choosers and questions run between these steps.
async fn while_busy<R>(app: &MeditateApplication, anchor: &gtk::Widget, writes: bool, work: impl std::future::Future<Output = R>) -> R {
    let _busy = Busy::new(app, anchor, writes);
    work.await
}

/// `job` runs on the main loop after a click on `button`.
fn on_click<F: std::future::Future<Output = ()> + 'static>(
    button: &gtk::Button,
    app: &MeditateApplication,
    dialog: &adw::PreferencesDialog,
    job: impl Fn(MeditateApplication, adw::PreferencesDialog) -> F + 'static,
) {
    let (app, dialog) = (app.downgrade(), dialog.downgrade());
    button.connect_clicked(move |_| {
        let (Some(app), Some(dialog)) = (app.upgrade(), dialog.upgrade()) else { return; };
        glib::spawn_future_local(job(app, dialog));
    });
}

/// After an import or Delete All: the page behind Preferences re-reads
/// once, as Preferences closes (it refreshes the shown page then), or
/// now when it has closed meanwhile.
fn refresh_after_job(app: &MeditateApplication, dialog: &adw::PreferencesDialog) {
    if dialog.parent().is_some() {
        app.mark_stale(Refresh::ALL);
    } else {
        app.data_changed(Refresh::ALL);
    }
}

/// Delete every session once the user confirms.
async fn delete_all(app: &MeditateApplication, dialog: &adw::PreferencesDialog) {
    let alert = adw::AlertDialog::builder()
        .heading(gettext("Delete Every Session?"))
        .body(gettext("This permanently removes every session in your log. Export a backup first if you want to keep any history."))
        .default_response("cancel")
        .close_response("cancel")
        .build();
    alert.add_response("cancel", &gettext("Cancel"));
    alert.add_response("delete", &gettext("Delete All"));
    alert.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
    if alert.choose_future(Some(dialog)).await != "delete" {
        return;
    }
    let result = while_busy(app, dialog.upcast_ref(), true, crate::data_io::delete_all(app)).await;
    if let Ok(n) = result {
        crate::db::show_toast(dialog, ngettext(
            "Deleted 1 session",
            "Deleted {n} sessions",
            n as u32,
        ).replace("{n}", &n.to_string()));
        refresh_after_job(app, dialog);
    } else {
        crate::db::write_ok(dialog, "delete_all", Some(result), crate::db::Failed::Delete);
    }
}

/// Pick a file and import it (`import_path`).
async fn import_file(
    app: &MeditateApplication,
    dialog: &adw::PreferencesDialog,
    title: &str,
    format: meditate_core::data_io::CsvFormat,
) {
    let file_dialog = gtk::FileDialog::builder().title(title).default_filter(&csv_filter()).build();
    let parent = app.active_window();
    let Ok(file) = file_dialog.open_future(parent.as_ref()).await else { return; };
    let Some(path) = file.path() else { return; };
    import_path(app, dialog, path, format).await;
}

/// Read `path` off the main thread, ask before importing part of it,
/// then write it off the main thread.
async fn import_path(
    app: &MeditateApplication,
    dialog: &adw::PreferencesDialog,
    path: std::path::PathBuf,
    format: meditate_core::data_io::CsvFormat,
) {
    let parsed = match while_busy(app, dialog.upcast_ref(), false, gio::spawn_blocking(move || format.read(&path).map_err(crate::data_io::DataIoError::from))).await {
        Ok(Ok(parsed)) => parsed,
        Ok(Err(e)) => {
            meditate_core::log("import.read", &format!("failed: {e}"));
            crate::db::show_failure(dialog, import_failed_text());
            return;
        }
        Err(_) => {
            meditate_core::log("import.read", "the reader panicked");
            crate::db::show_failure(dialog, import_failed_text());
            return;
        }
    };
    // Part of a file is imported only when the user says so.
    if let Some(question) = parsed.question() {
        let alert = adw::AlertDialog::builder()
            .heading(gettext("Some Lines Can't Be Read"))
            .body(import_question_text(&question))
            .default_response("cancel")
            .close_response("cancel")
            .build();
        alert.add_response("cancel", &gettext("Cancel"));
        alert.add_response("import", &gettext("Import the Rest"));
        alert.set_response_appearance("import", adw::ResponseAppearance::Suggested);
        alert.set_response_enabled("import", question.can_import);
        if alert.choose_future(Some(dialog)).await != "import" {
            return;
        }
    }
    let result = while_busy(app, dialog.upcast_ref(), true, crate::data_io::import_parsed(app, parsed)).await;
    if let Ok(n) = result {
        crate::db::show_toast(dialog, ngettext(
            "Imported 1 session",
            "Imported {n} sessions",
            n as u32,
        ).replace("{n}", &n.to_string()));
        refresh_after_job(app, dialog);
    } else {
        crate::db::write_ok(dialog, "import.write", Some(result), crate::db::Failed::Save);
    }
}

/// What a sessions file that can't be read says.
fn import_failed_text() -> String {
    gettext("Couldn't import this file. Check that it is a sessions export from Meditate, Insight Timer or Meditation Assistant.")
}

fn import_question_text(question: &meditate_core::data_io::ImportQuestion) -> String {
    use meditate_core::data_io::{ImportSentence, Unreadable};
    let sentences: Vec<String> = question
        .sentences()
        .into_iter()
        .map(|sentence| match sentence {
            ImportSentence::Line { line, what } => match what {
                Unreadable::StartTime => gettext("Line {line}: the start time can't be read."),
                Unreadable::Duration => gettext("Line {line}: the duration can't be read."),
            }
            .replace("{line}", &line.to_string()),
            ImportSentence::More(n) => ngettext(
                "{n} more line can't be read either.",
                "{n} more lines can't be read either.",
                n as u32,
            )
            .replace("{n}", &n.to_string()),
            ImportSentence::NothingImportable => gettext("Nothing in this file can be imported. Check that you picked the right format."),
        })
        .collect();
    sentences.join(" ")
}

/// The Language row: System, then each language in its own name. A
/// pick is kept on this device. While it differs from the language
/// Meditate started in, a banner at the top of `page` offers to restart
/// into it.
fn language_group(app: &MeditateApplication, page: &adw::PreferencesPage) -> adw::PreferencesGroup {
    use meditate_core::settings_keys::{language_at, language_from_db, language_row, restart_needed, set_language, LANGUAGES};
    let system = gettext("System");
    let names: Vec<&str> = std::iter::once(system.as_str()).chain(LANGUAGES.iter().map(|(_, name)| *name)).collect();
    let row = adw::ComboRow::builder()
        .title(gettext("Language"))
        .model(&gtk::StringList::new(&names))
        .build();
    let stored = app.with_db(language_from_db).and_then(Result::ok);
    let shown = std::rc::Rc::new(std::cell::Cell::new(language_row(stored.flatten()) as u32));
    row.set_selected(shown.get());
    // Up while the pick isn't the language Meditate runs in.
    let banner = adw::Banner::builder()
        .title(gettext("Restart Meditate to use the new language"))
        .button_label(gettext("Restart"))
        .revealed(stored.is_some_and(|code| restart_needed(code, crate::started_language())))
        .build();
    banner.connect_button_clicked(clone!(#[weak] app, move |_| crate::restart(&app)));
    page.set_banner(Some(&banner));
    if stored.is_none() {
        unreadable_row(&row);
    }
    row.connect_selected_notify(clone!(
        #[weak] app,
        move |row| {
            if row.selected() == shown.get() {
                return;
            }
            let code = language_at(row.selected() as usize);
            if !crate::db::write_ok(row, "language.write", app.with_db(|db| set_language(db, code)), crate::db::Failed::Save) {
                row.set_selected(shown.get());
                return;
            }
            shown.set(row.selected());
            banner.set_revealed(restart_needed(code, crate::started_language()));
        }
    ));
    let group = adw::PreferencesGroup::new();
    group.add(&row);
    group
}

/// A row whose stored value can't be read: it can't be changed (a step
/// would store its stand-in value), said on the dialog once it shows.
fn unreadable_row(row: &impl IsA<gtk::Widget>) {
    row.set_sensitive(false);
    let row = row.clone().upcast::<gtk::Widget>();
    glib::idle_add_local_once(move || crate::db::show_failure(&row, crate::db::read_failed_text()));
}

#[cfg(test)]
mod tests {
    use adw::prelude::*;

    /// The suggested export name is core's, as on Android.
    #[test]
    fn the_export_takes_its_name_from_core() {
        crate::gtk_test::run(|| {
            let now = chrono::NaiveDate::from_ymd_opt(2026, 12, 7).unwrap().and_hms_opt(9, 5, 3).unwrap();
            assert_eq!(super::export_dialog(now).initial_name().as_deref(), Some("meditate-backup-2026-12-07_090503.csv"));
        });
    }

    /// Preferences over a main window that is never shown.
    fn preferences() -> (crate::application::MeditateApplication, crate::window::MeditateWindow, adw::PreferencesDialog) {
        let (app, window) = crate::gtk_test::log_host();
        let dialog = super::preferences_dialog(&app, None);
        dialog.present(Some(&window));
        (app, window, dialog)
    }

    /// The page a Preferences row opens: activates the row and returns
    /// the subpage now on top.
    fn open_page(dialog: &adw::PreferencesDialog, title: &str) -> adw::NavigationPage {
        crate::gtk_test::row_in(&dialog.visible_page().unwrap(), title).downcast::<adw::ActionRow>().unwrap().emit_by_name::<()>("activated", &[]);
        shown_subpage(dialog).unwrap_or_else(|| panic!("{title} opened no page"))
    }

    /// The subpage on top of the dialog, if one is pushed.
    fn shown_subpage(dialog: &adw::PreferencesDialog) -> Option<adw::NavigationPage> {
        crate::gtk_test::widgets_in(dialog).into_iter()
            .find_map(|w| w.downcast::<adw::NavigationView>().ok())
            .filter(|nav| nav.navigation_stack().n_items() > 1)
            .and_then(|nav| nav.visible_page())
    }

    fn group_titles(root: &impl IsA<gtk::Widget>) -> Vec<String> {
        crate::gtk_test::widgets_in(root).into_iter()
            .filter_map(|w| w.downcast::<adw::PreferencesGroup>().ok())
            .map(|g| g.title().to_string())
            .collect()
    }

    /// Preferences is one list of five rows, each opening its page with
    /// today's groups; Back (pop) shows the list again.
    #[test]
    fn preferences_open_as_a_list_of_pages() {
        crate::gtk_test::run(|| {
            let (_app, window, dialog) = preferences();
            let list = dialog.visible_page().unwrap();
            let rows: Vec<String> = crate::gtk_test::widgets_in(&list).into_iter()
                .filter_map(|w| w.downcast::<adw::PreferencesRow>().ok())
                .map(|r| r.title().to_string())
                .collect();
            assert_eq!(rows, ["General", "Appearance", "Sound", "Nextcloud Sync", "Data"], "only the rows");
            let pages = [
                ("General", vec!["", "Statistics"]),
                ("Appearance", vec![""]),
                ("Sound", vec!["Bluetooth"]),
                ("Nextcloud Sync", vec![""]),
                ("Data", vec!["Backup", "Migrate", "Danger Zone"]),
            ];
            for (title, groups) in pages {
                let page = open_page(&dialog, title);
                assert_eq!(page.title(), title);
                assert_eq!(group_titles(&page), groups, "{title}");
                dialog.pop_subpage();
                crate::gtk_test::settle();
                assert!(shown_subpage(&dialog).is_none(), "Back shows the list after {title}");
            }
            let general = open_page(&dialog, "General");
            assert!(crate::gtk_test::widgets_in(&general).into_iter().any(|w| w.downcast::<adw::ComboRow>().is_ok()), "the language choice");
            dialog.pop_subpage();
            crate::gtk_test::settle();
            // A second activation while the page slides in opens it once,
            // without libadwaita's "already in navigation stack" critical.
            use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
            let criticals = std::sync::Arc::new(AtomicUsize::new(0));
            let count = criticals.clone();
            let handler = gtk::glib::log_set_handler(Some("Adwaita"), gtk::glib::LogLevels::LEVEL_CRITICAL, false, false, move |_, _, _| { count.fetch_add(1, Relaxed); });
            open_page(&dialog, "Sound");
            open_page(&dialog, "Sound");
            gtk::glib::log_remove_handler(Some("Adwaita"), handler);
            assert_eq!(criticals.load(Relaxed), 0, "pushed once");
            dialog.pop_subpage();
            crate::gtk_test::settle();
            assert!(shown_subpage(&dialog).is_none(), "one Back shows the list");
            dialog.close();
            window.destroy();
        });
    }

    /// The sync status opens Preferences on the Nextcloud Sync page.
    #[test]
    fn the_sync_status_opens_the_sync_page() {
        crate::gtk_test::run(|| {
            let (app, window) = crate::gtk_test::log_host();
            for (field, title) in [(super::SyncField::Url, "WebDAV URL"), (super::SyncField::Password, "App password")] {
                let dialog = super::preferences_dialog(&app, Some(field));
                dialog.present(Some(&window));
                crate::gtk_test::settle();
                let page = shown_subpage(&dialog).expect("a page on top");
                assert_eq!(page.title(), "Nextcloud Sync");
                // The field is chosen, with no text selected.
                let text = crate::gtk_test::widgets_in(&crate::gtk_test::row_in(&page, title)).into_iter()
                    .find_map(|w| w.downcast::<gtk::Text>().ok()).unwrap();
                assert!(text.is_focus(), "{title} is the chosen field");
                assert!(text.selection_bounds().is_none(), "nothing selected in {title}");
                dialog.pop_subpage();
                crate::gtk_test::settle();
                assert!(shown_subpage(&dialog).is_none(), "Back shows the list");
                dialog.close();
            }
            window.destroy();
        });
    }

    /// Picking a language keeps it on this device and offers to restart
    /// into it, in a banner that is up whenever the General page shows a
    /// pick Meditate doesn't run in.
    #[test]
    fn picking_a_language_offers_a_restart() {
        crate::gtk_test::run(|| {
            let (app, window, dialog) = preferences();
            // The banner sits on the General page, under the choice.
            let banner = |dialog: &adw::PreferencesDialog| crate::gtk_test::widgets_in(&shown_subpage(dialog).unwrap()).into_iter()
                .find_map(|w| w.downcast::<adw::PreferencesPage>().ok()).unwrap().banner().unwrap();
            let row = crate::gtk_test::row_in(&open_page(&dialog, "General"), "Language").downcast::<adw::ComboRow>().unwrap();
            assert_eq!(row.selected(), 0, "System until picked");
            assert!(!banner(&dialog).is_revealed(), "nothing to restart for");
            row.set_selected(2);
            let picked = app.with_db(meditate_core::settings_keys::language_from_db).unwrap().unwrap();
            assert_eq!(picked, Some("de"));
            assert!(banner(&dialog).is_revealed());
            assert_eq!(banner(&dialog).button_label().as_deref(), Some("Restart"));
            dialog.close();

            let dialog = super::preferences_dialog(&app, None);
            dialog.present(Some(&window));
            let general = open_page(&dialog, "General");
            assert!(banner(&dialog).is_revealed(), "offered again");
            crate::gtk_test::row_in(&general, "Language").downcast::<adw::ComboRow>().unwrap().set_selected(0);
            assert!(!banner(&dialog).is_revealed(), "the running language needs no restart");
            dialog.close();
        });
    }

    /// Restart closes Preferences first (a window's close would only
    /// close it), then the window, to start again.
    #[test]
    fn a_restart_with_preferences_open_quits() {
        crate::gtk_test::run(|| {
            use std::sync::atomic::Ordering::Relaxed;
            let (app, window, dialog) = preferences();
            // An unrealized window ignores close().
            window.present();
            crate::restart(&app);
            crate::gtk_test::pump_until(|| app.windows().is_empty());
            assert!(dialog.parent().is_none() && app.windows().is_empty() && crate::RESTART.load(Relaxed), "quits to restart");
            crate::RESTART.store(false, Relaxed);
        });
    }

    /// The Bluetooth Test's button.
    fn test_button(sound: &adw::NavigationPage) -> gtk::Button {
        crate::gtk_test::widgets_in(&crate::gtk_test::row_in(sound, "Test")).into_iter()
            .find_map(|w| w.downcast::<gtk::Button>().ok())
            .unwrap()
    }

    /// A stored value that can't be read is never stepped from its
    /// stand-in: the daily goal and the lead-in rows can't be changed.
    #[test]
    fn an_unreadable_value_cannot_be_changed() {
        crate::gtk_test::run(|| {
            use adw::prelude::*;
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            let (app, window, _nav) = crate::gtk_test::chooser_host();
            *app.imp().db.lock().unwrap() = None;
            let dialog = super::preferences_dialog(&app, None);
            dialog.present(Some(&window));
            for (page, title) in [("General", "Daily goal"), ("Sound", "Wake-up Lead-in for Bluetooth")] {
                assert!(!crate::gtk_test::row_in(&open_page(&dialog, page), title).is_sensitive(), "{title}");
                dialog.pop_subpage();
            }
            dialog.close();
        });
    }

    /// Holding + writes one synced change once the number rests, not
    /// one per step (#363); closing with a number still waiting saves it.
    #[test]
    fn a_held_number_is_saved_once_it_rests() {
        crate::gtk_test::run(|| {
            use adw::prelude::*;
            use meditate_core::settings_keys::BLUETOOTH_WAKE_LEAD_IN_MS_KEY;
            let (app, window, _nav) = crate::gtk_test::chooser_host();
            let writes = |key: &str| app.with_db(|db| db.pending_events().unwrap()).unwrap()
                .into_iter()
                .filter(|(_, e)| e.kind == "setting_changed" && e.target_id == key)
                .map(|(_, e)| e.payload)
                .collect::<Vec<_>>();
            let dialog = super::preferences_dialog(&app, None);
            dialog.present(Some(&window));
            let spin = |page: &adw::NavigationPage, title: &str| crate::gtk_test::row_in(page, title).downcast::<adw::SpinRow>().unwrap();
            let goal = spin(&open_page(&dialog, "General"), "Daily goal");
            for v in 21..=40 {
                goal.set_value(f64::from(v));
                crate::gtk_test::settle();
            }
            assert!(writes(meditate_core::goal::DAILY_GOAL_KEY).is_empty(), "nothing while it moves");
            crate::gtk_test::pump_until(|| !writes(meditate_core::goal::DAILY_GOAL_KEY).is_empty());
            let goal_writes = writes(meditate_core::goal::DAILY_GOAL_KEY);
            assert_eq!(goal_writes.len(), 1, "{goal_writes:?}");
            assert!(goal_writes[0].contains("40"), "{goal_writes:?}");

            dialog.pop_subpage();
            let sound = open_page(&dialog, "Sound");
            let length = spin(&sound, "Length (Seconds)");
            // Play reads the stored length: a waiting one is saved first.
            let lead_switch = crate::gtk_test::row_in(&sound, "Wake-up Lead-in for Bluetooth").downcast::<adw::SwitchRow>().unwrap();
            lead_switch.set_active(true);
            length.set_value(2.0);
            let play = test_button(&sound);
            play.emit_clicked();
            assert_eq!(app.with_db(meditate_core::settings_keys::bluetooth_wake_lead_in_ms_from_db).map(Result::unwrap), Some(2000), "saved before it plays");
            crate::sound::stop_preview();
            length.set_value(1.5);
            dialog.close();
            crate::gtk_test::settle();
            assert_eq!(writes(BLUETOOTH_WAKE_LEAD_IN_MS_KEY).len(), 2, "saved on close");
            // The settle delay passes: no second write.
            let later = std::time::Instant::now() + std::time::Duration::from_millis(600);
            crate::gtk_test::pump_until(|| std::time::Instant::now() > later);
            let length_writes = writes(BLUETOOTH_WAKE_LEAD_IN_MS_KEY);
            assert_eq!(length_writes.len(), 2, "on Play, then on close, once each: {length_writes:?}");
            assert!(length_writes[1].contains("1500"), "{length_writes:?}");
            window.destroy();
        });
    }

    /// Delete All runs off the main thread; until it has ended, the
    /// window (Preferences with it) takes no clicks and refuses to close
    /// while it writes (#359).
    #[test]
    fn the_data_buttons_wait_for_a_running_job() {
        crate::gtk_test::run(|| {
            use adw::prelude::*;
            let (app, window) = crate::gtk_test::log_host();
            crate::gtk_test::add_session(&app, "2026-12-01T08:00:00", 600, None, None);
            let dialog = super::preferences_dialog(&app, None);
            dialog.present(Some(&window));
            let data = open_page(&dialog, "Data");
            let button = |row: &str| crate::gtk_test::widgets_in(&crate::gtk_test::row_in(&data, row)).into_iter()
                .find_map(|w| w.downcast::<gtk::Button>().ok())
                .unwrap_or_else(|| panic!("no button on {row}"));
            let buttons = ["Export session log", "Import from Meditate CSV", "Import from Insight Timer", "Import from Meditation Assistant", "Delete all sessions"].map(button);
            let delete = &buttons[4];
            delete.emit_clicked();
            crate::gtk_test::settle();
            let alert = window.visible_dialog().and_downcast::<adw::AlertDialog>().expect("the question");
            // The job waits for the database while the test holds it.
            let held = gtk::glib::subclass::prelude::ObjectSubclassIsExt::imp(&app).db.lock().unwrap();
            crate::gtk_test::answer(&alert, "delete");
            crate::gtk_test::pump_until(super::data_job_writing);
            let grey = !window.is_sensitive() && buttons.iter().all(|b| !b.is_sensitive());
            drop(held);
            assert!(grey, "the window waits while it runs");
            crate::gtk_test::pump_until(|| window.is_sensitive());
            assert!(buttons.iter().all(gtk::prelude::WidgetExt::is_sensitive), "back once it ended");
            assert_eq!(crate::gtk_test::stored_count(&app), 0);
            window.destroy();

            // One step at a time, held by the test: the window greys, a
            // value still settling is saved first, and a close waits while it writes, not while it
            // reads. A window never shown can't be closed, so ask as a close does.
            let other = crate::window::MeditateWindow::new(&app);
            let refuses = || other.emit_by_name::<bool>("close-request", &[]);
            let step = |writes: bool| {
                let (go, wait) = std::sync::mpsc::channel::<()>();
                let (app, anchor): (_, gtk::Widget) = (app.clone(), other.clone().upcast());
                gtk::glib::spawn_future_local(async move {
                    let _ = super::while_busy(&app, &anchor, writes, gtk::gio::spawn_blocking(move || wait.recv())).await;
                });
                crate::gtk_test::pump_until(|| !other.is_sensitive());
                go
            };
            let saved = std::rc::Rc::new(std::cell::Cell::new(0));
            let settle = crate::volume_row::Settle::default();
            settle.later({ let saved = saved.clone(); move || saved.set(saved.get() + 1) });
            let go = step(true);
            let (grey, refused, flushed) = (!other.is_sensitive(), refuses(), saved.get());
            go.send(()).unwrap();
            crate::gtk_test::pump_until(|| other.is_sensitive());
            assert!(grey, "the window greys");
            assert!(refused, "no close while it writes");
            assert_eq!(flushed, 1, "a settling value is saved before the job");
            assert!(!refuses(), "then it closes");
            let go = step(false);
            let refused = refuses();
            go.send(()).unwrap();
            crate::gtk_test::pump_until(|| other.is_sensitive());
            assert!(!refused, "a read can be closed");
            other.destroy();
            assert_eq!(crate::gtk_test::stored_count(&app), 0);
        });
    }

    /// The Test plays as a preview: closing Preferences stops that
    /// slot, not the end bell's.
    #[test]
    fn closing_preferences_stops_the_test_sound() {
        crate::gtk_test::run(|| {
            let (_app, window, dialog) = preferences();
            test_button(&open_page(&dialog, "Sound")).emit_clicked();
            assert!(crate::sound::previewing(), "the Test plays");
            dialog.close();
            assert!(!crate::sound::previewing());
            window.destroy();
        });
    }

    /// Back from the Sound page stops the Test: its Stop goes with it.
    #[test]
    fn leaving_the_sound_page_stops_the_test() {
        crate::gtk_test::run(|| {
            let (_app, window, dialog) = preferences();
            test_button(&open_page(&dialog, "Sound")).emit_clicked();
            assert!(crate::sound::previewing(), "the Test plays");
            dialog.pop_subpage();
            assert!(crate::gtk_test::pump_until(|| !crate::sound::previewing()), "stopped on Back");
            dialog.close();
            window.destroy();
        });
    }

    #[test]
    fn the_appearance_group_holds_the_black_session_switch() {
        crate::gtk_test::run(|| {
            let (app, _window, dialog) = preferences();
            let group = open_page(&dialog, "Appearance");
            let switch = crate::gtk_test::row_in(&group, "Black Session Screen").downcast::<adw::SwitchRow>().unwrap();
            assert_eq!(switch.subtitle().as_deref(), Some("Off: the session screen follows the light or dark theme"));
            assert!(switch.is_active(), "on until set");
            switch.set_active(false);
            assert_eq!(app.with_db(meditate_core::settings_keys::black_session_screen_from_db).map(Result::unwrap), Some(false), "stored");
            // A failed save springs back to what is stored.
            crate::gtk_test::without_db(&app, || switch.set_active(true));
            crate::gtk_test::settle();
            assert!(!switch.is_active(), "springs back");
            assert_eq!(app.with_db(meditate_core::settings_keys::black_session_screen_from_db).map(Result::unwrap), Some(false), "unchanged");
        });
    }

    /// A Bluetooth group right after Statistics: the explanation as its
    /// description, the switch, the length 0.10 to 5.00 s in 0.01 s
    /// steps (usable only while the switch is on), and Test.
    #[test]
    fn the_bluetooth_group_holds_the_lead_in() {
        crate::gtk_test::run(|| {
            let (app, window, dialog) = preferences();
            let sound = open_page(&dialog, "Sound");
            assert_eq!(group_titles(&sound), ["Bluetooth"], "the Sound page is the Bluetooth group");
            let group = &crate::gtk_test::widgets_in(&sound).into_iter().find_map(|w| w.downcast::<adw::PreferencesGroup>().ok()).unwrap();
            assert!(group.description().unwrap().starts_with("Bluetooth devices fall asleep after 30 to 60 seconds of silence."));

            let switch = crate::gtk_test::row_in(group, "Wake-up Lead-in for Bluetooth").downcast::<adw::SwitchRow>().unwrap();
            let length = crate::gtk_test::row_in(group, "Length (Seconds)").downcast::<adw::SpinRow>().unwrap();
            let adj = length.adjustment();
            assert_eq!((adj.lower(), adj.upper(), adj.step_increment(), length.digits()), (0.10, 5.00, 0.01, 2));
            switch.set_active(false);
            assert!(!length.is_sensitive(), "only while the switch is on");
            switch.set_active(true);
            assert!(length.is_sensitive());
            assert_eq!(app.with_db(meditate_core::settings_keys::bluetooth_wake_lead_in_from_db).map(Result::unwrap), Some(true), "stored");
            length.set_value(1.23);
            assert!(crate::gtk_test::pump_until(|| app.with_db(meditate_core::settings_keys::bluetooth_wake_lead_in_ms_from_db).map(Result::unwrap) == Some(1230)), "the length stored");
            // Off again (also so the Test plays no lead-in on a Bluetooth output here).
            switch.set_active(false);
            assert_eq!(app.with_db(meditate_core::settings_keys::bluetooth_wake_lead_in_from_db).map(Result::unwrap), Some(false), "stored");

            // Play, then Stop, from its own state; it plays the woodblock.
            assert!(crate::test_src::production("src/preferences.rs").contains("crate::sound::play_bell_preview(&app, crate::db::BUNDLED_WOODBLOCK_UUID, meditate_core::bell_volume::BellVolume::default(), None)"));
            let play = test_button(&sound);
            assert_eq!(play.label().as_deref(), Some("Play"));
            play.emit_clicked();
            assert!(crate::sound::previewing());
            play.emit_clicked();
            assert!(!crate::sound::previewing(), "the second press stops");
            dialog.close();
            window.destroy();
        });
    }

    /// A file is read before anything is written. One with unreadable
    /// lines is imported in part only when the user says so: the
    /// question names the first such line, and Cancel writes nothing.
    #[test]
    fn a_partly_unreadable_file_asks_before_importing() {
        crate::gtk_test::run(|| {
            let (app, window, dialog) = preferences();
            let dir = tempfile::tempdir().unwrap();
            let file = |name: &str, text: &str| { let path = dir.path().join(name); std::fs::write(&path, text).unwrap(); path };
            let partly = file("partly.csv", "start_time_unix,duration_secs,mode,label,note\n1700000000,600,timer,,\nx,600,timer,,\n1700007200,600,timer,,\n");
            let import = |path: std::path::PathBuf| {
                let (app, dialog) = (app.clone(), dialog.clone());
                gtk::glib::spawn_future_local(async move {
                    super::import_path(&app, &dialog, path, meditate_core::data_io::CsvFormat::Backup).await;
                });
            };
            let shown_alert = || window.visible_dialog().and_downcast::<adw::AlertDialog>();
            let question = || {
                assert!(crate::gtk_test::pump_until(|| shown_alert().is_some()), "asked");
                shown_alert().unwrap()
            };
            // Until the job ends, so nothing of it runs in the next step.
            let stored = |n: usize| crate::gtk_test::pump_until(|| crate::gtk_test::stored_count(&app) == n && !super::data_job_writing());

            import(partly.clone());
            let alert = question();
            assert!(alert.body().contains("Line 3: the start time can't be read."), "{}", alert.body());
            crate::gtk_test::answer(&alert, "cancel");
            assert!(stored(0), "Cancel writes nothing");

            import(partly);
            crate::gtk_test::answer(&question(), "import");
            assert!(stored(2), "the readable lines");

            import(file("clean.csv", "start_time_unix,duration_secs,mode,label,note\n1700100000,600,timer,,\n"));
            assert!(stored(3), "a clean file asks nothing");
            assert!(shown_alert().is_none());

            // Nothing readable: Import can't be chosen.
            import(file("none.csv", "start_time_unix,duration_secs,mode,label,note\nx,600,timer,,\n"));
            let alert = question();
            assert!(!alert.is_response_enabled("import"));
            crate::gtk_test::answer(&alert, "cancel");
            dialog.close();
            window.destroy();
        });
    }

    /// Save kept an empty password field even with nothing stored for a
    /// changed URL, and Test sent the password over http. Both now run
    /// the same checks, so every error has its toast. (An http URL is
    /// refused before the keyring is asked, and the password field stays
    /// empty, so nothing could be stored; the other two messages need
    /// the system keyring.)
    #[test]
    fn save_and_test_check_the_password_and_https_alike() {
        crate::gtk_test::run(|| {
            let (app, window, dialog) = preferences();
            let sync = open_page(&dialog, "Nextcloud Sync");
            let entry = |title: &str, text: &str| crate::gtk_test::row_in(&sync, title).downcast::<adw::EntryRow>().unwrap().set_text(text);
            entry("WebDAV URL", "http://example.invalid/remote.php/dav/files/me/");
            entry("Username", "me");
            let overlay = crate::db::first_overlay(dialog.upcast_ref()).unwrap();
            for button in ["_Save", "_Test"] {
                crate::gtk_test::button_in(&dialog, button).emit_clicked();
                assert!(crate::gtk_test::pump_until(|| crate::db::shows_toast(&overlay, "URL must start with https://")), "{button}");
                overlay.dismiss_all();
                crate::gtk_test::settle();
            }
            assert_eq!(app.with_db(|db| meditate_core::sync::settings::nextcloud_account_from_db(db).unwrap()).unwrap(), None, "nothing stored");
            // One mapping for the keyring's answers too, which need the system keyring.
            assert_eq!(crate::test_src::production("src/preferences.rs").matches(".map_err(settings_error_text)").count(), 2, "Test and Save");
            dialog.close();
            window.destroy();
        });
    }

    /// Phosh's portal hands out an empty key: Save and Test say how to
    /// get a keyring, not "unlock it". (Save stops before the account is
    /// stored; the keyring itself can't run here.)
    #[test]
    fn no_keyring_says_how_to_fix_it() {
        use meditate_core::sync::credentials::{KeyringError, SyncSettingsError};
        assert_eq!(
            super::no_keyring_text_in(false),
            "No keyring found to keep the password safe. Install a keyring service, then try again.",
        );
        // The text for where the tests run, in or outside Flatpak.
        let text = super::no_keyring_text();
        assert_eq!(super::settings_error_text(SyncSettingsError::NoKeyring), text, "a read for Test or Save");
        assert_eq!(super::store_error_text(KeyringError::NoKeyring), text, "Save's store");
        assert_eq!(
            super::store_error_text(KeyringError::Failed("locked".into())),
            "The password couldn't be saved in the keyring. Unlock your keyring and try again.",
        );
        // Inside Flatpak only the desktop's secret portal may keep it.
        assert_eq!(
            super::no_keyring_text_in(true),
            "No secret portal found to keep the password safe. Your desktop needs one for Meditate to sync.",
        );
    }
}
