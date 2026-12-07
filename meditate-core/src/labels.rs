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

/// Read the persisted label UUID for `mode`. `None` when the setting
/// is missing or empty — callers fall back to `default_label_uuid_
/// for_mode` (or, if even the seeded default row was deleted, treat
/// the label as un-resolvable).
pub fn label_uuid_from_db(db: &Database, mode: SessionMode) -> crate::db::Result<Option<String>> {
    let val = db.get_setting(label_uuid_key_for_mode(mode), "")?;
    Ok((!val.is_empty()).then_some(val))
}

/// Persist the master-toggle state for `mode`. Errors fall through —
/// callers usually `let _ =` since failure here only means the next
/// launch shows the prior value; no data loss.
pub fn persist_active_for_mode(
    db: &Database,
    mode: SessionMode,
    on: bool,
) -> crate::db::Result<()> {
    db.set_setting(label_active_key_for_mode(mode), format_bool(on))
}

/// The user flipped the label master toggle for `mode`. Turning it
/// on with no label picked yet also stores the mode's default label,
/// so reads resolve cleanly and a preset saved now pins that label
/// (its snapshot reads the stored uuid). Turning it off leaves the
/// stored label alone, ready for the next time it's turned on.
pub fn set_active_for_mode(
    db: &Database,
    mode: SessionMode,
    on: bool,
) -> crate::db::Result<()> {
    // Both or neither; read under the lock, so a synced label stays.
    let tx = db.tx()?;
    let adopt_default = on && label_uuid_from_db(db, mode)?.is_none();
    persist_active_for_mode(db, mode, on)?;
    if adopt_default {
        persist_uuid_for_mode(db, mode, default_label_uuid_for_mode(mode))?;
    }
    tx.commit()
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
    let uuid = label_uuid_from_db(db, mode)?
        .unwrap_or_else(|| default_label_uuid_for_mode(mode).to_string());
    if uuid.is_empty() {
        return Ok(None);
    }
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

/// Typed key for the delete-label dialog's body copy. The shell
/// maps each variant to its gettext template — "Sessions tagged
/// '{name}': {n}" for `InUse`, "'{name}' isn't used by any saved
/// session yet" for `Unused`. Owns the policy "do we surface the
/// session count?" so every shell agrees.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteImpactKey {
    /// The label is currently attached to one or more saved
    /// sessions. Shell shows the count so the user knows what's
    /// about to be untagged.
    InUse(i64),
    /// No saved session references the label yet.
    Unused,
}

/// Pick the typed key the shell renders in the "Delete label?"
/// confirmation dialog. Positive count → `InUse(n)` ("12 sessions
/// will be untagged"); zero or negative → `Unused`. Stays out of
/// the shell so the count→variant boundary is unit-testable.
pub fn delete_impact_key(session_count: i64) -> DeleteImpactKey {
    if session_count > 0 {
        DeleteImpactKey::InUse(session_count)
    } else {
        DeleteImpactKey::Unused
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_takes_its_label_only_when_the_switch_is_on() {
        let db = Database::open_in_memory().unwrap();
        let label = db.insert_label("Morning").unwrap();
        persist_uuid_for_mode(&db, SessionMode::Timer, label.uuid.as_str()).unwrap();
        assert_eq!(session_label(&db, SessionMode::Timer).unwrap(), None);
        persist_active_for_mode(&db, SessionMode::Timer, true).unwrap();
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
        persist_active_for_mode(&db, SessionMode::Timer, true).unwrap();
        assert!(label_active_from_db(&db, SessionMode::Timer).unwrap());
        persist_active_for_mode(&db, SessionMode::Guided, false).unwrap();
        assert!(!label_active_from_db(&db, SessionMode::Guided).unwrap());
    }

    #[test]
    fn label_uuid_from_db_is_none_when_empty_or_missing() {
        let db = Database::open_in_memory().unwrap();
        assert!(label_uuid_from_db(&db, SessionMode::Timer).unwrap().is_none());
        persist_uuid_for_mode(&db, SessionMode::Timer, "").unwrap();
        assert!(label_uuid_from_db(&db, SessionMode::Timer).unwrap().is_none());
    }

    #[test]
    fn label_uuid_from_db_round_trips_through_settings() {
        let db = Database::open_in_memory().unwrap();
        persist_uuid_for_mode(&db, SessionMode::Timer, "custom-uuid").unwrap();
        assert_eq!(
            label_uuid_from_db(&db, SessionMode::Timer).unwrap().as_deref(),
            Some("custom-uuid"),
        );
    }



    #[test]
    fn delete_impact_key_routes_at_zero_boundary() {
        assert_eq!(delete_impact_key(0), DeleteImpactKey::Unused);
        assert_eq!(delete_impact_key(1), DeleteImpactKey::InUse(1));
        assert_eq!(delete_impact_key(42), DeleteImpactKey::InUse(42));
        assert_eq!(delete_impact_key(-1), DeleteImpactKey::Unused, "no negative counts in practice");
    }


    // ── Turning the label on adopts the mode's default ──────────────

    #[test]
    fn turning_the_label_on_stores_the_modes_default_label() {
        let db = Database::open_in_memory().unwrap();
        set_active_for_mode(&db, SessionMode::Timer, true).unwrap();
        assert!(label_active_from_db(&db, SessionMode::Timer).unwrap());
        assert_eq!(
            label_uuid_from_db(&db, SessionMode::Timer).unwrap().as_deref(),
            Some(default_label_uuid_for_mode(SessionMode::Timer)),
        );
    }

    #[test]
    fn turning_the_label_on_keeps_a_label_already_picked() {
        let db = Database::open_in_memory().unwrap();
        persist_uuid_for_mode(&db, SessionMode::BoxBreath, "picked").unwrap();
        set_active_for_mode(&db, SessionMode::BoxBreath, true).unwrap();
        assert_eq!(label_uuid_from_db(&db, SessionMode::BoxBreath).unwrap().as_deref(), Some("picked"));
    }

    #[test]
    fn turning_the_label_off_leaves_the_label_alone() {
        let db = Database::open_in_memory().unwrap();
        set_active_for_mode(&db, SessionMode::Guided, false).unwrap();
        assert!(!label_active_from_db(&db, SessionMode::Guided).unwrap());
        assert_eq!(label_uuid_from_db(&db, SessionMode::Guided).unwrap(), None, "off adopts nothing");
    }

    #[test]
    fn each_mode_adopts_its_own_default() {
        let db = Database::open_in_memory().unwrap();
        for mode in [SessionMode::Timer, SessionMode::BoxBreath, SessionMode::Guided] {
            set_active_for_mode(&db, mode, true).unwrap();
            assert_eq!(label_uuid_from_db(&db, mode).unwrap().as_deref(), Some(default_label_uuid_for_mode(mode)));
        }
    }

    #[test]
    fn a_preset_saved_after_turning_the_label_on_pins_the_label() {
        use crate::preset_config::{snapshot, PresetTiming};
        let db = Database::open_in_memory().unwrap();
        set_active_for_mode(&db, SessionMode::Timer, true).unwrap();
        let cfg = snapshot(&db, SessionMode::Timer, PresetTiming::Timer { stopwatch: false, duration_secs: 600 }).unwrap();
        assert!(cfg.label.enabled);
        assert_eq!(
            cfg.label.uuid.as_ref().map(|u| u.as_str()),
            Some(default_label_uuid_for_mode(SessionMode::Timer)),
        );
    }
}
