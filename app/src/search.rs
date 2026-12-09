use std::path::Path;

use eframe::egui::{self, Align2, Rect, Stroke, Ui, pos2, vec2};
use serde::{Deserialize, Serialize};
use sift_engine::browser::{
    CHART_BANDS, FrequencyDistribution, FrequencyFilter, FrequencyMode, HiddenFilter, MAX_HZ,
    SampleQuery, TagNode, frequency_distribution, hz_at_fraction, hz_fraction, matching_samples,
    read_tags,
};

use crate::chrome::PopupMotion as _;
use crate::chrome::{self, ButtonStyle, CONTROL_HEIGHT, ChromeButton, Icon};
use crate::library::{Column, Library};
use crate::worker::Worker;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Filters {
    pub bpm: (Option<f64>, Option<f64>),
    half_double: bool,
    key: Option<Key>,
    relative_key: bool,
    sample_type: Option<String>,
    tags: Vec<TagFilter>,
    frequency: Option<FrequencyFilter>,
    hidden: HiddenFilter,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RecentSearches(Vec<RecentSearch>);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct RecentSearch {
    text: String,
    filters: Filters,
}

impl RecentSearch {
    fn label(&self) -> String {
        std::iter::once(self.text.as_str())
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
            .chain(self.filters.chips().into_iter().map(|(_, label)| label))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

impl RecentSearches {
    fn record(&mut self, text: &str, filters: &Filters) {
        let text = text.trim().to_owned();
        if text.is_empty() && filters.chips().is_empty() {
            return;
        }
        let query = RecentSearch {
            text,
            filters: filters.clone(),
        };
        self.0.retain(|entry| *entry != query);
        self.0.insert(0, query);
        self.0.truncate(4);
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct TagFilter {
    path: String,
    excluded: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Key {
    pitch: usize,
    mode: Mode,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
enum Mode {
    Either,
    Major,
    Minor,
}

const NOTES: [&str; 12] = [
    "C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
];

impl Key {
    fn root(&self) -> &str {
        NOTES[self.pitch % 12]
    }

    fn label(&self) -> String {
        match self.mode {
            Mode::Either => self.root().into(),
            Mode::Major => format!("{} maj", self.root()),
            Mode::Minor => format!("{} min", self.root()),
        }
    }

    fn stored(&self) -> String {
        const ROOTS: [&str; 12] = [
            "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
        ];
        let root = ROOTS[self.pitch % 12];
        if self.mode == Mode::Minor {
            format!("{root}m")
        } else {
            root.into()
        }
    }

    fn relative(&self) -> Option<String> {
        self.relative_key().map(|key| key.label())
    }

    fn relative_key(&self) -> Option<Self> {
        let (offset, mode) = match self.mode {
            Mode::Either => return None,
            Mode::Major => (9, Mode::Minor),
            Mode::Minor => (3, Mode::Major),
        };
        Some(Self {
            pitch: (self.pitch + offset) % 12,
            mode,
        })
    }
}

impl Filters {
    pub fn tempo_match_badge(&self, bpm: Option<f64>) -> Option<&'static str> {
        let bpm = bpm?;
        let (low, high) = self.bpm;
        if !self.half_double || low.is_none() && high.is_none() {
            return None;
        }
        let low = low.unwrap_or_default();
        let high = high.unwrap_or(f64::INFINITY);
        if (low..=high).contains(&bpm) {
            None
        } else if (low / 2. ..=high / 2.).contains(&bpm) {
            Some("÷2")
        } else if (low * 2. ..=high * 2.).contains(&bpm) {
            Some("×2")
        } else {
            None
        }
    }

    pub fn is_relative_match(&self, key: Option<&str>) -> bool {
        if !self.relative_key {
            return false;
        }
        let Some(mut sample) = key.and_then(parse_key) else {
            return false;
        };
        if sample.mode == Mode::Either {
            sample.mode = Mode::Major;
        }
        self.key
            .as_ref()
            .and_then(Key::relative_key)
            .is_some_and(|relative| relative == sample)
    }

    pub const fn hidden(&self) -> HiddenFilter {
        self.hidden
    }

    pub fn count(&self) -> usize {
        usize::from(self.bpm.0.is_some())
            + usize::from(self.key.is_some())
            + usize::from(self.sample_type.is_some())
            + usize::from(self.frequency.is_some())
            + usize::from(!self.tags.is_empty())
            + usize::from(self.hidden != HiddenFilter::Hide)
    }

    pub fn similar(&mut self, bpm: Option<f64>, key: Option<&str>) {
        if let Some(bpm) = bpm.filter(|bpm| *bpm > 0.) {
            self.bpm = (Some(bpm.round() - 3.), Some(bpm.round() + 3.));
        }
        if let Some(raw) = key
            && let Some(mut key) = parse_key(raw)
        {
            if key.mode == Mode::Either {
                key.mode = Mode::Major;
            }
            self.key = Some(key);
        }
    }

    pub fn query(
        &self,
        search: &str,
        folder: Option<&Path>,
        favorites: bool,
        sort: (Column, bool),
        shuffle_seed: Option<u32>,
    ) -> SampleQuery {
        SampleQuery {
            hidden: self.hidden,
            shuffle_seed,
            folder_prefix: folder.map(|path| path.to_string_lossy().into_owned()),
            text: (!search.trim().is_empty()).then(|| search.trim().to_owned()),
            tag_paths: self
                .tags
                .iter()
                .filter(|tag| !tag.excluded)
                .map(|tag| tag.path.clone())
                .collect(),
            tag_exclude_paths: self
                .tags
                .iter()
                .filter(|tag| tag.excluded)
                .map(|tag| tag.path.clone())
                .collect(),
            bpm_min: self.bpm.0,
            bpm_max: self.bpm.1,
            half_double: self.half_double,
            key: self.key.as_ref().map(Key::stored),
            key_either: self
                .key
                .as_ref()
                .is_some_and(|key| key.mode == Mode::Either),
            relative_key: self.relative_key,
            sample_type: self.sample_type.clone(),
            frequency: self.frequency,
            favorites_only: favorites,
            sort_column: sort.0.sort_key().into(),
            sort_direction: if sort.1 { "desc".into() } else { "asc".into() },
            ..SampleQuery::default()
        }
    }

    pub fn set_tag(&mut self, path: String, excluded: bool) {
        if let Some(tag) = self
            .tags
            .iter_mut()
            .find(|tag| tag.path.eq_ignore_ascii_case(&path))
        {
            tag.excluded = excluded;
        } else {
            self.tags.push(TagFilter { path, excluded });
        }
    }

    pub fn update_tag_paths(&mut self, before: &[TagNode], after: &[TagNode]) {
        let mut old_tags = Vec::new();
        let mut new_tags = Vec::new();
        flatten(before, &mut old_tags);
        flatten(after, &mut new_tags);
        self.tags.retain_mut(|tag| {
            let Some(old) = old_tags
                .iter()
                .find(|node| node.path.eq_ignore_ascii_case(&tag.path))
            else {
                return true;
            };
            let Some(current) = new_tags.iter().find(|node| node.id == old.id) else {
                return false;
            };
            tag.path.clone_from(&current.path);
            true
        });
    }

    fn chips(&self) -> Vec<(Kind, String)> {
        let mut chips = Vec::new();
        if let Some(low) = self.bpm.0 {
            let value = self.bpm.1.filter(|high| *high != low).map_or_else(
                || format!("{low:.0} BPM"),
                |high| format!("{low:.0}–{high:.0} BPM"),
            );
            chips.push((Kind::Bpm, value));
        }
        if let Some(band) = self.frequency {
            let mode = match band.mode {
                FrequencyMode::Contains => "Has",
                FrequencyMode::Only => "Only",
            };
            chips.push((
                Kind::Frequency,
                format!("{mode} {}", frequency_label(band.low, band.high)),
            ));
        }
        if let Some(key) = &self.key {
            chips.push((Kind::Key, key.label()));
        }
        if self.sample_type.is_some() {
            let label = choice_label(&TYPE_CHOICES, self.sample_type.as_deref());
            chips.push((Kind::Type, label.into()));
        }
        if self.hidden != HiddenFilter::Hide {
            chips.push((
                Kind::Hidden,
                choice_label(&HIDDEN_CHOICES, self.hidden).into(),
            ));
        }
        if !self.tags.is_empty() {
            let label = if self.tags.len() == 1 {
                let tag = &self.tags[0];
                format!("{}{}", if tag.excluded { "Exclude " } else { "" }, tag.path)
            } else {
                format!("{} tags", self.tags.len())
            };
            chips.push((Kind::Tag, label));
        }
        chips
    }

    fn clear(&mut self, kind: Kind) {
        match kind {
            Kind::Bpm => self.bpm = (None, None),
            Kind::Frequency => self.frequency = None,
            Kind::Key => self.key = None,
            Kind::Tag => self.tags.clear(),
            Kind::Type => self.sample_type = None,
            Kind::Hidden => self.hidden = HiddenFilter::Hide,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Tag,
    Bpm,
    Frequency,
    Key,
    Type,
    Hidden,
}

impl Kind {
    const ALL: [Self; 6] = [
        Self::Bpm,
        Self::Key,
        Self::Frequency,
        Self::Type,
        Self::Hidden,
        Self::Tag,
    ];

    /// Kinds with a few exclusive choices, shown as segmented rows in the Filters menu.
    const fn is_choice(self) -> bool {
        matches!(self, Self::Type | Self::Hidden)
    }

    fn title(self) -> &'static str {
        match self {
            Self::Tag => "Tags",
            Self::Bpm => "BPM",
            Self::Frequency => "Frequency content",
            Self::Key => "Key",
            Self::Type => "Type",
            Self::Hidden => "Hidden",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Tag => Icon::Tag,
            Self::Bpm => Icon::Tempo,
            Self::Frequency => Icon::Spectrum,
            Self::Key => Icon::Music,
            Self::Type => Icon::Shape,
            Self::Hidden => Icon::EyeOff,
        }
    }

    fn aliases(self) -> &'static [&'static str] {
        match self {
            Self::Tag => &["t", "tag", "#"],
            Self::Bpm => &["b", "bpm"],
            Self::Frequency => &["f", "freq"],
            Self::Key => &["k", "key"],
            Self::Type => &["type"],
            Self::Hidden => &["hidden"],
        }
    }
}

/// One option of a filter with a few exclusive choices.
struct Choice<T> {
    /// The label on the segmented control in the Filters menu.
    short: &'static str,
    /// The label in the typed-filter list and on the search chip.
    long: &'static str,
    value: T,
}

const TYPE_CHOICES: [Choice<Option<&str>>; 3] = [
    Choice {
        short: "All",
        long: "All types",
        value: None,
    },
    Choice {
        short: "Loops",
        long: "Loop",
        value: Some("loop"),
    },
    Choice {
        short: "One-shots",
        long: "One-shot",
        value: Some("one-shot"),
    },
];

const HIDDEN_CHOICES: [Choice<HiddenFilter>; 3] = [
    Choice {
        short: "Hide",
        long: "Hide hidden",
        value: HiddenFilter::Hide,
    },
    Choice {
        short: "Show",
        long: "Show hidden",
        value: HiddenFilter::Show,
    },
    Choice {
        short: "Only",
        long: "Only hidden",
        value: HiddenFilter::Only,
    },
];

fn choice_label<T: PartialEq>(choices: &[Choice<T>], value: T) -> &'static str {
    choices
        .iter()
        .find(|choice| choice.value == value)
        .map_or("", |choice| choice.long)
}

fn parse_hidden(value: &str) -> Option<HiddenFilter> {
    match value.to_ascii_lowercase().as_str() {
        "hide" | "no" => Some(HiddenFilter::Hide),
        "show" | "yes" => Some(HiddenFilter::Show),
        "only" => Some(HiddenFilter::Only),
        _ => None,
    }
}

fn parse_type(value: &str) -> Option<Option<String>> {
    match value.to_ascii_lowercase().as_str() {
        "loops" | "loop" => Some(Some("loop".into())),
        "shot" | "one-shot" | "oneshot" | "one_shot" => Some(Some("one-shot".into())),
        "all" => Some(None),
        _ => None,
    }
}

fn parse_key(value: &str) -> Option<Key> {
    let value = value.to_lowercase().replace('♭', "b").replace('♯', "#");
    let value: String = value.chars().filter(|c| !c.is_whitespace()).collect();
    if let Some(number) = value
        .strip_suffix(['a', 'b'])
        .and_then(|n| n.parse::<usize>().ok())
        && (1..=12).contains(&number)
    {
        let minor = value.ends_with('a');
        return Some(Key {
            pitch: ((if minor { 8 } else { 11 }) + 7 * (number - 1)) % 12,
            mode: if minor { Mode::Minor } else { Mode::Major },
        });
    }
    let note_len = if value
        .as_bytes()
        .get(1)
        .is_some_and(|c| matches!(c, b'#' | b'b'))
    {
        2
    } else {
        1
    };
    let (note, mode) = value.split_at_checked(note_len)?;
    let natural = match note.as_bytes().first()? {
        b'c' => 0,
        b'd' => 2,
        b'e' => 4,
        b'f' => 5,
        b'g' => 7,
        b'a' => 9,
        b'b' => 11,
        _ => return None,
    };
    let pitch = (natural
        + match note.as_bytes().get(1) {
            Some(b'#') => 1,
            Some(b'b') => 11,
            _ => 0,
        })
        % 12;
    let mode = match mode {
        "" => Mode::Either,
        "maj" | "ma" | "major" => Mode::Major,
        "m" | "min" | "mi" | "minor" => Mode::Minor,
        _ => return None,
    };
    Some(Key { pitch, mode })
}

fn bpm_value(value: &str) -> Option<f64> {
    let value = value.trim();
    if value.is_empty() || value.len() > 3 || !value.bytes().all(|n| n.is_ascii_digit()) {
        return None;
    }
    value.parse::<f64>().ok().map(|n| n.clamp(20., 300.))
}

fn range(low: &str, high: &str) -> Option<(Option<f64>, Option<f64>)> {
    let low = bpm_value(low)?;
    if high.trim().is_empty() {
        return Some((Some((low - 2.).max(20.)), Some((low + 2.).min(300.))));
    }
    let high = bpm_value(high)?;
    Some((Some(low.min(high)), Some(low.max(high))))
}

fn frequency_range(low: &str, high: &str, mode: FrequencyMode) -> Option<FrequencyFilter> {
    let low = if low.trim().is_empty() {
        0
    } else {
        low.trim().parse().ok()?
    };
    let high = if high.trim().is_empty() {
        MAX_HZ
    } else {
        high.trim().parse().ok()?
    };
    FrequencyFilter::new(low, high, mode)
}

fn frequency_label(low: u16, high: u16) -> String {
    let khz = |hz: u16| {
        let value = format!("{:.3}", f64::from(hz) / 1000.);
        value.trim_end_matches('0').trim_end_matches('.').to_owned()
    };
    match (low, high) {
        (_, 0..=999) => format!("{low}–{high} Hz"),
        (0 | 1000.., _) => format!("{}–{} kHz", khz(low), khz(high)),
        _ => format!("{low} Hz–{} kHz", khz(high)),
    }
}

fn apply_token(filters: &mut Filters, word: &str) -> bool {
    if let Some(path) = word.strip_prefix("-#").filter(|p| !p.is_empty()) {
        filters.set_tag(path.into(), true);
        return true;
    }
    if let Some(path) = word.strip_prefix('#').filter(|p| !p.is_empty()) {
        filters.set_tag(path.into(), false);
        return true;
    }
    if let Some((prefix, value)) = word.split_once(':') {
        return match prefix.to_ascii_lowercase().as_str() {
            "t" | "tag" if !value.is_empty() => {
                filters.set_tag(value.into(), false);
                true
            }
            "b" | "bpm" => {
                let (low, high) = value.split_once(['-', '–']).unwrap_or((value, ""));
                range(low, high).is_some_and(|value| {
                    filters.bpm = value;
                    true
                })
            }
            "f" | "freq" => value.split_once(['-', '–']).is_some_and(|(low, high)| {
                frequency_range(low, high, FrequencyMode::Contains).is_some_and(|band| {
                    filters.frequency = Some(band);
                    true
                })
            }),
            "k" | "key" => parse_key(value).is_some_and(|value| {
                filters.key = Some(value);
                true
            }),
            "type" => parse_type(value).is_some_and(|value| {
                filters.sample_type = value;
                true
            }),
            "hidden" => parse_hidden(value).is_some_and(|value| {
                filters.hidden = value;
                true
            }),
            _ => false,
        };
    }
    if matches!(
        word.to_ascii_lowercase().as_str(),
        "loops" | "loop" | "one-shot" | "oneshot"
    ) {
        filters.sample_type = parse_type(word).flatten();
        return true;
    }
    false
}

fn trigger(word: &str) -> Option<Kind> {
    let prefix = if word == "#" {
        "#"
    } else {
        word.strip_suffix(':')?
    };
    Kind::ALL.into_iter().find(|kind| {
        kind.aliases()
            .iter()
            .any(|alias| alias.eq_ignore_ascii_case(prefix))
    })
}

fn trailing_word(text: &str) -> (&str, &str) {
    let start = text.rfind(char::is_whitespace).map_or(0, |index| {
        index + text[index..].chars().next().unwrap().len_utf8()
    });
    (&text[..start], &text[start..])
}

struct Editor {
    kind: Kind,
    anchor: Rect,
    changed: bool,
    value: String,
    end: String,
    focus: bool,
    tag_cursor: usize,
    invalid: bool,
    key_mode: Mode,
    facets_requested: bool,
    facets: Option<Facets>,
    frequency_mode: FrequencyMode,
    frequency_counts: Option<Result<FrequencyDistribution, String>>,
}

#[derive(Default)]
struct Facets {
    tempo: [u32; 32],
    keys: [u32; 12],
}

impl Facets {
    fn for_rows(library: &Library, ids: Vec<i32>) -> Self {
        let rows = ids
            .into_iter()
            .filter_map(|id| library.sample_index(id))
            .map(|index| &library.samples[index].row);
        let mut keys = [0; 12];
        for key in rows
            .clone()
            .filter_map(|row| row.key_name.as_deref().and_then(parse_key))
        {
            keys[key.pitch] += 1;
        }
        Self {
            keys,
            tempo: tempo_bins(rows.filter_map(|row| row.bpm)),
        }
    }
}

impl Editor {
    fn new(kind: Kind, anchor: Rect, filters: &Filters) -> Self {
        let mut value = String::new();
        let mut end = String::new();
        match kind {
            Kind::Bpm => {
                value = filters.bpm.0.map_or(String::new(), |n| format!("{n:.0}"));
                end = filters.bpm.1.map_or(String::new(), |n| format!("{n:.0}"));
            }
            Kind::Frequency => {
                if let Some(band) = filters.frequency {
                    value = band.low.to_string();
                    end = band.high.to_string();
                }
            }
            Kind::Key => value = filters.key.as_ref().map_or(String::new(), Key::label),
            _ => {}
        }
        Self {
            kind,
            anchor,
            changed: false,
            value,
            end,
            focus: true,
            tag_cursor: 0,
            invalid: false,
            key_mode: filters.key.as_ref().map_or(Mode::Either, |key| key.mode),
            facets_requested: false,
            facets: None,
            frequency_mode: filters
                .frequency
                .map_or(FrequencyMode::Contains, |band| band.mode),
            frequency_counts: None,
        }
    }

    fn update_frequency(&mut self, filters: &mut Filters) {
        if self.value.trim().is_empty() && self.end.trim().is_empty() {
            filters.clear(Kind::Frequency);
            self.invalid = false;
        } else if let Some(band) = frequency_range(&self.value, &self.end, self.frequency_mode) {
            filters.frequency = Some(band);
            self.invalid = false;
        } else {
            self.invalid = true;
        }
    }

    fn update_bpm(&mut self, filters: &mut Filters) {
        if self.value.trim().is_empty() && self.end.trim().is_empty() {
            filters.clear(Kind::Bpm);
            self.invalid = false;
        } else if self
            .value
            .trim()
            .parse::<u16>()
            .is_ok_and(|bpm| (20..=300).contains(&bpm))
            && (self.end.trim().is_empty()
                || self
                    .end
                    .trim()
                    .parse::<u16>()
                    .is_ok_and(|bpm| (20..=300).contains(&bpm)))
            && let Some(bpm) = range(&self.value, &self.end)
        {
            filters.bpm = bpm;
            self.invalid = false;
        } else {
            self.invalid = true;
        }
    }

    fn update_key(&mut self, filters: &mut Filters) {
        let key = parse_key(&self.value);
        self.invalid = key.is_none() && !self.value.trim().is_empty();
        if !self.invalid {
            if let Some(key) = &key {
                self.key_mode = key.mode;
            }
            filters.key = key;
        }
    }
}

pub struct Omnibox {
    editor: Option<Editor>,
    menu_open: bool,
    suggestions: bool,
    suggestion_cursor: usize,
    tags: Vec<TagNode>,
    tag_error: Option<String>,
    tag_loader: Worker<(), Vec<TagNode>>,
    facet_loader: Worker<SampleQuery, Vec<i32>>,
    frequency_loader: Worker<SampleQuery, FrequencyDistribution>,
    extra_rows: u8,
}

const CHIP_HEIGHT: f32 = 24.;
const CHIP_ROW: f32 = CHIP_HEIGHT + 4.;
const MIN_INPUT_WIDTH: f32 = 140.;

impl Omnibox {
    /// How much taller than one control the search field is, because its chips wrap onto
    /// more rows. Comes from the last frame.
    pub fn extra_height(&self) -> f32 {
        f32::from(self.extra_rows) * CHIP_ROW
    }

    pub fn new(ctx: &egui::Context) -> Self {
        Self {
            editor: None,
            menu_open: false,
            suggestions: false,
            suggestion_cursor: 0,
            extra_rows: 0,
            tags: vec![],
            tag_error: None,
            tag_loader: Worker::new(ctx, "Could not load tags.", |()| {
                read_tags().map_err(|error| error.to_string())
            }),
            facet_loader: Worker::new(ctx, "Could not read filter counts.", |query| {
                matching_samples(&query).map_err(|error| error.to_string())
            }),
            frequency_loader: Worker::new(ctx, "Could not read frequency counts.", |query| {
                frequency_distribution(&query).map_err(|error| error.to_string())
            }),
        }
    }

    pub fn blocks_library_keys(&self) -> bool {
        self.editor.is_some() || self.menu_open
    }

    pub fn invalidate_frequency_counts(&mut self) {
        if let Some(editor) = &mut self.editor
            && editor.kind == Kind::Frequency
        {
            editor.facets_requested = false;
        }
    }

    pub fn focus_search(&mut self, ui: &Ui) {
        ui.memory_mut(|memory| memory.request_focus(Self::input_id(ui)));
        self.suggestion_cursor = 0;
        self.suggestions = true;
    }

    pub fn input_id(ui: &Ui) -> egui::Id {
        ui.scope_id().with("search samples")
    }

    pub fn compact_preview(&self, filters: &Filters) -> Option<String> {
        let editor = self.editor.as_ref()?;
        Some(
            filters
                .chips()
                .into_iter()
                .find_map(|(kind, label)| (kind == editor.kind).then_some(label))
                .unwrap_or_else(|| editor.kind.title().into()),
        )
    }

    fn edit(&mut self, kind: Kind, anchor: Rect, filters: &Filters) {
        self.menu_open = false;
        self.suggestions = false;
        self.facet_loader.cancel();
        self.frequency_loader.cancel();
        self.editor = Some(Editor::new(kind, anchor, filters));
        if kind == Kind::Tag {
            self.tag_error = self.tag_loader.send(()).err();
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        (field, filter_button): (Rect, Rect),
        compact: bool,
        (search, filters, recents): (&mut String, &mut Filters, &mut RecentSearches),
        (library, scope, favorites): (&Library, Option<&Path>, bool),
    ) -> bool {
        let colors = chrome::palette(ui.ctx());
        if let Some(tags) = self.tag_loader.poll() {
            match tags {
                Ok(tags) => {
                    self.tags = tags;
                    self.tag_error = None;
                }
                Err(error) => self.tag_error = Some(error),
            }
        }
        let mut changed = false;
        let mut editor_request = None;
        let input_id = Self::input_id(ui);
        let focus = ui.memory(|mem| mem.has_focus(input_id));
        let p = ui.painter();
        p.rect_filled(
            field,
            8.,
            chrome::field_fill(colors, focus, ui.rect_contains_pointer(field)),
        );
        p.rect_stroke(
            field,
            8.,
            Stroke::new(1., colors.divider),
            egui::StrokeKind::Inside,
        );
        let top_row = Rect::from_min_size(field.min, vec2(field.width(), chrome::CONTROL_HEIGHT));
        chrome::icon(
            p,
            top_row.left_center() + vec2(16., 0.),
            Icon::Search,
            colors.muted,
            false,
        );
        let row_left = field.left() + 32.;
        let has_clear = !search.is_empty() || !filters.chips().is_empty();
        let field_end = field.right() - if has_clear { 31. } else { 8. };
        let half_double = filters.half_double;
        let has_bpm = filters.bpm.0.is_some();
        let relative = filters.relative_key;
        let has_relative = filters
            .key
            .as_ref()
            .is_some_and(|key| key.relative().is_some());
        let mut chips = filters.chips();
        if let Some(editor) = &self.editor
            && !chips.iter().any(|(kind, _)| *kind == editor.kind)
        {
            chips.push((editor.kind, editor.kind.title().into()));
        }
        let mut x = row_left;
        let mut row = 0_u8;
        if !compact {
            for (kind, label) in &chips {
                let label_width =
                    ChromeButton::labeled(label, Some(kind.icon())).label_width(ui.painter());
                let toggle = match kind {
                    Kind::Bpm if has_bpm => Some(("half/double", half_double)),
                    Kind::Key if has_relative => Some(("relative", relative)),
                    _ => None,
                };
                let toggle_width =
                    toggle.map_or(0., |(text, _)| chrome::switch_width(ui.painter(), text));
                let width = (label_width + toggle_width + 20.).min(field_end - row_left);
                if x + width > field_end && x > row_left {
                    row += 1;
                    x = row_left;
                }
                let rect = Rect::from_min_size(
                    pos2(x, field.top() + 4. + f32::from(row) * CHIP_ROW),
                    vec2(width, CHIP_HEIGHT),
                );
                ui.painter().rect_filled(
                    rect,
                    5.,
                    if self.editor.as_ref().is_some_and(|edit| edit.kind == *kind) {
                        colors.pressed
                    } else {
                        colors.active
                    },
                );
                let button = Rect::from_min_max(rect.min, rect.max - vec2(20. + toggle_width, 0.));
                let chip = chrome::chip_button(
                    ui,
                    button,
                    Some(label),
                    kind.icon(),
                    ("chip", kind.title()),
                );
                if chip.clicked() {
                    editor_request = Some((*kind, rect));
                }
                if let Some((label, checked)) = toggle {
                    let toggle_rect = Rect::from_min_max(
                        pos2(button.right(), rect.top()),
                        rect.max - vec2(20., 0.),
                    );
                    if chrome::switch(ui, toggle_rect, label, checked, true) {
                        match kind {
                            Kind::Bpm => filters.half_double = !checked,
                            Kind::Key => filters.relative_key = !checked,
                            _ => {}
                        }
                        changed = true;
                        if let Some(editor) = &mut self.editor {
                            editor.changed = true;
                        }
                    }
                }
                let close = Rect::from_min_max(pos2(rect.right() - 20., rect.top()), rect.max);
                if chrome::chip_button(
                    ui,
                    close.shrink(2.),
                    None,
                    Icon::Close,
                    ("clear", kind.title()),
                )
                .clicked()
                {
                    filters.clear(*kind);
                    self.editor = None;
                    changed = true;
                }
                x = rect.right() + 4.;
            }
        }
        if field_end - x < MIN_INPUT_WIDTH && x > row_left {
            row += 1;
            x = row_left;
        }
        if row != self.extra_rows {
            self.extra_rows = row;
            ui.ctx().request_repaint();
        }
        if has_clear {
            let clear =
                Rect::from_center_size(top_row.right_center() - vec2(15., 0.), vec2(24., 24.));
            if ChromeButton::icon("Clear search and filters", Icon::Close)
                .show(ui, clear, "clear search")
                .clicked()
            {
                search.clear();
                *filters = Filters::default();
                self.editor = None;
                self.menu_open = false;
                self.suggestions = false;
                ui.memory_mut(|mem| mem.request_focus(input_id));
                changed = true;
            }
        }
        let input_top = field.top() + f32::from(row) * CHIP_ROW;
        let input = Rect::from_min_max(
            pos2(x, input_top + 2.),
            pos2(
                field_end.max(x + 1.),
                input_top + chrome::CONTROL_HEIGHT - 2.,
            ),
        );
        #[cfg(feature = "screenshot")]
        if self.editor.is_none()
            && let Some(scene) = crate::screenshot::scene(ui.ctx())
        {
            let example = match scene {
                "filter-bpm" => Some((Kind::Bpm, "bpm:110-140")),
                "filter-key" => Some((Kind::Key, "key:am")),
                "filter-frequency" => Some((Kind::Frequency, "freq:0-200")),
                "filter-type" => Some((Kind::Type, "type:loop")),
                "filter-tags" => Some((Kind::Tag, "tag:Drums")),
                _ => None,
            };
            if let Some((kind, token)) = example {
                apply_token(filters, token);
                self.edit(kind, input, filters);
            } else if scene == "filter-chips" && filters.count() == 0 {
                for token in [
                    "bpm:171-175",
                    "freq:0-973",
                    "key:c#",
                    "type:loop",
                    "hidden:show",
                    "#Drums",
                    "#Bass",
                ] {
                    apply_token(filters, token);
                }
            } else if scene == "filter-menu" {
                self.menu_open = true;
            } else if scene == "search-suggestions" {
                self.suggestions = true;
            }
        }
        let enter = focus && ui.input(|input| input.key_pressed(egui::Key::Enter));
        let response = ui.put(
            input,
            egui::TextEdit::singleline(search)
                .id(input_id)
                .hint_text(egui::RichText::new("Search samples").color(colors.ghost))
                .font(egui::FontId::proportional(14.))
                .desired_width(input.width())
                .frame(egui::Frame::NONE)
                .align(Align2::LEFT_CENTER)
                .margin(egui::Margin::ZERO),
        );
        let (prefix, word) = trailing_word(search);
        if response.changed() {
            changed = true;
            self.suggestion_cursor = 0;
            self.suggestions = true;
            if let Some(kind) = trigger(word) {
                editor_request = Some((kind, input));
                *search = prefix.trim_end().into();
            }
        } else if response.gained_focus() || response.clicked() {
            self.suggestion_cursor = 0;
            self.suggestions = true;
        }
        let filter_count = filters.count();
        let filters_clicked = (ChromeButton {
            selected: self.menu_open || filter_count > 0,
            style: ButtonStyle::Field,
            ..ChromeButton::labeled("Filters", Some(Icon::Filters))
        })
        .show(ui, filter_button, "filters")
        .on_hover_text(match filter_count {
            0 => "Filter by BPM, key, type, tags and more".to_owned(),
            1 => "1 filter on".to_owned(),
            count => format!("{count} filters on"),
        })
        .clicked();
        chrome::count_badge(ui.painter(), filter_button.right_top(), filter_count);
        if filters_clicked {
            self.menu_open = !self.menu_open;
            self.editor = None;
            self.suggestions = false;
        }
        if self.menu_open {
            let chips = filters.chips();
            let popup = popover(ui, "filter menu", filter_button, 252.)
                .align(egui::RectAlign::BOTTOM_END)
                .open_bool(&mut self.menu_open)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
            popup.show_animated(|ui| {
                ui.set_width(252.);
                ui.add_space(3.);
                ui.label(egui::RichText::new("Filter by").strong().size(14.));
                ui.add_space(6.);
                for kind in Kind::ALL.into_iter().filter(|kind| !kind.is_choice()) {
                    let active = chips.iter().find(|(active, _)| *active == kind);
                    let label = active.map_or_else(
                        || kind.title().to_owned(),
                        |(_, label)| format!("{} ({label})", kind.title()),
                    );
                    if menu_row(ui, &label, kind.icon(), true, active.is_some()).clicked() {
                        editor_request = Some((kind, filter_button));
                    }
                }
                ui.add_space(2.);
                ui.separator();
                ui.add_space(2.);
                if let Some(value) = choice_row(
                    ui,
                    Kind::Type,
                    &TYPE_CHOICES,
                    filters.sample_type.as_deref(),
                ) {
                    filters.sample_type = value.map(str::to_owned);
                    changed = true;
                }
                if let Some(value) = choice_row(ui, Kind::Hidden, &HIDDEN_CHOICES, filters.hidden) {
                    filters.hidden = value;
                    changed = true;
                }
            });
        }
        if self.suggestions && self.editor.is_none() && editor_request.is_none() && !self.menu_open
        {
            let (prefix, word) = trailing_word(search);
            let word = word.to_ascii_lowercase();
            enum Suggestion {
                Filter(Kind),
                Recent(usize),
            }
            let mut choices: Vec<_> = Kind::ALL
                .into_iter()
                .filter(|kind| {
                    word.is_empty()
                        || kind
                            .aliases()
                            .iter()
                            .any(|alias| alias.starts_with(&word) || word == *alias)
                })
                .map(Suggestion::Filter)
                .collect();
            if search.trim().is_empty() {
                choices.extend((0..recents.0.len()).map(Suggestion::Recent));
            }
            if choices.is_empty() {
                self.suggestions = false;
            } else {
                let search_focused = response.has_focus();
                let (up, down, dismiss) = ui.input(|i| {
                    (
                        search_focused && i.key_pressed(egui::Key::ArrowUp),
                        search_focused && i.key_pressed(egui::Key::ArrowDown),
                        i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Tab),
                    )
                });
                if dismiss {
                    self.suggestions = false;
                }
                if up {
                    self.suggestion_cursor =
                        (self.suggestion_cursor + choices.len() - 1) % choices.len();
                }
                if down {
                    self.suggestion_cursor = (self.suggestion_cursor + 1) % choices.len();
                }
                let mut picked = enter.then_some(self.suggestion_cursor.min(choices.len() - 1));
                let close_behavior = if response.clicked() {
                    egui::PopupCloseBehavior::IgnoreClicks
                } else {
                    egui::PopupCloseBehavior::CloseOnClickOutside
                };
                popover(ui, "filter suggestions", input, 236.)
                    .open_bool(&mut self.suggestions)
                    .close_behavior(close_behavior)
                    .show_animated(|ui| {
                        ui.set_width(236.);
                        for (index, suggestion) in choices.iter().enumerate() {
                            let (label, icon) = match *suggestion {
                                Suggestion::Filter(kind) => (kind.title().into(), kind.icon()),
                                Suggestion::Recent(recent) => {
                                    (recents.0[recent].label(), Icon::History)
                                }
                            };
                            let row =
                                menu_row(ui, &label, icon, false, index == self.suggestion_cursor);
                            if row.clicked() {
                                picked = Some(index);
                            }
                        }
                    });
                if let Some(index) = picked {
                    match choices[index] {
                        Suggestion::Filter(kind) => {
                            *search = prefix.trim_end().into();
                            editor_request = Some((kind, input));
                        }
                        Suggestion::Recent(recent) => {
                            search.clone_from(&recents.0[recent].text);
                            filters.clone_from(&recents.0[recent].filters);
                            recents.record(search, filters);
                            self.suggestions = false;
                            ui.memory_mut(|mem| mem.request_focus(input_id));
                        }
                    }
                    changed = true;
                }
            }
        }
        if enter && editor_request.is_none() && self.editor.is_none() {
            let rest = search
                .split_whitespace()
                .filter(|word| !apply_token(filters, word))
                .collect::<Vec<_>>()
                .join(" ");
            changed |= rest != *search;
            *search = rest;
            recents.record(search, filters);
            self.suggestions = false;
            ui.memory_mut(|mem| mem.request_focus(input_id));
        }
        if let Some((kind, anchor)) = editor_request {
            if self.editor.as_ref().is_some_and(|editor| editor.changed) {
                recents.record(search, filters);
            }
            // The Enter that picked this filter must not also confirm its new editor.
            ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
            self.edit(kind, anchor, filters);
        }
        if let Some(editor) = &mut self.editor {
            if matches!(editor.kind, Kind::Bpm | Kind::Key | Kind::Frequency)
                && !editor.facets_requested
            {
                editor.facets_requested = true;
                let mut other_filters = filters.clone();
                other_filters.clear(editor.kind);
                let query =
                    other_filters.query(search, scope, favorites, (Column::Name, false), None);
                if editor.kind == Kind::Frequency {
                    if let Err(error) = self.frequency_loader.send(query) {
                        editor.frequency_counts = Some(Err(error));
                    }
                } else {
                    let _ = self.facet_loader.send(query);
                }
            }
            if let Some(Ok(ids)) = self.facet_loader.poll() {
                editor.facets = Some(Facets::for_rows(library, ids));
            }
            if let Some(counts) = self.frequency_loader.poll() {
                editor.frequency_counts = Some(counts);
            }
            let before = filters.clone();
            let close = show_editor(ui, editor, filters, &self.tags, self.tag_error.as_deref());
            changed |= *filters != before;
            editor.changed |= *filters != before;
            if close {
                if editor.changed {
                    recents.record(search, filters);
                }
                self.editor = None;
                ui.memory_mut(|mem| mem.request_focus(input_id));
                self.suggestions = false;
            }
        }
        changed
    }
}

fn editor_switch(ui: &mut Ui, label: &str, value: &mut bool) {
    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), 22.));
    if chrome::switch(ui, rect, label, *value, true) {
        *value = !*value;
    }
}

fn popover<'a>(ui: &Ui, id: &str, anchor: Rect, width: f32) -> egui::Popup<'a> {
    egui::Popup::new(
        ui.scope_id().with(id),
        ui.ctx().clone(),
        anchor,
        ui.layer_id(),
    )
    .gap(4.)
    .width(width)
}

/// A filter with a few exclusive choices: its label above a segmented control.
/// Returns the new value when the user picks another choice.
fn choice_row<T: Copy + PartialEq>(
    ui: &mut Ui,
    kind: Kind,
    choices: &[Choice<T>],
    current: T,
) -> Option<T> {
    let colors = chrome::palette(ui.ctx());
    ui.add_space(4.);
    let (_, label) = ui.allocate_space(vec2(ui.available_width(), 24.));
    chrome::icon(
        ui.painter(),
        label.left_center() + vec2(15., 0.),
        kind.icon(),
        colors.secondary,
        false,
    );
    chrome::text(
        ui.painter(),
        label.left_center() + vec2(33., 0.),
        Align2::LEFT_CENTER,
        kind.title(),
        13.,
        colors.secondary,
    );
    ui.add_space(4.);
    let options: Vec<(T, &str)> = choices
        .iter()
        .map(|choice| (choice.value, choice.short))
        .collect();
    let (_, row) = ui.allocate_space(vec2(ui.available_width(), 30.));
    let mut control = ui.new_child(egui::UiBuilder::new().max_rect(row.shrink2(vec2(8., 0.))));
    let picked = chrome::segmented_full(&mut control, current, &options);
    ui.add_space(8.);
    (picked != current).then_some(picked)
}

fn menu_row(
    ui: &mut Ui,
    label: &str,
    icon: Icon,
    trailing: bool,
    selected: bool,
) -> egui::Response {
    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), CONTROL_HEIGHT));
    ChromeButton {
        selected,
        trailing: trailing.then_some(Icon::Right),
        ..ChromeButton::labeled(label, Some(icon))
    }
    .show(ui, rect, label)
}

fn field(
    ui: &mut Ui,
    value: &mut String,
    hint: &str,
    width: f32,
    focus: &mut bool,
) -> egui::Response {
    let response = chrome::text_field(ui, value, hint, vec2(width, 31.), Align2::LEFT_CENTER);
    if std::mem::take(focus) {
        response.request_focus();
    }
    response
}

fn show_editor(
    ui: &Ui,
    editor: &mut Editor,
    filters: &mut Filters,
    tags: &[TagNode],
    error: Option<&str>,
) -> bool {
    let colors = chrome::palette(ui.ctx());
    let mut open = true;
    let width = if editor.kind == Kind::Frequency {
        (ui.ctx().content_rect().width() - 24.).clamp(278., 508.)
    } else {
        278.
    };
    popover(ui, "filter editor", editor.anchor, width)
        .open_bool(&mut open)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_animated(|ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 7.;
            let mut close = false;
            chrome::heading_label(ui, editor.kind.title(), 15.);
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            let mut tab = ui.input(|i| i.key_pressed(egui::Key::Tab));
            match editor.kind {
                Kind::Bpm => {
                    let focus = ui.memory(|mem| mem.focused());
                    let (minimum, maximum) = ui
                        .horizontal(|ui| {
                            let minimum = ui
                                .vertical(|ui| {
                                    ui.label("Tempo or min BPM");
                                    field(ui, &mut editor.value, "", 128., &mut editor.focus)
                                })
                                .inner;
                            ui.add_space(8.);
                            let maximum = ui
                                .vertical(|ui| {
                                    ui.label("Max BPM (optional)");
                                    field(ui, &mut editor.end, "±2 BPM", 128., &mut false)
                                })
                                .inner;
                            (minimum, maximum)
                        })
                        .inner;
                    let min_focused = focus == Some(minimum.id);
                    if min_focused
                        && ui.input(|input| {
                            input.key_pressed(egui::Key::Minus) || (tab && !input.modifiers.shift)
                        })
                    {
                        editor.value.retain(|ch| ch.is_ascii_digit());
                        maximum.request_focus();
                        tab = false;
                    } else if focus == Some(maximum.id)
                        && tab
                        && ui.input(|input| input.modifiers.shift)
                    {
                        minimum.request_focus();
                        tab = false;
                    }
                    if minimum.changed() || maximum.changed() {
                        editor.update_bpm(filters);
                    }
                    editor_switch(
                        ui,
                        "Include half- and double-time",
                        &mut filters.half_double,
                    );
                    let bins = editor
                        .facets
                        .as_ref()
                        .map_or([0; 32], |facets| facets.tempo);
                    tempo_range(ui, editor, filters, &bins);
                }
                Kind::Frequency => {
                    frequency_editor(ui, editor, filters, &mut tab);
                }
                Kind::Key => {
                    if field(
                        ui,
                        &mut editor.value,
                        "a, f#m, 8a…",
                        278.,
                        &mut editor.focus,
                    )
                    .changed()
                    {
                        editor.update_key(filters);
                    }
                    for (pitches, offset) in [
                        (&[1, 3, 6, 8, 10][..], 0.5),
                        (&[0, 2, 4, 5, 7, 9, 11][..], 0.),
                    ] {
                        let (_, row) = ui.allocate_space(vec2(ui.available_width(), 34.));
                        let step = row.width() / 7.;
                        for (index, pitch) in pitches.iter().copied().enumerate() {
                            let note = [
                                "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
                            ][pitch];
                            let column = index + usize::from(offset > 0. && index >= 2);
                            let rect = Rect::from_min_size(
                                row.min + vec2((column as f32 + offset) * step + 2., 0.),
                                vec2(step - 4., row.height()),
                            );
                            let next = Key {
                                pitch,
                                mode: editor.key_mode,
                            };
                            let selected =
                                filters.key.as_ref().is_some_and(|key| key.pitch == pitch);
                            let count = editor.facets.as_ref().map(|facets| facets.keys[pitch]);
                            let count_label =
                                count.map_or_else(|| "…".into(), |count| count.to_string());
                            if chrome::choice_tile(
                                ui,
                                rect,
                                note,
                                Some(&count_label),
                                selected,
                                count != Some(0),
                            )
                            .clicked()
                            {
                                editor.value = next.label();
                                filters.key = Some(next);
                                editor.invalid = false;
                            }
                        }
                    }
                    let mode = chrome::segmented_full(
                        ui,
                        editor.key_mode,
                        &[
                            (Mode::Either, "Either"),
                            (Mode::Major, "Major"),
                            (Mode::Minor, "Minor"),
                        ],
                    );
                    if mode != editor.key_mode {
                        editor.key_mode = mode;
                        if let Some(key) = &mut filters.key {
                            key.mode = mode;
                            editor.value = key.label();
                            editor.invalid = false;
                        }
                    }
                    if let Some(relative) = filters.key.as_ref().and_then(Key::relative) {
                        editor_switch(
                            ui,
                            &format!("Include relative ({relative})"),
                            &mut filters.relative_key,
                        );
                    }
                }
                Kind::Type => {
                    for choice in &TYPE_CHOICES {
                        let selected = filters.sample_type.as_deref() == choice.value;
                        if menu_row(ui, choice.long, Icon::Shape, false, selected).clicked() {
                            filters.sample_type = choice.value.map(str::to_owned);
                            close = true;
                        }
                    }
                }
                Kind::Hidden => {
                    for choice in &HIDDEN_CHOICES {
                        let selected = filters.hidden == choice.value;
                        if menu_row(ui, choice.long, Icon::EyeOff, false, selected).clicked() {
                            filters.hidden = choice.value;
                            close = true;
                        }
                    }
                }
                Kind::Tag => {
                    if field(ui, &mut editor.value, "Find a tag", 272., &mut editor.focus).changed()
                    {
                        editor.tag_cursor = 0;
                    }
                    if let Some(error) = error {
                        ui.label(error);
                    }
                    let needle = editor.value.trim().to_lowercase();
                    let flat =
                        crate::tag_manager::tag_rows(tags, colors, &Default::default(), &needle);
                    if flat.is_empty() {
                        ui.label("No matching tags");
                    }
                    if !flat.is_empty() {
                        let shift = ui.input(|i| i.modifiers.shift);
                        let up = ui.input(|i| i.key_pressed(egui::Key::ArrowUp));
                        let down = ui.input(|i| i.key_pressed(egui::Key::ArrowDown));
                        editor.tag_cursor = editor.tag_cursor.min(flat.len() - 1);
                        if up {
                            editor.tag_cursor = editor.tag_cursor.saturating_sub(1);
                        }
                        if down {
                            editor.tag_cursor = (editor.tag_cursor + 1).min(flat.len() - 1);
                        }
                        if enter {
                            toggle_tag(filters, &flat[editor.tag_cursor].0.path, shift);
                            editor.value.clear();
                            editor.tag_cursor = 0;
                        }
                        egui::ScrollArea::vertical()
                            .max_height(232.)
                            .show(ui, |ui| {
                                for (i, (node, _, color)) in flat.into_iter().enumerate() {
                                    ui.horizontal(|ui| {
                                        let active =
                                            filters.tags.iter().find(|tag| tag.path == node.path);
                                        let label = if active.is_some_and(|tag| !tag.excluded) {
                                            format!("✓ {}", node.path)
                                        } else {
                                            node.path.clone()
                                        };
                                        let (_, rect) = ui.allocate_space(vec2(227., 29.));
                                        let pick = ChromeButton {
                                            selected: editor.tag_cursor == i || active.is_some(),
                                            glyph_ink: Some(color),
                                            ..ChromeButton::labeled(&label, Some(Icon::Tag))
                                        }
                                        .show(
                                            ui,
                                            rect,
                                            ("include", node.id),
                                        );
                                        let (_, rect) = ui.allocate_space(vec2(34., 26.));
                                        let exclude = ChromeButton {
                                            selected: active.is_some_and(|tag| tag.excluded),
                                            ..ChromeButton::labeled("−", None)
                                        }
                                        .show(ui, rect, ("exclude", node.id))
                                        .on_hover_text("Exclude tag");
                                        if pick.clicked() {
                                            toggle_tag(filters, &node.path, shift);
                                        }
                                        if exclude.clicked() {
                                            toggle_tag(filters, &node.path, true);
                                        }
                                        if (up || down) && editor.tag_cursor == i {
                                            pick.scroll_to_me(None);
                                        }
                                    });
                                }
                            });
                    }
                    ui.label(
                        egui::RichText::new(
                            "Enter adds a tag. Shift+Enter excludes it. Tab returns to search.",
                        )
                        .color(colors.muted)
                        .size(11.),
                    );
                }
            }
            if !editor.kind.is_choice() {
                if editor.invalid {
                    ui.label(match editor.kind {
                        Kind::Bpm => "Enter a BPM from 20 to 300.",
                        Kind::Frequency => "Enter a range within 0–20,000 Hz.",
                        _ => "Enter a key such as C major or F# minor.",
                    });
                }
                ui.separator();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (_, rect) = ui.allocate_space(vec2(61., 29.));
                    close = ChromeButton::labeled("Done", None)
                        .show(ui, rect, "done")
                        .clicked()
                        || tab
                        || (enter && !editor.invalid && editor.kind != Kind::Tag);
                });
            }
            if close {
                ui.close();
            }
        });
    !open
}

pub fn tempo_bins(values: impl IntoIterator<Item = f64>) -> [u32; 32] {
    let mut bins = [0; 32];
    for bpm in values.into_iter().filter(|bpm| (40. ..=200.).contains(bpm)) {
        let index = (((bpm - 40.) / 5.) as usize).min(bins.len() - 1);
        bins[index] += 1;
    }
    bins
}

fn frequency_editor(ui: &mut Ui, editor: &mut Editor, filters: &mut Filters, tab: &mut bool) {
    let colors = chrome::palette(ui.ctx());
    let focus = ui.memory(|memory| memory.focused());
    let field_width = (ui.available_width() - 248.) / 2.;
    let (low, high, mode) = ui
        .horizontal(|ui| {
            let low = ui
                .vertical(|ui| {
                    ui.label("From (Hz)");
                    field(ui, &mut editor.value, "0", field_width, &mut editor.focus)
                })
                .inner;
            ui.add_space(8.);
            let high = ui
                .vertical(|ui| {
                    ui.label("To (Hz)");
                    field(ui, &mut editor.end, "20,000", field_width, &mut false)
                })
                .inner;
            ui.add_space(8.);
            let mode = ui
                .vertical(|ui| {
                    ui.label("Match");
                    chrome::segmented(
                        ui,
                        editor.frequency_mode,
                        &[
                            (FrequencyMode::Contains, "Has content"),
                            (FrequencyMode::Only, "Only in band"),
                        ],
                    )
                })
                .inner;
            (low, high, mode)
        })
        .inner;
    if *tab && focus == Some(low.id) && !ui.input(|input| input.modifiers.shift) {
        high.request_focus();
        *tab = false;
    } else if *tab && focus == Some(high.id) && ui.input(|input| input.modifiers.shift) {
        low.request_focus();
        *tab = false;
    }

    if low.changed() || high.changed() || mode != editor.frequency_mode {
        editor.frequency_mode = mode;
        editor.update_frequency(filters);
    }
    let bins = editor
        .frequency_counts
        .as_ref()
        .and_then(|result| result.as_ref().ok())
        .map_or([0; CHART_BANDS], |distribution| distribution.counts);
    frequency_plot(ui, editor, filters, &bins);

    ui.label(
        egui::RichText::new(match mode {
            FrequencyMode::Contains => "Sounds in this range may have content elsewhere.",
            FrequencyMode::Only => "Skips sounds with noticeable content outside the range.",
        })
        .size(11.)
        .color(colors.muted),
    );
    let status = match &editor.frequency_counts {
        None => Some("Loading frequency counts…"),
        Some(Err(_)) => Some("Frequency counts are unavailable."),
        _ => None,
    };
    if let Some(status) = status {
        ui.label(egui::RichText::new(status).size(11.).color(colors.muted));
    }
}

fn frequency_plot(
    ui: &mut Ui,
    editor: &mut Editor,
    filters: &mut Filters,
    bins: &[u32; CHART_BANDS],
) {
    let colors = chrome::palette(ui.ctx());
    let (_, panel) = ui.allocate_space(vec2(ui.available_width(), 136.));
    let plot = Rect::from_min_max(panel.min + vec2(10., 8.), panel.max - vec2(10., 22.));
    let response = ui.interact(
        plot,
        ui.scope_id().with("frequency plot"),
        egui::Sense::click_and_drag(),
    );
    let x = |hz: u16| egui::lerp(plot.x_range(), hz_fraction(f64::from(hz)) as f32);
    let hz = |position: f32| {
        let fraction = egui::remap_clamp(position, plot.x_range(), 0. ..=1.);
        if fraction == 0. {
            0
        } else {
            hz_at_fraction(f64::from(fraction)).round() as u16
        }
    };
    let selection = |editor: &Editor, filters: &Filters| {
        frequency_range(&editor.value, &editor.end, editor.frequency_mode)
            .filter(|_| !editor.value.is_empty() || !editor.end.is_empty())
            .or(filters.frequency)
    };
    let edge_to_keep = |position: f32, selection: Option<FrequencyFilter>| {
        selection.and_then(|band| {
            let left = (position - x(band.low)).abs();
            let right = (position - x(band.high)).abs();
            (left.min(right) <= 7.).then_some(if left <= right { band.high } else { band.low })
        })
    };
    let anchor = response.id.with("frequency selection anchor");
    if response.drag_started_by(egui::PointerButton::Primary)
        && let Some(origin) = ui.input(|input| input.pointer.press_origin())
    {
        let fixed =
            edge_to_keep(origin.x, selection(editor, filters)).unwrap_or_else(|| hz(origin.x));
        ui.data_mut(|data| data.insert_temp(anchor, fixed));
    }
    let fixed = ui.data_mut(|data| data.get_temp::<u16>(anchor));
    if let (Some(fixed), Some(pointer)) = (fixed, response.interact_pointer_pos()) {
        let moving = hz(pointer.x);
        if moving != fixed {
            editor.value = moving.min(fixed).to_string();
            editor.end = moving.max(fixed).to_string();
        }
    }
    if response.drag_stopped() && fixed.is_some() {
        ui.data_mut(|data| data.remove::<u16>(anchor));
        editor.update_frequency(filters);
    }
    let selected = selection(editor, filters);
    if let Some(pointer) = response.hover_pos() {
        ui.ctx()
            .set_cursor_icon(if edge_to_keep(pointer.x, selected).is_some() {
                egui::CursorIcon::ResizeHorizontal
            } else {
                egui::CursorIcon::Crosshair
            });
    }

    let painter = ui.painter();
    painter.rect_filled(panel, 7., colors.well);
    painter.rect_stroke(
        panel,
        7.,
        Stroke::new(1., colors.divider),
        egui::StrokeKind::Inside,
    );
    if let Some(band) = selected {
        painter.rect_filled(
            Rect::from_min_max(
                pos2(x(band.low), plot.top()),
                pos2(x(band.high), plot.bottom()),
            ),
            0.,
            colors.active,
        );
    }
    for decade in [10, 100, 1_000, 10_000] {
        for multiple in 1..10 {
            let hz = u32::from(decade as u16) * multiple;
            if hz >= u32::from(MAX_HZ) {
                break;
            }
            let major = multiple == 1;
            painter.vline(
                x(hz as u16),
                plot.y_range(),
                Stroke::new(
                    1.,
                    if major {
                        colors.wave_grid_bar
                    } else {
                        colors.wave_grid
                    },
                ),
            );
        }
    }
    for fraction in [0., 0.33, 0.67, 1.] {
        painter.hline(
            plot.x_range(),
            egui::lerp(plot.y_range(), fraction),
            Stroke::new(1., colors.wave_grid),
        );
    }
    let max = bins.iter().copied().max().unwrap_or_default().max(1) as f32;
    let point = |fraction, count: u32| {
        pos2(
            egui::lerp(plot.x_range(), fraction),
            plot.bottom() - plot.height() * count as f32 / max,
        )
    };
    let mut points = Vec::with_capacity(CHART_BANDS + 2);
    points.push(point(0., bins[0]));
    points.extend(
        bins.iter()
            .enumerate()
            .map(|(i, &count)| point((i as f32 + 0.5) / CHART_BANDS as f32, count)),
    );
    points.push(point(1., bins[CHART_BANDS - 1]));
    let mut area = egui::Mesh::default();
    let fill = colors.accent.gamma_multiply(0.18);
    for (i, &point) in points.iter().enumerate() {
        area.colored_vertex(point, fill);
        area.colored_vertex(pos2(point.x, plot.bottom()), fill);
        if i > 0 {
            let index = 2 * (i as u32 - 1);
            area.add_triangle(index, index + 1, index + 2);
            area.add_triangle(index + 1, index + 2, index + 3);
        }
    }
    painter.add(egui::Shape::mesh(area));
    painter.add(egui::Shape::line(points, Stroke::new(1.5, colors.accent)));
    if let Some(band) = selected {
        for hz in [band.low, band.high] {
            painter.vline(x(hz), plot.y_range(), Stroke::new(1.5, colors.accent));
            painter.circle_filled(pos2(x(hz), plot.center().y), 3., colors.accent);
        }
    }
    for (hz, label, align) in [
        (0, "0", Align2::LEFT_CENTER),
        (100, "100", Align2::CENTER_CENTER),
        (1000, "1k", Align2::CENTER_CENTER),
        (10000, "10k", Align2::RIGHT_CENTER),
        (MAX_HZ, "20k Hz", Align2::RIGHT_CENTER),
    ] {
        chrome::text(
            painter,
            pos2(x(hz), panel.bottom() - 11.),
            align,
            label,
            11.,
            colors.muted,
        );
    }
}

fn tempo_range(ui: &mut Ui, editor: &mut Editor, filters: &mut Filters, bins: &[u32; 32]) {
    let colors = chrome::palette(ui.ctx());
    let (_, chart) = ui.allocate_space(vec2(ui.available_width(), 34.));
    let (low, high) = filters.bpm;
    let low = low.unwrap_or(40.).clamp(40., 200.);
    let high = high.unwrap_or(200.).clamp(40., 200.);
    let max = bins.iter().copied().max().unwrap_or(1).max(1) as f32;
    let bar_width = chart.width() / bins.len() as f32;
    for (index, count) in bins.iter().enumerate() {
        let start = 40. + index as f64 * 5.;
        let active = filters.bpm.0.is_some() && start + 5. > low && start < high;
        let x = chart.left() + index as f32 * bar_width;
        let height = (chart.height() * (*count as f32 / max)).max(3.);
        let bar = Rect::from_min_size(
            pos2(x, chart.bottom() - height),
            vec2(bar_width - 1., height),
        );
        ui.painter()
            .rect_filled(bar, 0., if active { colors.accent } else { colors.dim });
    }
    let (_, axis) = ui.allocate_space(vec2(ui.available_width(), 13.));
    for (x, align, bpm) in [
        (axis.left(), Align2::LEFT_CENTER, "40"),
        (axis.center().x, Align2::CENTER_CENTER, "120"),
        (axis.right(), Align2::RIGHT_CENTER, "200"),
    ] {
        chrome::text(
            ui.painter(),
            pos2(x, axis.center().y),
            align,
            bpm,
            11.,
            colors.muted,
        );
    }
    let (track, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), 14.),
        egui::Sense::click_and_drag(),
    );
    let track = track.shrink2(vec2(6., 0.));
    let x = |bpm| egui::lerp(track.x_range(), ((bpm - 40.) / 160.) as f32);
    ui.painter().hline(
        track.x_range(),
        track.center().y,
        Stroke::new(2., colors.dim),
    );
    ui.painter().hline(
        x(low)..=x(high),
        track.center().y,
        Stroke::new(2., colors.accent),
    );
    for bpm in [low, high] {
        ui.painter()
            .circle_filled(pos2(x(bpm), track.center().y), 5., colors.accent);
    }
    let handle = response.id.with("tempo handle");
    if let Some(pointer) = response.interact_pointer_pos() {
        let tempo = f64::from(egui::remap_clamp(pointer.x, track.x_range(), 40. ..=200.)).round();
        if response.drag_started() || response.clicked() {
            let distance = |value: f64| (value - tempo).abs();
            let left = if low == high {
                tempo < low
            } else {
                distance(low) <= distance(high)
            };
            ui.data_mut(|data| data.insert_temp(handle, left));
        }
        if response.dragged() || response.clicked() {
            let left = ui.data_mut(|data| data.get_temp::<bool>(handle).unwrap_or(true));
            editor.value = format!("{:.0}", if left { tempo.min(high) } else { low });
            editor.end = format!("{:.0}", if left { high } else { tempo.max(low) });
            editor.update_bpm(filters);
        }
    }
}

pub fn flatten<'a>(nodes: &'a [TagNode], output: &mut Vec<&'a TagNode>) {
    for node in nodes {
        output.push(node);
        flatten(&node.children, output);
    }
}

pub fn key_value(value: &str) -> Option<String> {
    parse_key(value).map(|key| key.stored())
}

pub fn key_choices(query: &str) -> Vec<(String, String)> {
    let query = query
        .trim()
        .to_ascii_lowercase()
        .replace(' ', "")
        .replace('♯', "#")
        .replace('♭', "b");
    let parsed = parse_key(&query);
    (0..NOTES.len())
        .flat_map(|pitch| {
            [Mode::Major, Mode::Minor].into_iter().filter_map({
                let parsed = parsed.as_ref();
                let query = &query;
                move |mode| {
                    let key = Key { pitch, mode };
                    let value = key.stored();
                    let suffix = if mode == Mode::Major { "maj" } else { "min" };
                    let label = format!("{} {suffix}", value.trim_end_matches('m'));
                    let matches_parsed = parsed.is_some_and(|parsed| {
                        parsed.pitch == pitch
                            && (parsed.mode == Mode::Either || parsed.mode == mode)
                    });
                    if matches_parsed
                        || label
                            .to_ascii_lowercase()
                            .replace(' ', "")
                            .starts_with(query)
                        || key
                            .label()
                            .to_ascii_lowercase()
                            .replace(' ', "")
                            .starts_with(query)
                    {
                        Some((label, value))
                    } else {
                        None
                    }
                }
            })
        })
        .collect()
}

fn toggle_tag(filters: &mut Filters, path: &str, excluded: bool) {
    if let Some(index) = filters
        .tags
        .iter()
        .position(|tag| tag.path == path && tag.excluded == excluded)
    {
        filters.tags.remove(index);
    } else {
        filters.set_tag(path.into(), excluded);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frequency_chip_keeps_both_endpoints_without_rounding() {
        assert_eq!(frequency_label(2620, 20_000), "2.62–20 kHz");
        assert_eq!(frequency_label(80, 999), "80–999 Hz");
        assert_eq!(frequency_label(80, 1001), "80 Hz–1.001 kHz");
        assert_eq!(frequency_label(0, 20_000), "0–20 kHz");
    }

    #[test]
    fn frequency_plot_commits_the_dragged_range_on_release() {
        let ctx = egui::Context::default();
        let mut filters = Filters::default();
        let mut editor = Editor::new(Kind::Frequency, Rect::ZERO, &filters);
        let mut frame = |events| {
            let mut plot = Rect::NOTHING;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(550., 350.))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let top = ui.next_widget_position();
                    plot = Rect::from_min_size(
                        top + vec2(10., 8.),
                        vec2(ui.available_width() - 20., 106.),
                    );
                    frequency_plot(ui, &mut editor, &mut filters, &[0; CHART_BANDS]);
                },
            );
            output.textures_delta.clear();
            (plot, filters.frequency)
        };
        let (plot, _) = frame(vec![]);
        let point = |hz: f64| {
            pos2(
                egui::lerp(plot.x_range(), hz_fraction(hz) as f32),
                plot.center().y,
            )
        };
        let pointer = |pos, pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        let start = point(200.);
        let end = point(2_000.);
        frame(vec![egui::Event::PointerMoved(start), pointer(start, true)]);
        assert!(frame(vec![egui::Event::PointerMoved(end)]).1.is_none());
        assert_eq!(
            frame(vec![pointer(end, false)]).1,
            FrequencyFilter::new(200, 2000, FrequencyMode::Contains)
        );
    }

    #[test]
    fn filter_editors_keep_the_last_valid_values_while_typing() {
        let mut filters = Filters::default();
        let mut bpm = Editor::new(Kind::Bpm, Rect::ZERO, &filters);
        bpm.value = "174".into();
        bpm.update_bpm(&mut filters);
        assert_eq!(filters.bpm, (Some(172.), Some(176.)));
        bpm.end = "1".into();
        bpm.update_bpm(&mut filters);
        assert!(bpm.invalid);
        assert_eq!(filters.bpm, (Some(172.), Some(176.)));
        bpm.end = "185".into();
        bpm.update_bpm(&mut filters);
        assert_eq!(filters.bpm, (Some(174.), Some(185.)));

        let mut key = Editor::new(Kind::Key, Rect::ZERO, &filters);
        key.value = "C major".into();
        key.update_key(&mut filters);
        assert_eq!(filters.key, parse_key("C major"));
        key.value.push('x');
        key.update_key(&mut filters);
        assert!(key.invalid);
        assert_eq!(filters.key, parse_key("C major"));
        key.value.clear();
        key.update_key(&mut filters);
        assert!(filters.key.is_none());
    }

    #[test]
    fn clicking_a_search_suggestion_opens_its_editor_after_the_input_loses_focus() {
        use egui::{Event, Modifiers, PointerButton, RawInput};

        for (index, kind) in Kind::ALL.into_iter().enumerate() {
            let ctx = egui::Context::default();
            ctx.style_mut_of(ctx.theme(), |style| {
                style.spacing.item_spacing = vec2(0., 0.);
                style.spacing.menu_margin = 10.into();
            });
            let mut omni = Omnibox::new(&ctx);
            omni.tag_loader = Worker::new(&ctx, "", |()| Ok(vec![]));
            omni.facet_loader = Worker::new(&ctx, "", |_| Ok(vec![]));
            let mut search = String::new();
            let mut filters = Filters::default();
            let mut recents = RecentSearches::default();
            let library = Library::from_index(Default::default());
            let field = Rect::from_min_size(pos2(20., 20.), vec2(400., 34.));
            let button = Rect::from_min_size(pos2(428., 20.), vec2(80., 34.));
            let mut popup_id = egui::Id::NULL;
            let mut frame = |events, focus| {
                let mut output = ctx.run_ui(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(700., 500.))),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        popup_id = ui.scope_id().with("filter suggestions");
                        if focus {
                            omni.focus_search(ui);
                        }
                        omni.show(
                            ui,
                            (field, button),
                            false,
                            (&mut search, &mut filters, &mut recents),
                            (&library, None, false),
                        );
                    },
                );
                output.textures_delta.clear();
                (
                    popup_id,
                    omni.editor.as_ref().map(|editor| editor.kind),
                    omni.suggestions,
                )
            };
            let (id, _, _) = frame(vec![], true);
            frame(vec![], false);
            let menu = egui::AreaState::load(&ctx, id).unwrap().rect();
            let pointer = pos2(
                menu.center().x,
                menu.top() + 10. + (index as f32 + 0.5) * CONTROL_HEIGHT,
            );
            let click = |pressed| Event::PointerButton {
                pos: pointer,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            let (_, before, open) = frame(vec![Event::PointerMoved(pointer), click(true)], false);
            assert!(open && before.is_none());
            let (_, editor, open) = frame(vec![click(false)], false);
            assert_eq!(editor, Some(kind));
            assert!(!open);
        }
    }

    #[test]
    fn badges_explain_expanded_matches_without_labeling_direct_matches() {
        let filters = Filters {
            bpm: (Some(172.), Some(176.)),
            half_double: true,
            key: parse_key("Gb major"),
            relative_key: true,
            ..Default::default()
        };
        assert_eq!(filters.tempo_match_badge(Some(174.)), None);
        assert_eq!(filters.tempo_match_badge(Some(87.)), Some("÷2"));
        assert_eq!(filters.tempo_match_badge(Some(348.)), Some("×2"));
        assert_eq!(filters.tempo_match_badge(Some(120.)), None);
        assert!(filters.is_relative_match(Some("Ebm")));
        assert!(!filters.is_relative_match(Some("F#")));
        assert!(!filters.is_relative_match(Some("D#")));
    }

    #[test]
    fn recent_searches_keep_four_unique_queries_with_their_filters() {
        let mut recent = RecentSearches::default();
        let filters = Filters {
            bpm: (Some(172.), Some(176.)),
            half_double: true,
            ..Default::default()
        };
        for needle in ["hat", "bass", "texture", "pad", "shaker", "bass"] {
            recent.record(needle, &filters);
        }
        recent.record("", &Filters::default());
        let saved = serde_json::to_string(&recent).unwrap();
        let restored: RecentSearches = serde_json::from_str(&saved).unwrap();
        assert_eq!(restored.0.len(), 4);
        assert_eq!(restored.0[0].text, "bass");
        assert_eq!(restored.0[0].filters, filters);
        assert_eq!(restored.0[0].label(), "bass, 172–176 BPM");
        assert_eq!(restored.0[3].text, "texture");
    }

    #[test]
    fn typed_filters_generate_the_same_query_fields_as_the_editors() {
        let mut filters = Filters::default();
        for word in ["bpm:174", "-#Drums/Hats", "tag:Drums", "k:8a", "type:loop"] {
            assert!(apply_token(&mut filters, word));
        }
        assert!(!apply_token(&mut filters, "broken"));
        let query = filters.query("dust", None, true, (Column::Bpm, true), None);
        assert_eq!((query.bpm_min, query.bpm_max), (Some(172.), Some(176.)));
        assert_eq!(query.key.as_deref(), Some("Am"));
        assert_eq!(query.tag_paths, ["Drums"]);
        assert_eq!(query.tag_exclude_paths, ["Drums/Hats"]);
        assert_eq!(query.sample_type.as_deref(), Some("loop"));
    }

    #[test]
    fn hidden_filter_has_a_token_a_chip_and_a_query_field() {
        let mut filters = Filters::default();
        assert_eq!(filters.count(), 0);
        assert_eq!(
            filters
                .query("", None, false, (Column::Name, false), None)
                .hidden,
            HiddenFilter::Hide
        );
        assert!(apply_token(&mut filters, "hidden:only"));
        assert_eq!(filters.count(), 1);
        assert_eq!(filters.chips(), [(Kind::Hidden, "Only hidden".to_owned())]);
        let query = filters.query("", None, false, (Column::Name, false), Some(7));
        assert_eq!(query.hidden, HiddenFilter::Only);
        assert_eq!(query.shuffle_seed, Some(7));
        assert!(!apply_token(&mut filters, "hidden:maybe"));
        filters.clear(Kind::Hidden);
        assert_eq!(filters, Filters::default());
        assert_eq!(trigger("hidden:"), Some(Kind::Hidden));
    }

    #[test]
    fn ranges_normalize_order_and_single_tempo_clamps_the_tolerance() {
        assert_eq!(range("180", "170"), Some((Some(170.), Some(180.))));
        assert_eq!(range("20", ""), Some((Some(20.), Some(22.))));
        assert_eq!(range("0.5", ""), None);
        assert_eq!(trigger("bpm:"), Some(Kind::Bpm));
        assert_eq!(trigger("f:"), Some(Kind::Frequency));
        assert_eq!(trigger("freq:"), Some(Kind::Frequency));
        assert_eq!(trigger("t:"), Some(Kind::Tag));
        assert_eq!(trigger("tag:"), Some(Kind::Tag));
        let mut filters = Filters::default();
        assert!(apply_token(&mut filters, "freq:0-200"));
        assert_eq!(
            filters.frequency,
            FrequencyFilter::new(0, 200, FrequencyMode::Contains)
        );
        assert!(apply_token(&mut filters, "t:Drums/Kick"));
        assert_eq!(filters.count(), 2);
    }

    #[test]
    fn tempo_histogram_includes_both_limits() {
        let bins = tempo_bins([39., 40., 44.9, 45., 199., 200., 201., f64::NAN]);
        assert_eq!(bins.iter().sum::<u32>(), 5);
        assert_eq!(bins[0], 2);
        assert_eq!(bins[1], 1);
        assert_eq!(bins[31], 2);
    }

    #[test]
    fn key_picker_accepts_flats_and_writes_the_index_spelling() {
        assert_eq!(key_choices("").len(), 24);
        assert_eq!(key_choices("B♭ minor"), [("A# min".into(), "A#m".into())]);
        assert_eq!(key_choices("C ma"), [("C maj".into(), "C".into())]);
    }
}
