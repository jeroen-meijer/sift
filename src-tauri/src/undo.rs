//! In-memory undo/redo for sample metadata edits (session-scoped, bounded).

use std::collections::VecDeque;

use diesel::sqlite::SqliteConnection;
use serde::{Deserialize, Serialize};

use crate::error::AppResult;
use crate::samples;
use crate::tags;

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
}

pub enum SampleEdit {
    Favorite(bool),
    Bpm(Option<f64>),
    Key(Option<String>),
    Type(Option<String>),
    Tags(Vec<tags::TagAssignmentEdit>),
}

#[cfg(feature = "native-browser")]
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
            Self::Favorite { id, .. }
            | Self::Bpm { id, .. }
            | Self::Key { id, .. }
            | Self::SampleType { id, .. } => ids.push(*id),
        }
    }
}

#[derive(Default)]
pub struct UndoStack {
    undo: VecDeque<UndoAction>,
    redo: VecDeque<UndoAction>,
}

impl UndoStack {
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

    pub fn undo(&mut self, conn: &mut SqliteConnection) -> AppResult<Option<UndoAction>> {
        let Some(action) = self.undo.pop_back() else {
            return Ok(None);
        };
        match apply_inverse(conn, &action) {
            Ok(()) => {
                self.redo.push_back(action.clone());
                while self.redo.len() > MAX_STACK {
                    self.redo.pop_front();
                }
                Ok(Some(action))
            }
            Err(e) => {
                self.undo.push_back(action);
                Err(e)
            }
        }
    }

    pub fn redo(&mut self, conn: &mut SqliteConnection) -> AppResult<Option<UndoAction>> {
        let Some(action) = self.redo.pop_back() else {
            return Ok(None);
        };
        match apply_forward(conn, &action) {
            Ok(()) => {
                self.undo.push_back(action.clone());
                while self.undo.len() > MAX_STACK {
                    self.undo.pop_front();
                }
                Ok(Some(action))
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

fn apply_inverse(conn: &mut SqliteConnection, action: &UndoAction) -> AppResult<()> {
    match action {
        UndoAction::Batch(changes) => conn.immediate_transaction(|conn| {
            for change in changes.iter().rev() {
                apply_inverse(conn, change)?;
            }
            Ok(())
        }),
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

fn apply_forward(conn: &mut SqliteConnection, action: &UndoAction) -> AppResult<()> {
    match action {
        UndoAction::Batch(changes) => conn.immediate_transaction(|conn| {
            for change in changes {
                apply_forward(conn, change)?;
            }
            Ok(())
        }),
        UndoAction::Favorite { id, after, .. } => samples::set_sample_favorite(conn, *id, *after),
        UndoAction::TagAssignments { changes } => tags::restore_tag_changes(conn, changes, true),
        UndoAction::Bpm {
            id,
            after,
            after_source,
            ..
        } => samples::restore_sample_bpm(conn, *id, *after, after_source.as_deref()),
        UndoAction::Key {
            id,
            after,
            after_source,
            ..
        } => samples::restore_sample_key(conn, *id, after.as_deref(), after_source.as_deref()),
        UndoAction::SampleType {
            id,
            after,
            after_source,
            ..
        } => samples::restore_sample_type(conn, *id, after.as_deref(), after_source.as_deref()),
    }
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
}
