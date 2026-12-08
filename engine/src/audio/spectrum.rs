use std::sync::{Arc, LazyLock};

use rustfft::{Fft, FftPlanner, num_complex::Complex32};
use serde::{Deserialize, Serialize};

use super::decode::DecodedAudio;

pub const MAX_HZ: u16 = 20_000;
pub const CHART_BANDS: usize = 48;
const BANDS: usize = CHART_BANDS * 2;
const MIN_LOG_HZ: f64 = 10.;
const FFT_SIZE: usize = 8192;
const MAX_WINDOWS: usize = 32;
static FFT: LazyLock<Arc<dyn Fft<f32>>> =
    LazyLock::new(|| FftPlanner::new().plan_fft_forward(FFT_SIZE));

static EDGES: LazyLock<[f64; BANDS + 1]> = LazyLock::new(|| {
    std::array::from_fn(|i| {
        if i == 0 {
            0.
        } else {
            let index = u32::try_from(i).unwrap_or_default();
            let bands = u32::try_from(BANDS).unwrap_or_default();
            hz_at_fraction(f64::from(index) / f64::from(bands))
        }
    })
});

pub fn hz_at_fraction(fraction: f64) -> f64 {
    MIN_LOG_HZ * (f64::from(MAX_HZ) / MIN_LOG_HZ).powf(fraction)
}

pub fn hz_fraction(hz: f64) -> f64 {
    (hz.max(MIN_LOG_HZ) / MIN_LOG_HZ).log(f64::from(MAX_HZ) / MIN_LOG_HZ)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FrequencyMode {
    #[default]
    Contains,
    #[serde(alias = "Mostly")]
    Only,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrequencyFilter {
    pub low: u16,
    pub high: u16,
    pub mode: FrequencyMode,
}

impl FrequencyFilter {
    pub fn new(low: u16, high: u16, mode: FrequencyMode) -> Option<Self> {
        (low < high && high <= MAX_HZ).then_some(Self { low, high, mode })
    }

    pub(crate) fn matches(self, spectrum: &Spectrum) -> bool {
        if Self::new(self.low, self.high, self.mode).is_none() {
            return false;
        }
        let (inside, outside_peak) = spectrum.band_energy(self.low, self.high, self.mode);
        match self.mode {
            FrequencyMode::Contains => inside >= 0.10,
            FrequencyMode::Only => inside >= 0.99 && outside_peak <= 0.01,
        }
    }
}

pub struct FrequencyDistribution {
    pub counts: [u32; CHART_BANDS],
    pub analyzed: usize,
    pub total: usize,
}

impl Default for FrequencyDistribution {
    fn default() -> Self {
        Self {
            counts: [0; CHART_BANDS],
            analyzed: 0,
            total: 0,
        }
    }
}

impl FrequencyDistribution {
    pub(crate) fn add(&mut self, spectrum: &Spectrum) {
        self.analyzed = self.analyzed.saturating_add(1);
        for (count, band) in self
            .counts
            .iter_mut()
            .zip(spectrum.average.as_chunks::<2>().0)
        {
            if band.iter().sum::<f32>() >= 0.01 {
                *count = count.saturating_add(1);
            }
        }
    }
}

pub struct Spectrum {
    average: [f32; BANDS],
    peak: [f32; BANDS],
}

impl Spectrum {
    pub(crate) fn from_blob(blob: &[u8]) -> Option<Self> {
        const BLOB_BYTES: usize = 2 * BANDS * size_of::<f32>();
        if blob.len() != BLOB_BYTES {
            return None;
        }
        let mut average = [0.; BANDS];
        let mut peak = [0.; BANDS];
        for (value, bytes) in average
            .iter_mut()
            .chain(&mut peak)
            .zip(blob.as_chunks::<4>().0)
        {
            *value = f32::from_le_bytes(*bytes);
        }
        Some(Self { average, peak })
    }

    pub(crate) fn to_blob(&self) -> Vec<u8> {
        self.average
            .iter()
            .chain(&self.peak)
            .flat_map(|value| value.to_le_bytes())
            .collect()
    }

    fn band_energy(&self, low: u16, high: u16, mode: FrequencyMode) -> (f64, f64) {
        let mut inside = 0.;
        let mut outside_peak = 0.;
        for ((&power, &peak), edges) in self.average.iter().zip(&self.peak).zip(EDGES.windows(2)) {
            let [from, to] = edges else {
                continue;
            };
            let low = f64::from(low).max(*from);
            let high = f64::from(high).min(*to);
            let fraction = if low >= high {
                0.
            } else if low <= *from && high >= *to {
                1.
            } else if *from == 0. {
                (high - low) / (to - from)
            } else {
                (high / low).log(to / from)
            };
            inside = f64::from(power).mul_add(fraction, inside);
            if mode == FrequencyMode::Only {
                outside_peak = f64::from(peak).mul_add(1. - fraction, outside_peak);
            }
        }
        (inside, outside_peak)
    }
}

#[allow(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::arithmetic_side_effects,
    reason = "FFT coordinates and energy are bounded audio measurements"
)]
pub fn analyze(pcm: &DecodedAudio) -> Spectrum {
    let channels = usize::from(pcm.channels).max(1);
    let frame_count = pcm.samples.len() / channels;
    let length = frame_count.min(FFT_SIZE);
    let mut energy = [0.; BANDS];
    let mut peaks = [0.0_f32; BANDS];
    let mut loudest_window = 0.0_f32;
    if length < 2 || pcm.sample_rate == 0 {
        return Spectrum {
            average: energy,
            peak: peaks,
        };
    }
    let mut buffer = vec![Complex32::default(); FFT_SIZE];
    let mut scratch = vec![Complex32::default(); FFT.get_inplace_scratch_len()];
    let window: Vec<_> = (0..length)
        .map(|i| (1. - (std::f32::consts::TAU * i as f32 / length as f32).cos()) * 0.5)
        .collect();
    let windows = frame_count.div_ceil(FFT_SIZE / 2).clamp(2, MAX_WINDOWS);
    let windows = if frame_count == length { 1 } else { windows };
    let fft_bands: Vec<_> = (1..=FFT_SIZE / 2)
        .map_while(|bin| {
            let hz = bin as f64 * f64::from(pcm.sample_rate) / FFT_SIZE as f64;
            (hz <= f64::from(MAX_HZ)).then(|| {
                EDGES
                    .partition_point(|edge| *edge <= hz)
                    .saturating_sub(1)
                    .min(BANDS - 1)
            })
        })
        .collect();

    for index in 0..windows {
        let mut frame_energy = [0.; BANDS];
        let start = (frame_count - length) * index / windows.saturating_sub(1).max(1);
        for channel in 0..channels {
            let samples = pcm
                .samples
                .iter()
                .skip(start * channels + channel)
                .step_by(channels);
            buffer.fill(Complex32::default());
            for ((slot, &weight), &sample) in buffer.iter_mut().zip(&window).zip(samples) {
                slot.re = sample * weight;
            }
            FFT.process_with_scratch(&mut buffer, &mut scratch);
            for (bin, &band) in buffer.iter().skip(1).zip(&fft_bands) {
                if let Some(power) = frame_energy.get_mut(band) {
                    *power += bin.norm_sqr();
                }
            }
        }
        loudest_window = loudest_window.max(frame_energy.iter().sum());
        for ((total, peak), power) in energy.iter_mut().zip(&mut peaks).zip(frame_energy) {
            *total += power;
            *peak = peak.max(power);
        }
    }
    let total = energy.iter().sum::<f32>();
    if total.is_finite() && total > 0. {
        for power in &mut energy {
            *power /= total;
        }
    } else {
        energy.fill(0.);
    }
    if loudest_window.is_finite() && loudest_window > 0. {
        for peak in &mut peaks {
            *peak /= loudest_window;
        }
    } else {
        peaks.fill(0.);
    }
    Spectrum {
        average: energy,
        peak: peaks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_bright_attack_excludes_a_sample_even_when_average_is_in_band() {
        let samples = (0..48_000_u16)
            .map(|frame| {
                let phase = std::f32::consts::TAU * f32::from(frame) / 48_000.;
                let bass = 0.6 * (60. * phase).sin();
                if (23_900..24_100).contains(&frame) {
                    0.65_f32.mul_add((3_000. * phase).sin(), bass)
                } else {
                    bass
                }
            })
            .collect();
        let spectrum = analyze(&DecodedAudio {
            sample_rate: 48_000,
            channels: 1,
            bit_depth_hint: None,
            samples,
        });
        let only = FrequencyFilter {
            low: 0,
            high: 200,
            mode: FrequencyMode::Only,
        };
        assert!(spectrum.band_energy(0, 200, FrequencyMode::Only).0 >= 0.99);
        assert!(!only.matches(&spectrum));
        assert!(
            FrequencyFilter {
                mode: FrequencyMode::Contains,
                ..only
            }
            .matches(&spectrum)
        );
    }

    #[test]
    fn bass_with_bright_content_matches_contains_but_not_only() {
        let sample_rate = 48_000;
        let make = |high_gain: f32| {
            let samples = (0..4096_u16)
                .flat_map(|frame| {
                    let phase = std::f32::consts::TAU * f32::from(frame) / 48_000.;
                    let bass = 0.6 * (60. * phase).sin();
                    let high = high_gain * (3_000. * phase).sin();
                    [bass + high, -bass + high]
                })
                .collect();
            analyze(&DecodedAudio {
                sample_rate,
                channels: 2,
                bit_depth_hint: None,
                samples,
            })
        };
        let bass = make(0.);
        let bright_kick = make(0.35);
        let contains = FrequencyFilter {
            low: 0,
            high: 200,
            mode: FrequencyMode::Contains,
        };
        let only = FrequencyFilter {
            mode: FrequencyMode::Only,
            ..contains
        };
        assert!(only.matches(&bass));
        assert!(contains.matches(&bright_kick));
        assert!(!only.matches(&bright_kick));
        assert!(
            !FrequencyFilter {
                low: 500,
                high: 1500,
                ..contains
            }
            .matches(&bright_kick)
        );
    }
}
