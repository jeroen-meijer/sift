use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use chrono::{Local, TimeZone};
use sift_lib::native_browser::{BrowserLibrary, BrowserSample};
use walkdir::WalkDir;

pub struct Sample {
    pub row: BrowserSample,
    pub path: PathBuf,
    pub name_folded: String,
    pub added: String,
    pub created: String,
}

impl From<BrowserSample> for Sample {
    fn from(row: BrowserSample) -> Self {
        Self {
            path: PathBuf::from(&row.path),
            name_folded: row.filename.to_lowercase(),
            added: date(row.date_added_ms),
            created: date(row.date_created_ms),
            row,
        }
    }
}

fn date(timestamp: Option<i64>) -> String {
    timestamp
        .and_then(|ms| Local.timestamp_millis_opt(ms).single())
        .map_or_else(|| "—".into(), |date| date.format("%-d-%-m-%Y").to_string())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Column {
    Name,
    Bpm,
    Key,
    Wave,
    Added,
    Created,
    Time,
}

impl Column {
    pub const ALL: [Self; 7] = [
        Self::Name,
        Self::Bpm,
        Self::Key,
        Self::Wave,
        Self::Added,
        Self::Created,
        Self::Time,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Bpm => "BPM",
            Self::Key => "Key",
            Self::Wave => "Waveform",
            Self::Added => "Date added",
            Self::Created => "Date created",
            Self::Time => "Time",
        }
    }
}

pub struct Library {
    pub samples: Vec<Sample>,
    pub roots: Vec<PathBuf>,
    pub children: BTreeMap<PathBuf, BTreeSet<PathBuf>>,
    pub peaks_dir: PathBuf,
}

impl Library {
    pub fn from_index(index: BrowserLibrary) -> Self {
        let roots = index
            .roots
            .into_iter()
            .map(PathBuf::from)
            .collect::<Vec<_>>();
        let mut children: BTreeMap<PathBuf, BTreeSet<PathBuf>> = BTreeMap::new();
        for row in &index.rows {
            let folder = Path::new(&row.parent_path);
            let Some(root) = roots
                .iter()
                .filter(|root| folder.starts_with(root))
                .max_by_key(|root| root.components().count())
            else {
                continue;
            };
            for path in folder
                .ancestors()
                .take_while(|path| *path != root.as_path())
            {
                if let Some(parent) = path.parent() {
                    let inserted = children
                        .entry(parent.to_owned())
                        .or_default()
                        .insert(path.to_owned());
                    if !inserted {
                        break;
                    }
                }
            }
        }
        Self {
            samples: index.rows.into_iter().map(Sample::from).collect(),
            roots,
            children,
            peaks_dir: index.peaks_dir,
        }
    }

    pub fn from_folder(root: PathBuf) -> Self {
        let rows = WalkDir::new(&root)
            .into_iter()
            .filter_map(Result::ok)
            .filter(|entry| entry.file_type().is_file())
            .filter(|entry| {
                entry.path().extension().is_some_and(|ext| {
                    [
                        "wav", "flac", "aiff", "aif", "mp3", "ogg", "m4a", "aac", "opus", "caf",
                        "mp4",
                    ]
                    .iter()
                    .any(|kind| ext.eq_ignore_ascii_case(kind))
                })
            })
            .enumerate()
            .filter_map(|(index, entry)| {
                let id = i32::try_from(index).ok()?.checked_add(1)?;
                let created = entry
                    .metadata()
                    .ok()
                    .and_then(|m| m.created().ok())
                    .map(chrono::DateTime::<Local>::from)
                    .map(|d| d.timestamp_millis());
                let path = entry.into_path();
                Some(BrowserSample {
                    id: -id,
                    filename: path.file_name()?.to_string_lossy().into_owned(),
                    parent_path: path.parent()?.to_string_lossy().into_owned(),
                    path: path.to_string_lossy().into_owned(),
                    bpm: None,
                    key_name: None,
                    duration_ms: None,
                    date_added_ms: None,
                    date_created_ms: created,
                    favorite: 0,
                    sample_type: None,
                    availability: "local".into(),
                    missing: 0,
                })
            })
            .collect();
        Self::from_index(BrowserLibrary {
            rows,
            roots: vec![root.to_string_lossy().into_owned()],
            peaks_dir: PathBuf::new(),
        })
    }

    pub fn sorted_matches(
        &self,
        query: &str,
        scope: Option<&Path>,
        favorites: bool,
        bpm: (Option<f64>, Option<f64>),
        column: Column,
        descending: bool,
    ) -> Vec<usize> {
        let query = query.to_lowercase();
        let words: Vec<_> = query.split_whitespace().collect();
        let mut rows: Vec<_> = self
            .samples
            .iter()
            .enumerate()
            .filter_map(|(index, sample)| {
                let row = &sample.row;
                let matches_bpm = match bpm {
                    (None, None) => true,
                    (a, b) => row.bpm.is_some_and(|value| {
                        a.is_none_or(|a| value >= a) && b.is_none_or(|b| value <= b)
                    }),
                };
                (scope.is_none_or(|scope| sample.path.starts_with(scope))
                    && (!favorites || row.favorite != 0)
                    && matches_bpm
                    && words.iter().all(|word| sample.name_folded.contains(word)))
                .then_some(index)
            })
            .collect();

        rows.sort_by(|&a, &b| {
            let left = &self.samples[a];
            let right = &self.samples[b];
            let l = &left.row;
            let r = &right.row;
            let cmp = match column {
                Column::Name | Column::Wave => left.name_folded.cmp(&right.name_folded),
                Column::Bpm => l
                    .bpm
                    .partial_cmp(&r.bpm)
                    .unwrap_or(std::cmp::Ordering::Equal),
                Column::Key => l.key_name.cmp(&r.key_name),
                Column::Added => l.date_added_ms.cmp(&r.date_added_ms),
                Column::Created => l.date_created_ms.cmp(&r.date_created_ms),
                Column::Time => l
                    .duration_ms
                    .partial_cmp(&r.duration_ms)
                    .unwrap_or(std::cmp::Ordering::Equal),
            };
            (if descending { cmp.reverse() } else { cmp }).then_with(|| r.id.cmp(&l.id))
        });
        rows
    }
}

pub fn label(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_scopes_and_filters_indexed_rows() {
        let make = |id, parent: &str, filename: &str, bpm, favorite| BrowserSample {
            id,
            path: format!("{parent}/{filename}"),
            parent_path: parent.into(),
            filename: filename.into(),
            bpm,
            favorite,
            key_name: None,
            duration_ms: None,
            date_added_ms: None,
            date_created_ms: None,
            sample_type: None,
            availability: "local".into(),
            missing: 0,
        };
        let library = Library::from_index(BrowserLibrary {
            rows: vec![
                make(1, "/samples/drums", "Dark Kick.wav", Some(174.0), 1),
                make(2, "/samples/drumsticks", "Dark Kick 2.wav", Some(172.0), 1),
                make(3, "/samples/drums", "Light Kick.wav", Some(172.0), 0),
            ],
            roots: vec!["/samples".into()],
            peaks_dir: PathBuf::new(),
        });
        assert_eq!(
            library.sorted_matches(
                "KICK dark",
                Some(Path::new("/samples/drums")),
                true,
                (Some(173.0), None),
                Column::Name,
                false
            ),
            vec![0]
        );
        assert_eq!(library.children[Path::new("/samples")].len(), 2);
    }
}
