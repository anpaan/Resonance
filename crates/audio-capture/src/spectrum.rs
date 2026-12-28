//! Samples → window → FFT → levels of log-spaced bands.

use std::f32::consts::PI;
use std::sync::Arc;
use std::time::Duration;

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};

use crate::FLOOR_DB;

const F_MIN: f32 = 20.0;
const F_MAX: f32 = 20_000.0;

/// Lower edge of band `i` out of `count` in Hz; the upper edge is that of band `i + 1`.
pub(crate) fn edge(i: usize, count: usize) -> f32 {
    F_MIN * (F_MAX / F_MIN).powf(i as f32 / count as f32)
}

/// FFT size: 4096 at 44.1 and 48 kHz, and about the same time (85–93 ms) at rates 2ⁿ as high.
pub(crate) fn fft_size(sample_rate: u32) -> usize {
    let samples = (u64::from(sample_rate) * 4096 / 44_100).max(256) as usize;
    1 << samples.ilog2()
}

/// Slow half-cosine rise over the first 3/4, quick fall over the newest 1/4. The late top makes
/// a new sound visible sooner than a symmetric window would (NFR-2).
fn window(size: usize) -> Vec<f32> {
    let rise = size / 4 * 3;
    let fall = size - rise;
    (0..size)
        .map(|n| {
            if n < rise {
                0.5 - 0.5 * (PI * n as f32 / rise as f32).cos()
            } else {
                0.5 + 0.5 * (PI * (n - rise) as f32 / fall as f32).cos()
            }
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Band {
    /// Loudest of these bins (half-open range).
    Max(usize, usize),
    /// Band narrower than one bin: interpolate at this fractional bin position.
    Interpolate(f32),
    /// Above half the sample rate, where there is no sound.
    Empty,
}

impl Band {
    /// `lo` and `hi` are the edges in bins; the last of the `bins` is half the sample rate.
    fn new(lo: f32, hi: f32, bins: usize) -> Self {
        let last = (bins - 1) as f32;
        if lo >= last {
            Self::Empty
        } else if hi - lo < 1.0 {
            Self::Interpolate((lo * hi).sqrt().min(last))
        } else {
            Self::Max(lo.ceil() as usize, (hi.ceil() as usize).min(bins))
        }
    }

    fn level(self, magnitudes: &[f32]) -> f32 {
        match self {
            Self::Max(lo, hi) => magnitudes[lo..hi].iter().copied().fold(0.0, f32::max),
            Self::Interpolate(pos) => {
                let k = (pos as usize).min(magnitudes.len() - 2);
                let t = pos - k as f32;
                magnitudes[k] * (1.0 - t) + magnitudes[k + 1] * t
            }
            Self::Empty => 0.0,
        }
    }
}

fn to_db(amplitude: f32) -> f32 {
    (20.0 * amplitude.max(1e-9).log10()).max(FLOOR_DB)
}

pub(crate) struct Spectrum {
    sample_rate: u32,
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    /// Turns |X[k]| into the amplitude of the sine that caused it: 2 / sum(window). The sum
    /// carries both the FFT size and the window gain; the 2 is the negative-frequency half.
    scale: f32,
    bands: Vec<Band>,
    buf: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    magnitudes: Vec<f32>,
}

impl Spectrum {
    pub fn new(sample_rate: u32, bands: usize) -> Self {
        let size = fft_size(sample_rate);
        let fft = FftPlanner::new().plan_fft_forward(size);
        let window = window(size);
        let bin_hz = sample_rate as f32 / size as f32;
        let bins = size / 2 + 1;
        Self {
            sample_rate,
            scale: 2.0 / window.iter().sum::<f32>(),
            bands: (0..bands)
                .map(|i| Band::new(edge(i, bands) / bin_hz, edge(i + 1, bands) / bin_hz, bins))
                .collect(),
            buf: vec![Complex::default(); size],
            scratch: vec![Complex::default(); fft.get_inplace_scratch_len()],
            magnitudes: vec![0.0; bins],
            fft,
            window,
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Levels in dBFS of the newest [`fft_size`] samples, oldest first.
    pub fn analyse(&mut self, samples: &[f32], levels: &mut [f32]) {
        debug_assert_eq!(samples.len(), self.buf.len());
        for ((out, &s), &w) in self.buf.iter_mut().zip(samples).zip(&self.window) {
            *out = Complex::new(s * w, 0.0);
        }
        self.fft
            .process_with_scratch(&mut self.buf, &mut self.scratch);
        for (m, x) in self.magnitudes.iter_mut().zip(&self.buf) {
            *m = x.norm() * self.scale;
        }
        for (level, band) in levels.iter_mut().zip(&self.bands) {
            *level = to_db(band.level(&self.magnitudes));
        }
    }

    /// Time until a new sound reaches −6 dB: when it fills the newest part of the window that
    /// holds half of its sum.
    pub fn onset(&self) -> Duration {
        let mut left = 1.0 / self.scale;
        let samples = self
            .window
            .iter()
            .rev()
            .take_while(|&&w| {
                left -= w;
                left > 0.0
            })
            .count();
        Duration::from_secs_f64(samples as f64 / f64::from(self.sample_rate))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATES: [u32; 6] = [44_100, 48_000, 88_200, 96_000, 176_400, 192_000];
    const COUNTS: [usize; 4] = [32, 64, 96, 128];

    /// `phase` in turns.
    fn sine(freq: f32, amplitude: f32, phase: f64, rate: u32) -> Vec<f32> {
        (0..fft_size(rate))
            .map(|n| {
                let turns = f64::from(freq) * n as f64 / f64::from(rate) + phase;
                amplitude * (std::f64::consts::TAU * turns).sin() as f32
            })
            .collect()
    }

    fn band_of(freq: f32, count: usize) -> usize {
        (0..count).find(|&i| freq < edge(i + 1, count)).unwrap()
    }

    fn analyse(spectrum: &mut Spectrum, samples: &[f32]) -> Vec<f32> {
        let mut levels = vec![0.0; spectrum.bands.len()];
        spectrum.analyse(samples, &mut levels);
        levels
    }

    #[test]
    fn size_covers_the_same_time_at_every_rate() {
        assert_eq!(
            RATES.map(fft_size),
            [4096, 4096, 8192, 8192, 16_384, 16_384]
        );
        // Bluetooth in a call.
        assert_eq!(fft_size(16_000), 1024);
    }

    #[test]
    fn full_scale_sine_reads_0_dbfs() {
        for rate in RATES {
            let bin_hz = rate as f32 / fft_size(rate) as f32;
            for count in COUNTS {
                let mut s = Spectrum::new(rate, count);
                for freq in [440.0, 1000.0, 5000.0, 15_000.0] {
                    let on_bin = (freq / bin_hz).round() * bin_hz;
                    let levels = analyse(&mut s, &sine(on_bin, 1.0, 0.0, rate));
                    let level = levels[band_of(on_bin, count)];
                    assert!(level.abs() < 0.05, "{on_bin} Hz at {rate}: {level}");
                    let loudest = levels.iter().copied().fold(FLOOR_DB, f32::max);
                    assert_eq!(level, loudest, "{on_bin} Hz at {rate}, {count} bands");

                    // Halfway between two bins is the worst case: 1.53 dB with this window.
                    let between = on_bin + bin_hz / 2.0;
                    let levels = analyse(&mut s, &sine(between, 1.0, 0.0, rate));
                    let loudest = levels.iter().copied().fold(FLOOR_DB, f32::max);
                    assert!(
                        (-1.6..0.05).contains(&loudest),
                        "{between} Hz at {rate}: {loudest}"
                    );
                }
            }
        }
    }

    #[test]
    fn half_amplitude_is_6_db_lower() {
        let mut s = Spectrum::new(48_000, 64);
        let freq = 85.0 * 48_000.0 / 4096.0;
        let levels = analyse(&mut s, &sine(freq, 0.5, 0.0, 48_000));
        assert!((levels[band_of(freq, 64)] + 6.02).abs() < 0.05);
    }

    #[test]
    fn silence_is_at_the_floor() {
        for count in COUNTS {
            let mut s = Spectrum::new(48_000, count);
            assert_eq!(analyse(&mut s, &[0.0; 4096]), vec![FLOOR_DB; count]);
        }
    }

    #[test]
    fn bass_tones_stay_two_peaks_at_any_phase() {
        for rate in RATES {
            for count in COUNTS {
                let mut s = Spectrum::new(rate, count);
                let (low, high) = (band_of(50.0, count), band_of(100.0, count));
                let mut smallest_dip = f32::INFINITY;
                for step in 0..16 {
                    let mix: Vec<f32> = sine(50.0, 0.5, 0.0, rate)
                        .iter()
                        .zip(sine(100.0, 0.5, f64::from(step) / 16.0, rate))
                        .map(|(a, b)| a + b)
                        .collect();
                    let levels = analyse(&mut s, &mix);
                    let dip = levels[low..=high]
                        .iter()
                        .copied()
                        .fold(f32::INFINITY, f32::min);
                    smallest_dip = smallest_dip.min(levels[low].min(levels[high]) - dip);
                }
                println!("{rate} Hz, {count} bands: dip of at least {smallest_dip:.1} dB");
                assert!(
                    smallest_dip > 6.0,
                    "{rate} Hz, {count} bands: {smallest_dip}"
                );
            }
        }
    }

    #[test]
    fn a_new_tone_reaches_minus_6_db_in_time() {
        for rate in RATES {
            let mut s = Spectrum::new(rate, 64);
            let size = fft_size(rate);
            let tone = sine(1000.0, 1.0, 0.0, rate);
            let needed = (0..size)
                .step_by(size / 512)
                .find(|&n| {
                    let mut samples = vec![0.0; size];
                    samples[size - n..].copy_from_slice(&tone[..n]);
                    analyse(&mut s, &samples)[band_of(1000.0, 64)] >= -6.02
                })
                .unwrap();
            let needed = needed as f32 / rate as f32 * 1000.0;
            let onset = s.onset().as_secs_f32() * 1000.0;
            println!("{rate} Hz: {needed:.1} ms, from the window {onset:.1} ms");
            // With 5 ms of sample age and 8 ms for half a frame, 36 ms stays below 50.
            assert!(needed < 36.0, "{rate} Hz: {needed} ms");
            assert!((needed - onset).abs() < 1.0, "{rate} Hz: {needed}, {onset}");
        }
    }

    #[test]
    fn bands_cover_20_hz_to_20_khz() {
        for count in COUNTS {
            assert!((edge(0, count) - 20.0).abs() < 0.01);
            assert!((edge(count, count) - 20_000.0).abs() < 1.0);
            for rate in RATES {
                let s = Spectrum::new(rate, count);
                assert_eq!(s.bands.len(), count);
                assert!(!s.bands.contains(&Band::Empty));
                // No bin is left out between two bands, and none is empty.
                for pair in s.bands.windows(2) {
                    match pair {
                        [Band::Max(lo, hi), Band::Max(next, _)] => {
                            assert!(lo < hi);
                            assert_eq!(hi, next);
                        }
                        [Band::Interpolate(a), Band::Interpolate(b)] => assert!(a < b),
                        [Band::Interpolate(_), Band::Max(..)] => (),
                        // Next to a width of one bin, rounding may swap the two kinds once.
                        other => panic!("{rate} Hz, {count} bands: {other:?}"),
                    }
                }
            }
        }
    }

    #[test]
    fn bands_above_half_the_sample_rate_stay_at_the_floor() {
        for rate in [8000, 16_000, 22_050, 32_000] {
            for count in COUNTS {
                let mut s = Spectrum::new(rate, count);
                // Noise-like: every bin gets something.
                let mut click = vec![0.0; fft_size(rate)];
                click[fft_size(rate) / 2] = 1.0;
                let levels = analyse(&mut s, &click);
                for (i, level) in levels.iter().enumerate() {
                    let above = edge(i, count) >= rate as f32 / 2.0;
                    assert_eq!(*level == FLOOR_DB, above, "{rate} Hz, band {i} of {count}");
                }
            }
        }
    }
}
