mod analyze;
mod audio;
pub mod browser;
mod db;
mod error;
mod fs_dates;
mod fs_ready;
mod ids;
mod indexer;
mod library;
#[cfg(target_os = "macos")]
mod macos_window;
mod meta_source;
mod paths;
#[cfg(test)]
mod perf_budgets;
pub mod profile_log;
mod sample_trash;
mod samples;
mod splice;
mod tags;
mod trash;
mod undo;
mod watch;

pub mod perf {
    pub use crate::analyze::{AnalysisInput, Analyzer, HeuristicAnalyzer, PathTokenAnalyzer};
    pub use crate::audio::decode::{DecodedAudio, decode_file, to_mono};
    pub use crate::audio::jit::render_clip;
    pub use crate::audio::peaks::{DEFAULT_BUCKETS, generate_peaks};
}
