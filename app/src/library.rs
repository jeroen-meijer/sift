use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use chrono::{Local, TimeZone};
use sift_engine::browser::{BrowserLibrary, BrowserSample, FolderNode, SampleDto, TagChip};

pub struct Sample {
    pub row: BrowserSample,
    pub path: PathBuf,
    pub added: String,
    pub created: String,
    pub tags: Vec<TagChip>,
}

impl From<BrowserSample> for Sample {
    fn from(row: BrowserSample) -> Self {
        Self {
            path: PathBuf::from(&row.path),
            added: date(row.date_added_ms),
            created: date(row.date_created_ms),
            tags: vec![],
            row,
        }
    }
}

pub fn date(timestamp: Option<i64>) -> String {
    timestamp
        .and_then(|ms| Local.timestamp_millis_opt(ms).single())
        .map_or_else(|| "-".into(), |date| date.format("%-d-%-m-%Y").to_string())
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Column {
    Name,
    Source,
    Type,
    Bpm,
    Key,
    Wave,
    Added,
    Created,
    Time,
    Uses,
    Tags,
    Folder,
}

impl Column {
    pub fn sort_key(self) -> &'static str {
        match self {
            Self::Name | Self::Wave | Self::Source | Self::Tags => "name",
            Self::Type => "type",
            Self::Folder => "folder",
            Self::Bpm => "bpm",
            Self::Key => "key",
            Self::Added => "date_added",
            Self::Created => "date_created",
            Self::Time => "duration",
            Self::Uses => "uses",
        }
    }

    pub const ALL: [Self; 12] = [
        Self::Name,
        Self::Source,
        Self::Type,
        Self::Bpm,
        Self::Key,
        Self::Wave,
        Self::Time,
        Self::Uses,
        Self::Tags,
        Self::Added,
        Self::Created,
        Self::Folder,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Source => "Source",
            Self::Type => "Type",
            Self::Folder => "Folder",
            Self::Tags => "Tags",
            Self::Bpm => "BPM",
            Self::Key => "Key",
            Self::Wave => "Waveform",
            Self::Added => "Date added",
            Self::Created => "Date created",
            Self::Time => "Time",
            Self::Uses => "Uses",
        }
    }

    /// What the column shows, in the Columns menu.
    pub fn description(self) -> &'static str {
        match self {
            Self::Name => "The file name. Always shown.",
            Self::Source => "Marks samples that came from Splice.",
            Self::Type => "Loop or one-shot.",
            Self::Bpm => "Tempo, detected or set by you.",
            Self::Key => "Musical key, detected or set by you.",
            Self::Wave => "The sound's shape. Click to play from a point.",
            Self::Added if cfg!(target_os = "macos") => "When the file arrived in its folder.",
            Self::Added => "Only available on macOS.",
            Self::Created => "When the file was made.",
            Self::Time => "Length of the sample.",
            Self::Uses => "Times you dragged it into another program.",
            Self::Tags => "Your tags on the sample.",
            Self::Folder => "The folder the file is in.",
        }
    }

    pub fn sortable(self) -> bool {
        !matches!(self, Self::Source | Self::Tags | Self::Wave)
    }

    pub fn resizable(self) -> bool {
        !matches!(self, Self::Name | Self::Source)
    }

    pub fn default_width(self, compact: bool) -> f32 {
        match self {
            Self::Name => 120.,
            Self::Source => 54.,
            Self::Type => 58.,
            Self::Bpm => 60.,
            Self::Key => 70.,
            Self::Wave => {
                if compact {
                    82.
                } else {
                    126.
                }
            }
            Self::Time => 70.,
            Self::Uses => 58.,
            Self::Tags => 210.,
            Self::Added | Self::Created => 110.,
            Self::Folder => 135.,
        }
    }

    pub fn minimum_width(self, compact: bool) -> f32 {
        match self {
            Self::Name | Self::Source => self.default_width(compact),
            Self::Type | Self::Key => 44.,
            Self::Bpm => 40.,
            Self::Wave => {
                if compact {
                    48.
                } else {
                    100.
                }
            }
            Self::Time => 62.,
            Self::Uses => 44.,
            Self::Tags => 96.,
            Self::Added | Self::Created => 72.,
            Self::Folder => 90.,
        }
    }
}

pub struct Library {
    pub samples: Vec<Sample>,
    pub roots: Vec<PathBuf>,
    pub children: BTreeMap<PathBuf, BTreeSet<PathBuf>>,
    pub folders: Vec<FolderNode>,
    folder_indices: BTreeMap<PathBuf, usize>,
    sample_indices: HashMap<i32, usize>,
    pub peaks_dir: PathBuf,
}

impl Library {
    pub fn from_index(mut index: BrowserLibrary) -> Self {
        let roots = index
            .folders
            .iter()
            .filter(|node| node.is_root)
            .map(|node| PathBuf::from(&node.path))
            .collect::<Vec<_>>();
        let mut children: BTreeMap<PathBuf, BTreeSet<PathBuf>> = BTreeMap::new();
        let mut folder_indices = BTreeMap::new();
        for (i, node) in index.folders.iter().enumerate() {
            let path = PathBuf::from(&node.path);
            if !node.is_root
                && let Some(parent) = path.parent()
            {
                children
                    .entry(parent.to_owned())
                    .or_default()
                    .insert(path.clone());
            }
            folder_indices.insert(path, i);
        }
        Self {
            sample_indices: index
                .rows
                .iter()
                .enumerate()
                .map(|(i, row)| (row.id, i))
                .collect(),
            samples: index
                .rows
                .into_iter()
                .map(|row| {
                    let tags = index.tags.remove(&i64::from(row.id)).unwrap_or_default();
                    Sample {
                        tags,
                        ..Sample::from(row)
                    }
                })
                .collect(),
            roots,
            children,
            folders: index.folders,
            folder_indices,
            peaks_dir: index.peaks_dir,
        }
    }

    pub fn sample_index(&self, id: i32) -> Option<usize> {
        self.sample_indices.get(&id).copied()
    }

    pub fn patch_metadata(&mut self, changes: SampleDto) -> Option<usize> {
        let index = self.sample_index(i32::try_from(changes.id).ok()?)?;
        let sample = &mut self.samples[index];
        sample.row.bpm = changes.bpm;
        sample.row.key_name = changes.key_name;
        sample.row.sample_type = changes.sample_type;
        sample.row.duration_ms = changes.duration_ms;
        sample.row.favorite = i32::from(changes.favorite);
        sample.row.hidden = i32::from(changes.hidden);
        sample.row.use_count = i32::try_from(changes.use_count).unwrap_or(i32::MAX);
        sample.row.catalog_source = changes.catalog_source;
        sample.tags = changes.tags;
        Some(index)
    }

    pub fn folder(&self, path: &Path) -> Option<&FolderNode> {
        self.folder_indices
            .get(path)
            .and_then(|&i| self.folders.get(i))
    }

    pub fn scope_label(&self, path: &Path) -> String {
        let Some((root, suffix)) = self
            .roots
            .iter()
            .filter_map(|root| path.strip_prefix(root).ok().map(|suffix| (root, suffix)))
            .max_by_key(|(root, _)| root.components().count())
        else {
            return path.display().to_string();
        };
        let name = self
            .folder(root)
            .map_or_else(|| label(root), |node| node.name.clone());
        std::iter::once(name)
            .chain(
                suffix
                    .iter()
                    .map(|part| part.to_string_lossy().into_owned()),
            )
            .collect::<Vec<_>>()
            .join("/")
    }
}

fn label(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}
