//! Per-mode label state: which label rolls into the next session's
//! saved row (when the master toggle is on) and the user's per-mode
//! choice of which label that is. Persisted in the `settings` table
//! under the keys from `settings_keys` so every shell agrees on
//! placement; the Guided-default rule and the resolve-via-uuid
//! fallback chain live here so the Android shell doesn't have to
//! re-implement them.

use crate::db::{Database, Label, SessionMode};
use crate::settings_keys::{
    default_label_uuid_for_mode, format_bool, label_active_key_for_mode,
    label_uuid_key_for_mode,
};

/// Whether the active-label master toggle is on for `mode`. Guided
/// defaults to ON when the setting is absent — a fresh user almost
/// always wants their Guided sessions tagged with the seeded "Guided
/// Meditation" label, and it's a hassle to flip the toggle every
/// visit. Timer and Box-Breath default OFF: their label rows ship
/// disabled so a fresh user isn't surprised by a default tag they
/// didn't ask for. Persisted user choice always wins on subsequent
/// visits because `get_setting` only falls back here when the key is
/// missing entirely.
pub fn label_active_from_db(db: &Database, mode: SessionMode) -> crate::db::Result<bool> {
    crate::settings_keys::read_bool(db, label_active_key_for_mode(mode), mode == SessionMode::Guided)
}

/// The label `mode` is on: the one picked, or the mode's default
/// when none was. The row may have been deleted since.
pub fn label_uuid_from_db(db: &Database, mode: SessionMode) -> crate::db::Result<String> {
    let picked = db.get_setting(label_uuid_key_for_mode(mode), "")?;
    Ok(if picked.is_empty() { default_label_uuid_for_mode(mode).to_owned() } else { picked })
}

/// The user flipped the label master toggle for `mode`. The label
/// behind it stays, ready for the next time it's turned on; none
/// picked reads as the mode's default.
pub fn set_active_for_mode(
    db: &Database,
    mode: SessionMode,
    on: bool,
) -> crate::db::Result<()> {
    db.set_setting(label_active_key_for_mode(mode), format_bool(on))
}

/// Persist the per-mode label UUID. `set_setting` upserts.
pub fn persist_uuid_for_mode(
    db: &Database,
    mode: SessionMode,
    uuid: &str,
) -> crate::db::Result<()> {
    db.set_setting(label_uuid_key_for_mode(mode), uuid)
}

/// Resolve the label row currently associated with `mode`: the
/// user's persisted choice if any, else the mode's seeded default,
/// else `None` when even the default row has been deleted by the
/// user. `list_labels` walks happen here so callers don't repeat the
/// "fetch list + find by uuid" pattern.
pub fn resolve_label_for_mode(db: &Database, mode: SessionMode) -> crate::db::Result<Option<Label>> {
    let uuid = label_uuid_from_db(db, mode)?;
    Ok(crate::db::list_labels_from_db(db)?.into_iter().find(|l| l.uuid == uuid))
}

/// The label a session of `mode` saves with: the mode's label while
/// its switch is on and the row still exists.
pub fn session_label(db: &Database, mode: SessionMode) -> crate::db::Result<Option<Label>> {
    if !label_active_from_db(db, mode)? {
        return Ok(None);
    }
    resolve_label_for_mode(db, mode)
}

/// What deleting a label takes it from, for the "Delete Label?"
/// dialog: the sessions it tags and the presets with the label on
/// that use it. Each shell words it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteImpactKey {
    InUse { sessions: usize, presets: usize },
    Unused,
}

/// The delete dialog's counts for label `id`, read together.
pub fn delete_impact(db: &Database, id: i64) -> crate::db::Result<DeleteImpactKey> {
    db.snapshot(|| {
        let sessions = usize::try_from(crate::db::label_session_count_from_db(db, id)?).unwrap_or(0);
        let presets = match crate::db::find_label_by_id_from_db(db, id)? {
            None => 0,
            Some(label) => crate::db::list_presets_from_db(db)?
                .iter()
                .filter(|p| {
                    serde_json::from_str::<serde_json::Value>(&p.config_json)
                        .is_ok_and(|c| crate::preset_config::shown_label(&c, p.mode) == Some(label.uuid.as_str()))
                })
                .count(),
        };
        Ok(if sessions > 0 || presets > 0 { DeleteImpactKey::InUse { sessions, presets } } else { DeleteImpactKey::Unused })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seeds::{DEFAULT_BREATHING_LABEL_UUID, DEFAULT_TIMER_LABEL_UUID};

    #[test]
    fn a_session_takes_its_label_only_when_the_switch_is_on() {
        let db = Database::open_in_memory().unwrap();
        let label = db.insert_label("Morning").unwrap();
        persist_uuid_for_mode(&db, SessionMode::Timer, label.uuid.as_str()).unwrap();
        assert_eq!(session_label(&db, SessionMode::Timer).unwrap(), None);
        set_active_for_mode(&db, SessionMode::Timer, true).unwrap();
        assert_eq!(session_label(&db, SessionMode::Timer).unwrap().map(|l| l.id), Some(label.id));
        db.delete_label(label.id).unwrap();
        assert_eq!(session_label(&db, SessionMode::Timer).unwrap(), None);
    }

    #[test]
    fn label_active_from_db_defaults_to_off_for_timer_and_box_breath() {
        let db = Database::open_in_memory().unwrap();
        assert!(!label_active_from_db(&db, SessionMode::Timer).unwrap());
        assert!(!label_active_from_db(&db, SessionMode::BoxBreath).unwrap());
    }

    #[test]
    fn label_active_from_db_defaults_to_on_for_guided() {
        let db = Database::open_in_memory().unwrap();
        assert!(label_active_from_db(&db, SessionMode::Guided).unwrap());
    }

    #[test]
    fn label_active_from_db_reads_back_the_user_override() {
        let db = Database::open_in_memory().unwrap();
        set_active_for_mode(&db, SessionMode::Timer, true).unwrap();
        assert!(label_active_from_db(&db, SessionMode::Timer).unwrap());
        set_active_for_mode(&db, SessionMode::Guided, false).unwrap();
        assert!(!label_active_from_db(&db, SessionMode::Guided).unwrap());
    }

    #[test]
    fn an_unpicked_label_reads_as_the_modes_default() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(label_uuid_from_db(&db, SessionMode::Timer).unwrap(), DEFAULT_TIMER_LABEL_UUID);
        persist_uuid_for_mode(&db, SessionMode::BoxBreath, "").unwrap();
        assert_eq!(label_uuid_from_db(&db, SessionMode::BoxBreath).unwrap(), DEFAULT_BREATHING_LABEL_UUID);
        set_active_for_mode(&db, SessionMode::Guided, true).unwrap();
        assert_eq!(label_uuid_from_db(&db, SessionMode::Guided).unwrap(), default_label_uuid_for_mode(SessionMode::Guided), "switched on, still none picked");
    }

    #[test]
    fn label_uuid_from_db_round_trips_through_settings() {
        let db = Database::open_in_memory().unwrap();
        persist_uuid_for_mode(&db, SessionMode::Timer, "custom-uuid").unwrap();
        assert_eq!(
            label_uuid_from_db(&db, SessionMode::Timer).unwrap(),
            "custom-uuid",
        );
    }



    #[test]
    fn a_label_delete_counts_the_presets_that_lose_it() {
        use crate::preset_config::{PresetConfig, PresetLabel, PresetTiming};
        let db = Database::open_in_memory().unwrap();
        db.seed_default_labels().unwrap();
        let walking = db.insert_label("Walking").unwrap();
        let default = db.existing_rowid_by_uuid("labels", DEFAULT_TIMER_LABEL_UUID).unwrap().unwrap();
        assert_eq!(delete_impact(&db, walking.id).unwrap(), DeleteImpactKey::Unused);
        let preset = |enabled: bool, uuid: Option<&str>| PresetConfig {
            label: PresetLabel { enabled, uuid: uuid.map(crate::db::LabelUuid::new) },
            timing: PresetTiming::Timer { stopwatch: false, duration_secs: 600 },
            ..PresetConfig::default()
        }.to_json();
        db.insert_preset("Pinned", SessionMode::Timer, &preset(true, Some(walking.uuid.as_str()))).unwrap();
        db.insert_preset("Off", SessionMode::Timer, &preset(false, Some(walking.uuid.as_str()))).unwrap();
        db.insert_preset("Default", SessionMode::Timer, &preset(true, None)).unwrap();
        assert_eq!(delete_impact(&db, walking.id).unwrap(), DeleteImpactKey::InUse { sessions: 0, presets: 1 }, "switched off doesn't count");
        assert_eq!(delete_impact(&db, default).unwrap(), DeleteImpactKey::InUse { sessions: 0, presets: 1 }, "none picked is the default");
        // A newer version's preset this one can't read loses it too.
        let newer = preset(true, Some(walking.uuid.as_str())).replace("\"mode\":\"timer\"", "\"mode\":\"walk\"");
        assert!(PresetConfig::from_json(&newer).is_err(), "{newer}");
        db.insert_preset("Newer", SessionMode::Timer, &newer).unwrap();
        assert_eq!(delete_impact(&db, walking.id).unwrap(), DeleteImpactKey::InUse { sessions: 0, presets: 2 }, "counted as the merge carries it");
        let mut session = crate::db::test_helpers::guided_session();
        session.label_id = Some(walking.id);
        db.insert_session(&session).unwrap();
        assert_eq!(delete_impact(&db, walking.id).unwrap(), DeleteImpactKey::InUse { sessions: 1, presets: 2 });
    }

    #[test]
    fn turning_the_label_on_keeps_a_label_already_picked() {
        let db = Database::open_in_memory().unwrap();
        persist_uuid_for_mode(&db, SessionMode::BoxBreath, "picked").unwrap();
        set_active_for_mode(&db, SessionMode::BoxBreath, true).unwrap();
        assert_eq!(label_uuid_from_db(&db, SessionMode::BoxBreath).unwrap(), "picked");
    }

    #[test]
    fn turning_the_label_off_leaves_the_label_alone() {
        let db = Database::open_in_memory().unwrap();
        persist_uuid_for_mode(&db, SessionMode::Guided, "picked").unwrap();
        set_active_for_mode(&db, SessionMode::Guided, false).unwrap();
        assert!(!label_active_from_db(&db, SessionMode::Guided).unwrap());
        assert_eq!(label_uuid_from_db(&db, SessionMode::Guided).unwrap(), "picked");
    }

}
