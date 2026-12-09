use std::collections::{HashMap, HashSet};

use diesel::dsl::{exists, not, sql};
use diesel::prelude::*;
use diesel::sql_types::Text;
use diesel::sqlite::{Sqlite, SqliteConnection};
use serde::{Deserialize, Serialize};

use crate::audio::spectrum::{FrequencyDistribution, FrequencyFilter, Spectrum};
use crate::db::models::Sample;
use crate::db::schema::sample_spectra::dsl as spectra;
use crate::db::schema::sample_tags::dsl as sample_tags_dsl;
use crate::db::schema::samples::dsl as samples_dsl;
use crate::db::schema::tags::dsl as tags_dsl;
use crate::db::{escape_like, utc_now};
use crate::error::{AppError, AppResult};
use crate::fs_ready::{self, Availability};
use crate::ids::{id_from_i64, id_to_i64};

#[derive(Debug, Clone, Serialize)]
pub struct TagChip {
    pub id: i64,
    pub path: String,
    pub color: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SampleDto {
    pub id: i64,
    pub root_id: i64,
    pub path: String,
    pub filename: String,
    pub parent_path: String,
    pub extension: String,
    pub size_bytes: Option<i64>,
    pub missing: bool,
    /// `local` | `cloud` | `missing` | `unknown`
    pub availability: String,
    pub sample_rate: Option<i64>,
    pub bit_depth: Option<i64>,
    pub channels: Option<i64>,
    pub duration_ms: Option<f64>,
    pub format: Option<String>,
    pub bpm: Option<f64>,
    pub key_name: Option<String>,
    pub sample_type: Option<String>,
    pub favorite: bool,
    pub tags: Vec<TagChip>,
    pub catalog_source: Option<String>,
    pub bpm_source: Option<String>,
    pub key_source: Option<String>,
    pub sample_type_source: Option<String>,
    pub date_added_ms: Option<i64>,
    pub date_created_ms: Option<i64>,
    pub hidden: bool,
    pub use_count: i64,
}

/// Which hidden samples a search shows.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum HiddenFilter {
    #[default]
    Hide,
    Show,
    Only,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct Query {
    pub folder_prefix: Option<String>,
    pub text: Option<String>,
    pub tag_path: Option<String>,
    #[serde(default)]
    pub tag_paths: Vec<String>,
    /// Samples must not have these tags (or any descendant path).
    #[serde(default)]
    pub tag_exclude_paths: Vec<String>,
    pub bpm_min: Option<f64>,
    pub bpm_max: Option<f64>,
    pub key: Option<String>,
    pub sample_type: Option<String>,
    #[serde(default)]
    pub half_double: bool,
    #[serde(default)]
    pub relative_key: bool,
    /// When true with a root-only key, match both major and minor enharmonic forms.
    #[serde(default)]
    pub key_either: bool,
    #[serde(default)]
    pub favorites_only: bool,
    #[serde(default)]
    pub sort_column: String,
    #[serde(default)]
    pub sort_direction: String,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
    pub frequency: Option<FrequencyFilter>,
    #[serde(default)]
    pub hidden: HiddenFilter,
    /// Orders results by a stable hash of this seed and the sample id, so a
    /// narrower search keeps the relative order of the wider one.
    #[serde(default)]
    pub shuffle_seed: Option<u32>,
}

fn sample_to_dto(s: Sample) -> SampleDto {
    SampleDto {
        id: id_to_i64(s.id),
        root_id: id_to_i64(s.root_id),
        path: s.path,
        filename: s.filename,
        parent_path: s.parent_path,
        extension: s.extension,
        size_bytes: s.size_bytes,
        missing: s.missing != 0,
        availability: s.availability,
        sample_rate: s.sample_rate.map(id_to_i64),
        bit_depth: s.bit_depth.map(id_to_i64),
        channels: s.channels.map(id_to_i64),
        duration_ms: s.duration_ms,
        format: s.format,
        // BPM ≤ 0 is "no BPM" (same as null).
        bpm: s.bpm.filter(|b| *b > 0.0),
        key_name: s.key_name,
        sample_type: s.sample_type,
        favorite: s.favorite != 0,
        tags: Vec::new(),
        catalog_source: s.catalog_source,
        bpm_source: s.bpm_source,
        key_source: s.key_source,
        sample_type_source: s.sample_type_source,
        date_added_ms: s.date_added_ms,
        date_created_ms: s.date_created_ms,
        hidden: s.hidden != 0,
        use_count: i64::from(s.use_count),
    }
}

fn shuffle_sql(seed: u32) -> String {
    // SQLite has no XOR operator: a ^ b == (a | b) - (a & b).
    fn xor_shift(value: &str, shift: u32) -> String {
        format!("(({value} | ({value} >> {shift})) - ({value} & ({value} >> {shift})))")
    }
    let mixed = format!("((id * 2654435761 + {seed} * 7919) & 2147483647)");
    let mixed = xor_shift(&mixed, 15);
    let mixed = format!("(({mixed} * 2246822519) & 2147483647)");
    let mixed = xor_shift(&mixed, 13);
    format!("{mixed} ASC, id ASC")
}

fn order_sql(sort_column: &str, sort_direction: &str) -> &'static str {
    let cleared = sort_direction.eq_ignore_ascii_case("clear")
        || sort_direction.is_empty()
        || sort_column.is_empty();
    if cleared {
        return "filename COLLATE NOCASE ASC";
    }
    let desc = sort_direction.eq_ignore_ascii_case("desc");
    match sort_column {
        "name" => {
            if desc {
                "filename COLLATE NOCASE DESC"
            } else {
                "filename COLLATE NOCASE ASC"
            }
        }
        "type" => {
            if desc {
                "sample_type COLLATE NOCASE DESC NULLS LAST"
            } else {
                "sample_type COLLATE NOCASE ASC NULLS LAST"
            }
        }
        "bpm" => {
            if desc {
                "bpm DESC NULLS LAST"
            } else {
                "bpm ASC NULLS LAST"
            }
        }
        "key" => {
            if desc {
                "key_name COLLATE NOCASE DESC NULLS LAST"
            } else {
                "key_name COLLATE NOCASE ASC NULLS LAST"
            }
        }
        "created_at" => {
            if desc {
                "created_at DESC"
            } else {
                "created_at ASC"
            }
        }
        "date_added" => {
            if desc {
                "date_added_ms DESC NULLS LAST"
            } else {
                "date_added_ms ASC NULLS LAST"
            }
        }
        "date_created" => {
            if desc {
                "date_created_ms DESC NULLS LAST"
            } else {
                "date_created_ms ASC NULLS LAST"
            }
        }
        "duration" => {
            if desc {
                "duration_ms DESC NULLS LAST"
            } else {
                "duration_ms ASC NULLS LAST"
            }
        }
        "folder" => {
            if desc {
                "parent_path COLLATE NOCASE DESC"
            } else {
                "parent_path COLLATE NOCASE ASC"
            }
        }
        "uses" => {
            if desc {
                "use_count DESC, filename COLLATE NOCASE ASC"
            } else {
                "use_count ASC, filename COLLATE NOCASE ASC"
            }
        }
        "favorite" => {
            if desc {
                "favorite DESC, filename COLLATE NOCASE ASC"
            } else {
                "favorite ASC, filename COLLATE NOCASE ASC"
            }
        }
        _ => "filename COLLATE NOCASE ASC",
    }
}

fn load_tags_for(conn: &mut SqliteConnection, samples: &mut [SampleDto]) -> AppResult<()> {
    if samples.is_empty() {
        return Ok(());
    }
    let ids: Vec<i32> = samples
        .iter()
        .map(|s| id_from_i64(s.id))
        .collect::<AppResult<_>>()?;
    let mut by_id = tag_chips(conn, Some(&ids))?;
    for sample in samples.iter_mut() {
        if let Some(tags) = by_id.remove(&sample.id) {
            sample.tags = tags;
        }
    }
    Ok(())
}

pub fn tag_chips(
    conn: &mut SqliteConnection,
    ids: Option<&[i32]>,
) -> AppResult<HashMap<i64, Vec<TagChip>>> {
    let mut query = sample_tags_dsl::sample_tags
        .inner_join(tags_dsl::tags)
        .select((
            sample_tags_dsl::sample_id,
            tags_dsl::id,
            tags_dsl::path,
            tags_dsl::color,
        ))
        .order(tags_dsl::path.asc())
        .into_boxed();
    if let Some(ids) = ids {
        query = query.filter(sample_tags_dsl::sample_id.eq_any(ids));
    }
    let rows: Vec<(i32, i32, String, Option<String>)> = query.load(conn)?;

    let mut by_id: HashMap<i64, Vec<TagChip>> = HashMap::new();
    let mut inherited = HashMap::new();
    for (sample_id, tag_id, path, stored_color) in rows {
        let color = stored_color.or_else(|| {
            inherited
                .entry(tag_id)
                .or_insert_with(|| {
                    crate::tags::resolve_color(conn, id_to_i64(tag_id))
                        .ok()
                        .flatten()
                })
                .clone()
        });
        by_id
            .entry(id_to_i64(sample_id))
            .or_default()
            .push(TagChip {
                id: id_to_i64(tag_id),
                path,
                color,
            });
    }
    Ok(by_id)
}

/// Split a search string into words. Spaces and the separators common in
/// sample names (`_`, `-`, `.`) all count as word breaks.
pub fn search_tokens(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| c.is_whitespace() || matches!(c, '_' | '-' | '.'))
        .filter(|t| !t.is_empty())
}

fn filtered_samples(query: &Query) -> crate::db::schema::samples::BoxedQuery<'_, Sqlite> {
    let mut q = samples_dsl::samples.into_boxed();

    if let Some(prefix) = query.folder_prefix.as_deref().filter(|s| !s.is_empty()) {
        let like = format!("{}{}%", escape_like(prefix), std::path::MAIN_SEPARATOR);
        q = q.filter(
            samples_dsl::parent_path
                .eq(prefix)
                .or(samples_dsl::parent_path.like(like).escape('\\')),
        );
    }

    // Every word must appear somewhere in the filename, in any order:
    // "cw amen", "amen cw" and "cw am" all match "cw_amen_chopper.wav".
    if let Some(text) = query.text.as_deref() {
        for token in search_tokens(text) {
            q = q.filter(
                samples_dsl::filename
                    .like(format!("%{}%", escape_like(token)))
                    .escape('\\'),
            );
        }
    }

    let mut tag_filters: Vec<String> = query
        .tag_paths
        .iter()
        .filter(|s| !s.is_empty())
        .cloned()
        .collect();
    if tag_filters.is_empty()
        && let Some(tag_path) = query.tag_path.as_deref().filter(|s| !s.is_empty())
    {
        tag_filters.push(tag_path.to_string());
    }
    for tag_path in &tag_filters {
        let like = format!("{}/%", escape_like(tag_path));
        let tp = tag_path.clone();
        q = q.filter(exists(
            sample_tags_dsl::sample_tags
                .inner_join(tags_dsl::tags)
                .filter(sample_tags_dsl::sample_id.eq(samples_dsl::id))
                .filter(
                    tags_dsl::path
                        .eq(tp)
                        .or(tags_dsl::path.like(like).escape('\\')),
                ),
        ));
    }

    for tag_path in query.tag_exclude_paths.iter().filter(|s| !s.is_empty()) {
        let like = format!("{}/%", escape_like(tag_path));
        let tp = tag_path.clone();
        q = q.filter(not(exists(
            sample_tags_dsl::sample_tags
                .inner_join(tags_dsl::tags)
                .filter(sample_tags_dsl::sample_id.eq(samples_dsl::id))
                .filter(
                    tags_dsl::path
                        .eq(tp)
                        .or(tags_dsl::path.like(like).escape('\\')),
                ),
        )));
    }

    if query.bpm_min.is_some() || query.bpm_max.is_some() {
        let min = query.bpm_min.unwrap_or(0.0);
        let max = query.bpm_max.unwrap_or(f64::MAX);
        if query.half_double {
            q = q.filter(
                samples_dsl::bpm.is_not_null().and(
                    samples_dsl::bpm
                        .ge(min)
                        .and(samples_dsl::bpm.le(max))
                        .or(samples_dsl::bpm
                            .ge(min / 2.0)
                            .and(samples_dsl::bpm.le(max / 2.0)))
                        .or(samples_dsl::bpm
                            .ge(min * 2.0)
                            .and(samples_dsl::bpm.le(max * 2.0))),
                ),
            );
        } else {
            q = q.filter(
                samples_dsl::bpm
                    .is_not_null()
                    .and(samples_dsl::bpm.ge(min))
                    .and(samples_dsl::bpm.le(max)),
            );
        }
    }

    if let Some(key) = query.key.as_deref().filter(|s| !s.is_empty()) {
        let keys = key_match_set(key, query.relative_key, query.key_either);
        if !keys.is_empty() {
            q = q.filter(
                samples_dsl::key_name
                    .is_not_null()
                    .and(sql::<Text>("lower(replace(key_name, ' ', ''))").eq_any(keys)),
            );
        }
    }

    if let Some(sample_type) = query.sample_type.as_deref().filter(|s| !s.is_empty()) {
        let lowered = sample_type.to_ascii_lowercase();
        q = q.filter(sql::<Text>("lower(sample_type)").eq(lowered));
    }

    if query.favorites_only {
        q = q.filter(samples_dsl::favorite.eq(1));
    }

    match query.hidden {
        HiddenFilter::Hide => q = q.filter(samples_dsl::hidden.eq(0)),
        HiddenFilter::Only => q = q.filter(samples_dsl::hidden.eq(1)),
        HiddenFilter::Show => {}
    }

    let order = query.shuffle_seed.map_or_else(
        || order_sql(&query.sort_column, &query.sort_direction).to_owned(),
        shuffle_sql,
    );
    q = q.order(sql::<Text>(&order));

    if let Some(limit) = query.limit {
        q = q.limit(limit);
        if let Some(offset) = query.offset {
            q = q.offset(offset);
        }
    } else if let Some(offset) = query.offset {
        q = q.limit(i64::MAX).offset(offset);
    }

    q
}

#[cfg(test)]
fn list_samples(conn: &mut SqliteConnection, query: &Query) -> AppResult<Vec<SampleDto>> {
    let rows: Vec<Sample> = filtered_samples(query)
        .select(Sample::as_select())
        .load(conn)?;
    let mut samples: Vec<SampleDto> = rows.into_iter().map(sample_to_dto).collect();
    load_tags_for(conn, &mut samples)?;
    Ok(samples)
}

pub fn matching_sample_ids(conn: &mut SqliteConnection, query: &Query) -> AppResult<Vec<i32>> {
    let Some(filter) = query.frequency else {
        return Ok(filtered_samples(query).select(samples_dsl::id).load(conn)?);
    };
    let unpaged = Query {
        limit: None,
        offset: None,
        ..query.clone()
    };
    let started = std::time::Instant::now();
    let spectra = load_spectra(conn, &unpaged)?;
    crate::profile_log::event(
        "frequency.search_read",
        started.elapsed(),
        &format!("spectra={}", spectra.len()),
    );
    let matching = std::time::Instant::now();
    let matches: HashSet<_> = spectra
        .into_iter()
        .filter_map(|(id, data)| filter.matches(&Spectrum::from_blob(&data)?).then_some(id))
        .collect();
    let ordered: Vec<i32> = filtered_samples(&unpaged)
        .select(samples_dsl::id)
        .load(conn)?;
    crate::profile_log::event(
        "frequency.search_match",
        matching.elapsed(),
        &format!(
            "candidates={} matches={} low={} high={} mode={:?}",
            ordered.len(),
            matches.len(),
            filter.low,
            filter.high,
            filter.mode
        ),
    );
    let offset = usize::try_from(query.offset.unwrap_or_default().max(0)).unwrap_or(usize::MAX);
    let limit = query
        .limit
        .and_then(|limit| usize::try_from(limit).ok())
        .unwrap_or(usize::MAX);
    Ok(ordered
        .into_iter()
        .filter(|id| matches.contains(id))
        .skip(offset)
        .take(limit)
        .collect())
}

fn load_spectra(conn: &mut SqliteConnection, query: &Query) -> AppResult<Vec<(i32, Vec<u8>)>> {
    Ok(spectra::sample_spectra
        .filter(spectra::sample_id.eq_any(filtered_samples(query).select(samples_dsl::id)))
        .select((spectra::sample_id, spectra::energy))
        .load(conn)?)
}

pub fn frequency_distribution(
    conn: &mut SqliteConnection,
    query: &Query,
) -> AppResult<FrequencyDistribution> {
    let started = std::time::Instant::now();
    let total: i64 = filtered_samples(query)
        .select(diesel::dsl::count_star())
        .first(conn)?;
    let mut distribution = FrequencyDistribution {
        total: usize::try_from(total).unwrap_or_default(),
        ..FrequencyDistribution::default()
    };
    for (_, blob) in load_spectra(conn, query)? {
        if let Some(spectrum) = Spectrum::from_blob(&blob) {
            distribution.add(&spectrum);
        }
    }
    crate::profile_log::event(
        "frequency.histogram",
        started.elapsed(),
        &format!("candidates={total} analyzed={}", distribution.analyzed),
    );
    Ok(distribution)
}

/// Normalized lowercase key tokens that should match `key` (enharmonics + optional relatives).
/// When `either` is true, both major and minor forms of the root are included.
fn key_match_set(key: &str, relative: bool, either: bool) -> Vec<String> {
    let normalized = normalize_key_token(key);
    if normalized.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<String> = Vec::new();
    let mut push = |s: String| {
        if !out.iter().any(|x| x == &s) {
            out.push(s);
        }
    };

    let seeds: Vec<String> = if either {
        let root = normalized
            .strip_suffix('m')
            .unwrap_or(&normalized)
            .to_string();
        if root.is_empty() {
            vec![normalized]
        } else {
            vec![root.clone(), format!("{root}m")]
        }
    } else {
        vec![normalized]
    };

    for seed in seeds {
        for equiv in enharmonic_forms(&seed) {
            push(equiv.clone());
            if relative
                && !either
                && let Some(rel) = relative_of(&equiv)
            {
                for e in enharmonic_forms(&rel) {
                    push(e);
                }
            }
        }
    }
    out
}

fn normalize_key_token(raw: &str) -> String {
    let s = raw.trim().to_lowercase().replace(' ', "");
    let s = s
        .replace("major", "")
        .replace("maj", "")
        .replace("minor", "m")
        .replace("min", "m");
    s.replace("♯", "#").replace("♭", "b")
}

fn parse_root_mode(key: &str) -> Option<(String, bool)> {
    let k = normalize_key_token(key);
    if k.is_empty() {
        return None;
    }
    let (root, minor) = k.strip_suffix('m').map_or_else(
        || (k.clone(), false),
        |stripped| (stripped.to_string(), true),
    );
    if root.is_empty() {
        return None;
    }
    Some((root, minor))
}

fn pitch_class(root: &str) -> Option<u8> {
    match root {
        "c" => Some(0),
        "c#" | "db" => Some(1),
        "d" => Some(2),
        "d#" | "eb" => Some(3),
        "e" | "fb" => Some(4),
        "f" | "e#" => Some(5),
        "f#" | "gb" => Some(6),
        "g" => Some(7),
        "g#" | "ab" => Some(8),
        "a" => Some(9),
        "a#" | "bb" => Some(10),
        "b" | "cb" => Some(11),
        _ => None,
    }
}

const fn spellings_for(pc: u8) -> &'static [&'static str] {
    match pc {
        0 => &["c", "b#"],
        1 => &["c#", "db"],
        2 => &["d"],
        3 => &["d#", "eb"],
        4 => &["e", "fb"],
        5 => &["f", "e#"],
        6 => &["f#", "gb"],
        7 => &["g"],
        8 => &["g#", "ab"],
        9 => &["a"],
        10 => &["a#", "bb"],
        11 => &["b", "cb"],
        _ => &[],
    }
}

fn enharmonic_forms(key: &str) -> Vec<String> {
    let Some((root, minor)) = parse_root_mode(key) else {
        return vec![normalize_key_token(key)];
    };
    let Some(pc) = pitch_class(&root) else {
        return vec![normalize_key_token(key)];
    };
    spellings_for(pc)
        .iter()
        .map(|sp| {
            if minor {
                format!("{sp}m")
            } else {
                (*sp).to_string()
            }
        })
        .collect()
}

fn relative_of(key: &str) -> Option<String> {
    let (root, minor) = parse_root_mode(key)?;
    let pc = pitch_class(&root)?;
    let rel_pc = if minor {
        pc.wrapping_add(3).wrapping_rem(12)
    } else {
        pc.wrapping_add(9).wrapping_rem(12)
    };
    let spelling = spellings_for(rel_pc).first()?;
    Some(if minor {
        (*spelling).to_string()
    } else {
        format!("{spelling}m")
    })
}

pub fn set_sample_hidden(conn: &mut SqliteConnection, id: i64, hidden: bool) -> AppResult<()> {
    let n = diesel::update(samples_dsl::samples.find(id_from_i64(id)?))
        .set(samples_dsl::hidden.eq(i32::from(hidden)))
        .execute(conn)?;
    if n == 0 {
        return Err(AppError::msg("Sample is no longer in the library."));
    }
    Ok(())
}

pub fn set_sample_use_count(conn: &mut SqliteConnection, id: i64, count: i64) -> AppResult<()> {
    let count = i32::try_from(count.max(0)).unwrap_or(i32::MAX);
    let n = diesel::update(samples_dsl::samples.find(id_from_i64(id)?))
        .set(samples_dsl::use_count.eq(count))
        .execute(conn)?;
    if n == 0 {
        return Err(AppError::msg("Sample is no longer in the library."));
    }
    Ok(())
}

pub fn reset_all_use_counts(conn: &mut SqliteConnection) -> AppResult<()> {
    diesel::update(samples_dsl::samples)
        .set(samples_dsl::use_count.eq(0))
        .execute(conn)?;
    Ok(())
}

pub fn add_sample_uses(conn: &mut SqliteConnection, ids: &[i64]) -> AppResult<()> {
    let ids: Vec<i32> = ids.iter().filter_map(|&id| id_from_i64(id).ok()).collect();
    diesel::update(samples_dsl::samples.filter(samples_dsl::id.eq_any(ids)))
        .set(samples_dsl::use_count.eq(sql::<diesel::sql_types::Integer>("use_count + 1")))
        .execute(conn)?;
    Ok(())
}

pub fn set_sample_favorite(conn: &mut SqliteConnection, id: i64, favorite: bool) -> AppResult<()> {
    let n = diesel::update(samples_dsl::samples.find(id_from_i64(id)?))
        .set((
            samples_dsl::favorite.eq(i32::from(favorite)),
            samples_dsl::updated_at.eq(utc_now()),
        ))
        .execute(conn)?;
    if n == 0 {
        return Err(AppError::msg("Sample is no longer in the library."));
    }
    Ok(())
}

/// Rows (with tags) for the given ids, in no particular order. Missing ids are skipped.
/// The UI uses this to patch rows in place instead of refetching the list.
pub fn get_samples(conn: &mut SqliteConnection, ids: &[i64]) -> AppResult<Vec<SampleDto>> {
    let mut out: Vec<SampleDto> = Vec::with_capacity(ids.len());
    for chunk in ids.chunks(500) {
        let ids_i32: Vec<i32> = chunk
            .iter()
            .filter_map(|&id| id_from_i64(id).ok())
            .collect();
        let rows: Vec<Sample> = samples_dsl::samples
            .filter(samples_dsl::id.eq_any(&ids_i32))
            .select(Sample::as_select())
            .load(conn)?;
        out.extend(rows.into_iter().map(sample_to_dto));
    }
    load_tags_for(conn, &mut out)?;
    Ok(out)
}

pub fn get_sample(conn: &mut SqliteConnection, id: i64) -> AppResult<Option<SampleDto>> {
    let row: Option<Sample> = samples_dsl::samples
        .find(id_from_i64(id)?)
        .select(Sample::as_select())
        .first(conn)
        .optional()?;
    let mut sample = row.map(sample_to_dto);
    if let Some(ref mut s) = sample {
        load_tags_for(conn, std::slice::from_mut(s))?;
    }
    Ok(sample)
}

pub fn get_sample_by_path(conn: &mut SqliteConnection, path: &str) -> AppResult<Option<SampleDto>> {
    let row: Option<Sample> = samples_dsl::samples
        .filter(samples_dsl::path.eq(path))
        .select(Sample::as_select())
        .first(conn)
        .optional()?;
    let mut sample = row.map(sample_to_dto);
    if let Some(ref mut s) = sample {
        load_tags_for(conn, std::slice::from_mut(s))?;
    }
    Ok(sample)
}

pub fn mark_missing(conn: &mut SqliteConnection, path: &str) -> AppResult<bool> {
    let now = utc_now();
    let n = diesel::update(
        samples_dsl::samples
            .filter(samples_dsl::path.eq(path))
            .filter(samples_dsl::missing.eq(0)),
    )
    .set((
        samples_dsl::missing.eq(1),
        samples_dsl::availability.eq(Availability::Missing.as_str()),
        samples_dsl::availability_checked_at.eq(Some(now.as_str())),
        samples_dsl::updated_at.eq(now.as_str()),
    ))
    .execute(conn)?;
    Ok(n > 0)
}

/// Outcome of a watch-driven technical refresh for one path.
#[derive(Debug, Clone)]
pub struct TechnicalRefresh {
    pub sample_id: i64,
    /// Size/mtime/missing/availability changed enough for the UI to reload.
    pub changed: bool,
    /// Flipped to on-disk local bytes (hydrate or first classify).
    pub became_local: bool,
    /// Local file whose size or mtime changed: its peakfile and technical
    /// fields are stale and it needs a trip through the analyze queue.
    pub content_changed: bool,
}

#[must_use]
fn stored_is_local(availability: &str) -> bool {
    availability == Availability::Local.as_str()
}

pub fn remove_sample(conn: &mut SqliteConnection, id: i64) -> AppResult<()> {
    let n = diesel::delete(samples_dsl::samples.find(id_from_i64(id)?)).execute(conn)?;
    if n == 0 {
        return Err(AppError::msg("Sample is no longer in the library."));
    }
    Ok(())
}

pub fn purge_missing(conn: &mut SqliteConnection) -> AppResult<u64> {
    let n =
        diesel::delete(samples_dsl::samples.filter(samples_dsl::missing.eq(1))).execute(conn)?;
    u64::try_from(n).map_err(|_| AppError::msg("purge count out of range"))
}

pub fn update_path(conn: &mut SqliteConnection, from: &str, to: &str) -> AppResult<bool> {
    use std::path::Path;
    let path = Path::new(to);
    let filename = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    let parent = path
        .parent()
        .map_or_default(|p| p.to_string_lossy().to_string());
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let n = diesel::update(samples_dsl::samples.filter(samples_dsl::path.eq(from)))
        .set((
            samples_dsl::path.eq(to),
            samples_dsl::filename.eq(filename),
            samples_dsl::parent_path.eq(parent),
            samples_dsl::extension.eq(extension),
            samples_dsl::missing.eq(0),
            samples_dsl::updated_at.eq(utc_now()),
        ))
        .execute(conn)?;
    Ok(n > 0)
}

/// Refresh size/mtime/inode and availability. Keeps bpm/key/tags/type.
///
/// Holds the DB lock only for the reads and writes; `stat` runs without it.
/// Local files whose content changed come back with `content_changed` so the
/// caller can queue them for analysis.
pub fn refresh_technical(db: &crate::db::Db, path: &str) -> AppResult<Option<TechnicalRefresh>> {
    use std::fs;
    use std::path::Path;
    use std::time::SystemTime;

    type ExistingRow = (i32, Option<i64>, Option<i64>, String, i32);
    let existing: Option<ExistingRow> = db.with_conn(|conn| {
        Ok(samples_dsl::samples
            .filter(samples_dsl::path.eq(path))
            .select((
                samples_dsl::id,
                samples_dsl::size_bytes,
                samples_dsl::mtime_ms,
                samples_dsl::availability,
                samples_dsl::missing,
            ))
            .first(conn)
            .optional()?)
    })?;
    let Some((id, old_size, old_mtime, old_avail, old_missing)) = existing else {
        return Ok(None);
    };
    let sample_id = id_to_i64(id);

    let path_buf = Path::new(path);
    let Ok(meta) = fs::metadata(path_buf) else {
        let marked = db.with_conn(|conn| mark_missing(conn, path))?;
        return Ok(Some(TechnicalRefresh {
            sample_id,
            changed: marked,
            became_local: false,
            content_changed: false,
        }));
    };
    let size = i64::try_from(meta.len()).unwrap_or(i64::MAX);
    let mtime = meta.modified().ok().and_then(|t| {
        t.duration_since(SystemTime::UNIX_EPOCH)
            .ok()
            .and_then(|d| i64::try_from(d.as_millis()).ok())
    });
    #[cfg(unix)]
    let inode = {
        use std::os::unix::fs::MetadataExt;
        i64::try_from(meta.ino()).ok()
    };
    #[cfg(not(unix))]
    let inode: Option<i64> = None;
    let date_created = crate::fs_dates::date_created_ms(&meta);
    let date_added = crate::fs_dates::date_added_ms(path_buf);
    let avail = fs_ready::classify_meta(&meta);
    let now = utc_now();
    let missing_flag = i32::from(avail == Availability::Missing);
    let became_local = !stored_is_local(&old_avail) && avail == Availability::Local;
    let avail_changed = old_avail != avail.as_str() || old_missing != missing_flag;

    if old_size == Some(size) && old_mtime == mtime {
        db.with_conn(|conn| {
            diesel::update(samples_dsl::samples.find(id))
                .set((
                    samples_dsl::missing.eq(missing_flag),
                    samples_dsl::availability.eq(avail.as_str()),
                    samples_dsl::availability_checked_at.eq(Some(now.as_str())),
                    samples_dsl::date_added_ms.eq(date_added),
                    samples_dsl::date_created_ms.eq(date_created),
                ))
                .execute(conn)?;
            Ok(())
        })?;
        return Ok(Some(TechnicalRefresh {
            sample_id,
            changed: avail_changed,
            became_local,
            content_changed: false,
        }));
    }

    db.with_conn(|conn| {
        diesel::update(samples_dsl::samples.find(id))
            .set((
                samples_dsl::size_bytes.eq(Some(size)),
                samples_dsl::mtime_ms.eq(mtime),
                samples_dsl::inode.eq(inode),
                samples_dsl::missing.eq(missing_flag),
                samples_dsl::availability.eq(avail.as_str()),
                samples_dsl::availability_checked_at.eq(Some(now.as_str())),
                samples_dsl::date_added_ms.eq(date_added),
                samples_dsl::date_created_ms.eq(date_created),
                samples_dsl::updated_at.eq(now.as_str()),
            ))
            .execute(conn)?;
        Ok(())
    })?;
    // No decode here: the caller sends changed local files through the
    // analyze queue (status bar shows it). Cloud placeholders are never decoded.
    Ok(Some(TechnicalRefresh {
        sample_id,
        changed: true,
        became_local,
        content_changed: avail == Availability::Local,
    }))
}

pub fn set_sample_bpm(conn: &mut SqliteConnection, id: i64, bpm: Option<f64>) -> AppResult<()> {
    // 0 and negatives mean "no BPM" (clear). Clearing is a user choice.
    let bpm = bpm.filter(|b| *b > 0.0);
    let n = diesel::update(samples_dsl::samples.find(id_from_i64(id)?))
        .set((
            samples_dsl::bpm.eq(bpm),
            samples_dsl::bpm_source.eq(Some("user")),
            samples_dsl::bpm_confidence.eq(Some(1.0)),
            samples_dsl::updated_at.eq(utc_now()),
        ))
        .execute(conn)?;
    if n == 0 {
        return Err(AppError::msg("Sample is no longer in the library."));
    }
    Ok(())
}

pub fn set_sample_key(conn: &mut SqliteConnection, id: i64, key: Option<&str>) -> AppResult<()> {
    let n = diesel::update(samples_dsl::samples.find(id_from_i64(id)?))
        .set((
            samples_dsl::key_name.eq(key),
            samples_dsl::key_source.eq(key.map(|_| "user")),
            samples_dsl::key_confidence.eq(key.map(|_| 1.0)),
            samples_dsl::updated_at.eq(utc_now()),
        ))
        .execute(conn)?;
    if n == 0 {
        return Err(AppError::msg("Sample is no longer in the library."));
    }
    Ok(())
}

pub fn set_sample_type(
    conn: &mut SqliteConnection,
    id: i64,
    sample_type: Option<&str>,
) -> AppResult<()> {
    let n = diesel::update(samples_dsl::samples.find(id_from_i64(id)?))
        .set((
            samples_dsl::sample_type.eq(sample_type),
            samples_dsl::sample_type_source.eq(sample_type.map(|_| "user")),
            samples_dsl::updated_at.eq(utc_now()),
        ))
        .execute(conn)?;
    if n == 0 {
        return Err(AppError::msg("Sample is no longer in the library."));
    }
    Ok(())
}

/// Restore BPM and source without forcing `user` (undo / redo).
pub fn restore_sample_bpm(
    conn: &mut SqliteConnection,
    id: i64,
    bpm: Option<f64>,
    source: Option<&str>,
) -> AppResult<()> {
    let n = diesel::update(samples_dsl::samples.find(id_from_i64(id)?))
        .set((
            samples_dsl::bpm.eq(bpm),
            samples_dsl::bpm_source.eq(source),
            samples_dsl::bpm_confidence.eq(source.map(|_| 1.0)),
            samples_dsl::updated_at.eq(utc_now()),
        ))
        .execute(conn)?;
    if n == 0 {
        return Err(AppError::msg("Sample is no longer in the library."));
    }
    Ok(())
}

/// Restore key and source without forcing `user` (undo / redo).
pub fn restore_sample_key(
    conn: &mut SqliteConnection,
    id: i64,
    key: Option<&str>,
    source: Option<&str>,
) -> AppResult<()> {
    let n = diesel::update(samples_dsl::samples.find(id_from_i64(id)?))
        .set((
            samples_dsl::key_name.eq(key),
            samples_dsl::key_source.eq(source),
            samples_dsl::key_confidence.eq(source.map(|_| 1.0)),
            samples_dsl::updated_at.eq(utc_now()),
        ))
        .execute(conn)?;
    if n == 0 {
        return Err(AppError::msg("Sample is no longer in the library."));
    }
    Ok(())
}

/// Restore sample type and source without forcing `user` (undo / redo).
pub fn restore_sample_type(
    conn: &mut SqliteConnection,
    id: i64,
    sample_type: Option<&str>,
    source: Option<&str>,
) -> AppResult<()> {
    let n = diesel::update(samples_dsl::samples.find(id_from_i64(id)?))
        .set((
            samples_dsl::sample_type.eq(sample_type),
            samples_dsl::sample_type_source.eq(source),
            samples_dsl::updated_at.eq(utc_now()),
        ))
        .execute(conn)?;
    if n == 0 {
        return Err(AppError::msg("Sample is no longer in the library."));
    }
    Ok(())
}

/// Wipe creative analysis fields for the whole library (nuclear reset).
/// Keeps favorites, user tags, tag rejects, roots, and UI prefs.
/// Returns ids of local samples that should be re-queued for full analyze.
pub fn wipe_analysis_all(
    conn: &mut SqliteConnection,
    peaks_dir: &std::path::Path,
) -> AppResult<Vec<i64>> {
    use crate::db::schema::sample_tags::dsl as sample_tags_dsl;
    use std::fs;

    diesel::update(samples_dsl::samples)
        .set((
            samples_dsl::bpm.eq(Option::<f64>::None),
            samples_dsl::bpm_confidence.eq(Option::<f64>::None),
            samples_dsl::key_name.eq(Option::<String>::None),
            samples_dsl::key_confidence.eq(Option::<f64>::None),
            samples_dsl::sample_type.eq(Option::<String>::None),
            samples_dsl::catalog_source.eq(Option::<String>::None),
            samples_dsl::bpm_source.eq(Option::<String>::None),
            samples_dsl::key_source.eq(Option::<String>::None),
            samples_dsl::sample_type_source.eq(Option::<String>::None),
            samples_dsl::analyzed_at.eq(Option::<String>::None),
            samples_dsl::updated_at.eq(utc_now()),
        ))
        .execute(conn)?;

    diesel::delete(sample_tags_dsl::sample_tags.filter(sample_tags_dsl::source.eq("auto")))
        .execute(conn)?;

    if peaks_dir.is_dir() {
        for entry in fs::read_dir(peaks_dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("peaks") {
                let _ = fs::remove_file(path);
            }
        }
    }

    let ids: Vec<i32> = samples_dsl::samples
        .filter(samples_dsl::missing.eq(0))
        .filter(samples_dsl::availability.eq(Availability::Local.as_str()))
        .select(samples_dsl::id)
        .load(conn)?;
    Ok(ids.into_iter().map(id_to_i64).collect())
}

/// Favorite plus BPM / key / type values and their sources.
#[derive(Debug, Clone)]
pub struct SampleMetaSnapshot {
    pub favorite: bool,
    pub bpm: Option<f64>,
    pub bpm_source: Option<String>,
    pub key: Option<String>,
    pub key_source: Option<String>,
    pub sample_type: Option<String>,
    pub sample_type_source: Option<String>,
    pub hidden: bool,
    pub use_count: i64,
}

pub fn sample_meta_snapshot_full(
    conn: &mut SqliteConnection,
    id: i64,
) -> AppResult<SampleMetaSnapshot> {
    samples_dsl::samples
        .find(id_from_i64(id)?)
        .select((
            samples_dsl::favorite,
            samples_dsl::bpm,
            samples_dsl::bpm_source,
            samples_dsl::key_name,
            samples_dsl::key_source,
            samples_dsl::sample_type,
            samples_dsl::sample_type_source,
            samples_dsl::hidden,
            samples_dsl::use_count,
        ))
        .first::<(
            i32,
            Option<f64>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            i32,
            i32,
        )>(conn)
        .map(
            |(
                fav,
                bpm,
                bpm_source,
                key,
                key_source,
                sample_type,
                sample_type_source,
                hidden,
                use_count,
            )| {
                SampleMetaSnapshot {
                    favorite: fav != 0,
                    bpm,
                    bpm_source,
                    key,
                    key_source,
                    sample_type,
                    sample_type_source,
                    hidden: hidden != 0,
                    use_count: i64::from(use_count),
                }
            },
        )
        .map_err(|_| AppError::msg("Sample is no longer in the library."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::schema::roots::dsl as roots_dsl;

    fn seed(conn: &mut SqliteConnection) -> Vec<i64> {
        diesel::insert_into(roots_dsl::roots)
            .values((roots_dsl::path.eq("/lib"), roots_dsl::label.eq("lib")))
            .execute(conn)
            .unwrap();
        let root_id: i32 = roots_dsl::roots.select(roots_dsl::id).first(conn).unwrap();
        for name in ["a.wav", "b.wav", "c.wav"] {
            diesel::insert_into(samples_dsl::samples)
                .values((
                    samples_dsl::root_id.eq(root_id),
                    samples_dsl::path.eq(format!("/lib/{name}")),
                    samples_dsl::filename.eq(name),
                    samples_dsl::parent_path.eq("/lib"),
                    samples_dsl::extension.eq("wav"),
                ))
                .execute(conn)
                .unwrap();
        }
        samples_dsl::samples
            .select(samples_dsl::id)
            .order(samples_dsl::id.asc())
            .load::<i32>(conn)
            .unwrap()
            .into_iter()
            .map(id_to_i64)
            .collect()
    }

    #[test]
    fn get_samples_returns_requested_rows() {
        let mut conn = crate::db::test_conn();
        let ids = seed(&mut conn);
        let want = [ids[0], ids[2], 9_999];
        let mut got: Vec<i64> = get_samples(&mut conn, &want)
            .unwrap()
            .into_iter()
            .map(|s| s.id)
            .collect();
        got.sort_unstable();
        assert_eq!(got, vec![ids[0], ids[2]]);
    }

    fn search(conn: &mut SqliteConnection, text: &str) -> Vec<String> {
        let query: Query = serde_json::from_value(serde_json::json!({
            "folder_prefix": null,
            "text": text,
            "tag_path": null,
            "bpm_min": null,
            "bpm_max": null,
            "key": null,
            "sample_type": null,
            "limit": null,
            "offset": null,
        }))
        .unwrap();
        let mut names: Vec<String> = list_samples(conn, &query)
            .unwrap()
            .into_iter()
            .map(|s| s.filename)
            .collect();
        names.sort();
        names
    }

    #[test]
    fn search_matches_words_in_any_order() {
        let mut conn = crate::db::test_conn();
        diesel::insert_into(roots_dsl::roots)
            .values((roots_dsl::path.eq("/lib"), roots_dsl::label.eq("lib")))
            .execute(&mut conn)
            .unwrap();
        let root_id: i32 = roots_dsl::roots
            .select(roots_dsl::id)
            .first(&mut conn)
            .unwrap();
        for name in [
            "cw_amen_chopper.wav",
            "Amen-Break 170.wav",
            "cwkick.wav",
            "50%_snare.wav",
        ] {
            diesel::insert_into(samples_dsl::samples)
                .values((
                    samples_dsl::root_id.eq(root_id),
                    samples_dsl::path.eq(format!("/lib/{name}")),
                    samples_dsl::filename.eq(name),
                    samples_dsl::parent_path.eq("/lib"),
                    samples_dsl::extension.eq("wav"),
                ))
                .execute(&mut conn)
                .unwrap();
        }
        let chopper = vec!["cw_amen_chopper.wav".to_string()];
        assert_eq!(search(&mut conn, "cw amen"), chopper);
        assert_eq!(search(&mut conn, "amen cw"), chopper);
        assert_eq!(search(&mut conn, "cw am"), chopper);
        assert_eq!(search(&mut conn, "CW_AMEN"), chopper);
        assert_eq!(
            search(&mut conn, "amen"),
            vec![
                "Amen-Break 170.wav".to_string(),
                "cw_amen_chopper.wav".to_string()
            ]
        );
        // `%` is literal, not a wildcard.
        assert_eq!(search(&mut conn, "50%"), vec!["50%_snare.wav".to_string()]);
        // Blank input does not filter.
        assert_eq!(search(&mut conn, "  ").len(), 4);
    }

    #[test]
    fn get_samples_empty_input() {
        let mut conn = crate::db::test_conn();
        assert!(get_samples(&mut conn, &[]).unwrap().is_empty());
    }

    fn filter_query(extra: serde_json::Value) -> Query {
        let mut base = serde_json::json!({
            "folder_prefix": null,
            "text": null,
            "tag_path": null,
            "bpm_min": null,
            "bpm_max": null,
            "key": null,
            "sample_type": null,
            "limit": null,
            "offset": null,
        });
        if let (Some(obj), Some(extra_obj)) = (base.as_object_mut(), extra.as_object()) {
            for (k, v) in extra_obj {
                obj.insert(k.clone(), v.clone());
            }
        }
        serde_json::from_value(base).unwrap()
    }

    #[test]
    fn list_samples_half_double_bpm() {
        let mut conn = crate::db::test_conn();
        diesel::insert_into(roots_dsl::roots)
            .values((roots_dsl::path.eq("/lib"), roots_dsl::label.eq("lib")))
            .execute(&mut conn)
            .unwrap();
        let root_id: i32 = roots_dsl::roots
            .select(roots_dsl::id)
            .first(&mut conn)
            .unwrap();
        for (name, bpm) in [
            ("direct.wav", 90.0),
            ("double.wav", 180.0),
            ("other.wav", 120.0),
        ] {
            diesel::insert_into(samples_dsl::samples)
                .values((
                    samples_dsl::root_id.eq(root_id),
                    samples_dsl::path.eq(format!("/lib/{name}")),
                    samples_dsl::filename.eq(name),
                    samples_dsl::parent_path.eq("/lib"),
                    samples_dsl::extension.eq("wav"),
                    samples_dsl::bpm.eq(Some(bpm)),
                ))
                .execute(&mut conn)
                .unwrap();
        }

        let off = filter_query(serde_json::json!({
            "bpm_min": 88.0,
            "bpm_max": 92.0,
            "half_double": false,
        }));
        let mut off_names: Vec<_> = list_samples(&mut conn, &off)
            .unwrap()
            .into_iter()
            .map(|s| s.filename)
            .collect();
        off_names.sort();
        assert_eq!(off_names, vec!["direct.wav".to_string()]);

        let on = filter_query(serde_json::json!({
            "bpm_min": 88.0,
            "bpm_max": 92.0,
            "half_double": true,
        }));
        let mut on_names: Vec<_> = list_samples(&mut conn, &on)
            .unwrap()
            .into_iter()
            .map(|s| s.filename)
            .collect();
        on_names.sort();
        assert_eq!(
            on_names,
            vec!["direct.wav".to_string(), "double.wav".to_string()]
        );
    }

    #[test]
    fn list_samples_key_enharmonic_and_relative() {
        let mut conn = crate::db::test_conn();
        diesel::insert_into(roots_dsl::roots)
            .values((roots_dsl::path.eq("/lib"), roots_dsl::label.eq("lib")))
            .execute(&mut conn)
            .unwrap();
        let root_id: i32 = roots_dsl::roots
            .select(roots_dsl::id)
            .first(&mut conn)
            .unwrap();
        for (name, key) in [
            ("fs.wav", "F#"),
            ("gb.wav", "Gb"),
            ("ebmin.wav", "Ebm"),
            ("other.wav", "C"),
        ] {
            diesel::insert_into(samples_dsl::samples)
                .values((
                    samples_dsl::root_id.eq(root_id),
                    samples_dsl::path.eq(format!("/lib/{name}")),
                    samples_dsl::filename.eq(name),
                    samples_dsl::parent_path.eq("/lib"),
                    samples_dsl::extension.eq("wav"),
                    samples_dsl::key_name.eq(Some(key)),
                ))
                .execute(&mut conn)
                .unwrap();
        }

        let enh = filter_query(serde_json::json!({ "key": "F#" }));
        let mut enh_names: Vec<_> = list_samples(&mut conn, &enh)
            .unwrap()
            .into_iter()
            .map(|s| s.filename)
            .collect();
        enh_names.sort();
        assert_eq!(enh_names, vec!["fs.wav".to_string(), "gb.wav".to_string()]);

        let rel = filter_query(serde_json::json!({
            "key": "F#",
            "relative_key": true,
        }));
        let mut rel_names: Vec<_> = list_samples(&mut conn, &rel)
            .unwrap()
            .into_iter()
            .map(|s| s.filename)
            .collect();
        rel_names.sort();
        assert_eq!(
            rel_names,
            vec![
                "ebmin.wav".to_string(),
                "fs.wav".to_string(),
                "gb.wav".to_string()
            ]
        );
    }

    fn seed_named(conn: &mut SqliteConnection, count: usize) -> Vec<i32> {
        diesel::insert_into(roots_dsl::roots)
            .values((roots_dsl::path.eq("/lib"), roots_dsl::label.eq("lib")))
            .execute(conn)
            .unwrap();
        let root_id: i32 = roots_dsl::roots.select(roots_dsl::id).first(conn).unwrap();
        for n in 0..count {
            let name = format!("s{n:02}.wav");
            diesel::insert_into(samples_dsl::samples)
                .values((
                    samples_dsl::root_id.eq(root_id),
                    samples_dsl::path.eq(format!("/lib/{name}")),
                    samples_dsl::filename.eq(name),
                    samples_dsl::parent_path.eq("/lib"),
                    samples_dsl::extension.eq("wav"),
                ))
                .execute(conn)
                .unwrap();
        }
        matching_sample_ids(conn, &Query::default()).unwrap()
    }

    #[test]
    fn hidden_samples_follow_the_hidden_filter() {
        let mut conn = crate::db::test_conn();
        let ids = seed(&mut conn);
        set_sample_hidden(&mut conn, ids[1], true).unwrap();
        let find = |conn: &mut SqliteConnection, hidden| {
            matching_sample_ids(
                conn,
                &Query {
                    hidden,
                    ..Query::default()
                },
            )
            .unwrap()
            .len()
        };
        assert_eq!(find(&mut conn, HiddenFilter::Hide), 2);
        assert_eq!(find(&mut conn, HiddenFilter::Show), 3);
        assert_eq!(find(&mut conn, HiddenFilter::Only), 1);
    }

    #[test]
    fn shuffle_keeps_its_order_when_a_search_narrows_the_results() {
        let mut conn = crate::db::test_conn();
        let all = seed_named(&mut conn, 40);
        let shuffled = |conn: &mut SqliteConnection, seed, text: Option<&str>| {
            matching_sample_ids(
                conn,
                &Query {
                    text: text.map(str::to_owned),
                    shuffle_seed: Some(seed),
                    ..Query::default()
                },
            )
            .unwrap()
        };
        let wide = shuffled(&mut conn, 7, None);
        assert_ne!(wide, all, "the shuffle must change the order");
        assert_eq!(wide, shuffled(&mut conn, 7, None), "a seed is repeatable");
        let narrow = shuffled(&mut conn, 7, Some("s1"));
        let expected: Vec<i32> = wide
            .iter()
            .copied()
            .filter(|id| narrow.contains(id))
            .collect();
        assert_eq!(narrow.len(), 10);
        assert_eq!(narrow, expected);

        let other = shuffled(&mut conn, 8, None);
        assert_ne!(other, wide, "a new seed gives a new order");
        let rotated = (0..other.len()).any(|shift| {
            let mut turned = wide.clone();
            turned.rotate_left(shift);
            turned == other
        });
        assert!(!rotated, "a new seed must not just rotate the old order");
    }

    #[test]
    fn uses_sort_puts_the_most_used_samples_first() {
        let mut conn = crate::db::test_conn();
        let ids = seed(&mut conn);
        add_sample_uses(&mut conn, &[ids[2], ids[1]]).unwrap();
        add_sample_uses(&mut conn, &[ids[2]]).unwrap();
        let order = |conn: &mut SqliteConnection, direction: &str| {
            matching_sample_ids(
                conn,
                &Query {
                    sort_column: "uses".into(),
                    sort_direction: direction.into(),
                    ..Query::default()
                },
            )
            .unwrap()
        };
        let most_used = order(&mut conn, "desc");
        assert_eq!(most_used.first().copied().map(id_to_i64), Some(ids[2]));
        assert_eq!(order(&mut conn, "asc").last(), most_used.first());
        set_sample_use_count(&mut conn, ids[2], 0).unwrap();
        assert_eq!(get_sample(&mut conn, ids[2]).unwrap().unwrap().use_count, 0);
    }
}
