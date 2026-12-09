//! In-memory undo/redo for sample metadata edits (session-scoped, bounded).

use std::collections::VecDeque;

use diesel::sqlite::SqliteConnection;
use serde::{Deserialize, Serialize};

use crate::error::AppResult;
use crate::sample_trash::{self, TrashedSample};
use crate::samples;
use crate::tags;
use crate::trash::{SystemTrash, TrashBin};

const MAX_STACK: usize = 100;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UndoAction {
    Batch(Vec<Self>),
    Favorite {
        id: i64,
        before: bool,
        after: bool,
    },
    TagAssignments {
        changes: Vec<tags::TagAssignmentChange>,
    },
    Bpm {
        id: i64,
        before: Option<f64>,
        before_source: Option<String>,
        after: Option<f64>,
        after_source: Option<String>,
    },
    Key {
        id: i64,
        before: Option<String>,
        before_source: Option<String>,
        after: Option<String>,
        after_source: Option<String>,
    },
    SampleType {
        id: i64,
        before: Option<String>,
        before_source: Option<String>,
        after: Option<String>,
        after_source: Option<String>,
    },
    Hidden {
        id: i64,
        before: bool,
        after: bool,
    },
    UseCount {
        id: i64,
        before: i64,
        after: i64,
    },
    Trash {
        items: Vec<TrashedSample>,
    },
}

pub enum SampleEdit {
    Favorite(bool),
    Bpm(Option<f64>),
    Key(Option<String>),
    Type(Option<String>),
    Hidden(bool),
    ResetUses,
    Tags(Vec<tags::TagAssignmentEdit>),
}

impl UndoAction {
    pub fn samples(&self) -> Vec<i64> {
        let mut ids = Vec::new();
        self.collect_sample_ids(&mut ids);
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    fn collect_sample_ids(&self, ids: &mut Vec<i64>) {
        match self {
            Self::Batch(changes) => {
                for change in changes {
                    change.collect_sample_ids(ids);
                }
            }
            Self::TagAssignments { changes } => {
                ids.extend(changes.iter().map(tags::TagAssignmentChange::sample_id));
            }
            Self::Trash { items } => ids.extend(items.iter().map(TrashedSample::id)),
            Self::Favorite { id, .. }
            | Self::Hidden { id, .. }
            | Self::UseCount { id, .. }
            | Self::Bpm { id, .. }
            | Self::Key { id, .. }
            | Self::SampleType { id, .. } => ids.push(*id),
        }
    }
}

impl UndoAction {
    /// True when undoing or redoing adds or removes library rows, not only edits them.
    pub const fn changes_rows(&self) -> bool {
        matches!(self, Self::Trash { .. })
    }
}

/// The result of a trash, undo or redo.
#[derive(Debug, Default)]
pub struct Step {
    /// The action that ran, or `None` when there was nothing to do.
    pub action: Option<UndoAction>,
    /// Problems the user should hear about, such as a file that could not be restored.
    pub notices: Vec<String>,
}

pub struct UndoStack {
    undo: VecDeque<UndoAction>,
    redo: VecDeque<UndoAction>,
    bin: Box<dyn TrashBin>,
}

impl Default for UndoStack {
    fn default() -> Self {
        Self::with_bin(Box::new(SystemTrash))
    }
}

impl UndoStack {
    pub fn with_bin(bin: Box<dyn TrashBin>) -> Self {
        Self {
            undo: VecDeque::new(),
            redo: VecDeque::new(),
            bin,
        }
    }

    /// Moves the samples' files to the Trash and removes them from the library.
    pub fn trash(&mut self, conn: &mut SqliteConnection, ids: &[i64]) -> AppResult<Step> {
        let mut notices = Vec::new();
        let items = sample_trash::trash_samples(conn, &*self.bin, ids, &mut notices)?;
        let action = (!items.is_empty()).then_some(UndoAction::Trash { items });
        if let Some(action) = &action {
            self.push(action.clone());
        }
        Ok(Step { action, notices })
    }

    pub fn edit(
        &mut self,
        conn: &mut SqliteConnection,
        ids: &[i64],
        edit: SampleEdit,
    ) -> AppResult<()> {
        let changes = conn.immediate_transaction(|conn| {
            let mut changes = Vec::new();
            for &id in ids {
                let before = samples::sample_meta_snapshot_full(conn, id)?;
                match &edit {
                    SampleEdit::Favorite(value) => samples::set_sample_favorite(conn, id, *value)?,
                    SampleEdit::Bpm(value) => samples::set_sample_bpm(conn, id, *value)?,
                    SampleEdit::Key(value) => samples::set_sample_key(conn, id, value.as_deref())?,
                    SampleEdit::Type(value) => {
                        samples::set_sample_type(conn, id, value.as_deref())?;
                    }
                    SampleEdit::Hidden(value) => samples::set_sample_hidden(conn, id, *value)?,
                    SampleEdit::ResetUses => samples::set_sample_use_count(conn, id, 0)?,
                    SampleEdit::Tags(edits) => {
                        let tag_changes = tags::edit_sample_tags(conn, ids, edits)?;
                        return Ok(if tag_changes.is_empty() {
                            Vec::new()
                        } else {
                            vec![UndoAction::TagAssignments {
                                changes: tag_changes,
                            }]
                        });
                    }
                }
                let after = samples::sample_meta_snapshot_full(conn, id)?;
                let action = match edit {
                    SampleEdit::Favorite(_) if before.favorite != after.favorite => {
                        UndoAction::Favorite {
                            id,
                            before: before.favorite,
                            after: after.favorite,
                        }
                    }
                    SampleEdit::Hidden(_) if before.hidden != after.hidden => UndoAction::Hidden {
                        id,
                        before: before.hidden,
                        after: after.hidden,
                    },
                    SampleEdit::ResetUses if before.use_count != after.use_count => {
                        UndoAction::UseCount {
                            id,
                            before: before.use_count,
                            after: after.use_count,
                        }
                    }
                    SampleEdit::Bpm(_)
                        if before.bpm != after.bpm || before.bpm_source != after.bpm_source =>
                    {
                        UndoAction::Bpm {
                            id,
                            before: before.bpm,
                            before_source: before.bpm_source,
                            after: after.bpm,
                            after_source: after.bpm_source,
                        }
                    }
                    SampleEdit::Key(_)
                        if before.key != after.key || before.key_source != after.key_source =>
                    {
                        UndoAction::Key {
                            id,
                            before: before.key,
                            before_source: before.key_source,
                            after: after.key,
                            after_source: after.key_source,
                        }
                    }
                    SampleEdit::Type(_)
                        if before.sample_type != after.sample_type
                            || before.sample_type_source != after.sample_type_source =>
                    {
                        UndoAction::SampleType {
                            id,
                            before: before.sample_type,
                            before_source: before.sample_type_source,
                            after: after.sample_type,
                            after_source: after.sample_type_source,
                        }
                    }
                    _ => continue,
                };
                changes.push(action);
            }
            Ok::<_, crate::error::AppError>(changes)
        })?;
        if !changes.is_empty() {
            self.push(UndoAction::Batch(changes));
        }
        Ok(())
    }

    pub fn push(&mut self, action: UndoAction) {
        self.undo.push_back(action);
        while self.undo.len() > MAX_STACK {
            self.undo.pop_front();
        }
        self.redo.clear();
    }

    pub fn undo(&mut self, conn: &mut SqliteConnection) -> AppResult<Step> {
        let Some(action) = self.undo.pop_back() else {
            return Ok(Step::default());
        };
        let mut notices = Vec::new();
        match apply_inverse(conn, &*self.bin, &mut notices, &action) {
            Ok(()) => {
                self.redo.push_back(action.clone());
                while self.redo.len() > MAX_STACK {
                    self.redo.pop_front();
                }
                Ok(Step {
                    action: Some(action),
                    notices,
                })
            }
            Err(e) => {
                self.undo.push_back(action);
                Err(e)
            }
        }
    }

    pub fn redo(&mut self, conn: &mut SqliteConnection) -> AppResult<Step> {
        let Some(action) = self.redo.pop_back() else {
            return Ok(Step::default());
        };
        let mut notices = Vec::new();
        match apply_forward(conn, &*self.bin, &mut notices, &action) {
            Ok(redone) => {
                self.undo.push_back(redone.clone());
                while self.undo.len() > MAX_STACK {
                    self.undo.pop_front();
                }
                Ok(Step {
                    action: Some(redone),
                    notices,
                })
            }
            Err(e) => {
                self.redo.push_back(action);
                Err(e)
            }
        }
    }

    #[allow(dead_code, reason = "public stack API used by future UI state")]
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    #[allow(dead_code, reason = "public stack API used by future UI state")]
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    #[cfg(test)]
    pub fn undo_len(&self) -> usize {
        self.undo.len()
    }
}

fn apply_inverse(
    conn: &mut SqliteConnection,
    bin: &dyn TrashBin,
    notices: &mut Vec<String>,
    action: &UndoAction,
) -> AppResult<()> {
    match action {
        UndoAction::Batch(changes) => conn.immediate_transaction(|conn| {
            for change in changes.iter().rev() {
                apply_inverse(conn, bin, notices, change)?;
            }
            Ok(())
        }),
        UndoAction::Trash { items } => sample_trash::restore_samples(conn, bin, items, notices),
        UndoAction::Hidden { id, before, .. } => samples::set_sample_hidden(conn, *id, *before),
        UndoAction::UseCount { id, before, .. } => {
            samples::set_sample_use_count(conn, *id, *before)
        }
        UndoAction::Favorite { id, before, .. } => samples::set_sample_favorite(conn, *id, *before),
        UndoAction::TagAssignments { changes } => tags::restore_tag_changes(conn, changes, false),
        UndoAction::Bpm {
            id,
            before,
            before_source,
            ..
        } => samples::restore_sample_bpm(conn, *id, *before, before_source.as_deref()),
        UndoAction::Key {
            id,
            before,
            before_source,
            ..
        } => samples::restore_sample_key(conn, *id, before.as_deref(), before_source.as_deref()),
        UndoAction::SampleType {
            id,
            before,
            before_source,
            ..
        } => samples::restore_sample_type(conn, *id, before.as_deref(), before_source.as_deref()),
    }
}

/// Applies `action` again. Returns it as it now stands: files trashed again have new places
/// in the Trash.
fn apply_forward(
    conn: &mut SqliteConnection,
    bin: &dyn TrashBin,
    notices: &mut Vec<String>,
    action: &UndoAction,
) -> AppResult<UndoAction> {
    match action {
        UndoAction::Batch(changes) => {
            return conn.immediate_transaction(|conn| {
                changes
                    .iter()
                    .map(|change| apply_forward(conn, bin, notices, change))
                    .collect::<AppResult<_>>()
                    .map(UndoAction::Batch)
            });
        }
        UndoAction::Trash { items } => {
            let ids: Vec<i64> = items.iter().map(TrashedSample::id).collect();
            let items = sample_trash::trash_samples(conn, bin, &ids, notices)?;
            return Ok(UndoAction::Trash { items });
        }
        UndoAction::Hidden { id, after, .. } => samples::set_sample_hidden(conn, *id, *after)?,
        UndoAction::UseCount { id, after, .. } => samples::set_sample_use_count(conn, *id, *after)?,
        UndoAction::Favorite { id, after, .. } => samples::set_sample_favorite(conn, *id, *after)?,
        UndoAction::TagAssignments { changes } => tags::restore_tag_changes(conn, changes, true)?,
        UndoAction::Bpm {
            id,
            after,
            after_source,
            ..
        } => samples::restore_sample_bpm(conn, *id, *after, after_source.as_deref())?,
        UndoAction::Key {
            id,
            after,
            after_source,
            ..
        } => samples::restore_sample_key(conn, *id, after.as_deref(), after_source.as_deref())?,
        UndoAction::SampleType {
            id,
            after,
            after_source,
            ..
        } => samples::restore_sample_type(conn, *id, after.as_deref(), after_source.as_deref())?,
    }
    Ok(action.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::schema::roots::dsl as roots_dsl;
    use crate::db::schema::samples::dsl as samples_dsl;
    use crate::db::schema::tags::dsl as tags_dsl;
    use crate::ids::id_to_i64;
    use diesel::prelude::*;

    fn seed_sample(conn: &mut SqliteConnection) -> i64 {
        diesel::insert_into(roots_dsl::roots)
            .values((roots_dsl::path.eq("/lib"), roots_dsl::label.eq("lib")))
            .execute(conn)
            .unwrap();
        let root_id: i32 = roots_dsl::roots.select(roots_dsl::id).first(conn).unwrap();
        diesel::insert_into(samples_dsl::samples)
            .values((
                samples_dsl::root_id.eq(root_id),
                samples_dsl::path.eq("/lib/a.wav"),
                samples_dsl::filename.eq("a.wav"),
                samples_dsl::parent_path.eq("/lib"),
                samples_dsl::extension.eq("wav"),
                samples_dsl::bpm.eq(Some(120.0)),
                samples_dsl::bpm_source.eq(Some("analysis")),
            ))
            .execute(conn)
            .unwrap();
        let id: i32 = samples_dsl::samples
            .select(samples_dsl::id)
            .first(conn)
            .unwrap();
        id_to_i64(id)
    }

    #[test]
    fn undo_bpm_restores_analysis_source() {
        let mut conn = crate::db::test_conn();
        let id = seed_sample(&mut conn);
        let mut stack = UndoStack::default();
        stack.push(UndoAction::Bpm {
            id,
            before: Some(120.0),
            before_source: Some("analysis".into()),
            after: Some(128.0),
            after_source: Some("user".into()),
        });
        samples::set_sample_bpm(&mut conn, id, Some(128.0)).unwrap();
        stack.undo(&mut conn).unwrap();
        let (bpm, source): (Option<f64>, Option<String>) = samples_dsl::samples
            .find(crate::ids::id_from_i64(id).unwrap())
            .select((samples_dsl::bpm, samples_dsl::bpm_source))
            .first(&mut conn)
            .unwrap();
        assert_eq!(bpm, Some(120.0));
        assert_eq!(source.as_deref(), Some("analysis"));
    }

    #[test]
    fn failed_undo_keeps_action_on_stack() {
        let mut conn = crate::db::test_conn();
        let mut stack = UndoStack::default();
        stack.push(UndoAction::Bpm {
            id: 9_999_999,
            before: Some(1.0),
            before_source: Some("analysis".into()),
            after: Some(2.0),
            after_source: Some("user".into()),
        });
        assert!(stack.undo(&mut conn).is_err());
        assert_eq!(stack.undo_len(), 1);
    }

    #[test]
    fn add_existing_tag_returns_false() {
        let mut conn = crate::db::test_conn();
        let sample_id = seed_sample(&mut conn);
        diesel::insert_into(tags_dsl::tags)
            .values((
                tags_dsl::path.eq("Kick"),
                tags_dsl::name.eq("Kick"),
                tags_dsl::parent_id.eq(Option::<i32>::None),
            ))
            .execute(&mut conn)
            .unwrap();
        let tag_id: i32 = tags_dsl::tags
            .select(tags_dsl::id)
            .first(&mut conn)
            .unwrap();
        let tag_id = id_to_i64(tag_id);
        assert!(tags::add_sample_tag(&mut conn, sample_id, tag_id).unwrap());
        assert!(!tags::add_sample_tag(&mut conn, sample_id, tag_id).unwrap());
    }

    #[test]
    fn batch_tags_roll_back_and_undo_as_one_edit() {
        let mut conn = crate::db::test_conn();
        let sample_id = seed_sample(&mut conn);
        let tag = tags::create_tag(&mut conn, "Drums", None).unwrap();
        let edit = tags::TagAssignmentEdit {
            tag_id: tag.id,
            included: true,
        };
        let invalid = tags::TagAssignmentEdit {
            tag_id: i64::MAX,
            included: true,
        };
        assert!(tags::edit_sample_tags(&mut conn, &[sample_id], &[edit.clone(), invalid]).is_err());
        let changes =
            tags::edit_sample_tags(&mut conn, &[sample_id], std::slice::from_ref(&edit)).unwrap();
        assert_eq!(changes.len(), 1);
        let mut stack = UndoStack::default();
        stack.push(UndoAction::TagAssignments { changes });
        stack.undo(&mut conn).unwrap();
        stack.redo(&mut conn).unwrap();
        assert!(
            tags::edit_sample_tags(&mut conn, &[sample_id], &[edit])
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn hide_and_reset_uses_undo_and_redo() {
        let mut conn = crate::db::test_conn();
        let id = seed_sample(&mut conn);
        samples::add_sample_uses(&mut conn, &[id]).unwrap();
        samples::add_sample_uses(&mut conn, &[id]).unwrap();
        let mut stack = UndoStack::default();
        stack
            .edit(&mut conn, &[id], SampleEdit::Hidden(true))
            .unwrap();
        stack.edit(&mut conn, &[id], SampleEdit::ResetUses).unwrap();
        let read = |conn: &mut SqliteConnection| {
            let sample = samples::get_sample(conn, id).unwrap().unwrap();
            (sample.hidden, sample.use_count)
        };
        assert_eq!(read(&mut conn), (true, 0));
        stack.undo(&mut conn).unwrap();
        assert_eq!(read(&mut conn), (true, 2));
        stack.undo(&mut conn).unwrap();
        assert_eq!(read(&mut conn), (false, 2));
        stack.redo(&mut conn).unwrap();
        assert_eq!(read(&mut conn), (true, 2));
    }

    #[test]
    fn trashed_samples_come_back_with_their_tags_and_counts() {
        use crate::trash::FolderTrash;
        let directory = tempfile::tempdir().unwrap();
        let mut conn = crate::db::test_conn();
        let id = seed_sample(&mut conn);
        let file = directory.path().join("a.wav");
        std::fs::write(&file, b"audio").unwrap();
        diesel::update(samples_dsl::samples.find(crate::ids::id_from_i64(id).unwrap()))
            .set(samples_dsl::path.eq(file.to_string_lossy().into_owned()))
            .execute(&mut conn)
            .unwrap();
        let tag = tags::create_tag(&mut conn, "Drums", None).unwrap();
        tags::add_sample_tag(&mut conn, id, tag.id).unwrap();
        for _ in 0..3 {
            samples::add_sample_uses(&mut conn, &[id]).unwrap();
        }

        let mut stack = UndoStack::with_bin(Box::new(FolderTrash(directory.path().join("bin"))));
        assert!(stack.trash(&mut conn, &[id]).unwrap().action.is_some());
        assert!(!file.exists());
        assert!(samples::get_sample(&mut conn, id).unwrap().is_none());

        let undone = stack.undo(&mut conn).unwrap();
        assert!(undone.action.is_some_and(|action| action.changes_rows()));
        assert_eq!(undone.notices, Vec::<String>::new());
        assert!(file.exists());
        let back = samples::get_sample(&mut conn, id).unwrap().unwrap();
        assert_eq!(back.use_count, 3);
        assert_eq!(back.tags.len(), 1);

        stack.redo(&mut conn).unwrap();
        assert!(!file.exists());
        assert!(samples::get_sample(&mut conn, id).unwrap().is_none());
        stack.undo(&mut conn).unwrap();
        assert!(file.exists());
    }

    #[test]
    fn undo_reports_a_file_that_left_the_trash() {
        use crate::trash::FolderTrash;
        let directory = tempfile::tempdir().unwrap();
        let mut conn = crate::db::test_conn();
        let id = seed_sample(&mut conn);
        let file = directory.path().join("a.wav");
        std::fs::write(&file, b"audio").unwrap();
        diesel::update(samples_dsl::samples.find(crate::ids::id_from_i64(id).unwrap()))
            .set(samples_dsl::path.eq(file.to_string_lossy().into_owned()))
            .execute(&mut conn)
            .unwrap();
        let bin = directory.path().join("bin");
        let mut stack = UndoStack::with_bin(Box::new(FolderTrash(bin.clone())));
        stack.trash(&mut conn, &[id]).unwrap();
        std::fs::remove_file(bin.join("a.wav")).unwrap();
        let notices = stack.undo(&mut conn).unwrap().notices;
        assert_eq!(notices.len(), 1);
        assert!(notices[0].contains("no longer in the Trash"), "{notices:?}");
        assert!(samples::get_sample(&mut conn, id).unwrap().is_none());
    }
}
