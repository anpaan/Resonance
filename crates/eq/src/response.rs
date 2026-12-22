//! Frequency response of the filters (FR-22) and the preamp derived from it (FR-21).
//!
//! RBJ cookbook biquads. The functions expect filters that pass [`Filter::check`].

use std::f64::consts::TAU;

use serde::Serialize;

use crate::{EqProfile, Filter, FilterKind};

/// Sample rate the response is computed for.
pub const SAMPLE_RATE_HZ: f64 = 48_000.0;
/// First and last frequency of the curve.
pub const CURVE_MIN_HZ: f64 = 20.0;
pub const CURVE_MAX_HZ: f64 = 20_000.0;
/// Default number of points of the curve.
pub const CURVE_POINTS: usize = 512;

/// Range searched for the highest gain: wider than the curve, up to half the sample rate.
const SEARCH_MIN_HZ: f64 = 1.0;
const SEARCH_MAX_HZ: f64 = SAMPLE_RATE_HZ / 2.0;
const SEARCH_POINTS: usize = 512;
/// Steps that narrow down each peak; 30 leave 5 millionths of the starting interval.
const REFINE_STEPS: usize = 30;

/// Computation noise, in 0.1 dB steps, that must not push the auto preamp to the next step.
const ROUNDING_NOISE: f64 = 1e-6;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct CurvePoint {
    pub freq: f64,
    pub gain_db: f64,
}

/// Biquad coefficients, not normalised by `a0`.
struct Biquad {
    b: [f64; 3],
    a: [f64; 3],
}

impl Biquad {
    fn new(filter: &Filter) -> Self {
        let (sin, cos) = (TAU * filter.fc / SAMPLE_RATE_HZ).sin_cos();
        let alpha = sin / (2.0 * filter.q);
        let pass_a = [1.0 + alpha, -2.0 * cos, 1.0 - alpha];
        match filter.kind {
            FilterKind::Pk => {
                let amp = amplitude(filter.gain_db);
                Self {
                    b: [1.0 + alpha * amp, -2.0 * cos, 1.0 - alpha * amp],
                    a: [1.0 + alpha / amp, -2.0 * cos, 1.0 - alpha / amp],
                }
            }
            FilterKind::Lsc => Self::shelf(filter.gain_db, cos, alpha, 1.0),
            FilterKind::Hsc => Self::shelf(filter.gain_db, cos, alpha, -1.0),
            FilterKind::Lp => Self {
                b: [(1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0],
                a: pass_a,
            },
            FilterKind::Hp => Self {
                b: [(1.0 + cos) / 2.0, -(1.0 + cos), (1.0 + cos) / 2.0],
                a: pass_a,
            },
        }
    }

    /// `side` is 1 for a low shelf and -1 for a high shelf; the formulas differ only in signs.
    fn shelf(gain_db: f64, cos: f64, alpha: f64, side: f64) -> Self {
        let amp = amplitude(gain_db);
        let (plus, minus) = (amp + 1.0, amp - 1.0);
        let c = side * cos;
        let slope = 2.0 * amp.sqrt() * alpha;
        Self {
            b: [
                amp * (plus - minus * c + slope),
                side * 2.0 * amp * (minus - plus * c),
                amp * (plus - minus * c - slope),
            ],
            a: [
                plus + minus * c + slope,
                side * -2.0 * (minus + plus * c),
                plus + minus * c - slope,
            ],
        }
    }

    fn gain_db(&self, freq: f64) -> f64 {
        let (sin, cos) = (TAU * freq / SAMPLE_RATE_HZ).sin_cos();
        // |c0 + c1·z⁻¹ + c2·z⁻²|, turned by z, which does not change the magnitude.
        let magnitude = |[c0, c1, c2]: [f64; 3]| (c1 + (c0 + c2) * cos).hypot((c0 - c2) * sin);
        20.0 * (magnitude(self.b) / magnitude(self.a)).log10()
    }
}

fn amplitude(gain_db: f64) -> f64 {
    10f64.powf(gain_db / 40.0)
}

fn enabled_biquads(filters: &[Filter]) -> Vec<Biquad> {
    filters
        .iter()
        .filter(|f| f.enabled)
        .map(Biquad::new)
        .collect()
}

fn total_db(biquads: &[Biquad], freq: f64) -> f64 {
    biquads.iter().map(|b| b.gain_db(freq)).sum()
}

/// Gain of one filter at `freq`, whether it is enabled or not.
pub fn filter_gain_db(filter: &Filter, freq: f64) -> f64 {
    Biquad::new(filter).gain_db(freq)
}

/// Gain of all enabled filters together at `freq`, without the preamp.
pub fn total_gain_db(filters: &[Filter], freq: f64) -> f64 {
    total_db(&enabled_biquads(filters), freq)
}

/// `points` log-spaced points from 20 Hz to 20 kHz, both ends included, without the preamp.
pub fn curve(filters: &[Filter], points: usize) -> Vec<CurvePoint> {
    let biquads = enabled_biquads(filters);
    let last = points.saturating_sub(1);
    (0..points)
        .map(|i| {
            let freq = if i == 0 {
                CURVE_MIN_HZ
            } else if i == last {
                CURVE_MAX_HZ
            } else {
                CURVE_MIN_HZ * (CURVE_MAX_HZ / CURVE_MIN_HZ).powf(i as f64 / last as f64)
            };
            CurvePoint {
                freq,
                gain_db: total_db(&biquads, freq),
            }
        })
        .collect()
}

/// Highest gain of the enabled filters from 1 Hz to 24 kHz, 0 if it never goes above 0.
fn peak_gain_db(filters: &[Filter]) -> f64 {
    let biquads = enabled_biquads(filters);
    let range = SEARCH_MAX_HZ / SEARCH_MIN_HZ;
    let grid = (0..SEARCH_POINTS)
        .map(|i| SEARCH_MIN_HZ * range.powf(i as f64 / (SEARCH_POINTS - 1) as f64));
    // A narrow peak can fall between two grid points, so sample around the filters too.
    let around_filters = filters
        .iter()
        .filter(|f| f.enabled)
        .flat_map(|f| (-8..=8).map(move |k| f.fc * 2f64.powf(f64::from(k) / (4.0 * f.q))));
    let mut freqs: Vec<f64> = grid
        .chain(around_filters)
        .filter(|freq| (SEARCH_MIN_HZ..=SEARCH_MAX_HZ).contains(freq))
        .collect();
    freqs.sort_by(f64::total_cmp);
    let gains: Vec<f64> = freqs.iter().map(|&freq| total_db(&biquads, freq)).collect();

    let last = freqs.len() - 1;
    let mut peak = 0.0;
    for (i, &gain) in gains.iter().enumerate() {
        let (before, after) = (i.saturating_sub(1), (i + 1).min(last));
        if gain > 0.0 && gain >= gains[before] && gain >= gains[after] {
            let refined = refine_peak_db(&biquads, freqs[before], freqs[after]);
            peak = f64::max(peak, gain.max(refined));
        }
    }
    peak
}

/// Highest gain seen by a ternary search between two frequencies, on a log scale.
fn refine_peak_db(biquads: &[Biquad], from: f64, to: f64) -> f64 {
    let (mut low, mut high) = (from.ln(), to.ln());
    let mut best = f64::NEG_INFINITY;
    for _ in 0..REFINE_STEPS {
        let third = (high - low) / 3.0;
        let (left, right) = (low + third, high - third);
        let left_db = total_db(biquads, left.exp());
        let right_db = total_db(biquads, right.exp());
        best = best.max(left_db).max(right_db);
        if left_db < right_db {
            low = left;
        } else {
            high = right;
        }
    }
    best
}

/// The preamp that keeps the response at or below 0 dB: 0 or negative, in steps of 0.1 dB.
pub fn auto_preamp_db(filters: &[Filter]) -> f64 {
    let peak = peak_gain_db(filters);
    let steps = (peak * 10.0 - ROUNDING_NOISE).ceil().max(0.0);
    // `0.0 -` instead of a minus sign, so that no peak gives 0 and not -0.
    0.0 - steps / 10.0
}

/// The preamp in effect: automatic or the profile's own value.
pub fn effective_preamp_db(profile: &EqProfile) -> f64 {
    if profile.auto_preamp {
        auto_preamp_db(&profile.filters)
    } else {
        profile.preamp_db
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::FRAC_1_SQRT_2;

    use super::*;

    const FREQS: [f64; 6] = [50.0, 100.0, 500.0, 1000.0, 2000.0, 10000.0];

    fn filter(kind: FilterKind, fc: f64, gain_db: f64, q: f64) -> Filter {
        Filter {
            enabled: true,
            kind,
            fc,
            gain_db,
            q,
        }
    }

    fn assert_gains(filters: &[Filter], expected: [f64; 6]) {
        for (freq, want) in FREQS.into_iter().zip(expected) {
            let got = total_gain_db(filters, freq);
            assert!(
                (got - want).abs() <= 0.005,
                "{filters:?} at {freq} Hz: {got}, expected {want}"
            );
        }
    }

    #[test]
    fn matches_the_reference_table() {
        let pk = filter(FilterKind::Pk, 1000.0, 6.0, 1.41);
        let lsc = filter(FilterKind::Lsc, 105.0, 5.0, 0.7);
        let hsc = filter(FilterKind::Hsc, 10000.0, -4.0, 0.7);
        let lp = filter(FilterKind::Lp, 8000.0, 0.0, FRAC_1_SQRT_2);
        let hp = filter(FilterKind::Hp, 30.0, 0.0, FRAC_1_SQRT_2);
        assert_gains(&[pk], [0.008, 0.033, 1.137, 6.0, 1.128, 0.024]);
        assert_gains(&[lsc], [4.724, 2.732, 0.015, 0.002, 0.0, 0.0]);
        assert_gains(&[hsc], [0.0, 0.0, 0.0, -0.001, -0.006, -2.0]);
        assert_gains(&[lp], [0.0, 0.0, 0.0, -0.001, -0.012, -6.149]);
        assert_gains(&[hp], [-0.529, -0.035, 0.0, 0.0, 0.0, 0.0]);
        assert_gains(&[pk, lsc, hsc], [4.732, 2.765, 1.152, 6.001, 1.122, -1.976]);
    }

    #[test]
    fn gain_is_ignored_for_pass_filters() {
        for kind in [FilterKind::Lp, FilterKind::Hp] {
            let plain = filter(kind, 500.0, 0.0, 1.0);
            let with_gain = filter(kind, 500.0, 12.0, 1.0);
            assert_eq!(
                filter_gain_db(&plain, 400.0),
                filter_gain_db(&with_gain, 400.0)
            );
        }
    }

    #[test]
    fn disabled_filters_do_not_count() {
        let mut pk = filter(FilterKind::Pk, 1000.0, 6.0, 1.41);
        pk.enabled = false;
        assert_eq!(total_gain_db(&[pk], 1000.0), 0.0);
        assert_eq!(auto_preamp_db(&[pk]), 0.0);
        assert!((filter_gain_db(&pk, 1000.0) - 6.0).abs() < 1e-9);
    }

    #[test]
    fn curve_is_log_spaced_and_includes_both_ends() {
        let points = curve(&[], CURVE_POINTS);
        assert_eq!(points.len(), CURVE_POINTS);
        assert_eq!(points[0].freq, 20.0);
        assert_eq!(points[CURVE_POINTS - 1].freq, 20000.0);
        let ratio = points[1].freq / points[0].freq;
        for pair in points.windows(2) {
            assert!((pair[1].freq / pair[0].freq - ratio).abs() < 1e-9);
        }
        assert!(points.iter().all(|p| p.gain_db == 0.0));
        assert!(curve(&[], 0).is_empty());
        assert_eq!(curve(&[], 1).len(), 1);
    }

    #[test]
    fn auto_preamp_finds_a_narrow_peak_between_curve_points() {
        let points = curve(&[], CURVE_POINTS);
        let fc = (points[290].freq * points[291].freq).sqrt();
        let narrow = filter(FilterKind::Pk, fc, 9.0, 30.0);
        let curve_peak = curve(&[narrow], CURVE_POINTS)
            .iter()
            .map(|p| p.gain_db)
            .fold(0.0, f64::max);
        assert!(curve_peak < 8.9, "the curve alone sees {curve_peak}");
        assert_eq!(auto_preamp_db(&[narrow]), -9.0);
    }

    #[test]
    fn auto_preamp_sees_gain_below_the_curve() {
        let low = filter(FilterKind::Lsc, 20.0, 6.0, 0.7);
        assert_eq!(auto_preamp_db(&[low]), -6.0);
    }

    #[test]
    fn auto_preamp_matches_a_dense_scan() {
        let two_peaks = |q: f64, distance: f64| {
            let second = 1000.0 * 2f64.powf(distance / q);
            vec![
                filter(FilterKind::Pk, 1000.0, 9.0, q),
                filter(FilterKind::Pk, second, 9.0, q),
            ]
        };
        let mut cases = vec![vec![filter(FilterKind::Lsc, 1000.0, 6.0, 10.0)]];
        for q in [5.0, 50.0] {
            for distance in [0.1, 0.3, 0.6, 1.0, 1.5] {
                cases.push(two_peaks(q, distance));
            }
        }
        const POINTS: usize = 100_000;
        for filters in cases {
            let biquads = enabled_biquads(&filters);
            let peak = (0..=POINTS)
                .map(|i| total_db(&biquads, 24_000f64.powf(i as f64 / POINTS as f64)))
                .fold(0.0, f64::max);
            let rest = peak + auto_preamp_db(&filters);
            assert!((-0.11..=0.001).contains(&rest), "{filters:?}: {rest}");
        }
    }

    #[test]
    fn auto_preamp_rounds_away_from_zero() {
        let peak = |gain| auto_preamp_db(&[filter(FilterKind::Pk, 1000.0, gain, 1.41)]);
        assert_eq!(peak(6.0), -6.0);
        assert_eq!(peak(6.01), -6.1);
        assert_eq!(peak(6.09), -6.1);
        assert_eq!(peak(0.02), -0.1);
    }

    #[test]
    fn auto_preamp_is_zero_without_a_positive_gain() {
        for filters in [
            vec![],
            vec![filter(FilterKind::Pk, 1000.0, -6.0, 1.41)],
            vec![filter(FilterKind::Hp, 30.0, 0.0, FRAC_1_SQRT_2)],
        ] {
            let preamp = auto_preamp_db(&filters);
            assert_eq!(preamp, 0.0);
            assert!(preamp.is_sign_positive());
        }
    }

    #[test]
    fn effective_preamp_is_auto_or_manual() {
        let mut profile = EqProfile {
            id: "1".into(),
            name: "Test".into(),
            preamp_db: -2.5,
            auto_preamp: true,
            filters: vec![filter(FilterKind::Pk, 1000.0, 6.0, 1.41)],
        };
        assert_eq!(effective_preamp_db(&profile), -6.0);
        profile.auto_preamp = false;
        assert_eq!(effective_preamp_db(&profile), -2.5);
    }
}
