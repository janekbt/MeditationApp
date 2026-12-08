//! What a Start fixes for the session's save and its crash backup:
//! when it began, its mode and the guided file it plays. Both apps
//! keep one beside the running session.

use crate::db::{GuidedFileUuid, Session, SessionInProgress};
use crate::guided::GuidedPick;
use crate::SessionMode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Started {
    /// The local start text, made once: a time zone change mid-session
    /// must not give the same session another one.
    pub start_iso: String,
    pub mode: SessionMode,
    pub guided_file: Option<GuidedFileUuid>,
    pub guided_name: Option<String>,
    /// The Local Folder row whose play the save counts.
    pub local_file: Option<i64>,
}

impl Started {
    /// Fix a Start of `mode`; only a Guided session keeps `pick`.
    pub fn new(start_iso: String, mode: SessionMode, pick: Option<&GuidedPick>) -> Self {
        let pick = pick.filter(|_| mode == SessionMode::Guided);
        Self {
            start_iso,
            mode,
            guided_file: pick.and_then(|g| g.uuid.clone()).map(GuidedFileUuid::new),
            guided_name: pick.map(|g| g.name.clone()),
            local_file: pick.and_then(|g| g.local.as_ref()).map(|l| l.id),
        }
    }

    /// Save's write: the row with the mode's label read in the same
    /// call, so a label that can't be read fails the save instead of
    /// dropping the label (#559).
    pub fn save(&self, db: &crate::db::Database, secs: u64, note: Option<String>) -> crate::db::Result<(i64, Session)> {
        let label = crate::labels::session_label(db, self.mode)?.map(|l| l.id);
        db.insert_session_counting_local_play(&self.record(secs, note, label), self.local_file)
    }

    /// The row Save writes once the session ended with `secs`.
    pub fn record(&self, secs: u64, note: Option<String>, label_id: Option<i64>) -> Session {
        Session::started(
            self.start_iso.clone(),
            i64::try_from(secs).unwrap_or(i64::MAX),
            label_id,
            note,
            self.mode,
            self.guided_file.clone(),
            self.guided_name.clone(),
        )
    }

    /// The crash backup with the meditation time so far.
    pub fn snapshot(&self, accumulated_secs: u32, label_id: Option<i64>) -> SessionInProgress {
        SessionInProgress {
            start_iso: self.start_iso.clone(),
            accumulated_secs,
            mode: self.mode,
            guided_file_name: self.guided_name.clone(),
            label_id,
            guided_file_uuid: self.guided_file.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guided::LocalRef;

    /// #559: a label read that failed at Save saved the session without
    /// its label, silently; now the save fails and nothing lands.
    #[test]
    fn a_save_whose_label_cant_be_read_fails() {
        let db = crate::db::Database::open_in_memory().unwrap();
        let morning = db.insert_label("Morning").unwrap();
        crate::labels::set_active_for_mode(&db, SessionMode::Timer, true).unwrap();
        crate::labels::persist_uuid_for_mode(&db, SessionMode::Timer, morning.uuid.as_str()).unwrap();
        let started = Started::new("2026-12-08T07:00:00".into(), SessionMode::Timer, None);
        let (_, saved) = started.save(&db, 600, None).unwrap();
        assert_eq!(saved.label_id, Some(morning.id), "read with the save");
        // A name that isn't text: the label read fails.
        crate::db::test_helpers::sql(&db, "UPDATE labels SET name = x'00ff' WHERE name = 'Morning';");
        let before = crate::db::list_sessions_from_db(&db).unwrap().len();
        assert!(Started::new("2026-12-08T08:00:00".into(), SessionMode::Timer, None).save(&db, 600, None).is_err());
        assert_eq!(crate::db::list_sessions_from_db(&db).unwrap().len(), before, "nothing landed");
    }

    fn file_a() -> GuidedPick {
        GuidedPick {
            name: "Body Scan".into(),
            path: "/g/a.ogg".into(),
            duration_secs: 900,
            uuid: Some("uuid-a".into()),
            local: Some(LocalRef { id: 7, folder: String::new(), root: "tree".into() }),
        }
    }

    #[test]
    fn only_guided_carries_a_guided_file() {
        for mode in [SessionMode::Timer, SessionMode::BoxBreath] {
            let s = Started::new("2026-12-06T08:00:00".into(), mode, Some(&file_a()));
            assert_eq!((s.guided_file, s.guided_name, s.local_file), (None, None, None), "{mode:?}");
        }
        let s = Started::new("2026-12-06T08:00:00".into(), SessionMode::Guided, Some(&file_a()));
        assert_eq!(s.guided_file, Some(GuidedFileUuid::new("uuid-a")));
        assert_eq!(s.guided_name.as_deref(), Some("Body Scan"));
        assert_eq!(s.local_file, Some(7));
    }

    #[test]
    fn the_save_and_the_backup_come_from_the_start() {
        let s = Started::new("2026-12-06T08:00:00".into(), SessionMode::Guided, Some(&file_a()));
        let backup = s.snapshot(420, Some(3));
        assert_eq!(backup, SessionInProgress {
            start_iso: "2026-12-06T08:00:00".into(),
            accumulated_secs: 420,
            mode: SessionMode::Guided,
            guided_file_name: Some("Body Scan".into()),
            label_id: Some(3),
            guided_file_uuid: Some(GuidedFileUuid::new("uuid-a")),
        });
        let saved = s.record(900, Some("calm".into()), Some(3));
        assert_eq!(saved.start_iso, "2026-12-06T08:00:00");
        assert_eq!(saved.duration_secs, 900);
        assert_eq!(saved.mode, SessionMode::Guided);
        assert_eq!(saved.guided_file_uuid, Some(GuidedFileUuid::new("uuid-a")));
        assert_eq!(saved.guided_file_name.as_deref(), Some("Body Scan"));
        assert_eq!(saved.notes.as_deref(), Some("calm"));
        assert_eq!(saved.label_id, Some(3));
    }
}
