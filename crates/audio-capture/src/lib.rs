//! Listens to the system output and turns it into spectrum bars (FR-40, FR-43).
//!
//! [`Capture::start`] runs one worker thread that owns the audio stream; dropping the
//! [`Capture`] ends both.

mod motion;
mod spectrum;
mod stream;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use motion::Motion;
use spectrum::Spectrum;
use stream::{Source, Waker};

/// The lowest level there is, in dBFS. Silence is at the floor.
pub const FLOOR_DB: f32 = -90.0;
/// Time between two frames while there is something to show. Half a display frame at 60 Hz: a
/// sound waits 4 ms for the next frame on average, not 8 (NFR-2).
pub const FRAME_TIME: Duration = Duration::from_millis(8);
/// Time between two frames while everything is at the floor.
const IDLE_FRAME_TIME: Duration = Duration::from_millis(200);

#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    #[error("{0} bands are not supported, only 32, 64, 96 or 128")]
    Bands(usize),
    #[error("the decay must be more than 0 dB/s, not {0}")]
    Decay(f32),
    #[error("could not start the capture thread: {0}")]
    Thread(#[from] std::io::Error),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    /// 32, 64, 96 or 128.
    pub bands: usize,
    /// How fast bars and peaks fall, in dB per second.
    pub decay: f32,
    pub peak_hold: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            bands: 64,
            decay: 40.0,
            peak_hold: true,
        }
    }
}

impl Config {
    fn check(&self) -> Result<(), CaptureError> {
        if !matches!(self.bands, 32 | 64 | 96 | 128) {
            return Err(CaptureError::Bands(self.bands));
        }
        if !(self.decay.is_finite() && self.decay > 0.0) {
            return Err(CaptureError::Decay(self.decay));
        }
        Ok(())
    }
}

/// Levels in dBFS, lowest band first: a full-scale sine is 0, silence is [`FLOOR_DB`].
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub bands: Vec<f32>,
    /// One for each band; empty without `peak_hold`.
    pub peaks: Vec<f32>,
}

/// Lower and upper edge in Hz of band `i` out of `count`.
pub fn band_range(i: usize, count: usize) -> (f32, f32) {
    (spectrum::edge(i, count), spectrum::edge(i + 1, count))
}

/// How the capture is doing, for measurements.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Stats {
    /// `None` while there is no stream.
    pub sample_rate: Option<u32>,
    /// Age of the newest sample when the latest frame was computed; `None` in silence.
    pub sample_age: Option<Duration>,
    /// Time until a new sound reaches −6 dB through the window.
    pub onset: Duration,
    /// Streams opened after the first one.
    pub rebuilds: u32,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Listens to the default output device until dropped.
pub struct Capture {
    stop: Arc<AtomicBool>,
    stats: Arc<Mutex<Stats>>,
    thread: Option<JoinHandle<()>>,
}

impl Capture {
    /// Starts listening. Without a device the bars stay at the floor until there is one.
    ///
    /// `on_frame` runs on the worker thread, about 125 times a second, or 5 in silence. It must
    /// be quick, and must not drop the `Capture`: that waits for the same thread.
    pub fn start<F>(config: Config, on_frame: F) -> Result<Self, CaptureError>
    where
        F: FnMut(&Frame) + Send + 'static,
    {
        config.check()?;
        let stop = Arc::new(AtomicBool::new(false));
        let stats = Arc::new(Mutex::new(Stats::default()));
        let thread = thread::Builder::new().name("audio-capture".into()).spawn({
            let (stop, stats) = (stop.clone(), stats.clone());
            move || run(&config, &stop, &stats, on_frame)
        })?;
        Ok(Self {
            stop,
            stats,
            thread: Some(thread),
        })
    }

    pub fn stats(&self) -> Stats {
        *lock(&self.stats)
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            let _ = thread.join();
        }
    }
}

fn run(config: &Config, stop: &AtomicBool, stats: &Mutex<Stats>, mut on_frame: impl FnMut(&Frame)) {
    let waker = Waker::for_this_thread();
    let mut source = Source::new(waker.clone());
    let mut spectrum = Spectrum::new(48_000, config.bands);
    let mut motion = Motion::new(config);
    let mut samples = Vec::new();
    let mut levels = vec![FLOOR_DB; config.bands];

    let mut last = Instant::now();
    let mut next = last;
    let mut was_idle = false;
    let mut idle_due = last;
    while !stop.load(Ordering::Acquire) {
        source.keep_open();
        if let Some(rate) = source.sample_rate() {
            if rate != spectrum.sample_rate() {
                spectrum = Spectrum::new(rate, config.bands);
            }
        }

        // After `keep_open`, which can take a while when it opens a stream.
        let now = Instant::now();
        let sample_age = source.read(now, &mut samples);
        if sample_age.is_some() {
            spectrum.analyse(&samples, &mut levels);
        } else {
            levels.fill(FLOOR_DB);
        }
        motion.update(&levels, now.duration_since(last));
        last = now;

        let idle = motion.at_floor();
        // The first idle frame goes out at once: it is the one that puts the bars on the floor.
        if !(idle && was_idle) || now >= idle_due {
            *lock(stats) = Stats {
                sample_rate: source.sample_rate(),
                sample_age,
                onset: spectrum.onset(),
                rebuilds: source.rebuilds(),
            };
            on_frame(motion.frame());
            idle_due = now + IDLE_FRAME_TIME;
        }
        was_idle = idle;

        if idle {
            let until = source.retry_at().map_or(idle_due, |t| t.min(idle_due));
            waker.wait_for_sound(until.saturating_duration_since(Instant::now()));
            next = Instant::now();
        } else {
            next += FRAME_TIME;
            // `sleep` is precise to about 1 ms on Windows, `park_timeout` only to about 16 ms.
            match next.checked_duration_since(Instant::now()) {
                Some(wait) => thread::sleep(wait),
                None => next = Instant::now(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{self, RecvTimeoutError};

    use super::*;

    #[test]
    fn config_is_checked() {
        for bands in [32, 64, 96, 128] {
            assert!(Config {
                bands,
                ..Config::default()
            }
            .check()
            .is_ok());
        }
        for bands in [0, 1, 63, 256] {
            let config = Config {
                bands,
                ..Config::default()
            };
            assert!(matches!(
                Capture::start(config, |_| ()),
                Err(CaptureError::Bands(b)) if b == bands
            ));
        }
        for decay in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            let config = Config {
                decay,
                ..Config::default()
            };
            assert!(matches!(config.check(), Err(CaptureError::Decay(_))));
        }
    }

    /// Runs with and without a sound device: frames come either way, and stop on drop.
    #[test]
    fn frames_come_until_the_capture_is_dropped() {
        for peak_hold in [true, false] {
            let (tx, rx) = mpsc::channel();
            let config = Config {
                peak_hold,
                ..Config::default()
            };
            let capture = Capture::start(config, move |frame| {
                let _ = tx.send(frame.clone());
            })
            .unwrap();
            for _ in 0..3 {
                let frame = rx.recv_timeout(Duration::from_secs(10)).unwrap();
                assert_eq!(frame.bands.len(), 64);
                assert_eq!(frame.peaks.len(), if peak_hold { 64 } else { 0 });
                assert!(frame.bands.iter().all(|&db| db >= FLOOR_DB));
            }
            drop(capture);
            // The closure, and `tx` in it, is gone: the thread has ended.
            while rx.try_recv().is_ok() {}
            assert_eq!(
                rx.recv_timeout(Duration::ZERO),
                Err(RecvTimeoutError::Disconnected)
            );
        }
    }

    #[test]
    fn capture_can_be_shared_between_threads() {
        fn check<T: Send + Sync>() {}
        check::<Capture>();
    }
}
