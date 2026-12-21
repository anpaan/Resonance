//! T-002 spike: WASAPI loopback of the default output -> FFT -> 32 log bands as ASCII bars.
//!
//! Usage: `loopback-fft-spike [--fft 4096|2048] [--log <file.csv>]`, quit with q / Esc / Ctrl+C.

use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, Sample, SampleFormat, SizedSample};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::{cursor, execute, queue, terminal};
use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};

const BANDS: usize = 32;
const F_MIN: f32 = 20.0;
const F_MAX: f32 = 20_000.0;
const FLOOR_DB: f32 = -90.0;
const TICK: Duration = Duration::from_millis(16);
/// WASAPI delivers a packet every ~10 ms while something plays. No packet for this long means
/// the engine is idle, not late.
const SILENCE_AFTER: Duration = Duration::from_millis(50);

// ---------------------------------------------------------------------------------------------
// Capture side
// ---------------------------------------------------------------------------------------------

/// The last N mono samples, plus when they arrived.
struct Ring {
    buf: Vec<f32>,
    pos: usize,
    last_data: Option<Instant>,
    /// Age of the newest sample at the moment the callback ran (device timestamp based).
    age_at_callback: Duration,
    packets: u64,
    packet_frames: usize,
    /// Errors after which cpal keeps the stream running, latest last.
    warnings: Vec<String>,
}

impl Ring {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len],
            pos: 0,
            last_data: None,
            age_at_callback: Duration::ZERO,
            packets: 0,
            packet_frames: 0,
            warnings: Vec::new(),
        }
    }

    fn push(&mut self, sample: f32) {
        self.buf[self.pos] = sample;
        self.pos = (self.pos + 1) % self.buf.len();
    }

    /// Copies the samples to `out`, oldest first. Returns false if no data is arriving, in which
    /// case the old samples are wiped: loopback goes quiet by stopping, not by sending zeros.
    fn snapshot(&mut self, now: Instant, out: &mut [f32]) -> bool {
        let live = self
            .last_data
            .is_some_and(|t| now.saturating_duration_since(t) <= SILENCE_AFTER);
        if !live {
            self.buf.fill(0.0);
        }
        let (newer, older) = self.buf.split_at(self.pos);
        out[..older.len()].copy_from_slice(older);
        out[older.len()..].copy_from_slice(newer);
        live
    }
}

fn build_stream<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    ring: Arc<Mutex<Ring>>,
    error: Arc<Mutex<Option<String>>>,
) -> Result<cpal::Stream>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels);
    let rate = config.sample_rate;
    let warn_ring = ring.clone();
    let stream = device.build_input_stream(
        config,
        move |data: &[T], info: &cpal::InputCallbackInfo| {
            let now = Instant::now();
            let frames = data.len() / channels;
            let ts = info.timestamp();
            // `capture` is the time of the first frame in the packet.
            let since_first = ts.callback.duration_since(ts.capture);
            let packet = Duration::from_secs_f64(frames as f64 / f64::from(rate));

            let mut ring = ring.lock().unwrap();
            for frame in data.chunks_exact(channels) {
                let sum: f32 = frame.iter().map(|&s| f32::from_sample(s)).sum();
                ring.push(sum / channels as f32);
            }
            ring.last_data = Some(now);
            ring.age_at_callback = since_first.saturating_sub(packet);
            ring.packets += 1;
            ring.packet_frames = frames;
        },
        // Xrun is routine here: loopback flags a discontinuity when playback resumes.
        move |e: cpal::Error| match e.kind() {
            ErrorKind::Xrun | ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied => {
                warn_ring.lock().unwrap().warnings.push(e.to_string());
            }
            _ => *error.lock().unwrap() = Some(e.to_string()),
        },
        None,
    )?;
    Ok(stream)
}

// ---------------------------------------------------------------------------------------------
// Analysis side
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
enum Band {
    /// Loudest of these bins (half-open range).
    Max(usize, usize),
    /// Band narrower than one bin: interpolate at this fractional bin position.
    Interpolate(f32),
}

fn band_edge(i: usize) -> f32 {
    F_MIN * (F_MAX / F_MIN).powf(i as f32 / BANDS as f32)
}

fn band_centre(i: usize) -> f32 {
    (band_edge(i) * band_edge(i + 1)).sqrt()
}

struct Spectrum {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    /// Turns |X[k]| into the amplitude of the sine that caused it: 2 / sum(window). The sum
    /// carries both the FFT size and the window gain; the 2 is the negative-frequency half.
    scale: f32,
    bands: [Band; BANDS],
    buf: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    mags: Vec<f32>,
}

impl Spectrum {
    fn new(size: usize, sample_rate: u32) -> Self {
        let fft = FftPlanner::new().plan_fft_forward(size);
        // Periodic Hann.
        let window: Vec<f32> = (0..size)
            .map(|n| 0.5 - 0.5 * (std::f32::consts::TAU * n as f32 / size as f32).cos())
            .collect();
        let scale = 2.0 / window.iter().sum::<f32>();

        let bin_hz = sample_rate as f32 / size as f32;
        let bins = size / 2 + 1;
        let bands = std::array::from_fn(|i| {
            let (lo, hi) = (band_edge(i) / bin_hz, band_edge(i + 1) / bin_hz);
            if hi - lo < 1.0 {
                Band::Interpolate(band_centre(i) / bin_hz)
            } else {
                Band::Max(
                    (lo.ceil() as usize).min(bins),
                    (hi.ceil() as usize).min(bins),
                )
            }
        });

        Self {
            scratch: vec![Complex::default(); fft.get_inplace_scratch_len()],
            buf: vec![Complex::default(); size],
            mags: vec![0.0; bins],
            fft,
            window,
            scale,
            bands,
        }
    }

    fn interpolated_bands(&self) -> usize {
        self.bands
            .iter()
            .filter(|b| matches!(b, Band::Interpolate(_)))
            .count()
    }

    /// Band levels in dBFS, where a full-scale sine is 0.
    fn analyse(&mut self, samples: &[f32]) -> [f32; BANDS] {
        for ((out, &s), &w) in self.buf.iter_mut().zip(samples).zip(&self.window) {
            *out = Complex::new(s * w, 0.0);
        }
        self.fft
            .process_with_scratch(&mut self.buf, &mut self.scratch);
        for (m, x) in self.mags.iter_mut().zip(&self.buf) {
            *m = x.norm() * self.scale;
        }
        self.bands.map(|band| {
            to_db(match band {
                Band::Max(lo, hi) => self.mags[lo..hi].iter().copied().fold(0.0, f32::max),
                Band::Interpolate(pos) => {
                    let k = pos as usize;
                    let t = pos - k as f32;
                    self.mags[k] * (1.0 - t) + self.mags[k + 1] * t
                }
            })
        })
    }
}

fn to_db(amplitude: f32) -> f32 {
    (20.0 * amplitude.max(1e-9).log10()).max(FLOOR_DB)
}

/// Peak and RMS in dBFS. RMS uses the same reference as the bands (full-scale sine = 0).
fn levels(samples: &[f32]) -> (f32, f32) {
    let peak = samples.iter().fold(0.0f32, |a, s| a.max(s.abs()));
    let mean_sq = samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32;
    (to_db(peak), to_db((2.0 * mean_sq).sqrt()))
}

// ---------------------------------------------------------------------------------------------
// Output
// ---------------------------------------------------------------------------------------------

fn bar(out: &mut String, db: f32, width: usize) {
    let filled = ((db - FLOOR_DB) / -FLOOR_DB * width as f32).round();
    let filled = (filled.max(0.0) as usize).min(width);
    out.extend(std::iter::repeat_n('█', filled));
    out.extend(std::iter::repeat_n('·', width - filled));
}

fn draw(out: &mut impl Write, frame: &mut String, status: &str, bands: &[f32]) -> Result<()> {
    // Short terminals (the VS Code panel) get two columns of 16 bands instead of one of 32.
    let (_, term_rows) = terminal::size()?;
    let columns = if usize::from(term_rows) >= BANDS + 4 {
        1
    } else {
        2
    };
    let rows = BANDS / columns;
    let width = if columns == 1 { 45 } else { 24 };

    frame.clear();
    for line in status.lines() {
        let _ = write!(frame, "{line}\x1b[K\r\n");
    }
    for row in 0..rows {
        for col in 0..columns {
            let i = row + col * rows;
            let _ = write!(frame, "{:>6.0} Hz ", band_centre(i));
            bar(frame, bands[i], width);
            let _ = write!(frame, " {:>5.1}   ", bands[i]);
        }
        frame.push_str("\x1b[K");
        if row + 1 < rows {
            frame.push_str("\r\n");
        }
    }
    queue!(out, cursor::MoveTo(0, 0))?;
    out.write_all(frame.as_bytes())?;
    out.flush()?;
    Ok(())
}

/// One CSV line per second, so manual checks can be compared afterwards.
struct Log {
    file: File,
    power: [f64; BANDS],
    peak: f32,
    mean_sq: f64,
    frames: u32,
    live_frames: u32,
    since: Instant,
}

impl Log {
    fn create(path: &str) -> Result<Self> {
        let mut file = File::create(path).with_context(|| format!("create {path}"))?;
        write!(file, "t_s,live_pct,peak_db,rms_db")?;
        for i in 0..BANDS {
            write!(file, ",{:.0}Hz", band_centre(i))?;
        }
        writeln!(file)?;
        Ok(Self {
            file,
            power: [0.0; BANDS],
            peak: FLOOR_DB,
            mean_sq: 0.0,
            frames: 0,
            live_frames: 0,
            since: Instant::now(),
        })
    }

    fn add(&mut self, t: Duration, live: bool, peak: f32, rms: f32, bands: &[f32]) -> Result<()> {
        let power = |db: f32| 10f64.powf(f64::from(db) / 10.0);
        for (sum, &db) in self.power.iter_mut().zip(bands) {
            *sum += power(db);
        }
        self.peak = self.peak.max(peak);
        self.mean_sq += power(rms);
        self.frames += 1;
        self.live_frames += u32::from(live);
        if self.since.elapsed() < Duration::from_secs(1) {
            return Ok(());
        }
        let n = f64::from(self.frames);
        write!(
            self.file,
            "{:.0},{:.0},{:.1},{:.1}",
            t.as_secs_f32(),
            f64::from(self.live_frames) / n * 100.0,
            self.peak,
            10.0 * (self.mean_sq / n).log10()
        )?;
        for sum in self.power {
            write!(self.file, ",{:.1}", 10.0 * (sum / n).log10())?;
        }
        writeln!(self.file)?;
        self.power = [0.0; BANDS];
        self.peak = FLOOR_DB;
        self.mean_sq = 0.0;
        self.frames = 0;
        self.live_frames = 0;
        self.since = Instant::now();
        Ok(())
    }
}

#[derive(Default)]
struct Stats {
    frames: u32,
    live_frames: u32,
    analyse: Duration,
    draw: Duration,
    sample_age: Duration,
}

impl Stats {
    fn ms(total: Duration, n: u32) -> f64 {
        total.as_secs_f64() * 1000.0 / f64::from(n.max(1))
    }
}

/// Restores the terminal even when the loop fails.
struct Screen;

impl Screen {
    fn enter() -> Result<Self> {
        terminal::enable_raw_mode()?;
        execute!(io::stdout(), terminal::EnterAlternateScreen, cursor::Hide)?;
        Ok(Self)
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), cursor::Show, terminal::LeaveAlternateScreen);
        let _ = terminal::disable_raw_mode();
    }
}

fn quit_requested() -> Result<bool> {
    while event::poll(Duration::ZERO)? {
        if let Event::Key(k) = event::read()? {
            let ctrl_c = k.code == KeyCode::Char('c') && k.modifiers == KeyModifiers::CONTROL;
            if k.kind == KeyEventKind::Press
                && (ctrl_c || matches!(k.code, KeyCode::Char('q') | KeyCode::Esc))
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

struct Args {
    fft_size: usize,
    log: Option<String>,
}

fn parse_args() -> Result<Args> {
    let mut args = Args {
        fft_size: 4096,
        log: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--fft" => {
                args.fft_size = match it.next().as_deref() {
                    Some("4096") => 4096,
                    Some("2048") => 2048,
                    other => bail!("--fft must be 4096 or 2048, got {other:?}"),
                }
            }
            "--log" => args.log = Some(it.next().context("--log needs a file path")?),
            other => bail!("unknown argument {other}; usage: [--fft 4096|2048] [--log <file.csv>]"),
        }
    }
    Ok(args)
}

fn main() -> Result<()> {
    let args = parse_args()?;
    let device = cpal::default_host()
        .default_output_device()
        .context("no default output device")?;
    let supported = device.default_output_config()?;
    let format = supported.sample_format();
    let config = supported.config();
    let rate = config.sample_rate;
    let source = format!(
        "{device} | {rate} Hz, {} ch, {format:?} | FFT {}",
        config.channels, args.fft_size
    );
    println!("{source}");

    let ring = Arc::new(Mutex::new(Ring::new(args.fft_size)));
    let error = Arc::new(Mutex::new(None));
    // An input stream on an output device is how cpal spells WASAPI loopback.
    let stream = match format {
        SampleFormat::F32 => build_stream::<f32>(&device, config, ring.clone(), error.clone()),
        SampleFormat::I16 => build_stream::<i16>(&device, config, ring.clone(), error.clone()),
        SampleFormat::I32 => build_stream::<i32>(&device, config, ring.clone(), error.clone()),
        other => Err(anyhow!("unsupported mix format {other:?}")),
    }?;
    stream.play()?;

    let mut spectrum = Spectrum::new(args.fft_size, rate);
    let mut log = args.log.as_deref().map(Log::create).transpose()?;
    let mut samples = vec![0.0; args.fft_size];
    let mut stats = Stats::default();
    let mut frame = String::new();
    let start = Instant::now();

    let screen = Screen::enter()?;
    let mut out = BufWriter::with_capacity(32 * 1024, io::stdout());
    let mut next = Instant::now();
    let failure = loop {
        if quit_requested()? {
            break None;
        }
        if let Some(e) = error.lock().unwrap().take() {
            break Some(e);
        }

        let t0 = Instant::now();
        let (live, age) = {
            let mut ring = ring.lock().unwrap();
            let live = ring.snapshot(t0, &mut samples);
            let since_callback = ring
                .last_data
                .map_or(Duration::ZERO, |t| t0.saturating_duration_since(t));
            (live, ring.age_at_callback + since_callback)
        };
        let bands = spectrum.analyse(&samples);
        let (peak, rms) = levels(&samples);
        let t1 = Instant::now();

        let state = if live {
            "capturing"
        } else {
            "no data (silence)"
        };
        let status = format!(
            "{source}\npeak {peak:>5.1}  rms {rms:>5.1} dBFS | {state} | newest sample {:.1} ms old\nq = quit",
            if live { age.as_secs_f32() * 1000.0 } else { 0.0 }
        );
        draw(&mut out, &mut frame, &status, &bands)?;
        let t2 = Instant::now();

        stats.frames += 1;
        stats.analyse += t1 - t0;
        stats.draw += t2 - t1;
        if live {
            stats.live_frames += 1;
            stats.sample_age += age;
        }
        if let Some(log) = &mut log {
            log.add(start.elapsed(), live, peak, rms, &bands)?;
        }

        next += TICK;
        match next.checked_duration_since(Instant::now()) {
            Some(wait) => std::thread::sleep(wait),
            None => next = Instant::now(),
        }
    };
    let elapsed = start.elapsed();
    drop(screen);
    drop(stream);

    let ring = ring.lock().unwrap();
    println!("{source}");
    println!(
        "{} frames in {:.1} s = {:.1} fps ({} with audio data)",
        stats.frames,
        elapsed.as_secs_f32(),
        stats.frames as f32 / elapsed.as_secs_f32(),
        stats.live_frames
    );
    println!(
        "packets: {} of {} frames | bands narrower than one bin: {}",
        ring.packets,
        ring.packet_frames,
        spectrum.interpolated_bands()
    );
    println!(
        "per frame: analyse {:.3} ms, draw {:.3} ms",
        Stats::ms(stats.analyse, stats.frames),
        Stats::ms(stats.draw, stats.frames)
    );
    // The Hann window peaks in its middle, so a sound that starts now is at half its final
    // height (-6 dB) once it fills half the window.
    let half_window = args.fft_size as f64 / 2.0 / f64::from(rate) * 1000.0;
    let age = Stats::ms(stats.sample_age, stats.live_frames);
    println!(
        "latency: newest sample {age:.1} ms + half window {half_window:.1} ms + half tick {:.1} ms + draw = {:.1} ms",
        TICK.as_secs_f64() * 500.0,
        age + half_window + TICK.as_secs_f64() * 500.0 + Stats::ms(stats.draw, stats.frames)
    );
    println!("stream warnings: {}", ring.warnings.len());
    if let Some(last) = ring.warnings.last() {
        println!("  last: {last}");
    }
    match failure {
        Some(e) => bail!("stream stopped: {e}"),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn sine(freq: f32, amplitude: f32, len: usize) -> Vec<f32> {
        (0..len)
            .map(|n| {
                let phase = std::f64::consts::TAU * f64::from(freq) * n as f64 / f64::from(RATE);
                amplitude * phase.sin() as f32
            })
            .collect()
    }

    fn band_of(freq: f32) -> usize {
        (0..BANDS)
            .find(|&i| freq < band_edge(i + 1))
            .expect("frequency in range")
    }

    fn loudest(bands: &[f32]) -> usize {
        (0..BANDS)
            .max_by(|&a, &b| bands[a].total_cmp(&bands[b]))
            .unwrap()
    }

    #[test]
    fn full_scale_sine_on_a_bin_reads_0_dbfs_in_its_band() {
        for size in [2048, 4096] {
            let mut s = Spectrum::new(size, RATE);
            let bin_hz = RATE as f32 / size as f32;
            for freq in [100.0, 440.0, 1000.0, 5000.0, 15_000.0] {
                let freq = (freq / bin_hz).round() * bin_hz;
                let bands = s.analyse(&sine(freq, 1.0, size));
                let i = loudest(&bands);
                assert_eq!(i, band_of(freq), "{freq} Hz, FFT {size}");
                // The low bands are interpolated between bins, so they may sit slightly under.
                let tolerance = match s.bands[i] {
                    Band::Max(..) => 0.05,
                    Band::Interpolate(_) => 1.5,
                };
                assert!(
                    bands[i].abs() < tolerance,
                    "{freq} Hz, FFT {size}: {}",
                    bands[i]
                );
            }
        }
    }

    /// Between two bins the Hann window reads up to 1.42 dB low; that is the worst case.
    #[test]
    fn full_scale_sine_in_any_band_reads_about_0_dbfs() {
        for size in [2048, 4096] {
            let mut s = Spectrum::new(size, RATE);
            for i in s.interpolated_bands()..BANDS {
                let freq = band_centre(i);
                let bands = s.analyse(&sine(freq, 1.0, size));
                assert_eq!(loudest(&bands), i, "{freq} Hz, FFT {size}");
                assert!(
                    (-1.5..0.1).contains(&bands[i]),
                    "{freq} Hz, FFT {size}: {}",
                    bands[i]
                );
            }
        }
    }

    #[test]
    fn half_amplitude_is_6_db_lower() {
        let mut s = Spectrum::new(4096, RATE);
        let freq = 85.0 * RATE as f32 / 4096.0;
        let bands = s.analyse(&sine(freq, 0.5, 4096));
        assert!((bands[band_of(freq)] + 6.02).abs() < 0.05);
    }

    #[test]
    fn silence_is_at_the_floor() {
        let mut s = Spectrum::new(4096, RATE);
        assert_eq!(s.analyse(&[0.0; 4096]), [FLOOR_DB; BANDS]);
    }

    #[test]
    fn ring_keeps_order_and_wipes_itself_when_data_stops() {
        let t = Instant::now();
        let mut ring = Ring::new(4);
        for v in 1..=6 {
            ring.push(v as f32);
        }
        ring.last_data = Some(t);
        let mut out = [0.0; 4];
        assert!(ring.snapshot(t + Duration::from_millis(20), &mut out));
        assert_eq!(out, [3.0, 4.0, 5.0, 6.0]);
        assert!(!ring.snapshot(t + Duration::from_millis(60), &mut out));
        assert_eq!(out, [0.0; 4]);
    }

    /// Not a check: prints the 4096 vs 2048 numbers for the session report.
    /// `cargo test --release -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn compare_fft_sizes() {
        for size in [4096, 2048] {
            let mut s = Spectrum::new(size, RATE);
            println!(
                "\nFFT {size}: bin {:.1} Hz, {} bands narrower than one bin",
                RATE as f32 / size as f32,
                s.interpolated_bands()
            );

            for freq in [40.0, 60.0, 100.0] {
                let bands = s.analyse(&sine(freq, 1.0, size));
                let top = bands[loudest(&bands)];
                let near = |db: f32| bands.iter().filter(|&&b| b > top - db).count();
                println!(
                    "  {freq} Hz sine: bands within 6 dB of the top: {}, within 20 dB: {}",
                    near(6.0),
                    near(20.0)
                );
            }

            let mix: Vec<f32> = sine(50.0, 0.5, size)
                .iter()
                .zip(sine(100.0, 0.5, size))
                .map(|(a, b)| a + b)
                .collect();
            let shown: Vec<String> = s.analyse(&mix)[..11]
                .iter()
                .enumerate()
                .map(|(i, b)| format!("{:.0}Hz {b:.1}", band_centre(i)))
                .collect();
            println!("  50 + 100 Hz at -6 dB each: {}", shown.join(", "));

            // A 1 kHz tone starts after silence: how much of it is needed to reach a level?
            for target in [-20.0, -6.0, -1.5] {
                let tone = sine(1000.0, 1.0, size);
                let needed = (0..=size).step_by(16).find(|&n| {
                    let mut x = vec![0.0; size];
                    x[size - n..].copy_from_slice(&tone[..n]);
                    s.analyse(&x)[band_of(1000.0)] >= target
                });
                println!(
                    "  onset reaches {target} dB after {:.1} ms",
                    needed.unwrap() as f32 / RATE as f32 * 1000.0
                );
            }
        }
    }
}
