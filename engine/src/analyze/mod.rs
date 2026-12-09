//! Background sample analysis: path auto-tags, BPM/key, loop vs one-shot, row peakfiles.

mod enrich;
mod name_meta;
pub mod work_ui;

pub use enrich::refresh_metadata_all;
pub use work_ui as work;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Instant;

use diesel::prelude::*;
use diesel::sqlite::SqliteConnection;
use serde::{Deserialize, Serialize};
use work::AnalysisSink;

use crate::audio::decode::{OpenedAudio, decode_all, open_audio, write_technical_info};
use crate::audio::peaks::{self, DEFAULT_BUCKETS};
use crate::audio::spectrum;
use crate::audio::to_mono;
use crate::db::models::SampleTag;
use crate::db::schema::sample_spectra::dsl as spectra;
use crate::db::schema::sample_tags::dsl as sample_tags_dsl;
use crate::db::schema::samples::dsl as samples_dsl;
use crate::db::schema::tag_rejects::dsl as rejects_dsl;
use crate::db::schema::tags::dsl as tags_dsl;
use crate::db::{Db, settings, utc_now};
use crate::error::{AppError, AppResult};
use crate::fs_ready::Availability;
use crate::ids::{f64_to_f32, id_from_i64, id_to_i64};
use crate::meta_source::{MetaSource, should_write};

const BPM_CONF_MIN: f64 = 0.08;
const KEY_CONF_MIN: f64 = 0.25;
const LOOP_MIN_DURATION_SECS: f64 = 1.5;

/// Every Nth sample gets decode/heuristic/db breakdown marks (all samples still
/// get a single `analyze.sample` total when profiling).
const ANALYZE_DETAIL_EVERY: u64 = 25;

/// Shared ceiling for decoded PCM held by analyze workers (~1 GiB). Jobs
/// reserve their expected interleaved + mono size and wait only when the
/// budget is full (a ~38 min file runs alone; four ~5 min files fit together).
const ANALYZE_PCM_BUDGET: u64 = 1 << 30;

struct PcmBudget {
    used: Mutex<u64>,
    cv: Condvar,
}

struct PcmPermit<'a> {
    budget: &'a PcmBudget,
    bytes: u64,
}

impl Drop for PcmPermit<'_> {
    fn drop(&mut self) {
        let mut used = self
            .budget
            .used
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *used = used.saturating_sub(self.bytes);
        drop(used);
        self.budget.cv.notify_all();
    }
}

impl PcmBudget {
    /// Block until `bytes` fit under the ceiling, then hold them until drop.
    /// Requests larger than the ceiling are clamped so one job can always run.
    fn reserve(&self, bytes: u64) -> PcmPermit<'_> {
        let need = bytes.clamp(1, ANALYZE_PCM_BUDGET);
        let mut used = self
            .used
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        loop {
            if used.saturating_add(need) <= ANALYZE_PCM_BUDGET {
                *used = used.saturating_add(need);
                return PcmPermit {
                    budget: self,
                    bytes: need,
                };
            }
            used = self
                .cv
                .wait(used)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
    }
}

static ANALYZE_PCM: PcmBudget = PcmBudget {
    used: Mutex::new(0),
    cv: Condvar::new(),
};

/// Interleaved f32 PCM plus a mono downmix, from container frame count when known.
/// Unknown length reserves the full budget so that job runs alone.
fn estimate_pcm_bytes(opened: &OpenedAudio) -> u64 {
    match opened.expected_samples() {
        Some(n) if n > 0 => {
            let ch = u64::from(opened.channels.max(1));
            let frames = n.checked_div(ch).unwrap_or(n);
            let pcm = n.saturating_mul(4);
            let mono = frames.saturating_mul(4);
            pcm.saturating_add(mono).max(1)
        }
        _ => ANALYZE_PCM_BUDGET,
    }
}

static ANALYZE_SEQ: AtomicU64 = AtomicU64::new(0);

/// BPM, key, type, and tag suggestions from one analyzer pass.
#[derive(Debug, Clone, Default)]
pub struct AnalysisResult {
    pub bpm: Option<f64>,
    pub bpm_confidence: Option<f64>,
    pub key_name: Option<String>,
    pub key_confidence: Option<f64>,
    /// `"loop"` or `"one-shot"`.
    pub sample_type: Option<String>,
    pub suggested_tag_paths: Vec<String>,
}

/// Longest stretch of audio fed to tempo, key and loop detection. Longer files
/// are cut to an excerpt so memory does not grow with file length.
pub const EXCERPT_SECS: f64 = 60.0;

/// What content analyzers see: a mono excerpt plus the full file duration.
pub struct AnalysisInput<'a> {
    /// Mono samples, at most [`EXCERPT_SECS`] long.
    pub mono: &'a [f32],
    pub sample_rate: u32,
    /// Duration of the whole file (not the excerpt), for the loop length rule.
    pub duration_ms: f64,
}

impl<'a> AnalysisInput<'a> {
    /// Cut the analysis excerpt out of a full-length mono signal.
    pub fn from_full_mono(mono: &'a [f32], sample_rate: u32) -> Self {
        let range = excerpt_range(mono.len(), sample_rate);
        Self {
            mono: mono.get(range).unwrap_or(mono),
            sample_rate,
            duration_ms: frames_to_ms(mono.len(), sample_rate),
        }
    }
}

#[allow(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "frame counts stay far below f64 mantissa range"
)]
fn frames_to_ms(frames: usize, sample_rate: u32) -> f64 {
    if sample_rate == 0 {
        return 0.0;
    }
    frames as f64 * 1000.0 / f64::from(sample_rate)
}

/// Frames to analyze. Files up to [`EXCERPT_SECS`]: all of it. Longer files:
/// [`EXCERPT_SECS`] starting at 10 % of the file (at most 30 s in), which skips
/// most intros.
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "excerpt bounds from positive, bounded float seconds"
)]
pub fn excerpt_range(frames: usize, sample_rate: u32) -> std::ops::Range<usize> {
    let rate = f64::from(sample_rate);
    let len = (EXCERPT_SECS * rate) as usize;
    if sample_rate == 0 || frames <= len {
        return 0..frames;
    }
    let start = ((frames as f64 * 0.1).min(30.0 * rate)) as usize;
    let end = start.saturating_add(len).min(frames);
    start..end
}

pub trait Analyzer {
    fn analyze(
        &self,
        path: &Path,
        input: &AnalysisInput<'_>,
        bpm_min: f64,
        bpm_max: f64,
    ) -> AnalysisResult;
}

/// Filename / path token matching into `DEFAULT_TAXONOMY`. Primary auto-tag source.
pub struct PathTokenAnalyzer;

impl Analyzer for PathTokenAnalyzer {
    fn analyze(
        &self,
        path: &Path,
        _input: &AnalysisInput<'_>,
        _bpm_min: f64,
        _bpm_max: f64,
    ) -> AnalysisResult {
        let haystack = path.to_string_lossy().to_lowercase();
        let tokens = drum_and_bass_as_genre(tokenize(&haystack));
        let mut tags: Vec<String> = Vec::new();
        let mut sample_type: Option<String> = None;

        let mut push_tag = |p: &str| {
            if !tags.iter().any(|t| t == p) {
                tags.push(p.to_string());
            }
        };

        for tok in &tokens {
            match tok.as_str() {
                "kick" | "kicks" | "bd" | "bassdrum" => push_tag("Drums/Kick"),
                "snare" | "snares" | "sd" => push_tag("Drums/Snare"),
                "clap" | "claps" | "clp" => push_tag("Drums/Clap"),
                "hat" | "hats" | "hh" | "hihat" | "hihats" => push_tag("Drums/Hats"),
                "closed" | "chh" | "closedhat" => push_tag("Drums/Hats/Closed"),
                "open" | "ohh" | "openhat" => push_tag("Drums/Hats/Open"),
                "perc" | "percussion" | "percs" => push_tag("Drums/Perc"),
                "tom" | "toms" => push_tag("Drums/Toms"),
                "cymbal" | "cymbals" | "crash" | "ride" => push_tag("Drums/Cymbals"),
                "break" | "breaks" | "breakbeat" => push_tag("Drums/Breaks"),
                "drum" | "drums" | "beat" | "beats" | "drumloop" | "drumloops" => {
                    push_tag("Drums");
                }
                "808" => {
                    if tokens.iter().any(|t| t == "bass") {
                        push_tag("Bass/808");
                    } else {
                        push_tag("Drums/Kick/808");
                    }
                }
                "bass" | "basses" | "sub" => push_tag("Bass"),
                "synthbass" => push_tag("Bass/Synth"),
                "vocal" | "vocals" | "vox" | "voice" => push_tag("Vocals"),
                "choir" => push_tag("Vocals/Choir"),
                "fx" | "sfx" | "effect" | "effects" => push_tag("FX"),
                "impact" | "impacts" | "hit" => push_tag("FX/Impact"),
                "riser" | "risers" => push_tag("FX/Riser"),
                "sweep" | "sweeps" | "whoosh" => push_tag("FX/Sweep"),
                "noise" => push_tag("FX/Noise"),
                "glitch" => push_tag("FX/Glitch"),
                "synth" | "synths" | "synthesizer" => push_tag("Synths"),
                "lead" | "leads" => push_tag("Synths/Lead"),
                "pad" | "pads" => push_tag("Synths/Pad"),
                "keys" | "key" => push_tag("Synths/Keys"),
                "pluck" | "plucks" => push_tag("Synths/Pluck"),
                "arp" | "arpeggio" => push_tag("Synths/Arp"),
                "piano" => push_tag("Piano"),
                "guitar" | "gtr" => push_tag("Guitar"),
                "electric" if tokens.iter().any(|t| t == "guitar" || t == "gtr") => {
                    push_tag("Guitar/Electric");
                }
                "acoustic"
                    if tokens
                        .iter()
                        .any(|t| t == "guitar" || t == "gtr" || t == "bass") =>
                {
                    if tokens.iter().any(|t| t == "bass") {
                        push_tag("Bass/Acoustic");
                    } else {
                        push_tag("Guitar/Acoustic");
                    }
                }
                "ambient" | "ambience" | "atmosphere" => push_tag("Ambience"),
                "drone" => push_tag("Ambience/Drone"),
                "texture" | "textures" => push_tag("Ambience/Texture"),
                "field" => push_tag("Field"),
                "nature" => push_tag("Field/Nature"),
                "city" | "urban" => push_tag("Field/City"),
                "strings" | "string" => push_tag("Strings"),
                "brass" => push_tag("Brass"),
                "woodwind" | "woodwinds" | "flute" | "sax" => push_tag("Woodwinds"),
                "house" => push_tag("Genre/House"),
                "techno" => push_tag("Genre/Techno"),
                "trap" => push_tag("Genre/Trap"),
                "dnb" | "drumandbass" | "drummbass" => push_tag("Genre/DnB"),
                "hiphop" => push_tag("Genre/Hip-Hop"),
                "funk" => push_tag("Genre/Funk"),
                "loop" | "loops" | "looped" => {
                    sample_type = Some("loop".into());
                }
                "oneshot" | "shot" if sample_type.is_none() => {
                    sample_type = Some("one-shot".into());
                }
                _ => {}
            }
        }

        let meta = name_meta::from_path(path);
        let key_name = meta.key_name;
        let key_confidence = key_name.as_ref().map(|_| name_meta::NAME_KEY_CONFIDENCE);
        AnalysisResult {
            sample_type,
            bpm: meta.bpm,
            bpm_confidence: meta.bpm.map(|_| name_meta::NAME_BPM_CONFIDENCE),
            key_name,
            key_confidence,
            suggested_tag_paths: prune_parent_tags(tags),
        }
    }
}

fn prune_parent_tags(mut tags: Vec<String>) -> Vec<String> {
    tags.sort();
    tags.dedup();
    let copy = tags.clone();
    tags.retain(|t| {
        let prefix = format!("{t}/");
        !copy.iter().any(|other| other.starts_with(&prefix))
    });
    tags
}

/// Reads "drum and bass" (or "drum n bass") as the genre token `dnb`, so its words do not
/// also tag the sample as Drums and Bass.
fn drum_and_bass_as_genre(tokens: Vec<String>) -> Vec<String> {
    let mut out = Vec::with_capacity(tokens.len());
    let mut rest = tokens.as_slice();
    while let Some((first, tail)) = rest.split_first() {
        if let [link, bass, after @ ..] = tail
            && (first == "drum" || first == "drums")
            && (link == "and" || link == "n")
            && bass == "bass"
        {
            out.push("dnb".to_owned());
            rest = after;
        } else {
            out.push(first.clone());
            rest = tail;
        }
    }
    out
}

fn tokenize(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            cur.push(ch);
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// BPM/key via `stratum-dsp` when possible; loop/one-shot heuristic always.
pub struct HeuristicAnalyzer;

impl Analyzer for HeuristicAnalyzer {
    fn analyze(
        &self,
        _path: &Path,
        input: &AnalysisInput<'_>,
        bpm_min: f64,
        bpm_max: f64,
    ) -> AnalysisResult {
        let mut result = AnalysisResult {
            sample_type: Some(detect_loop_or_oneshot(input)),
            ..Default::default()
        };

        let mono = input.mono;
        if mono.len() < 1024 {
            return result;
        }

        // Keep analysis cheap for short one-shots / pack browsing.
        let config = stratum_dsp::AnalysisConfig {
            min_bpm: f64_to_f32(bpm_min),
            max_bpm: f64_to_f32(bpm_max),
            enable_tempogram_multi_resolution: false,
            enable_tempogram_percussive_fallback: false,
            enable_hpss_onsets: false,
            enable_key_hpss_harmonic: false,
            ..stratum_dsp::AnalysisConfig::default()
        };

        match stratum_dsp::analyze_audio(mono, input.sample_rate, config) {
            Ok(r) => {
                let bpm_conf = f64::from(r.bpm_confidence);
                if r.bpm > 0.0 && bpm_conf >= BPM_CONF_MIN {
                    let bpm = clamp_bpm_to_range(f64::from(r.bpm), bpm_min, bpm_max);
                    result.bpm = Some(bpm);
                    result.bpm_confidence = Some(bpm_conf);
                }
                let key_conf = f64::from(r.key_confidence);
                if key_conf >= KEY_CONF_MIN {
                    result.key_name = Some(r.key.name());
                    result.key_confidence = Some(key_conf);
                }
            }
            Err(_) => {
                if let Some((bpm, conf)) =
                    estimate_bpm_envelope(mono, input.sample_rate, bpm_min, bpm_max)
                {
                    result.bpm = Some(bpm);
                    result.bpm_confidence = Some(conf);
                }
            }
        }

        result
    }
}

#[allow(
    clippy::arithmetic_side_effects,
    reason = "tempo octave folding: bounded float doubling/halving"
)]
fn clamp_bpm_to_range(mut bpm: f64, min: f64, max: f64) -> f64 {
    if bpm <= 0.0 {
        return bpm;
    }
    while bpm < min && bpm * 2.0 <= max * 1.05 {
        bpm *= 2.0;
    }
    while bpm > max && bpm / 2.0 >= min * 0.95 {
        bpm /= 2.0;
    }
    bpm.clamp(min, max)
}

fn detect_loop_or_oneshot(input: &AnalysisInput<'_>) -> String {
    let duration_secs = input.duration_ms / 1000.0;
    if duration_secs <= LOOP_MIN_DURATION_SECS {
        return "one-shot".into();
    }
    if has_repeating_energy(input.mono, input.sample_rate) {
        "loop".into()
    } else {
        "one-shot".into()
    }
}

/// Cheap check: envelope autocorrelation peak suggests periodic energy.
#[allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "envelope autocorrelation: float DSP over bounded, non-empty windows"
)]
fn has_repeating_energy(mono: &[f32], sample_rate: u32) -> bool {
    if mono.len() < sample_rate as usize {
        return false;
    }
    let hop = (sample_rate as usize / 50).max(1);
    let env: Vec<f32> = mono.chunks(hop).map(frame_mean_abs).collect();
    if env.len() < 16 {
        return false;
    }
    let min_lag = (0.25 * f64::from(sample_rate) / hop as f64) as usize;
    let max_lag = ((2.0 * f64::from(sample_rate) / hop as f64) as usize).min(env.len() / 2);
    if max_lag <= min_lag {
        return false;
    }
    let mean: f32 = env.iter().sum::<f32>() / env.len() as f32;
    let mut best = 0.0f32;
    for lag in min_lag..=max_lag {
        let mut num = 0.0f32;
        let mut den_a = 0.0f32;
        let mut den_b = 0.0f32;
        for (x, y) in env.iter().zip(env.iter().skip(lag)) {
            let a = x - mean;
            let b = y - mean;
            num = a.mul_add(b, num);
            den_a = a.mul_add(a, den_a);
            den_b = b.mul_add(b, den_b);
        }
        let den = (den_a * den_b).sqrt();
        if den > 1e-9 {
            best = best.max(num / den);
        }
    }
    best > 0.35
}

#[allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "envelope magnitude: float average over a non-empty chunk"
)]
fn frame_mean_abs(chunk: &[f32]) -> f32 {
    if chunk.is_empty() {
        return 0.0;
    }
    chunk.iter().map(|x| x.abs()).sum::<f32>() / chunk.len() as f32
}

#[allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "fallback tempo estimation: float DSP over bounded, non-empty windows"
)]
fn estimate_bpm_envelope(
    mono: &[f32],
    sample_rate: u32,
    bpm_min: f64,
    bpm_max: f64,
) -> Option<(f64, f64)> {
    let hop = (sample_rate as usize / 100).max(1);
    let env: Vec<f32> = mono.chunks(hop).map(frame_rms).collect();
    if env.len() < 32 {
        return None;
    }
    let min_lag = ((60.0 / bpm_max) * f64::from(sample_rate) / hop as f64) as usize;
    let max_lag = ((60.0 / bpm_min) * f64::from(sample_rate) / hop as f64) as usize;
    if max_lag <= min_lag || max_lag >= env.len() {
        return None;
    }
    let mean: f32 = env.iter().sum::<f32>() / env.len() as f32;
    let mut best_lag = min_lag;
    let mut best_corr = 0.0f32;
    for lag in min_lag..=max_lag {
        let mut num = 0.0f32;
        for (x, y) in env.iter().zip(env.iter().skip(lag)) {
            num = (x - mean).mul_add(y - mean, num);
        }
        if num > best_corr {
            best_corr = num;
            best_lag = lag;
        }
    }
    if best_corr <= 0.0 {
        return None;
    }
    let period_secs = best_lag as f64 * hop as f64 / f64::from(sample_rate);
    if period_secs <= 0.0 {
        return None;
    }
    let bpm = clamp_bpm_to_range(60.0 / period_secs, bpm_min, bpm_max);
    Some((bpm, 0.15))
}

#[allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "envelope RMS: float average over a non-empty chunk"
)]
fn frame_rms(chunk: &[f32]) -> f32 {
    if chunk.is_empty() {
        return 0.0;
    }
    (chunk.iter().map(|x| x * x).sum::<f32>() / chunk.len() as f32).sqrt()
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "analysis options: one independent flag per analysis step"
)]
pub struct CustomOpts {
    pub bpm_range: Option<(f64, f64)>,
    #[serde(default)]
    pub overwrite_tags: bool,
    #[serde(default)]
    pub rerun_bpm: bool,
    #[serde(default)]
    pub rerun_key: bool,
    #[serde(default)]
    pub rerun_type: bool,
}

#[derive(Debug, Clone)]
pub enum AnalyzeMode {
    Normal,
    Custom(CustomOpts),
}

#[derive(Debug, Clone, Serialize)]
pub struct AnalysisQueuePayload {
    pub total: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AnalysisProgress {
    pub completed: bool,
    pub sample_id: i64,
    pub done: u64,
    pub remaining: u64,
    pub total: u64,
    /// Samples a worker is analyzing right now (not the whole queue).
    pub active_ids: Vec<i64>,
}

#[derive(Debug, Clone)]
struct CreativeLive {
    bpm: Option<f64>,
    key_name: Option<String>,
    sample_type: Option<String>,
    bpm_source: Option<String>,
    key_source: Option<String>,
    sample_type_source: Option<String>,
}

/// Path / availability / peaks gate loaded before decode. Creative fields are
/// re-read live inside the write transaction.
#[derive(Debug, Clone)]
struct SampleGate {
    path: String,
    missing: bool,
    availability: String,
    analyzed_at: Option<String>,
    file_stamp: (Option<i64>, Option<i64>),
    has_spectrum: bool,
}

/// Analyze one sample. Decode outside the DB mutex; only short writes hold the lock.
/// Also writes the row peakfile from the same PCM (analysis includes waveforms).
///
/// Stages:
/// - Always runs non-decode Splice enrich first (when enabled).
/// - Peaks-only when Normal mode and `analyzed_at` is already set (stale peakfile).
/// - Full creative otherwise (filename / audio with source precedence).
pub fn analyze_sample(
    db: &Db,
    peaks_dir: &Path,
    sample_id: i64,
    mode: &AnalyzeMode,
    bpm_range: (f64, f64),
) -> AppResult<()> {
    let total = Instant::now();
    let seq = ANALYZE_SEQ.fetch_add(1, Ordering::Relaxed);
    let detail = seq.is_multiple_of(ANALYZE_DETAIL_EVERY);

    let gate = db
        .with_conn(|conn| load_sample_gate(conn, sample_id))?
        .ok_or_else(|| AppError::msg("sample not found"))?;
    if gate.missing || Availability::parse(&gate.availability) != Availability::Local {
        return Ok(());
    }
    let path = Path::new(&gate.path);

    let peaks_only = matches!(mode, AnalyzeMode::Normal) && gate.analyzed_at.is_some();
    let backfilling_spectrum = peaks_only && !gate.has_spectrum;
    let spectrum_only = backfilling_spectrum && peaks::has_current_peakfile(peaks_dir, sample_id);
    if !backfilling_spectrum {
        let _ = enrich::enrich_sample(db, sample_id, false);
    }

    let stat_start = Instant::now();
    let exists = path.exists();
    if detail {
        crate::profile_log::event(
            "analyze.stat",
            stat_start.elapsed(),
            &format!("id={sample_id} exists={exists} peaks_only={peaks_only}"),
        );
    }
    if !exists {
        return Ok(());
    }

    let decode_start = Instant::now();
    let Ok(opened) = open_audio(path) else {
        return Ok(());
    };
    let reserve_bytes = estimate_pcm_bytes(&opened);
    let _pcm_permit = ANALYZE_PCM.reserve(reserve_bytes);
    let Ok(pcm) = decode_all(opened) else {
        return Ok(());
    };
    if detail {
        crate::profile_log::event(
            "analyze.decode",
            decode_start.elapsed(),
            &format!(
                "id={sample_id} frames={} ch={} reserve_mb={}",
                pcm.frame_count(),
                pcm.channels,
                reserve_bytes / (1024 * 1024)
            ),
        );
    }

    let spectrum_start = Instant::now();
    let spectrum = spectrum::analyze(&pcm).to_blob();
    crate::profile_log::event(
        "frequency.analyze",
        spectrum_start.elapsed(),
        &format!(
            "id={sample_id} frames={} rate={} backfill={backfilling_spectrum}",
            pcm.frame_count(),
            pcm.sample_rate
        ),
    );
    let mono = if spectrum_only {
        Vec::new()
    } else {
        to_mono(&pcm)
    };
    if !spectrum_only {
        let peaks_start = Instant::now();
        match peaks::cache_peaks_from_decoded_with_mono(
            peaks_dir,
            sample_id,
            &pcm,
            &mono,
            DEFAULT_BUCKETS,
        ) {
            Ok(_) => {
                if detail {
                    crate::profile_log::event(
                        "analyze.peaks",
                        peaks_start.elapsed(),
                        &format!("id={sample_id}"),
                    );
                }
            }
            Err(e) => {
                crate::profile_log::event(
                    "analyze.peaks_err",
                    peaks_start.elapsed(),
                    &format!("id={sample_id} err={e}"),
                );
            }
        }
    }

    if backfilling_spectrum {
        let result = db.with_conn(|conn| write_spectrum(conn, sample_id, &gate, &spectrum));
        crate::profile_log::event(
            "frequency.backfill",
            total.elapsed(),
            &format!("id={sample_id}"),
        );
        return result;
    }

    let tech = pcm.tech();
    drop(pcm);

    if peaks_only {
        let db_start = Instant::now();
        db.with_conn(|conn| {
            conn.transaction::<_, AppError, _>(|conn| {
                write_technical_info(conn, sample_id, path, &tech)?;
                write_spectrum(conn, sample_id, &gate, &spectrum)
            })
        })?;
        if detail {
            crate::profile_log::event(
                "analyze.db_write",
                db_start.elapsed(),
                &format!("id={sample_id} peaks_only=1"),
            );
        }
        crate::profile_log::event(
            "analyze.sample",
            total.elapsed(),
            &format!("id={sample_id} peaks_only=1"),
        );
        return Ok(());
    }

    let (bpm_min, bpm_max) = bpm_range;
    let heur_start = Instant::now();
    let input = AnalysisInput::from_full_mono(&mono, tech.sample_rate);
    let path_result = PathTokenAnalyzer.analyze(path, &input, bpm_min, bpm_max);
    let audio_result = HeuristicAnalyzer.analyze(path, &input, bpm_min, bpm_max);
    drop(mono);
    if detail {
        crate::profile_log::event(
            "analyze.heuristic",
            heur_start.elapsed(),
            &format!("id={sample_id}"),
        );
    }

    let (overwrite_tags, skip_audio_bpm) = {
        let overwrite_tags = match mode {
            AnalyzeMode::Normal => false,
            AnalyzeMode::Custom(c) => c.overwrite_tags,
        };
        let path_type = path_result.sample_type.as_deref();
        let audio_type = audio_result.sample_type.as_deref();
        let skip_audio_bpm = path_type.or(audio_type) == Some("one-shot");
        (overwrite_tags, skip_audio_bpm)
    };
    let db_start = Instant::now();
    db.with_conn(|conn| {
        conn.transaction::<_, AppError, _>(|conn| {
            write_technical_info(conn, sample_id, path, &tech)?;
            write_spectrum(conn, sample_id, &gate, &spectrum)?;
            write_creative_fields(
                conn,
                sample_id,
                &path_result,
                &audio_result,
                mode,
                skip_audio_bpm,
            )?;
            apply_suggested_tags(
                conn,
                sample_id,
                &path_result.suggested_tag_paths,
                overwrite_tags,
            )?;
            Ok(())
        })
    })?;
    if detail {
        crate::profile_log::event(
            "analyze.db_write",
            db_start.elapsed(),
            &format!("id={sample_id}"),
        );
    }

    crate::profile_log::event(
        "analyze.sample",
        total.elapsed(),
        &format!("id={sample_id}"),
    );

    Ok(())
}

/// Reload live BPM/key/type sources and UPDATE only fields that still win
/// `should_write`. Pre-decode snapshots must not drive creative writes.
fn write_creative_fields(
    conn: &mut SqliteConnection,
    sample_id: i64,
    path_result: &AnalysisResult,
    audio_result: &AnalysisResult,
    mode: &AnalyzeMode,
    skip_audio_bpm: bool,
) -> AppResult<()> {
    let live =
        load_creative_live(conn, sample_id)?.ok_or_else(|| AppError::msg("sample not found"))?;
    let (rerun_bpm, rerun_key, rerun_type) = match mode {
        AnalyzeMode::Normal => (false, false, false),
        AnalyzeMode::Custom(c) => (c.rerun_bpm, c.rerun_key, c.rerun_type),
    };

    let now = utc_now();
    let id = id_from_i64(sample_id)?;

    let path_type = path_result.sample_type.as_deref();
    let audio_type = audio_result.sample_type.as_deref();

    // BPM: filename > audio (one-shots skip audio tempo). ≤ 0 is empty.
    let bpm_empty = live.bpm.is_none_or(|b| b <= 0.0);
    let bpm_candidate = if let Some(v) = path_result.bpm.filter(|b| *b > 0.0) {
        if should_write(
            bpm_empty,
            live.bpm_source.as_deref(),
            MetaSource::Filename,
            rerun_bpm,
        ) {
            Some((v, path_result.bpm_confidence, MetaSource::Filename))
        } else {
            None
        }
    } else if !skip_audio_bpm {
        if let Some(v) = audio_result.bpm.filter(|b| *b > 0.0) {
            if should_write(
                bpm_empty,
                live.bpm_source.as_deref(),
                MetaSource::Audio,
                rerun_bpm,
            ) {
                Some((v, audio_result.bpm_confidence, MetaSource::Audio))
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };
    if let Some((v, conf, src)) = bpm_candidate {
        diesel::update(samples_dsl::samples.find(id))
            .set((
                samples_dsl::bpm.eq(v),
                samples_dsl::bpm_confidence.eq(conf),
                samples_dsl::bpm_source.eq(src.as_str()),
            ))
            .execute(conn)?;
    }

    let key_candidate = if let Some(ref v) = path_result.key_name {
        if should_write(
            live.key_name.is_none(),
            live.key_source.as_deref(),
            MetaSource::Filename,
            rerun_key,
        ) {
            Some((v.clone(), path_result.key_confidence, MetaSource::Filename))
        } else {
            None
        }
    } else if let Some(ref v) = audio_result.key_name {
        if should_write(
            live.key_name.is_none(),
            live.key_source.as_deref(),
            MetaSource::Audio,
            rerun_key,
        ) {
            Some((v.clone(), audio_result.key_confidence, MetaSource::Audio))
        } else {
            None
        }
    } else {
        None
    };
    if let Some((v, conf, src)) = key_candidate {
        diesel::update(samples_dsl::samples.find(id))
            .set((
                samples_dsl::key_name.eq(v),
                samples_dsl::key_confidence.eq(conf),
                samples_dsl::key_source.eq(src.as_str()),
            ))
            .execute(conn)?;
    }

    let type_candidate = if let Some(v) = path_type {
        if should_write(
            live.sample_type.is_none(),
            live.sample_type_source.as_deref(),
            MetaSource::Filename,
            rerun_type,
        ) {
            Some((v.to_string(), MetaSource::Filename))
        } else {
            None
        }
    } else if let Some(v) = audio_type {
        if should_write(
            live.sample_type.is_none(),
            live.sample_type_source.as_deref(),
            MetaSource::Audio,
            rerun_type,
        ) {
            Some((v.to_string(), MetaSource::Audio))
        } else {
            None
        }
    } else {
        None
    };
    if let Some((v, src)) = type_candidate {
        diesel::update(samples_dsl::samples.find(id))
            .set((
                samples_dsl::sample_type.eq(v),
                samples_dsl::sample_type_source.eq(src.as_str()),
            ))
            .execute(conn)?;
    }

    diesel::update(samples_dsl::samples.find(id))
        .set((
            samples_dsl::analyzed_at.eq(&now),
            samples_dsl::updated_at.eq(&now),
        ))
        .execute(conn)?;
    Ok(())
}

fn apply_suggested_tags(
    conn: &mut SqliteConnection,
    sample_id: i64,
    suggested: &[String],
    overwrite_tags: bool,
) -> AppResult<()> {
    if suggested.is_empty() && !overwrite_tags {
        return Ok(());
    }

    let sample_id_i32 = id_from_i64(sample_id)?;

    if overwrite_tags {
        // Drop previous auto tags; keep user tags. Clear rejects so suggestions can return.
        diesel::delete(
            sample_tags_dsl::sample_tags
                .filter(sample_tags_dsl::sample_id.eq(sample_id_i32))
                .filter(sample_tags_dsl::source.eq("auto")),
        )
        .execute(conn)?;
        diesel::delete(rejects_dsl::tag_rejects.filter(rejects_dsl::sample_id.eq(sample_id_i32)))
            .execute(conn)?;
    }

    let rejects: Vec<i32> = if overwrite_tags {
        Vec::new()
    } else {
        rejects_dsl::tag_rejects
            .filter(rejects_dsl::sample_id.eq(sample_id_i32))
            .select(rejects_dsl::tag_id)
            .load(conn)?
    };

    for path in suggested {
        let Some(tag_id) = tag_id_by_path(conn, path)? else {
            continue;
        };
        if rejects.contains(&tag_id) {
            continue;
        }
        let exists: Option<i32> = sample_tags_dsl::sample_tags
            .filter(sample_tags_dsl::sample_id.eq(sample_id_i32))
            .filter(sample_tags_dsl::tag_id.eq(tag_id))
            .select(sample_tags_dsl::sample_id)
            .first(conn)
            .optional()?;
        if exists.is_some() {
            continue;
        }
        diesel::insert_into(sample_tags_dsl::sample_tags)
            .values(SampleTag {
                sample_id: sample_id_i32,
                tag_id,
                source: "auto".into(),
            })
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

type CreativeLiveTuple = (
    Option<f64>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

fn write_spectrum(
    conn: &mut SqliteConnection,
    sample_id: i64,
    gate: &SampleGate,
    energy: &[u8],
) -> AppResult<()> {
    if load_sample_gate(conn, sample_id)?
        .is_some_and(|live| live.path == gate.path && live.file_stamp == gate.file_stamp)
    {
        diesel::insert_into(spectra::sample_spectra)
            .values((
                spectra::sample_id.eq(id_from_i64(sample_id)?),
                spectra::energy.eq(energy),
            ))
            .on_conflict(spectra::sample_id)
            .do_update()
            .set(spectra::energy.eq(energy))
            .execute(conn)?;
    }
    Ok(())
}

fn load_sample_gate(conn: &mut SqliteConnection, id: i64) -> AppResult<Option<SampleGate>> {
    type GateRow = (
        String,
        i32,
        String,
        Option<String>,
        (Option<i64>, Option<i64>),
        Option<i32>,
    );
    let row: Option<GateRow> = samples_dsl::samples
        .left_join(spectra::sample_spectra)
        .filter(samples_dsl::id.eq(id_from_i64(id)?))
        .select((
            samples_dsl::path,
            samples_dsl::missing,
            samples_dsl::availability,
            samples_dsl::analyzed_at,
            (samples_dsl::mtime_ms, samples_dsl::size_bytes),
            spectra::sample_id.nullable(),
        ))
        .first(conn)
        .optional()?;
    Ok(row.map(
        |(path, missing, availability, analyzed_at, file_stamp, spectrum_id)| SampleGate {
            path,
            missing: missing != 0,
            availability,
            analyzed_at,
            file_stamp,
            has_spectrum: spectrum_id.is_some(),
        },
    ))
}

fn load_creative_live(conn: &mut SqliteConnection, id: i64) -> AppResult<Option<CreativeLive>> {
    let row: Option<CreativeLiveTuple> = samples_dsl::samples
        .find(id_from_i64(id)?)
        .select((
            samples_dsl::bpm,
            samples_dsl::key_name,
            samples_dsl::sample_type,
            samples_dsl::bpm_source,
            samples_dsl::key_source,
            samples_dsl::sample_type_source,
        ))
        .first(conn)
        .optional()?;
    Ok(row.map(
        |(bpm, key_name, sample_type, bpm_source, key_source, sample_type_source)| CreativeLive {
            bpm,
            key_name,
            sample_type,
            bpm_source,
            key_source,
            sample_type_source,
        },
    ))
}

pub fn normalize_bpm_range(min: f64, max: f64) -> Option<(f64, f64)> {
    if !min.is_finite() || !max.is_finite() || min >= max || min < 20.0 || max > 400.0 {
        return None;
    }
    Some((min, max))
}

pub fn bpm_range_from_settings(conn: &mut SqliteConnection) -> AppResult<(f64, f64)> {
    let min = settings::get(conn, "bpm_range_min")?
        .and_then(|v| v.as_f64())
        .unwrap_or(70.0);
    let max = settings::get(conn, "bpm_range_max")?
        .and_then(|v| v.as_f64())
        .unwrap_or(180.0);
    Ok((min, max))
}

/// Local samples that still need analysis work: never analyzed, peakfile
/// missing, or peakfile from an older format.
pub fn list_analysis_queue_ids(
    conn: &mut SqliteConnection,
    peaks_dir: &Path,
) -> AppResult<Vec<i64>> {
    let rows: Vec<(i32, Option<String>, Option<i32>)> = samples_dsl::samples
        .left_join(spectra::sample_spectra)
        .filter(samples_dsl::missing.eq(0))
        .filter(samples_dsl::availability.eq(Availability::Local.as_str()))
        .select((
            samples_dsl::id,
            samples_dsl::analyzed_at,
            spectra::sample_id.nullable(),
        ))
        .order(samples_dsl::id.asc())
        .load(conn)?;
    let mut ids = Vec::new();
    for (id, analyzed_at, spectrum_id) in rows {
        let sample_id = id_to_i64(id);
        if spectrum_id.is_none()
            || analyzed_at.is_none()
            || !peaks::has_current_peakfile(peaks_dir, sample_id)
        {
            ids.push(sample_id);
        }
    }
    Ok(ids)
}

const ANALYZE_WORKERS: usize = 4;
/// While the window is focused, only this many analyze workers take jobs.
const ANALYZE_WORKERS_FOCUSED: usize = 2;
const PROGRESS_EVERY: u64 = 25;

/// Caps how many analyze workers may take jobs (focus-aware).
pub struct WorkerGate {
    allowed: Mutex<usize>,
    cv: Condvar,
}

impl WorkerGate {
    fn new(allowed: usize) -> Self {
        Self {
            allowed: Mutex::new(allowed.max(1)),
            cv: Condvar::new(),
        }
    }

    pub fn set_allowed(&self, n: usize) {
        let mut allowed = self
            .allowed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if *allowed == n.max(1) {
            return;
        }
        *allowed = n.max(1);
        drop(allowed);
        self.cv.notify_all();
    }

    /// Block worker `index` while `index >= allowed`.
    fn wait_turn(&self, index: usize) {
        let mut allowed = self
            .allowed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        while index >= *allowed {
            allowed = self
                .cv
                .wait(allowed)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
        drop(allowed);
    }
}

fn worker_gate() -> &'static Arc<WorkerGate> {
    use std::sync::OnceLock;
    static GATE: OnceLock<Arc<WorkerGate>> = OnceLock::new();
    GATE.get_or_init(|| Arc::new(WorkerGate::new(ANALYZE_WORKERS_FOCUSED)))
}

/// Call from the window focus handler: 2 workers while focused, 4 when not.
pub fn set_analyze_workers_for_focus(focused: bool) {
    let n = if focused {
        ANALYZE_WORKERS_FOCUSED
    } else {
        ANALYZE_WORKERS
    };
    worker_gate().set_allowed(n);
}

struct AnalysisJob {
    sample_id: i64,
    mode: AnalyzeMode,
}

#[derive(Default)]
struct QueueProgress {
    /// Completed since the queue last went idle.
    done: u64,
    failed: bool,
    pending: u64,
    in_flight: u64,
    /// Pending or running ids (dedupe; released when idle).
    active: std::collections::HashSet<i64>,
    /// Ids currently inside a worker. Drives the per-row "analyzing" chrome.
    in_worker: std::collections::HashSet<i64>,
    last_emit: Option<Instant>,
    /// Jobs waiting for a worker.
    queue: std::collections::VecDeque<AnalysisJob>,
}

impl QueueProgress {
    const fn remaining(&self) -> u64 {
        self.pending.saturating_add(self.in_flight)
    }

    const fn total(&self) -> u64 {
        self.done.saturating_add(self.remaining())
    }

    const fn is_idle(&self) -> bool {
        self.pending == 0 && self.in_flight == 0
    }
}

struct AnalysisRuntime {
    progress: Arc<std::sync::Mutex<QueueProgress>>,
    /// Signals workers that `queue` has jobs.
    work: Arc<std::sync::Condvar>,
}

fn analysis_runtime(
    app: impl AnalysisSink + Clone,
    db: Arc<Db>,
    peaks_dir: PathBuf,
) -> &'static AnalysisRuntime {
    use std::sync::OnceLock;
    static RUNTIME: OnceLock<AnalysisRuntime> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        let progress = Arc::new(std::sync::Mutex::new(QueueProgress::default()));
        let work = Arc::new(std::sync::Condvar::new());
        for i in 0..ANALYZE_WORKERS {
            let db = Arc::clone(&db);
            let peaks_dir = peaks_dir.clone();
            let app = app.clone();
            let progress = Arc::clone(&progress);
            let work = Arc::clone(&work);
            let gate = Arc::clone(worker_gate());
            let _ = std::thread::Builder::new()
                .name(format!("sift-analyze-{i}"))
                .spawn(move || {
                    analysis_worker(&app, &db, &peaks_dir, &progress, &work, &gate, i);
                });
        }
        AnalysisRuntime { progress, work }
    })
}

#[allow(
    clippy::too_many_arguments,
    reason = "worker loop needs the shared queue handles and its index"
)]
fn analysis_worker(
    app: &impl AnalysisSink,
    db: &Db,
    peaks_dir: &Path,
    progress: &std::sync::Mutex<QueueProgress>,
    work: &std::sync::Condvar,
    gate: &WorkerGate,
    index: usize,
) {
    let _ = qos_threads::set_current_thread(qos_threads::Qos::Low);
    loop {
        gate.wait_turn(index);
        let job = {
            let mut st = progress
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let job = loop {
                if let Some(job) = st.queue.pop_front() {
                    break job;
                }
                st = work
                    .wait(st)
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
            };
            st.pending = st.pending.saturating_sub(1);
            st.in_flight = st.in_flight.saturating_add(1);
            st.in_worker.insert(job.sample_id);
            job
        };

        let bpm_range = match &job.mode {
            AnalyzeMode::Custom(opts) => opts
                .bpm_range
                .and_then(|(min, max)| normalize_bpm_range(min, max)),
            AnalyzeMode::Normal => None,
        }
        .unwrap_or_else(|| {
            db.with_conn(bpm_range_from_settings)
                .unwrap_or((70.0, 180.0))
        });
        let failed = analyze_sample(db, peaks_dir, job.sample_id, &job.mode, bpm_range).is_err();
        // New BPM/key/type/tags and a peakfile: let the UI patch this row.
        app.changed("analyze", false, &[job.sample_id]);

        // Emit under the progress lock so a concurrent enqueue cannot race a
        // "remaining=0" clear past newly queued work.
        let mut st = progress
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        st.in_flight = st.in_flight.saturating_sub(1);
        st.done = st.done.saturating_add(1);
        st.failed |= failed;
        st.active.remove(&job.sample_id);
        st.in_worker.remove(&job.sample_id);
        let remaining = st.remaining();
        let total = st.total();
        let done = st.done;
        let finished_idle = st.is_idle();
        let should_emit = finished_idle
            || done.is_multiple_of(PROGRESS_EVERY)
            || st
                .last_emit
                .is_none_or(|t| t.elapsed() >= std::time::Duration::from_millis(250));
        if should_emit {
            st.last_emit = Some(Instant::now());
            work::update(
                app,
                &AnalysisProgress {
                    completed: finished_idle && !st.failed,
                    sample_id: job.sample_id,
                    done,
                    remaining,
                    total,
                    active_ids: st.in_worker.iter().copied().collect(),
                },
            );
        }
        if finished_idle {
            crate::profile_log::event(
                "analyze.queue_done",
                std::time::Duration::ZERO,
                &format!("n={done}"),
            );
            st.done = 0;
            st.failed = false;
            st.active.clear();
            st.in_worker.clear();
            st.last_emit = None;
        }
        drop(st);
    }
}

pub fn reanalyze_library(
    app: impl AnalysisSink + Clone,
    db: Arc<Db>,
    peaks_dir: PathBuf,
) -> AppResult<u64> {
    let ids = db.with_conn(|conn| crate::samples::wipe_analysis_all(conn, &peaks_dir))?;
    let count = u64::try_from(ids.len()).unwrap_or(u64::MAX);
    if !ids.is_empty() {
        spawn_analysis_batch(app.clone(), db, peaks_dir, ids, AnalyzeMode::Normal);
    }
    app.changed("reanalyze-library", true, &[]);
    Ok(count)
}

fn push_jobs(st: &mut QueueProgress, sample_ids: Vec<i64>, mode: &AnalyzeMode) -> u64 {
    let mut added = 0u64;
    for sample_id in sample_ids {
        if st.active.insert(sample_id) {
            st.queue.push_back(AnalysisJob {
                sample_id,
                mode: mode.clone(),
            });
            st.pending = st.pending.saturating_add(1);
            added = added.saturating_add(1);
        }
    }
    added
}

/// Push work onto the shared analysis queue.
pub fn spawn_analysis_batch(
    app: impl AnalysisSink + Clone,
    db: Arc<Db>,
    peaks_dir: PathBuf,
    sample_ids: Vec<i64>,
    mode: AnalyzeMode,
) {
    if sample_ids.is_empty() {
        return;
    }
    let rt = analysis_runtime(app.clone(), db, peaks_dir);
    let mut st = rt
        .progress
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let was_idle = st.is_idle() && st.done == 0;
    let added = push_jobs(&mut st, sample_ids, &mode);
    rt.work.notify_all();
    if added == 0 {
        return;
    }
    if was_idle {
        crate::profile_log::event(
            "analyze.queue_start",
            std::time::Duration::ZERO,
            &format!("n={}", st.total()),
        );
        work::start(&app, st.total());
    }
    st.last_emit = Some(Instant::now());
    work::update(
        &app,
        &AnalysisProgress {
            completed: false,
            sample_id: 0,
            done: st.done,
            remaining: st.remaining(),
            total: st.total(),
            active_ids: st.in_worker.iter().copied().collect(),
        },
    );
}

/// After indexing (or on launch): analyze local samples that need metadata and/or peakfiles.
pub fn enqueue_unanalyzed(app: impl AnalysisSink + Clone, db: Arc<Db>, peaks_dir: PathBuf) {
    let peaks = peaks_dir.clone();
    let ids = db
        .with_conn(|conn| list_analysis_queue_ids(conn, &peaks))
        .unwrap_or_default();
    spawn_analysis_batch(app, db, peaks_dir, ids, AnalyzeMode::Normal);
}

/// Enqueue specific samples that just became local (hydrate / availability refresh).
pub fn enqueue_ids(
    app: impl AnalysisSink + Clone,
    db: Arc<Db>,
    peaks_dir: PathBuf,
    sample_ids: Vec<i64>,
) {
    if sample_ids.is_empty() {
        return;
    }
    let peaks = peaks_dir.clone();
    let ids = db
        .with_conn(|conn| filter_analysis_queue_ids(conn, &peaks, &sample_ids))
        .unwrap_or_default();
    spawn_analysis_batch(app, db, peaks_dir, ids, AnalyzeMode::Normal);
}

/// Keep only ids that are local and still need analysis or a current peakfile.
fn filter_analysis_queue_ids(
    conn: &mut SqliteConnection,
    peaks_dir: &Path,
    sample_ids: &[i64],
) -> AppResult<Vec<i64>> {
    let mut out = Vec::new();
    for &sample_id in sample_ids {
        let Ok(id) = id_from_i64(sample_id) else {
            continue;
        };
        let row: Option<(i32, String, Option<String>, Option<i32>)> = samples_dsl::samples
            .left_join(spectra::sample_spectra)
            .filter(samples_dsl::id.eq(id))
            .select((
                samples_dsl::missing,
                samples_dsl::availability,
                samples_dsl::analyzed_at,
                spectra::sample_id.nullable(),
            ))
            .first(conn)
            .optional()?;
        let Some((missing, availability, analyzed_at, spectrum_id)) = row else {
            continue;
        };
        if missing != 0 || availability != Availability::Local.as_str() {
            continue;
        }
        if spectrum_id.is_none()
            || analyzed_at.is_none()
            || !peaks::has_current_peakfile(peaks_dir, sample_id)
        {
            out.push(sample_id);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_kick_maps() {
        let mono = vec![0.0; 100];
        let input = AnalysisInput::from_full_mono(&mono, 44_100);
        let r = PathTokenAnalyzer.analyze(
            Path::new("/packs/Drums/Kick_Hard_01.wav"),
            &input,
            70.0,
            180.0,
        );
        assert!(r.suggested_tag_paths.iter().any(|t| t == "Drums/Kick"));
    }

    #[test]
    fn drum_words_tag_drums_unless_a_drum_part_is_known() {
        let mono = vec![0.0; 100];
        let input = AnalysisInput::from_full_mono(&mono, 44_100);
        let tags = |path: &str| {
            PathTokenAnalyzer
                .analyze(Path::new(path), &input, 70.0, 180.0)
                .suggested_tag_paths
        };
        assert_eq!(
            tags("/Pack - Loops - Drum Beats/001_a__Drum_Beats_128bpm.wav"),
            ["Drums"]
        );
        assert_eq!(tags("/Drums/Kick_Hard_01.wav"), ["Drums/Kick"]);
        assert_eq!(tags("/Drum and Bass Pack/Reese_174.wav"), ["Genre/DnB"]);
        assert_eq!(
            tags("/Drum n Bass/drum_loop_174.wav"),
            ["Drums", "Genre/DnB"]
        );
    }

    #[test]
    fn token_loop_sets_type() {
        let mono = vec![0.0; 100];
        let input = AnalysisInput::from_full_mono(&mono, 44_100);
        let r =
            PathTokenAnalyzer.analyze(Path::new("/loops/melody_loop_120.wav"), &input, 70.0, 180.0);
        assert_eq!(r.sample_type.as_deref(), Some("loop"));
    }

    #[test]
    fn excerpt_is_whole_file_up_to_limit() {
        assert_eq!(excerpt_range(30 * 44_100, 44_100), 0..30 * 44_100);
        assert_eq!(excerpt_range(60 * 44_100, 44_100), 0..60 * 44_100);
    }

    #[test]
    fn excerpt_skips_intro_on_long_files() {
        // 90 s: start at 10 % (9 s), 60 s long.
        assert_eq!(excerpt_range(90 * 1000, 1000), 9_000..69_000);
        // 10 min: 10 % would be 60 s, capped at 30 s in.
        assert_eq!(excerpt_range(600 * 1000, 1000), 30_000..90_000);
    }

    #[test]
    fn analysis_input_keeps_full_duration() {
        let mono = vec![0.0f32; 120 * 1000];
        let input = AnalysisInput::from_full_mono(&mono, 1000);
        assert_eq!(input.mono.len(), 60 * 1000);
        assert!((input.duration_ms - 120_000.0).abs() < 1e-6);
    }

    /// A long click track still reads as ~120 BPM from its excerpt.
    #[test]
    fn excerpt_bpm_on_long_click_track() {
        let rate = 22_050u32;
        let secs = 180usize;
        let rate_us = usize::try_from(rate).unwrap();
        let mut mono = vec![0.0f32; secs * rate_us];
        let beat = rate_us / 2; // 120 BPM
        for start in (0..mono.len()).step_by(beat) {
            for (i, s) in mono.iter_mut().skip(start).take(400).enumerate() {
                let decay = 1.0 - (f32::from(u16::try_from(i).unwrap()) / 400.0);
                *s = if i % 2 == 0 { decay } else { -decay };
            }
        }
        let input = AnalysisInput::from_full_mono(&mono, rate);
        let r = HeuristicAnalyzer.analyze(Path::new("/x/click.wav"), &input, 70.0, 180.0);
        let bpm = r.bpm.expect("bpm");
        assert!((bpm - 120.0).abs() <= 1.5, "bpm {bpm}");
    }

    #[test]
    fn queue_preserves_order_and_deduplicates_samples() {
        let mut st = QueueProgress::default();
        let mode = AnalyzeMode::Normal;
        assert_eq!(push_jobs(&mut st, vec![1, 2, 3, 4], &mode), 4);
        assert_eq!(push_jobs(&mut st, vec![9, 3], &mode), 1);
        let order: Vec<i64> = st.queue.iter().map(|j| j.sample_id).collect();
        assert_eq!(order, vec![1, 2, 3, 4, 9]);
        assert_eq!(st.pending, 5);
        assert_eq!(push_jobs(&mut st, vec![1], &mode), 0);
    }

    #[test]
    fn prune_parents() {
        let tags = prune_parent_tags(vec![
            "Drums".into(),
            "Drums/Kick".into(),
            "Drums/Kick/808".into(),
        ]);
        assert_eq!(tags, vec!["Drums/Kick/808".to_string()]);
    }

    #[test]
    fn analysis_queue_payload_shape() {
        let q = AnalysisQueuePayload { total: 42 };
        let v = serde_json::to_value(&q).expect("serialize");
        assert_eq!(v.get("total").and_then(serde_json::Value::as_u64), Some(42));
        assert!(v.get("ids").is_none());
    }

    #[test]
    fn analysis_progress_payload_shape() {
        let p = AnalysisProgress {
            completed: false,
            sample_id: 7,
            done: 3,
            remaining: 9,
            total: 12,
            active_ids: vec![7],
        };
        let v = serde_json::to_value(&p).expect("serialize");
        assert_eq!(v["sample_id"], 7);
        assert_eq!(v["done"], 3);
        assert_eq!(v["remaining"], 9);
        assert_eq!(v["total"], 12);
    }

    #[test]
    fn cloud_availability_is_not_local() {
        assert_ne!(Availability::parse("cloud"), Availability::Local);
        assert_eq!(Availability::parse("cloud"), Availability::Cloud);
    }

    #[test]
    fn pcm_budget_blocks_until_space() {
        let budget = PcmBudget {
            used: Mutex::new(0),
            cv: Condvar::new(),
        };
        let half = ANALYZE_PCM_BUDGET / 2;
        let first = budget.reserve(half);
        let _second = budget.reserve(half);
        let done = AtomicU64::new(0);
        std::thread::scope(|s| {
            s.spawn(|| {
                let _third = budget.reserve(half);
                done.store(1, Ordering::SeqCst);
            });
            std::thread::sleep(std::time::Duration::from_millis(40));
            assert_eq!(done.load(Ordering::SeqCst), 0);
            drop(first);
        });
        assert_eq!(done.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn worker_gate_blocks_high_index() {
        let gate = WorkerGate::new(2);
        let done = AtomicU64::new(0);
        std::thread::scope(|s| {
            s.spawn(|| {
                gate.wait_turn(3);
                done.store(1, Ordering::SeqCst);
            });
            std::thread::sleep(std::time::Duration::from_millis(40));
            assert_eq!(done.load(Ordering::SeqCst), 0);
            gate.set_allowed(4);
        });
        assert_eq!(done.load(Ordering::SeqCst), 1);
    }

    /// User edits during decode must win: live reload + `should_write`, not the
    /// pre-decode snapshot. Empty fields still fill.
    #[test]
    fn creative_write_uses_live_sources_not_stale_snapshot() {
        use crate::db::schema::roots::dsl as roots_dsl;
        use crate::db::schema::samples::dsl as samples_dsl;
        use diesel::prelude::*;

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
                samples_dsl::path.eq("/lib/kick.wav"),
                samples_dsl::filename.eq("kick.wav"),
                samples_dsl::parent_path.eq("/lib"),
                samples_dsl::extension.eq("wav"),
                // Stale pre-decode snapshot would see these as empty/auto.
                samples_dsl::bpm.eq(Option::<f64>::None),
                samples_dsl::key_name.eq(Option::<String>::None),
                samples_dsl::sample_type.eq(Option::<String>::None),
            ))
            .execute(&mut conn)
            .unwrap();
        let sample_id: i32 = samples_dsl::samples
            .select(samples_dsl::id)
            .first(&mut conn)
            .unwrap();
        let sample_id_i64 = i64::from(sample_id);

        // Flip to user mid-decode (before creative write).
        diesel::update(samples_dsl::samples.find(sample_id))
            .set((
                samples_dsl::bpm.eq(Some(128.0)),
                samples_dsl::bpm_source.eq(Some("user")),
                samples_dsl::key_name.eq(Some("Am")),
                samples_dsl::key_source.eq(Some("user")),
                samples_dsl::sample_type.eq(Some("one-shot")),
                samples_dsl::sample_type_source.eq(Some("user")),
            ))
            .execute(&mut conn)
            .unwrap();

        let path_result = AnalysisResult {
            bpm: Some(90.0),
            bpm_confidence: Some(0.9),
            key_name: Some("C".into()),
            key_confidence: Some(0.9),
            sample_type: Some("loop".into()),
            suggested_tag_paths: vec![],
        };
        let audio_result = AnalysisResult::default();
        write_creative_fields(
            &mut conn,
            sample_id_i64,
            &path_result,
            &audio_result,
            &AnalyzeMode::Normal,
            false,
        )
        .unwrap();

        let (bpm, bpm_src, key, key_src, stype, stype_src) = samples_dsl::samples
            .find(sample_id)
            .select((
                samples_dsl::bpm,
                samples_dsl::bpm_source,
                samples_dsl::key_name,
                samples_dsl::key_source,
                samples_dsl::sample_type,
                samples_dsl::sample_type_source,
            ))
            .first::<(
                Option<f64>,
                Option<String>,
                Option<String>,
                Option<String>,
                Option<String>,
                Option<String>,
            )>(&mut conn)
            .unwrap();
        assert_eq!(bpm, Some(128.0));
        assert_eq!(bpm_src.as_deref(), Some("user"));
        assert_eq!(key.as_deref(), Some("Am"));
        assert_eq!(key_src.as_deref(), Some("user"));
        assert_eq!(stype.as_deref(), Some("one-shot"));
        assert_eq!(stype_src.as_deref(), Some("user"));

        // Truly empty field still fills from analysis.
        diesel::update(samples_dsl::samples.find(sample_id))
            .set((
                samples_dsl::key_name.eq(Option::<String>::None),
                samples_dsl::key_source.eq(Option::<String>::None),
                samples_dsl::key_confidence.eq(Option::<f64>::None),
            ))
            .execute(&mut conn)
            .unwrap();
        write_creative_fields(
            &mut conn,
            sample_id_i64,
            &path_result,
            &audio_result,
            &AnalyzeMode::Normal,
            false,
        )
        .unwrap();
        let (key2, key_src2): (Option<String>, Option<String>) = samples_dsl::samples
            .find(sample_id)
            .select((samples_dsl::key_name, samples_dsl::key_source))
            .first(&mut conn)
            .unwrap();
        assert_eq!(key2.as_deref(), Some("C"));
        assert_eq!(key_src2.as_deref(), Some("filename"));
        // User BPM still untouched.
        let bpm2: Option<f64> = samples_dsl::samples
            .find(sample_id)
            .select(samples_dsl::bpm)
            .first(&mut conn)
            .unwrap();
        assert_eq!(bpm2, Some(128.0));
    }
}
