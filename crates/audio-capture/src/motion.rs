//! Movement of the bars: up at once, down at a steady speed, with peaks that wait before they
//! fall. Everything depends on the time that has passed, not on the number of frames.

use std::time::Duration;

use crate::{Config, Frame, FLOOR_DB};

/// How long a peak stays before it falls.
const PEAK_HOLD: Duration = Duration::from_secs(1);

pub(crate) struct Motion {
    /// dB per second.
    decay: f32,
    frame: Frame,
    /// Time since the bar last touched each peak.
    held: Vec<Duration>,
}

impl Motion {
    pub fn new(config: &Config) -> Self {
        let peaks = if config.peak_hold { config.bands } else { 0 };
        Self {
            decay: config.decay,
            frame: Frame {
                bands: vec![FLOOR_DB; config.bands],
                peaks: vec![FLOOR_DB; peaks],
            },
            held: vec![Duration::ZERO; peaks],
        }
    }

    /// Moves on by `elapsed`, towards `levels`. There is no smoothing on the way up: the window
    /// of the FFT does that already, and more would cost latency (NFR-2).
    pub fn update(&mut self, levels: &[f32], elapsed: Duration) {
        let fall = self.decay * elapsed.as_secs_f32();
        for (bar, &level) in self.frame.bands.iter_mut().zip(levels) {
            *bar = level.max(*bar - fall).max(FLOOR_DB);
        }
        let peaks = self.frame.peaks.iter_mut().zip(&mut self.held);
        for ((peak, held), &bar) in peaks.zip(&self.frame.bands) {
            if bar >= *peak {
                *peak = bar;
                *held = Duration::ZERO;
            } else {
                *held += elapsed;
                // Only the part of this step that lies after the hold.
                let falling = held.saturating_sub(PEAK_HOLD).min(elapsed);
                *peak = (*peak - self.decay * falling.as_secs_f32()).max(bar);
            }
        }
    }

    pub fn frame(&self) -> &Frame {
        &self.frame
    }

    pub fn at_floor(&self) -> bool {
        let Frame { bands, peaks } = &self.frame;
        bands.iter().chain(peaks).all(|&db| db <= FLOOR_DB)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BANDS: usize = 32;

    fn motion(peak_hold: bool) -> Motion {
        Motion::new(&Config {
            bands: BANDS,
            decay: 40.0,
            peak_hold,
        })
    }

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    /// Bar and peak `total` after a sound at −10 dB stopped, in steps of `step`.
    fn after(total: u64, step: u64) -> (f32, f32) {
        let mut m = motion(true);
        m.update(&[-10.0; BANDS], ms(step));
        for _ in 0..total / step {
            m.update(&[FLOOR_DB; BANDS], ms(step));
        }
        (m.frame().bands[0], m.frame().peaks[0])
    }

    #[test]
    fn a_rise_is_shown_at_once() {
        let mut m = motion(true);
        m.update(&[-10.0; BANDS], Duration::ZERO);
        assert_eq!(m.frame().bands, [-10.0; BANDS]);
        assert_eq!(m.frame().peaks, [-10.0; BANDS]);
    }

    #[test]
    fn falls_do_not_depend_on_the_frame_time() {
        for step in [4, 10, 16, 20, 50, 100, 400] {
            // 800 ms at 40 dB/s; the peak still holds.
            let (bar, peak) = after(800, step);
            assert!((bar + 42.0).abs() < 0.01, "{step} ms: {bar}");
            assert_eq!(peak, -10.0, "{step} ms");
            // 600 ms after the hold.
            let (bar, peak) = after(1600, step);
            assert!((bar + 74.0).abs() < 0.01, "{step} ms: {bar}");
            assert!((peak + 34.0).abs() < 0.01, "{step} ms: {peak}");
        }
    }

    #[test]
    fn a_bar_falls_no_further_than_the_sound() {
        let mut m = motion(true);
        m.update(&[-10.0; BANDS], ms(16));
        m.update(&[-12.0; BANDS], ms(500));
        assert_eq!(m.frame().bands, [-12.0; BANDS]);
        m.update(&[-12.0; BANDS], ms(5000));
        assert_eq!(m.frame().peaks, [-12.0; BANDS]);
    }

    #[test]
    fn a_louder_sound_restarts_the_hold() {
        let mut m = motion(true);
        m.update(&[-20.0; BANDS], ms(16));
        m.update(&[FLOOR_DB; BANDS], ms(900));
        m.update(&[-10.0; BANDS], ms(16));
        m.update(&[FLOOR_DB; BANDS], ms(900));
        assert_eq!(m.frame().peaks, [-10.0; BANDS]);
    }

    #[test]
    fn at_the_floor_only_when_the_peaks_are_too() {
        let mut m = motion(true);
        assert!(m.at_floor());
        m.update(&[-80.0; BANDS], ms(16));
        m.update(&[FLOOR_DB; BANDS], ms(500));
        assert_eq!(m.frame().bands, [FLOOR_DB; BANDS]);
        assert!(!m.at_floor());
        m.update(&[FLOOR_DB; BANDS], ms(1000));
        assert!(m.at_floor());
    }

    #[test]
    fn without_peak_hold_there_are_no_peaks() {
        let mut m = motion(false);
        m.update(&[-80.0; BANDS], ms(16));
        assert!(m.frame().peaks.is_empty());
        m.update(&[FLOOR_DB; BANDS], ms(500));
        assert!(m.at_floor());
    }
}
