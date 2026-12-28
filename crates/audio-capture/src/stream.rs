//! Loopback of the default output device: the stream, the newest samples, and opening the
//! stream again when it ends.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, SampleFormat, SizedSample};

use crate::spectrum::fft_size;
use crate::{lock, FLOOR_DB};

/// WASAPI delivers a packet every ~10 ms while something plays. In silence it stops doing so
/// instead of sending zeros.
const SILENCE_AFTER: Duration = Duration::from_millis(50);
const FIRST_RETRY: Duration = Duration::from_millis(100);
const LAST_RETRY: Duration = Duration::from_secs(2);

/// Wakes the worker thread while it waits in silence.
#[derive(Clone)]
pub(crate) struct Waker {
    thread: Thread,
    waiting: Arc<AtomicBool>,
}

impl Waker {
    pub fn for_this_thread() -> Self {
        Self {
            thread: thread::current(),
            waiting: Arc::default(),
        }
    }

    /// Waits until there is sound, the stream ends or the time is up. May return early.
    pub fn wait_for_sound(&self, timeout: Duration) {
        self.waiting.store(true, Ordering::Release);
        thread::park_timeout(timeout);
        self.waiting.store(false, Ordering::Release);
    }

    fn sound(&self) {
        if self.waiting.load(Ordering::Acquire) {
            self.thread.unpark();
        }
    }
}

/// The newest mono samples, and when they arrived.
struct Ring {
    buf: Vec<f32>,
    pos: usize,
    last_packet: Option<Instant>,
    /// Age of the newest sample when its packet arrived.
    age_on_arrival: Duration,
}

impl Ring {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len],
            pos: 0,
            last_packet: None,
            age_on_arrival: Duration::ZERO,
        }
    }

    fn is_live(&self, now: Instant) -> bool {
        self.last_packet
            .is_some_and(|t| now.saturating_duration_since(t) <= SILENCE_AFTER)
    }

    /// Adds a packet, mixed down to mono, and returns its highest absolute sample. After a
    /// silence the samples from before it are wiped: they are older than they look.
    fn push<T>(&mut self, now: Instant, age: Duration, data: &[T], channels: usize) -> f32
    where
        T: SizedSample,
        f32: FromSample<T>,
    {
        if !self.is_live(now) {
            self.buf.fill(0.0);
        }
        let mut highest = 0.0f32;
        for frame in data.chunks_exact(channels) {
            let sum: f32 = frame.iter().map(|&s| s.to_sample::<f32>()).sum();
            let sample = sum / channels as f32;
            highest = highest.max(sample.abs());
            self.buf[self.pos] = sample;
            self.pos = (self.pos + 1) % self.buf.len();
        }
        self.last_packet = Some(now);
        self.age_on_arrival = age;
        highest
    }

    /// Copies the samples to `out`, oldest first, and returns the age of the newest one.
    /// `None` in silence.
    fn read(&self, now: Instant, out: &mut Vec<f32>) -> Option<Duration> {
        let arrived = self.last_packet.filter(|_| self.is_live(now))?;
        let (newer, older) = self.buf.split_at(self.pos);
        out.clear();
        out.extend_from_slice(older);
        out.extend_from_slice(newer);
        Some(self.age_on_arrival + now.saturating_duration_since(arrived))
    }
}

/// How long to wait before the next try.
struct Backoff {
    next: Duration,
}

impl Backoff {
    fn new() -> Self {
        Self { next: FIRST_RETRY }
    }

    /// `lived` is how long the stream worked, zero if it did not open. Only one that lasted
    /// starts the times over, so a stream that ends at once is not reopened ten times a second.
    fn after(&mut self, lived: Duration) -> Duration {
        if lived >= LAST_RETRY {
            self.next = FIRST_RETRY;
        }
        let wait = self.next;
        self.next = (wait * 2).min(LAST_RETRY);
        wait
    }
}

/// Errors after which cpal keeps the stream running. `Xrun` is routine: loopback reports a gap
/// whenever playback resumes.
fn is_warning(kind: ErrorKind) -> bool {
    matches!(
        kind,
        ErrorKind::Xrun | ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied
    )
}

#[derive(Debug, thiserror::Error)]
enum OpenError {
    #[error("there is no output device")]
    NoDevice,
    #[error("the output device changed while the stream was opened")]
    Changed,
    #[error("unsupported sample format {0:?}")]
    Format(SampleFormat),
    #[error(transparent)]
    Cpal(#[from] cpal::Error),
}

struct OpenStream {
    // Dropping it waits for cpal's thread, so no callback runs afterwards.
    _stream: cpal::Stream,
    ring: Arc<Mutex<Ring>>,
    failure: Arc<Mutex<Option<cpal::Error>>>,
    sample_rate: u32,
    since: Instant,
}

impl OpenStream {
    fn open(waker: &Waker) -> Result<Self, OpenError> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or(OpenError::NoDevice)?;
        let id = device.id()?;
        let supported = device.default_output_config()?;
        let format = supported.sample_format();
        let config = supported.config();
        let sample_rate = config.sample_rate;
        let channels = config.channels;

        let ring = Arc::new(Mutex::new(Ring::new(fft_size(sample_rate))));
        let failure = Arc::new(Mutex::new(None));
        let build = match format {
            SampleFormat::F32 => build::<f32>,
            SampleFormat::I16 => build::<i16>,
            SampleFormat::I32 => build::<i32>,
            other => return Err(OpenError::Format(other)),
        };
        let stream = build(
            &device,
            config,
            ring.clone(),
            failure.clone(),
            waker.clone(),
        )?;
        stream.play()?;
        // cpal reports a new default device only from here on. One that came in between would
        // leave us listening to the old device.
        if device.id()? != id {
            return Err(OpenError::Changed);
        }
        log::info!("listening: {sample_rate} Hz, {channels} channels, {format:?}");
        Ok(Self {
            _stream: stream,
            ring,
            failure,
            sample_rate,
            since: Instant::now(),
        })
    }
}

fn build<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    ring: Arc<Mutex<Ring>>,
    failure: Arc<Mutex<Option<cpal::Error>>>,
    waker: Waker,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels.max(1));
    let rate = f64::from(config.sample_rate);
    let audible = 10f32.powf(FLOOR_DB / 20.0);
    let on_failure = waker.clone();
    // An input stream on an output device is how cpal spells WASAPI loopback.
    device.build_input_stream(
        config,
        // On the audio thread: no allocation, no logging. The worker holds the lock only to
        // copy the ring.
        move |data: &[T], info: &cpal::InputCallbackInfo| {
            let times = info.timestamp();
            // `capture` is the time of the first sample in the packet.
            let since_first = times.callback.duration_since(times.capture);
            let packet = Duration::from_secs_f64((data.len() / channels) as f64 / rate);
            let age = since_first.saturating_sub(packet);
            let highest = lock(&ring).push(Instant::now(), age, data, channels);
            if highest > audible {
                waker.sound();
            }
        },
        move |error: cpal::Error| {
            if !is_warning(error.kind()) {
                lock(&failure).get_or_insert(error);
                on_failure.sound();
            }
        },
        None,
    )
}

/// The stream on the current default output device, opened again whenever it ends.
pub(crate) struct Source {
    waker: Waker,
    stream: Option<OpenStream>,
    backoff: Backoff,
    retry_at: Instant,
    /// The failure is in the log already.
    reported: bool,
    opened: u32,
}

impl Source {
    pub fn new(waker: Waker) -> Self {
        Self {
            waker,
            stream: None,
            backoff: Backoff::new(),
            retry_at: Instant::now(),
            reported: false,
            opened: 0,
        }
    }

    /// Drops a stream that has ended, and opens a new one when it is time to.
    pub fn keep_open(&mut self) {
        let failure = self.stream.as_ref().and_then(|s| lock(&s.failure).take());
        if let Some(error) = failure {
            let lived = self
                .stream
                .take()
                .map_or(Duration::ZERO, |s| s.since.elapsed());
            self.wait_after(lived, &error);
        }
        if self.stream.is_none() && Instant::now() >= self.retry_at {
            match OpenStream::open(&self.waker) {
                Ok(stream) => {
                    self.stream = Some(stream);
                    self.opened += 1;
                    self.reported = false;
                }
                Err(error) => self.wait_after(Duration::ZERO, &error),
            }
        }
    }

    fn wait_after(&mut self, lived: Duration, error: &dyn std::error::Error) {
        if !self.reported {
            log::warn!("not listening, will keep trying: {error}");
            self.reported = true;
        }
        self.retry_at = Instant::now() + self.backoff.after(lived);
    }

    /// See [`Ring::read`].
    pub fn read(&self, now: Instant, out: &mut Vec<f32>) -> Option<Duration> {
        lock(&self.stream.as_ref()?.ring).read(now, out)
    }

    pub fn sample_rate(&self) -> Option<u32> {
        self.stream.as_ref().map(|s| s.sample_rate)
    }

    /// When [`keep_open`](Self::keep_open) will try again; `None` while there is a stream.
    pub fn retry_at(&self) -> Option<Instant> {
        self.stream.is_none().then_some(self.retry_at)
    }

    pub fn rebuilds(&self) -> u32 {
        self.opened.saturating_sub(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[test]
    fn ring_keeps_the_newest_samples_in_order() {
        let t = Instant::now();
        let mut ring = Ring::new(4);
        let mut out = Vec::new();
        ring.push(t, ms(3), &[0.1f32, 0.2, 0.3], 1);
        ring.push(t + ms(10), ms(2), &[0.4f32, 0.5, 0.6], 1);
        assert_eq!(ring.read(t + ms(15), &mut out), Some(ms(7)));
        assert_eq!(out, [0.3, 0.4, 0.5, 0.6]);
    }

    #[test]
    fn no_packet_for_50_ms_is_silence() {
        let t = Instant::now();
        let mut ring = Ring::new(4);
        let mut out = Vec::new();
        assert_eq!(ring.read(t, &mut out), None);
        ring.push(t, ms(0), &[0.1f32; 4], 1);
        assert!(ring.read(t + ms(50), &mut out).is_some());
        assert!(ring.read(t + ms(51), &mut out).is_none());
        // Old samples do not come back with the next packet.
        ring.push(t + ms(300), ms(0), &[0.2f32], 1);
        assert!(ring.read(t + ms(300), &mut out).is_some());
        assert_eq!(out, [0.0, 0.0, 0.0, 0.2]);
    }

    #[test]
    fn every_format_and_channel_count_becomes_mono() {
        let t = Instant::now();
        let mut out = Vec::new();
        let mut ring = Ring::new(2);
        assert_eq!(
            ring.push(t, ms(0), &[i16::MIN, 0, i16::MIN, i16::MIN], 2),
            1.0
        );
        ring.read(t, &mut out);
        assert_eq!(out, [-0.5, -1.0]);
        ring.push(t, ms(0), &[i32::MIN / 2, i32::MIN], 1);
        ring.read(t, &mut out);
        assert_eq!(out, [-0.5, -1.0]);
        let surround = [0.6f32, 0.0, 0.0, 0.0, 0.0, 0.0];
        assert!((ring.push(t, ms(0), &surround, 6) - 0.1).abs() < 1e-6);
    }

    #[test]
    fn waits_between_tries_grow_to_two_seconds() {
        let mut backoff = Backoff::new();
        let waits: Vec<_> = (0..7)
            .map(|_| backoff.after(Duration::ZERO).as_millis())
            .collect();
        assert_eq!(waits, [100, 200, 400, 800, 1600, 2000, 2000]);
        // A stream that ended at once does not start them over; one that worked does.
        assert_eq!(backoff.after(ms(500)), ms(2000));
        assert_eq!(backoff.after(ms(60_000)), ms(100));
        assert_eq!(backoff.after(Duration::ZERO), ms(200));
    }

    #[test]
    fn warnings_do_not_end_the_stream() {
        assert!(is_warning(ErrorKind::Xrun));
        for kind in [
            ErrorKind::StreamInvalidated,
            ErrorKind::DeviceNotAvailable,
            ErrorKind::BackendError,
        ] {
            assert!(!is_warning(kind));
        }
    }

    #[test]
    fn sound_ends_the_wait() {
        let waker = Waker::for_this_thread();
        let from_audio = waker.clone();
        let audio = thread::spawn(move || {
            while !from_audio.waiting.load(Ordering::Acquire) {
                thread::yield_now();
            }
            from_audio.sound();
        });
        let start = Instant::now();
        waker.wait_for_sound(Duration::from_secs(10));
        assert!(start.elapsed() < Duration::from_secs(5));
        audio.join().unwrap();
    }
}
