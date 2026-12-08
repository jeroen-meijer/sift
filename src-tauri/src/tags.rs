use std::collections::{HashMap, HashSet};

use diesel::dsl::count_star;

use diesel::prelude::*;
use diesel::sqlite::SqliteConnection;
use serde::{Deserialize, Serialize};

use crate::db::escape_like;
use crate::db::models::{NewTag, SampleTag, Tag, TagReject};
use crate::db::schema::sample_tags::dsl as sample_tags_dsl;
use crate::db::schema::samples::dsl as samples_dsl;
use crate::db::schema::tag_rejects::dsl as rejects_dsl;
use crate::db::schema::tags::dsl as tags_dsl;
use crate::error::{AppError, AppResult};
use crate::ids::{id_from_i64, id_to_i64};

#[derive(Debug, Clone, Serialize)]
pub struct TagNode {
    pub id: i64,
    pub path: String,
    pub name: String,
    pub parent_id: Option<i64>,
    pub color: Option<String>,
    pub sample_count: i64,
    pub children: Vec<Self>,
}

#[derive(Debug, Clone)]
struct TagRow {
    id: i64,
    path: String,
    name: String,
    parent_id: Option<i64>,
    color: Option<String>,
    sample_count: i64,
    position: i32,
}

fn build_tree(
    by_parent: &mut HashMap<Option<i64>, Vec<TagRow>>,
    parent: Option<i64>,
) -> Vec<TagNode> {
    let mut kids = by_parent.remove(&parent).unwrap_or_default();
    kids.sort_by_key(|row| (row.position, row.path.to_lowercase(), row.id));
    kids.into_iter()
        .map(|row| {
            let id = row.id;
            TagNode {
                id,
                path: row.path,
                name: row.name,
                parent_id: row.parent_id,
                color: row.color,
                sample_count: row.sample_count,
                children: build_tree(by_parent, Some(id)),
            }
        })
        .collect()
}

pub fn list_tags(conn: &mut SqliteConnection) -> AppResult<Vec<TagNode>> {
    let tags: Vec<Tag> = tags_dsl::tags
        .select(Tag::as_select())
        .order(tags_dsl::path.asc())
        .load(conn)?;

    let parents: HashMap<i32, Option<i32>> =
        tags.iter().map(|tag| (tag.id, tag.parent_id)).collect();
    let mut samples_by_branch: HashMap<i32, HashSet<i32>> = HashMap::new();
    let assignments: Vec<(i32, i32)> = sample_tags_dsl::sample_tags
        .select((sample_tags_dsl::tag_id, sample_tags_dsl::sample_id))
        .load(conn)?;
    for (tag_id, sample_id) in assignments {
        let mut current = Some(tag_id);
        while let Some(id) = current {
            if !samples_by_branch.entry(id).or_default().insert(sample_id) {
                break;
            }
            current = parents.get(&id).copied().flatten();
        }
    }

    let mut rows = Vec::with_capacity(tags.len());
    for tag in tags {
        rows.push(TagRow {
            id: id_to_i64(tag.id),
            path: tag.path,
            name: tag.name,
            parent_id: tag.parent_id.map(id_to_i64),
            color: tag.color,
            sample_count: samples_by_branch
                .get(&tag.id)
                .and_then(|samples| i64::try_from(samples.len()).ok())
                .unwrap_or(0),
            position: tag.position,
        });
    }

    let mut by_parent: HashMap<Option<i64>, Vec<TagRow>> = HashMap::new();
    for row in rows {
        by_parent.entry(row.parent_id).or_default().push(row);
    }

    Ok(build_tree(&mut by_parent, None))
}

pub fn create_tag(
    conn: &mut SqliteConnection,
    path: &str,
    color: Option<&str>,
) -> AppResult<TagNode> {
    let path = path.trim().trim_matches('/');
    if path.is_empty() {
        return Err(AppError::msg("tag path is empty"));
    }
    if path.contains("//") || path.starts_with('/') || path.ends_with('/') {
        return Err(AppError::msg("invalid tag path"));
    }

    let name = path.rsplit('/').next().unwrap_or(path);
    let parent_id = match path.rsplit_once('/') {
        Some((parent_path, _)) => Some(
            tag_id_by_path(conn, parent_path)?
                .ok_or_else(|| AppError::msg(format!("parent tag not found: {parent_path}")))?,
        ),
        None => None,
    };

    let id: i32 = diesel::insert_into(tags_dsl::tags)
        .values(NewTag {
            path,
            name,
            parent_id,
            color,
        })
        .returning(tags_dsl::id)
        .get_result(conn)?;

    Ok(TagNode {
        id: id_to_i64(id),
        path: path.to_string(),
        name: name.to_string(),
        parent_id: parent_id.map(id_to_i64),
        color: color.map(ToString::to_string),
        sample_count: 0,
        children: Vec::new(),
    })
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TagEdit {
    pub name: String,
    pub parent_id: Option<i64>,
    pub color: Option<String>,
    pub position: Option<usize>,
}

pub fn update_tag(conn: &mut SqliteConnection, id: i64, edit: &TagEdit) -> AppResult<()> {
    conn.transaction(|conn| {
        let name = edit.name.trim();
        if name.is_empty() || name.contains('/') {
            return Err(AppError::msg("invalid tag name"));
        }
        let id = id_from_i64(id)?;
        let tag = tags_dsl::tags
            .find(id)
            .select(Tag::as_select())
            .first(conn)?;
        let parent_id = edit.parent_id.map(id_from_i64).transpose()?;
        let path = if let Some(parent) = parent_id {
            let parent_path: String = tags_dsl::tags
                .find(parent)
                .select(tags_dsl::path)
                .first(conn)?;
            if parent == id || parent_path.starts_with(&format!("{}/", tag.path)) {
                return Err(AppError::msg("cannot move tag under its own branch"));
            }
            format!("{parent_path}/{name}")
        } else {
            name.to_string()
        };

        if path != tag.path {
            rewrite_paths(conn, &tag.path, &path)?;
        }

        diesel::update(tags_dsl::tags.find(id))
            .set((
                tags_dsl::name.eq(name),
                tags_dsl::path.eq(path),
                tags_dsl::parent_id.eq(parent_id),
                tags_dsl::color.eq(edit.color.as_deref()),
            ))
            .execute(conn)?;

        if edit.position.is_some() || tag.parent_id != parent_id {
            let mut query = tags_dsl::tags.filter(tags_dsl::id.ne(id)).into_boxed();
            if let Some(parent) = parent_id {
                query = query.filter(tags_dsl::parent_id.eq(parent));
            } else {
                query = query.filter(tags_dsl::parent_id.is_null());
            }
            let mut order: Vec<i32> = query
                .order((
                    tags_dsl::position.asc(),
                    tags_dsl::path.asc(),
                    tags_dsl::id.asc(),
                ))
                .select(tags_dsl::id)
                .load(conn)?;
            let index = edit.position.unwrap_or(order.len()).min(order.len());
            order.insert(index, id);
            for (position, sibling) in order.into_iter().enumerate() {
                let position =
                    i32::try_from(position).map_err(|_| AppError::msg("too many sibling tags"))?;
                diesel::update(tags_dsl::tags.find(sibling))
                    .set(tags_dsl::position.eq(position))
                    .execute(conn)?;
            }
        }
        Ok(())
    })
}

pub fn delete_tag(conn: &mut SqliteConnection, id: i64, cascade: bool) -> AppResult<()> {
    let id = id_from_i64(id)?;
    let path: String = tags_dsl::tags
        .find(id)
        .select(tags_dsl::path)
        .first(conn)
        .optional()?
        .ok_or_else(|| AppError::msg("tag not found"))?;

    let child_count: i64 = tags_dsl::tags
        .filter(
            tags_dsl::path
                .like(format!("{}/%", escape_like(&path)))
                .escape('\\'),
        )
        .select(count_star())
        .first(conn)?;

    if child_count > 0 && !cascade {
        return Err(AppError::msg(
            "This tag has child tags. Confirm that you want to delete them too.",
        ));
    }

    // FK ON DELETE CASCADE strips sample_tags / tag_rejects and child tags.
    let n = diesel::delete(tags_dsl::tags.find(id)).execute(conn)?;
    if n == 0 {
        return Err(AppError::msg("tag not found"));
    }
    Ok(())
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TagAssignmentEdit {
    pub tag_id: i64,
    pub included: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Association {
    source: Option<String>,
    rejected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TagAssignmentChange {
    sample_id: i32,
    tag_id: i32,
    before: Association,
    after: Association,
}

#[cfg(feature = "native-browser")]
impl TagAssignmentChange {
    pub(crate) fn sample_id(&self) -> i64 {
        id_to_i64(self.sample_id)
    }
}

fn association(conn: &mut SqliteConnection, sample: i32, tag: i32) -> AppResult<Association> {
    let source = sample_tags_dsl::sample_tags
        .find((sample, tag))
        .select(sample_tags_dsl::source)
        .first(conn)
        .optional()?;
    let rejected = rejects_dsl::tag_rejects
        .find((sample, tag))
        .select(rejects_dsl::tag_id)
        .first::<i32>(conn)
        .optional()?
        .is_some();
    Ok(Association { source, rejected })
}

pub fn edit_sample_tags(
    conn: &mut SqliteConnection,
    sample_ids: &[i64],
    edits: &[TagAssignmentEdit],
) -> AppResult<Vec<TagAssignmentChange>> {
    conn.transaction(|conn| {
        let mut changes = Vec::new();
        for &sample in sample_ids {
            let sample_id = id_from_i64(sample)?;
            ensure_sample(conn, sample_id)?;
            for edit in edits {
                let tag_id = id_from_i64(edit.tag_id)?;
                ensure_tag(conn, tag_id)?;
                let before = association(conn, sample_id, tag_id)?;
                if before.source.is_some() == edit.included {
                    continue;
                }
                if edit.included {
                    add_sample_tag(conn, sample, edit.tag_id)?;
                } else {
                    remove_sample_tag(conn, sample, edit.tag_id)?;
                }
                let after = association(conn, sample_id, tag_id)?;
                changes.push(TagAssignmentChange {
                    sample_id,
                    tag_id,
                    before,
                    after,
                });
            }
        }
        Ok(changes)
    })
}

pub fn restore_tag_changes(
    conn: &mut SqliteConnection,
    changes: &[TagAssignmentChange],
    forward: bool,
) -> AppResult<()> {
    conn.transaction(|conn| {
        for change in changes {
            let pair = (change.sample_id, change.tag_id);
            let state = if forward {
                &change.after
            } else {
                &change.before
            };
            diesel::delete(sample_tags_dsl::sample_tags.find(pair)).execute(conn)?;
            if let Some(source) = &state.source {
                diesel::insert_into(sample_tags_dsl::sample_tags)
                    .values(SampleTag {
                        sample_id: pair.0,
                        tag_id: pair.1,
                        source: source.clone(),
                    })
                    .execute(conn)?;
            }
            diesel::delete(rejects_dsl::tag_rejects.find(pair)).execute(conn)?;
            if state.rejected {
                diesel::insert_into(rejects_dsl::tag_rejects)
                    .values(TagReject {
                        sample_id: pair.0,
                        tag_id: pair.1,
                    })
                    .execute(conn)?;
            }
        }
        Ok(())
    })
}

pub fn add_sample_tag(conn: &mut SqliteConnection, sample_id: i64, tag_id: i64) -> AppResult<bool> {
    let sample_id = id_from_i64(sample_id)?;
    let tag_id = id_from_i64(tag_id)?;
    ensure_sample(conn, sample_id)?;
    ensure_tag(conn, tag_id)?;
    let existed: i64 = sample_tags_dsl::sample_tags
        .filter(sample_tags_dsl::sample_id.eq(sample_id))
        .filter(sample_tags_dsl::tag_id.eq(tag_id))
        .count()
        .get_result(conn)?;
    diesel::insert_into(sample_tags_dsl::sample_tags)
        .values(SampleTag {
            sample_id,
            tag_id,
            source: "user".into(),
        })
        .on_conflict((sample_tags_dsl::sample_id, sample_tags_dsl::tag_id))
        .do_update()
        .set(sample_tags_dsl::source.eq("user"))
        .execute(conn)?;
    diesel::delete(
        rejects_dsl::tag_rejects
            .filter(rejects_dsl::sample_id.eq(sample_id))
            .filter(rejects_dsl::tag_id.eq(tag_id)),
    )
    .execute(conn)?;
    Ok(existed == 0)
}

pub fn remove_sample_tag(
    conn: &mut SqliteConnection,
    sample_id: i64,
    tag_id: i64,
) -> AppResult<()> {
    let sample_id = id_from_i64(sample_id)?;
    let tag_id = id_from_i64(tag_id)?;
    let source: Option<String> = sample_tags_dsl::sample_tags
        .filter(sample_tags_dsl::sample_id.eq(sample_id))
        .filter(sample_tags_dsl::tag_id.eq(tag_id))
        .select(sample_tags_dsl::source)
        .first(conn)
        .optional()?;

    let Some(source) = source else {
        return Ok(());
    };

    diesel::delete(
        sample_tags_dsl::sample_tags
            .filter(sample_tags_dsl::sample_id.eq(sample_id))
            .filter(sample_tags_dsl::tag_id.eq(tag_id)),
    )
    .execute(conn)?;

    if source == "auto" {
        diesel::insert_into(rejects_dsl::tag_rejects)
            .values(TagReject { sample_id, tag_id })
            .on_conflict_do_nothing()
            .execute(conn)?;
    }
    Ok(())
}

/// Resolve stored color walking ancestors (nearest non-null wins).
pub fn resolve_color(conn: &mut SqliteConnection, tag_id: i64) -> AppResult<Option<String>> {
    let mut current = Some(id_from_i64(tag_id)?);
    while let Some(id) = current {
        let (color, parent_id): (Option<String>, Option<i32>) = tags_dsl::tags
            .find(id)
            .select((tags_dsl::color, tags_dsl::parent_id))
            .first(conn)?;
        if color.is_some() {
            return Ok(color);
        }
        current = parent_id;
    }
    Ok(None)
}

fn rewrite_paths(conn: &mut SqliteConnection, old_path: &str, new_path: &str) -> AppResult<()> {
    if tag_id_by_path(conn, new_path)?.is_some() {
        return Err(AppError::msg(format!(
            "tag path already exists: {new_path}"
        )));
    }
    // Descendants first (longer paths) so unique path constraint stays happy.
    let like = format!("{}/%", escape_like(old_path));
    let mut kids: Vec<(i32, String)> = tags_dsl::tags
        .filter(tags_dsl::path.like(like).escape('\\'))
        .select((tags_dsl::id, tags_dsl::path))
        .load(conn)?;
    kids.sort_by_key(|(_, p)| std::cmp::Reverse(p.len()));

    for (kid_id, kid_path) in kids {
        let suffix = kid_path.strip_prefix(old_path).unwrap_or(kid_path.as_str());
        let updated = format!("{new_path}{suffix}");
        if tag_id_by_path(conn, &updated)?.is_some() {
            return Err(AppError::msg(format!("tag path already exists: {updated}")));
        }
        diesel::update(tags_dsl::tags.find(kid_id))
            .set(tags_dsl::path.eq(updated))
            .execute(conn)?;
    }
    Ok(())
}

fn tag_id_by_path(conn: &mut SqliteConnection, path: &str) -> AppResult<Option<i32>> {
    Ok(tags_dsl::tags
        .filter(tags_dsl::path.eq(path))
        .select(tags_dsl::id)
        .first(conn)
        .optional()?)
}

fn ensure_tag(conn: &mut SqliteConnection, id: i32) -> AppResult<()> {
    let exists: Option<i32> = tags_dsl::tags
        .find(id)
        .select(tags_dsl::id)
        .first(conn)
        .optional()?;
    if exists.is_none() {
        return Err(AppError::msg("tag not found"));
    }
    Ok(())
}

fn ensure_sample(conn: &mut SqliteConnection, id: i32) -> AppResult<()> {
    let exists: Option<i32> = samples_dsl::samples
        .find(id)
        .select(samples_dsl::id)
        .first(conn)
        .optional()?;
    if exists.is_none() {
        return Err(AppError::msg("sample not found"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{TagEdit, add_sample_tag, create_tag, list_tags, update_tag};
    use crate::db::schema::roots::dsl as roots_dsl;
    use crate::db::schema::samples::dsl as samples_dsl;
    use crate::db::schema::tags::dsl as tags_dsl;
    use diesel::prelude::*;

    #[test]
    fn list_tags_counts_via_group_by() {
        let mut conn = crate::db::test_conn();
        diesel::insert_into(roots_dsl::roots)
            .values((roots_dsl::path.eq("/lib"), roots_dsl::label.eq("lib")))
            .execute(&mut conn)
            .unwrap();
        let root_id: i32 = roots_dsl::roots
            .select(roots_dsl::id)
            .first(&mut conn)
            .unwrap();
        diesel::insert_into(samples_dsl::samples)
            .values((
                samples_dsl::root_id.eq(root_id),
                samples_dsl::path.eq("/lib/a.wav"),
                samples_dsl::filename.eq("a.wav"),
                samples_dsl::parent_path.eq("/lib"),
                samples_dsl::extension.eq("wav"),
            ))
            .execute(&mut conn)
            .unwrap();
        diesel::insert_into(samples_dsl::samples)
            .values((
                samples_dsl::root_id.eq(root_id),
                samples_dsl::path.eq("/lib/b.wav"),
                samples_dsl::filename.eq("b.wav"),
                samples_dsl::parent_path.eq("/lib"),
                samples_dsl::extension.eq("wav"),
            ))
            .execute(&mut conn)
            .unwrap();
        let ids: Vec<i32> = samples_dsl::samples
            .select(samples_dsl::id)
            .load(&mut conn)
            .unwrap();

        let drums = create_tag(&mut conn, "drums", None).unwrap();
        let kicks = create_tag(&mut conn, "drums/kicks", None).unwrap();
        let unused = create_tag(&mut conn, "unused", None).unwrap();
        add_sample_tag(&mut conn, i64::from(ids[0]), kicks.id).unwrap();
        add_sample_tag(&mut conn, i64::from(ids[1]), kicks.id).unwrap();

        let tree = list_tags(&mut conn).unwrap();
        let drums_node = tree.iter().find(|n| n.path == "drums").expect("drums");
        assert_eq!(drums_node.id, drums.id);
        assert_eq!(drums_node.sample_count, 2);
        let kicks_node = drums_node
            .children
            .iter()
            .find(|n| n.path == "drums/kicks")
            .expect("kicks");
        assert_eq!(kicks_node.sample_count, 2);
        let unused_node = tree.iter().find(|n| n.path == "unused").expect("unused");
        assert_eq!(unused_node.sample_count, 0);
        assert_eq!(unused.id, unused_node.id);
    }

    #[test]
    fn rename_with_underscore_does_not_touch_sibling() {
        let mut conn = crate::db::test_conn();
        let lo_fi = create_tag(&mut conn, "Lo_Fi", None).unwrap();
        let _child = create_tag(&mut conn, "Lo_Fi/kick", None).unwrap();
        let _lo_dash = create_tag(&mut conn, "Lo-Fi", None).unwrap();
        let _dash_child = create_tag(&mut conn, "Lo-Fi/snare", None).unwrap();

        update_tag(
            &mut conn,
            lo_fi.id,
            &TagEdit {
                name: "LoFi".into(),
                parent_id: None,
                color: None,
                position: None,
            },
        )
        .unwrap();

        let paths: Vec<String> = tags_dsl::tags
            .select(tags_dsl::path)
            .order(tags_dsl::path.asc())
            .load(&mut conn)
            .unwrap();
        assert!(paths.contains(&"LoFi".to_string()));
        assert!(paths.contains(&"LoFi/kick".to_string()));
        assert!(paths.contains(&"Lo-Fi".to_string()));
        assert!(paths.contains(&"Lo-Fi/snare".to_string()));
        assert!(!paths.iter().any(|p| p.starts_with("Lo_Fi")));
    }

    #[test]
    fn move_tag_reorders_siblings_and_preserves_its_branch() {
        let mut conn = crate::db::test_conn();
        let bass = create_tag(&mut conn, "Bass", None).unwrap();
        let drums = create_tag(&mut conn, "Drums", None).unwrap();
        let breaks = create_tag(&mut conn, "Drums/Breaks", None).unwrap();
        let child = create_tag(&mut conn, "Drums/Breaks/Tape", None).unwrap();
        let mut edit = TagEdit {
            name: "Breaks".into(),
            parent_id: Some(bass.id),
            color: Some("#888888".into()),
            position: Some(0),
        };
        update_tag(&mut conn, breaks.id, &edit).unwrap();
        let tree = list_tags(&mut conn).unwrap();
        let bass_node = tree.iter().find(|node| node.id == bass.id).unwrap();
        assert_eq!(bass_node.children[0].id, breaks.id);
        assert_eq!(bass_node.children[0].children[0].path, "Bass/Breaks/Tape");
        edit.parent_id = Some(child.id);
        assert!(update_tag(&mut conn, breaks.id, &edit).is_err());
        edit.name = "Drums".into();
        edit.parent_id = None;
        assert!(update_tag(&mut conn, breaks.id, &edit).is_err());
        assert_eq!(list_tags(&mut conn).unwrap().len(), 2);
        assert_ne!(drums.id, breaks.id);
    }
}
