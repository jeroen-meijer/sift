//! Removing samples from the library together with their files, and bringing both back.

use std::path::Path;

use diesel::prelude::*;
use diesel::sqlite::SqliteConnection;
use serde::{Deserialize, Serialize};

use crate::db::models::Sample;
use crate::db::schema::sample_spectra::dsl as spectra;
use crate::db::schema::sample_tags::dsl as sample_tags;
use crate::db::schema::samples::dsl as samples_dsl;
use crate::db::schema::tag_rejects::dsl as rejects;
use crate::error::AppResult;
use crate::ids::id_from_i64;
use crate::trash::{TrashBin, TrashedFile};

/// Everything the library knew about a trashed sample.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrashedSample {
    sample: Sample,
    /// `(tag_id, source)`
    tags: Vec<(i32, String)>,
    rejects: Vec<i32>,
    spectrum: Option<Vec<u8>>,
    /// `None` when the file was already gone from disk.
    file: Option<TrashedFile>,
}

impl TrashedSample {
    pub fn id(&self) -> i64 {
        i64::from(self.sample.id)
    }
}

/// Moves each sample's file to the Trash and removes its library rows.
/// A sample whose file cannot be trashed stays in the library and is reported in the notices.
pub fn trash_samples(
    conn: &mut SqliteConnection,
    bin: &dyn TrashBin,
    ids: &[i64],
    notices: &mut Vec<String>,
) -> AppResult<Vec<TrashedSample>> {
    let mut done = Vec::new();
    for &id in ids {
        let id = id_from_i64(id)?;
        let Some(sample) = samples_dsl::samples
            .find(id)
            .select(Sample::as_select())
            .first::<Sample>(conn)
            .optional()?
        else {
            continue;
        };
        let file = if Path::new(&sample.path).exists() {
            match bin.trash(Path::new(&sample.path)) {
                Ok(file) => Some(file),
                Err(error) => {
                    notices.push(format!(
                        "Could not move {} to the Trash: {error}",
                        sample.filename
                    ));
                    continue;
                }
            }
        } else {
            None
        };
        let tags = sample_tags::sample_tags
            .filter(sample_tags::sample_id.eq(id))
            .select((sample_tags::tag_id, sample_tags::source))
            .load(conn)?;
        let rejected = rejects::tag_rejects
            .filter(rejects::sample_id.eq(id))
            .select(rejects::tag_id)
            .load(conn)?;
        let spectrum = spectra::sample_spectra
            .find(id)
            .select(spectra::energy)
            .first(conn)
            .optional()?;
        diesel::delete(samples_dsl::samples.find(id)).execute(conn)?;
        done.push(TrashedSample {
            sample,
            tags,
            rejects: rejected,
            spectrum,
            file,
        });
    }
    Ok(done)
}

/// Puts files back and re-adds the library rows. A file that cannot come back is reported
/// in the notices and its sample stays out of the library.
pub fn restore_samples(
    conn: &mut SqliteConnection,
    bin: &dyn TrashBin,
    items: &[TrashedSample],
    notices: &mut Vec<String>,
) -> AppResult<()> {
    for item in items {
        if let Some(file) = &item.file
            && let Err(error) = bin.restore(file)
        {
            notices.push(format!(
                "Could not restore {}: {error}",
                item.sample.filename
            ));
            continue;
        }
        conn.immediate_transaction(|conn| {
            let inserted = diesel::insert_or_ignore_into(samples_dsl::samples)
                .values(&item.sample)
                .execute(conn)?;
            if inserted == 0 {
                return Ok::<_, diesel::result::Error>(());
            }
            let id = item.sample.id;
            // A tag deleted while the sample was in the Trash no longer exists: skip it.
            for (tag_id, source) in &item.tags {
                diesel::insert_or_ignore_into(sample_tags::sample_tags)
                    .values((
                        sample_tags::sample_id.eq(id),
                        sample_tags::tag_id.eq(*tag_id),
                        sample_tags::source.eq(source),
                    ))
                    .execute(conn)
                    .ok();
            }
            for tag_id in &item.rejects {
                diesel::insert_or_ignore_into(rejects::tag_rejects)
                    .values((rejects::sample_id.eq(id), rejects::tag_id.eq(*tag_id)))
                    .execute(conn)
                    .ok();
            }
            if let Some(energy) = &item.spectrum {
                diesel::insert_or_ignore_into(spectra::sample_spectra)
                    .values((spectra::sample_id.eq(id), spectra::energy.eq(energy)))
                    .execute(conn)?;
            }
            Ok(())
        })?;
    }
    Ok(())
}
