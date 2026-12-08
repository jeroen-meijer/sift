//! JIT WAV clip rendering for drag-to-DAW.
//!
//! Decodes via Symphonia, slices by time, writes with `hound` at the source
//! rate / bit depth / channels. Preview gain is never applied.

use std::fs;
use std::path::{Path, PathBuf};

use hound::{SampleFormat, WavSpec, WavWriter};

use crate::audio::decode::decode_file;
use crate::error::{AppError, AppResult};
use crate::fs_ready::{Availability, classify_path};
use crate::ids::f64_to_usize;

/// Render `[start_secs, end_secs)` from `path` into a WAV at `out_path`.
///
/// Matches source sample rate, channel count, and bit depth as closely as
/// possible (16/24/32 PCM or 32-bit float). No cue/BPM/key chunks.
pub fn render_clip(path: &Path, start_secs: f64, end_secs: f64, out_path: &Path) -> AppResult<()> {
    if end_secs <= start_secs {
        return Err(AppError::msg("clip end must be after start"));
    }

    let decoded = decode_file(path)?;
    let channels = usize::from(decoded.channels.max(1));
    let rate = decoded.sample_rate.max(1);
    let total_frames = decoded.frame_count();

    let start_frame =
        f64_to_usize((start_secs.max(0.0) * f64::from(rate)).floor()).min(total_frames);
    let end_frame = f64_to_usize((end_secs * f64::from(rate)).ceil()).min(total_frames);
    if end_frame <= start_frame {
        return Err(AppError::msg("clip region is empty"));
    }

    let range_error = || AppError::msg("clip region out of range");
    let start_i = start_frame.checked_mul(channels).ok_or_else(range_error)?;
    let end_i = end_frame.checked_mul(channels).ok_or_else(range_error)?;
    let slice = decoded
        .samples
        .get(start_i..end_i)
        .ok_or_else(|| AppError::msg("clip region out of range"))?;

    let spec = wav_spec_for_source(
        path,
        decoded.sample_rate,
        decoded.channels,
        decoded.bit_depth_hint,
    );

    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent)?;
    }

    write_wav(out_path, spec, slice)?;
    Ok(())
}

pub fn save_clip(
    source: &Path,
    start_secs: f64,
    end_secs: f64,
    destination: &Path,
) -> AppResult<()> {
    if classify_path(source) != Availability::Local {
        return Err(AppError::msg("sample audio is not available locally"));
    }
    if !destination.is_absolute()
        || !destination
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("wav"))
        || !start_secs.is_finite()
        || !end_secs.is_finite()
        || start_secs < 0.0
        || end_secs <= start_secs
    {
        return Err(AppError::msg("invalid clip destination or bounds"));
    }
    let previous = match fs::symlink_metadata(destination) {
        Ok(meta)
            if !meta.file_type().is_file() || same_file::is_same_file(source, destination)? =>
        {
            return Err(AppError::msg(
                "clip destination must be a different regular file",
            ));
        }
        Ok(_) => Some(same_file::Handle::from_path(destination)?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    let parent = destination
        .parent()
        .ok_or_else(|| AppError::msg("invalid clip destination"))?;
    let staging = tempfile::Builder::new()
        .prefix(".sift-clip-")
        .suffix(".wav")
        .tempfile_in(parent)?;
    render_clip(source, start_secs, end_secs, staging.path())?;
    if let Some(previous) = previous {
        if fs::symlink_metadata(destination)?.file_type().is_symlink()
            || same_file::Handle::from_path(destination)? != previous
        {
            return Err(AppError::msg("clip destination changed during rendering"));
        }
        staging.persist(destination).map_err(|error| error.error)?;
    } else {
        staging
            .persist_noclobber(destination)
            .map_err(|error| error.error)?;
    }
    Ok(())
}

/// Build `{stem}_clip_{start}-{end}.wav` under `clips_dir`, with `_2`, `_3`, …
/// if the name already exists.
pub fn allocate_clip_path(
    clips_dir: &Path,
    original_filename: &str,
    start_secs: f64,
    end_secs: f64,
) -> PathBuf {
    let stem = Path::new(original_filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("clip");
    let stem = sanitize_filename(stem);
    let start_label = format_secs(start_secs);
    let end_label = format_secs(end_secs);
    let base = format!("{stem}_clip_{start_label}-{end_label}");

    fs::create_dir_all(clips_dir).ok();

    let mut candidate = clips_dir.join(format!("{base}.wav"));
    let mut n = 2u32;
    while candidate.exists() {
        candidate = clips_dir.join(format!("{base}_{n}.wav"));
        n = n.saturating_add(1);
    }
    candidate
}

/// Clear empties the default OS-cache clips path from `AppPaths`, never a
/// user-selected custom `clips_dir` setting.
pub fn clear_default_clips_cache(paths: &crate::paths::AppPaths) -> AppResult<()> {
    clear_cache(&paths.clips_dir)
}

/// Delete all files in the JIT clips directory (keeps the directory).
pub fn clear_cache(clips_dir: &Path) -> AppResult<()> {
    if !clips_dir.exists() {
        fs::create_dir_all(clips_dir)?;
        return Ok(());
    }
    for entry in fs::read_dir(clips_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_file() {
            fs::remove_file(&path)?;
        } else if path.is_dir() {
            fs::remove_dir_all(&path)?;
        }
    }
    Ok(())
}

/// Total bytes of every file under `clips_dir`. Unreadable entries count as 0.
pub fn cache_size(clips_dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(clips_dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| match entry.path() {
            path if path.is_dir() => cache_size(&path),
            path => fs::metadata(path).map_or(0, |m| m.len()),
        })
        .sum()
}

fn format_secs(secs: f64) -> String {
    format!("{secs:.3}")
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    if cleaned.is_empty() {
        "clip".into()
    } else {
        cleaned
    }
}

fn wav_spec_for_source(
    path: &Path,
    sample_rate: u32,
    channels: u16,
    bit_depth_hint: Option<u32>,
) -> WavSpec {
    if let Ok(reader) = hound::WavReader::open(path) {
        let mut spec = reader.spec();
        // Keep source format; force rate/channels from decode in case of mismatch.
        spec.sample_rate = sample_rate;
        spec.channels = channels;
        return normalize_spec(spec);
    }

    let bits = bit_depth_hint.unwrap_or(16);
    match bits {
        32 => WavSpec {
            channels,
            sample_rate,
            bits_per_sample: 32,
            sample_format: SampleFormat::Float,
        },
        24 => WavSpec {
            channels,
            sample_rate,
            bits_per_sample: 24,
            sample_format: SampleFormat::Int,
        },
        8 => WavSpec {
            channels,
            sample_rate,
            bits_per_sample: 8,
            sample_format: SampleFormat::Int,
        },
        _ => WavSpec {
            channels,
            sample_rate,
            bits_per_sample: 16,
            sample_format: SampleFormat::Int,
        },
    }
}

const fn normalize_spec(spec: WavSpec) -> WavSpec {
    match (spec.sample_format, spec.bits_per_sample) {
        (SampleFormat::Float, _) => WavSpec {
            bits_per_sample: 32,
            sample_format: SampleFormat::Float,
            ..spec
        },
        (SampleFormat::Int, b) if b <= 8 => WavSpec {
            bits_per_sample: 8,
            sample_format: SampleFormat::Int,
            ..spec
        },
        (SampleFormat::Int, b) if b <= 16 => WavSpec {
            bits_per_sample: 16,
            sample_format: SampleFormat::Int,
            ..spec
        },
        (SampleFormat::Int, b) if b <= 24 => WavSpec {
            bits_per_sample: 24,
            sample_format: SampleFormat::Int,
            ..spec
        },
        (SampleFormat::Int, _) => WavSpec {
            bits_per_sample: 32,
            sample_format: SampleFormat::Int,
            ..spec
        },
    }
}

#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "PCM quantization: inputs are clamped to [-1.0, 1.0] before scaling"
)]
fn write_wav(out_path: &Path, spec: WavSpec, samples: &[f32]) -> AppResult<()> {
    let mut writer = WavWriter::create(out_path, spec)
        .map_err(|e| AppError::msg(format!("wav create failed: {e}")))?;

    match (spec.sample_format, spec.bits_per_sample) {
        (SampleFormat::Float, _) => {
            for &s in samples {
                writer
                    .write_sample(s.clamp(-1.0, 1.0))
                    .map_err(|e| AppError::msg(format!("wav write failed: {e}")))?;
            }
        }
        (SampleFormat::Int, 8) => {
            for &s in samples {
                let v = (s.clamp(-1.0, 1.0) * 127.0).round() as i8;
                writer
                    .write_sample(v)
                    .map_err(|e| AppError::msg(format!("wav write failed: {e}")))?;
            }
        }
        (SampleFormat::Int, 16) => {
            for &s in samples {
                let v = (s.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16;
                writer
                    .write_sample(v)
                    .map_err(|e| AppError::msg(format!("wav write failed: {e}")))?;
            }
        }
        (SampleFormat::Int, 24) => {
            let max = (1_i32 << 23) as f32;
            for &s in samples {
                let v = (s.clamp(-1.0, 1.0) * (max - 1.0)).round() as i32;
                writer
                    .write_sample(v)
                    .map_err(|e| AppError::msg(format!("wav write failed: {e}")))?;
            }
        }
        (SampleFormat::Int, _) => {
            for &s in samples {
                let v = (s.clamp(-1.0, 1.0) * (i32::MAX as f32)).round() as i32;
                writer
                    .write_sample(v)
                    .map_err(|e| AppError::msg(format!("wav write failed: {e}")))?;
            }
        }
    }

    writer
        .finalize()
        .map_err(|e| AppError::msg(format!("wav finalize failed: {e}")))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn render_clip_from_fixture() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../testdata/spectral-fixtures/band-probe.wav");
        if !path.exists() {
            eprintln!("skip: missing {}", path.display());
            return;
        }
        let out = std::env::temp_dir().join("sift_jit_test_clip.wav");
        render_clip(&path, 0.1, 0.5, &out).expect("render");
        assert!(out.exists());
        let reader = hound::WavReader::open(&out).expect("read back");
        assert!(reader.duration() > 0);
        let _ = fs::remove_file(&out);
    }

    #[test]
    fn allocate_disambiguates() {
        let dir = std::env::temp_dir().join("sift_jit_alloc_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let a = allocate_clip_path(&dir, "kick.wav", 1.25, 3.0);
        assert_eq!(a.file_name().unwrap(), "kick_clip_1.250-3.000.wav");
        fs::write(&a, b"x").unwrap();
        let b = allocate_clip_path(&dir, "kick.wav", 1.25, 3.0);
        assert_eq!(b.file_name().unwrap(), "kick_clip_1.250-3.000_2.wav");
        let _ = fs::remove_dir_all(&dir);
    }

    /// Clear must use `AppPaths` clips (via `clear_default_clips_cache`), never a
    /// configured custom directory.
    #[test]
    fn clear_default_clips_cache_leaves_custom_dir_untouched() {
        let root = tempfile::tempdir().expect("temp");
        let paths = crate::paths::AppPaths::for_test(root.path());
        let custom_dir = root.path().join("custom_clips");
        fs::create_dir_all(custom_dir.join("nested")).unwrap();
        fs::write(paths.clips_dir.join("stale.wav"), b"default").unwrap();
        fs::write(custom_dir.join("nested").join("keep.wav"), b"custom").unwrap();

        assert_ne!(
            paths.clips_dir, custom_dir,
            "test setup: custom override must differ from AppPaths default"
        );
        clear_default_clips_cache(&paths).unwrap();

        assert!(
            paths.clips_dir.read_dir().unwrap().next().is_none(),
            "default clips dir should be emptied"
        );
        assert!(
            custom_dir.join("nested").join("keep.wav").is_file(),
            "configured custom clips dir must stay untouched"
        );
    }

    #[test]
    fn save_clip_refuses_the_source_and_its_hard_link() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.wav");
        let alias = dir.path().join("alias.wav");
        std::fs::write(&source, b"source").unwrap();
        std::fs::hard_link(&source, &alias).unwrap();
        for destination in [&source, &alias] {
            let error = super::save_clip(&source, 0.0, 0.25, destination).unwrap_err();
            assert!(error.to_string().contains("different regular file"));
        }
        assert_eq!(std::fs::read(&source).unwrap(), b"source");
    }
}
