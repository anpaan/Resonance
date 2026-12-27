//! Playback position rules (ADR-003). Pure: the caller passes the time in.

/// After a resume, players repeat a stale position for this long.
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
            duration_ms: (end > start).then_some((end - start) / TICKS_PER_MS),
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
    resumed_ms: Option<i64>,
    /// Backward jumps are suspect for [`SETTLE_MS`] from here: the last resume, unless the
    /// track changed since.
    settling_from_ms: Option<i64>,
    /// No reading has arrived since the track changed.
    new_track: bool,
    /// The track has not started to play yet, so the position stands still.
    held: bool,
}

impl Timeline {
    /// `hold` is for players that announce a track before it plays: the position stays at the
    /// start until the player's own position moves forward.
    pub fn track_changed(&mut self, hold: bool, now_ms: i64) {
        self.settling_from_ms = None;
        self.new_track = true;
        self.held = hold;
        if hold {
            self.current = Some(Position {
                position_ms: 0,
                at_ms: now_ms,
            });
        }
    }

    /// Whether the position moves on from the one [`update`](Self::update) returned.
    pub fn moving(&self) -> bool {
        self.playing && !self.held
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
            if !self.held {
                let position_ms = extrapolate(current, self.playing, now_ms);
                current = Position {
                    position_ms: position_ms.min(reading.duration_ms.unwrap_or(i64::MAX)),
                    at_ms: now_ms,
                };
            }
            self.playing = playing;
            if playing {
                self.resumed_ms = Some(now_ms);
                self.settling_from_ms = Some(now_ms);
            }
        }

        let id = (reading.position_ms, reading.updated_ms);
        if self.current.is_some() && self.seen != Some(id) {
            let mut at_ms = reading.updated_ms.unwrap_or(now_ms).min(now_ms);
            if let (true, Some(resumed_ms)) = (playing, self.resumed_ms) {
                at_ms = at_ms.max(resumed_ms);
            }
            let back_ms = extrapolate(current, self.moving(), at_ms) - reading.position_ms;
            let accept = if self.new_track {
                // While held this can still be the old track's, so it never ends the hold.
                true
            } else if self.held {
                self.held = back_ms >= 0;
                back_ms != 0
            } else {
                let settling = self
                    .settling_from_ms
                    .is_some_and(|t| now_ms - t <= SETTLE_MS);
                !(playing && settling && (1..MIN_SEEK_MS).contains(&back_ms))
            };
            if accept {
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
fn extrapolate(from: Position, moving: bool, at_ms: i64) -> i64 {
    if moving {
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
    fn holds_a_repeated_start_until_it_moves_forward() {
        let mut t = playing();
        t.track_changed(true, T0 + 500);
        // Still the old track's timeline, already seen.
        assert_eq!(t.update(reading(60_000, 0), true, T0 + 500), at(0, 500));
        assert!(!t.moving());
        assert_eq!(t.update(reading(0, 600), true, T0 + 600), at(0, 600));
        assert_eq!(t.update(reading(0, 1_600), true, T0 + 1_600), at(0, 600));
        assert_eq!(t.update(reading(0, 3_100), true, T0 + 3_100), at(0, 600));
        assert!(!t.moving());
        assert_eq!(
            t.update(reading(1_000, 4_000), true, T0 + 4_000),
            at(1_000, 4_000)
        );
        assert!(t.moving());
        // Back to normal: readings count as published.
        assert_eq!(
            t.update(reading(1_000, 4_300), true, T0 + 4_300),
            at(1_000, 4_300)
        );
        assert!(t.moving());
    }

    #[test]
    fn a_late_reading_of_the_old_track_does_not_end_the_hold() {
        let mut t = playing();
        t.track_changed(true, T0 + 900);
        t.update(reading(60_000, 0), true, T0 + 900);
        assert_eq!(
            t.update(reading(61_000, 1_000), true, T0 + 1_000),
            at(61_000, 1_000)
        );
        assert!(!t.moving());
        assert_eq!(t.update(reading(0, 1_100), true, T0 + 1_100), at(0, 1_100));
        assert!(!t.moving());
        t.update(reading(1_000, 3_000), true, T0 + 3_000);
        assert!(t.moving());
    }

    #[test]
    fn pause_and_resume_do_not_end_the_hold() {
        let mut t = playing();
        t.track_changed(true, T0 + 100);
        t.update(reading(0, 200), true, T0 + 200);
        assert_eq!(t.update(reading(0, 200), false, T0 + 1_000), at(0, 200));
        assert_eq!(t.update(reading(0, 1_100), false, T0 + 1_100), at(0, 200));
        assert_eq!(t.update(reading(0, 1_100), true, T0 + 9_000), at(0, 200));
        assert_eq!(t.update(reading(0, 9_500), true, T0 + 9_500), at(0, 200));
        assert!(!t.moving());
        assert_eq!(
            t.update(reading(1_000, 10_000), true, T0 + 10_000),
            at(1_000, 10_000)
        );
        assert!(t.moving());
    }

    #[test]
    fn other_players_keep_moving_after_one_reading() {
        let mut t = Timeline::default();
        t.update(reading(2_000, 0), true, T0);
        t.track_changed(false, T0 + 100);
        t.update(reading(2_000, 0), true, T0 + 100);
        assert!(t.moving());
        assert_eq!(t.update(reading(0, 200), true, T0 + 200), at(0, 200));
        assert_eq!(t.update(reading(0, 200), true, T0 + 5_000), at(0, 200));
        assert!(t.moving());
        // No settle rule after a track change: a small step back counts at once.
        let mut t = playing();
        t.track_changed(false, T0 + 100);
        t.update(reading(0, 200), true, T0 + 200);
        assert_eq!(t.update(reading(0, 1_200), true, T0 + 1_200), at(0, 1_200));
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
