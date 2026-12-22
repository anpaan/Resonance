//! Playback position rules (ADR-003). Pure: the caller passes the time in.

/// After a track change or resume, players repeat a stale position for this long.
const SETTLE_MS: i64 = 2_000;
/// Backward jumps at least this large are real seeks, even while settling.
const MIN_SEEK_MS: i64 = 3_000;

const TICKS_PER_MS: i64 = 10_000;
/// 1601-01-01 to 1970-01-01, in ms.
const UNIX_EPOCH_MS: i64 = 11_644_473_600_000;

/// One timeline as the player published it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Reading {
    pub position_ms: i64,
    pub duration_ms: Option<i64>,
    /// Unix ms; `None` if the player never set it.
    pub updated_ms: Option<i64>,
}

impl Reading {
    /// Takes WinRT values: 100 ns ticks, and `updated` counted from 1601.
    pub fn from_ticks(start: i64, end: i64, position: i64, updated: i64) -> Self {
        Self {
            position_ms: ((position - start) / TICKS_PER_MS).max(0),
            duration_ms: (end > start).then(|| (end - start) / TICKS_PER_MS),
            updated_ms: (updated > 0).then(|| updated / TICKS_PER_MS - UNIX_EPOCH_MS),
        }
    }
}

/// `position_ms` was the position at Unix time `at_ms`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Position {
    pub position_ms: i64,
    pub at_ms: i64,
}

/// Turns the player's readings into a position that is safe to extrapolate.
#[derive(Debug, Default)]
pub(crate) struct Timeline {
    current: Option<Position>,
    playing: bool,
    /// Position and time of the last reading, to skip it when it is read again.
    seen: Option<(i64, Option<i64>)>,
    /// Last track change or resume.
    started_ms: Option<i64>,
    resumed_ms: Option<i64>,
    /// No reading has arrived since the track changed, so `current` is the old track's.
    new_track: bool,
}

impl Timeline {
    pub fn track_changed(&mut self, now_ms: i64) {
        self.started_ms = Some(now_ms);
        self.new_track = true;
    }

    pub fn update(&mut self, reading: Reading, playing: bool, now_ms: i64) -> Position {
        let mut current = match self.current {
            Some(current) => current,
            None => {
                self.playing = playing;
                Position {
                    position_ms: reading.position_ms,
                    at_ms: reading.updated_ms.unwrap_or(now_ms).min(now_ms),
                }
            }
        };

        if playing != self.playing {
            // The player may not publish a new position here. Freeze ours on pause, and on
            // resume count from now instead of from the time of the pause.
            let position_ms = extrapolate(current, self.playing, now_ms);
            current = Position {
                position_ms: position_ms.min(reading.duration_ms.unwrap_or(i64::MAX)),
                at_ms: now_ms,
            };
            self.playing = playing;
            if playing {
                self.started_ms = Some(now_ms);
                self.resumed_ms = Some(now_ms);
            }
        }

        let id = (reading.position_ms, reading.updated_ms);
        if self.current.is_some() && self.seen != Some(id) {
            let mut at_ms = reading.updated_ms.unwrap_or(now_ms).min(now_ms);
            if let (true, Some(resumed_ms)) = (playing, self.resumed_ms) {
                at_ms = at_ms.max(resumed_ms);
            }
            let back_ms = extrapolate(current, playing, at_ms) - reading.position_ms;
            let settling = self.started_ms.is_some_and(|t| now_ms - t <= SETTLE_MS);
            let stale =
                playing && settling && !self.new_track && (1..MIN_SEEK_MS).contains(&back_ms);
            if !stale {
                current = Position {
                    position_ms: reading.position_ms,
                    at_ms,
                };
            }
            self.new_track = false;
        }
        self.seen = Some(id);
        self.current = Some(current);
        current
    }
}

fn extrapolate(from: Position, playing: bool, at_ms: i64) -> i64 {
    if playing {
        (from.position_ms + at_ms - from.at_ms).max(0)
    } else {
        from.position_ms
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Any Unix time; tests count from here.
    const T0: i64 = 1_800_000_000_000;

    fn reading(position_ms: i64, updated: i64) -> Reading {
        Reading {
            position_ms,
            duration_ms: Some(200_000),
            updated_ms: Some(T0 + updated),
        }
    }

    fn at(position_ms: i64, at: i64) -> Position {
        Position {
            position_ms,
            at_ms: T0 + at,
        }
    }

    /// Playing at 60 s, attached at T0.
    fn playing() -> Timeline {
        let mut t = Timeline::default();
        assert_eq!(t.update(reading(60_000, 0), true, T0), at(60_000, 0));
        t
    }

    #[test]
    fn follows_normal_updates() {
        let mut t = playing();
        assert_eq!(
            t.update(reading(61_000, 1_000), true, T0 + 1_010),
            at(61_000, 1_000)
        );
        // Whole-second positions may be slightly behind; outside the settle time they count.
        assert_eq!(
            t.update(reading(61_000, 2_000), true, T0 + 2_010),
            at(61_000, 2_000)
        );
    }

    #[test]
    fn ignores_stale_position_after_track_start() {
        let mut t = playing();
        t.track_changed(T0 + 500);
        // Still the old track's timeline.
        assert_eq!(t.update(reading(60_000, 0), true, T0 + 500), at(60_000, 0));
        assert_eq!(t.update(reading(0, 600), true, T0 + 600), at(0, 600));
        assert_eq!(t.update(reading(0, 1_600), true, T0 + 1_600), at(0, 600));
        assert_eq!(
            t.update(reading(2_000, 2_600), true, T0 + 2_600),
            at(2_000, 2_600)
        );
    }

    #[test]
    fn accepts_a_new_track_that_starts_slightly_behind_the_old_one() {
        let mut t = Timeline::default();
        t.update(reading(2_000, 0), true, T0);
        t.track_changed(T0 + 100);
        t.update(reading(2_000, 0), true, T0 + 100);
        assert_eq!(t.update(reading(0, 200), true, T0 + 200), at(0, 200));
    }

    #[test]
    fn ignores_stale_position_after_resume() {
        let mut t = Timeline::default();
        t.update(reading(4_000, 0), false, T0);
        // Resumed a minute later: count from now, not from the old timestamp.
        assert_eq!(
            t.update(reading(4_000, 0), true, T0 + 60_000),
            at(4_000, 60_000)
        );
        assert_eq!(
            t.update(reading(4_000, 61_000), true, T0 + 61_000),
            at(4_000, 60_000)
        );
        assert_eq!(
            t.update(reading(6_000, 62_500), true, T0 + 62_500),
            at(6_000, 62_500)
        );
    }

    #[test]
    fn freezes_position_on_pause() {
        let mut t = playing();
        assert_eq!(
            t.update(reading(60_000, 0), false, T0 + 700),
            at(60_700, 700)
        );
        // The player's own paused position wins when it arrives.
        assert_eq!(
            t.update(reading(60_000, 800), false, T0 + 800),
            at(60_000, 800)
        );
    }

    #[test]
    fn accepts_real_seeks() {
        // Small and large backward seeks in steady playback.
        let mut t = playing();
        assert_eq!(
            t.update(reading(59_000, 1_000), true, T0 + 1_000),
            at(59_000, 1_000)
        );
        assert_eq!(
            t.update(reading(10_000, 2_000), true, T0 + 2_000),
            at(10_000, 2_000)
        );
        // Large backward seek and any forward seek just after a resume.
        t.update(reading(10_000, 2_000), false, T0 + 2_000);
        t.update(reading(10_000, 2_000), true, T0 + 3_000);
        assert_eq!(
            t.update(reading(5_000, 3_500), true, T0 + 3_500),
            at(5_000, 3_500)
        );
        assert_eq!(
            t.update(reading(7_000, 4_000), true, T0 + 4_000),
            at(7_000, 4_000)
        );
        // Any seek while paused.
        t.update(reading(7_000, 4_000), false, T0 + 4_000);
        assert_eq!(
            t.update(reading(6_000, 4_500), false, T0 + 4_500),
            at(6_000, 4_500)
        );
    }

    #[test]
    fn reads_ticks() {
        let second = 1_000 * TICKS_PER_MS;
        let updated = (T0 + UNIX_EPOCH_MS) * TICKS_PER_MS;
        assert_eq!(
            Reading::from_ticks(0, 200 * second, 60 * second, updated),
            reading(60_000, 0)
        );
        assert_eq!(
            Reading::from_ticks(10 * second, 30 * second, 15 * second, updated),
            Reading {
                position_ms: 5_000,
                duration_ms: Some(20_000),
                updated_ms: Some(T0),
            }
        );
    }

    #[test]
    fn zero_end_means_unknown_duration() {
        assert_eq!(
            Reading::from_ticks(0, 0, 0, 0),
            Reading {
                position_ms: 0,
                duration_ms: None,
                updated_ms: None,
            }
        );
    }
}
