//! Console meter for the manual checks of T-040.
//!
//! `cargo run --release -p audio-capture --example meter [-- --bands N] [--seconds N]`
//!
//! Bars until q, Esc or Ctrl+C. With `--seconds`: one line of numbers a second instead.

use std::fmt::Write as _;
use std::io::{self, Write};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use audio_capture::{band_range, Capture, Config, Frame, Stats, FLOOR_DB, FRAME_TIME};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::{cursor, execute, queue, terminal};

/// Keeps the crate's log lines until they can be printed.
struct Log(Mutex<Vec<String>>);

static LOG: Log = Log(Mutex::new(Vec::new()));

impl log::Log for Log {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.target().starts_with("audio_capture")
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            let line = format!("[{}] {}", record.level(), record.args());
            self.0.lock().unwrap().push(line);
        }
    }

    fn flush(&self) {}
}

fn take_log() -> Vec<String> {
    std::mem::take(&mut LOG.0.lock().unwrap())
}

/// Sums over a second, or over the whole run.
#[derive(Default)]
struct Totals {
    frames: u32,
    live: u32,
    age: Duration,
    longest_gap: Duration,
}

impl Totals {
    fn add(&mut self, stats: &Stats, gap: Duration) {
        self.frames += 1;
        self.longest_gap = self.longest_gap.max(gap);
        if let Some(age) = stats.sample_age {
            self.live += 1;
            self.age += age;
        }
    }

    fn describe(&self, elapsed: Duration, stats: &Stats) -> String {
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        let mut text = format!(
            "{:5.1} fps, longest gap {:3.0} ms | ",
            f64::from(self.frames) / elapsed.as_secs_f64(),
            ms(self.longest_gap)
        );
        if self.live > 0 {
            let age = ms(self.age / self.live);
            let latency = age + ms(stats.onset) + ms(FRAME_TIME / 2);
            let _ = write!(
                text,
                "sample age {age:4.1} ms, estimated latency {latency:4.1} ms"
            );
        } else {
            text.push_str("silence");
        }
        let _ = write!(text, " | {} rebuilds", stats.rebuilds);
        text
    }
}

fn draw(out: &mut impl Write, status: &str, frame: &Frame) -> Result<()> {
    let (columns, rows) = terminal::size()?;
    let (columns, rows) = (usize::from(columns), usize::from(rows).saturating_sub(4));
    let bands = frame.bands.len();
    // As many columns as it takes to get all bands on the screen.
    let across = bands.div_ceil(rows.max(1));
    let down = bands.div_ceil(across);
    let width = (columns / across).saturating_sub(18).max(4);
    let filled = |db: f32| ((db - FLOOR_DB) / -FLOOR_DB * width as f32).round() as usize;

    let mut text = String::new();
    for line in status.lines() {
        let _ = write!(text, "{line}\x1b[K\r\n");
    }
    for row in 0..down {
        for i in (row..bands).step_by(down) {
            let (lo, hi) = band_range(i, bands);
            let _ = write!(text, "{:>5.0} Hz ", (lo * hi).sqrt());
            let bar = filled(frame.bands[i]);
            let peak = frame.peaks.get(i).map_or(0, |&db| filled(db));
            text.extend((1..=width).map(|x| match x {
                _ if x <= bar => '█',
                _ if x == peak => '|',
                _ => '·',
            }));
            let _ = write!(text, " {:>5.1}  ", frame.bands[i]);
        }
        text.push_str("\x1b[K\r\n");
    }
    text.push_str("\x1b[J");
    queue!(out, cursor::MoveTo(0, 0))?;
    out.write_all(text.as_bytes())?;
    out.flush()?;
    Ok(())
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

fn measure(capture: &Capture, frames: &Receiver<Frame>, seconds: Option<u64>) -> Result<()> {
    let screen = match seconds {
        Some(_) => None,
        None => Some(Screen::enter()?),
    };
    let mut out = io::BufWriter::with_capacity(64 * 1024, io::stdout());
    let start = Instant::now();
    let mut last_frame = start;
    let mut since = start;
    let mut second = Totals::default();
    let mut total = Totals::default();
    let mut status = String::from("measuring\n");
    loop {
        let mut frame = frames
            .recv_timeout(Duration::from_secs(5))
            .context("no frame for 5 seconds")?;
        let mut count = 1;
        // A slow terminal must not add up a delay.
        while let Ok(newer) = frames.try_recv() {
            frame = newer;
            count += 1;
        }
        let stats = capture.stats();
        let gap = last_frame.elapsed() / count;
        last_frame = Instant::now();
        for _ in 0..count {
            second.add(&stats, gap);
            total.add(&stats, gap);
        }

        if since.elapsed() >= Duration::from_secs(1) {
            let numbers = second.describe(since.elapsed(), &stats);
            let rate = stats
                .sample_rate
                .map_or("no stream".into(), |r| format!("{r} Hz"));
            if screen.is_some() {
                status = format!("{rate} | {numbers}\nq = quit");
            } else {
                let loudest = frame.bands.iter().copied().fold(FLOOR_DB, f32::max);
                for line in take_log() {
                    println!("{line}");
                }
                println!(
                    "{:4.0} s | {rate} | {numbers} | loudest band {loudest:5.1} dB",
                    start.elapsed().as_secs_f32()
                );
            }
            second = Totals::default();
            since = Instant::now();
        }
        let done = match seconds {
            Some(s) => start.elapsed() >= Duration::from_secs(s),
            None => {
                draw(&mut out, &status, &frame)?;
                quit_requested()?
            }
        };
        if done {
            drop(screen);
            println!(
                "whole run, {:.0} s: {}",
                start.elapsed().as_secs_f32(),
                total.describe(start.elapsed(), &stats)
            );
            return Ok(());
        }
    }
}

fn main() -> Result<()> {
    let mut config = Config::default();
    let mut seconds = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let value = args.next().with_context(|| format!("{arg} needs a number"));
        match arg.as_str() {
            "--bands" => config.bands = value?.parse()?,
            "--seconds" => seconds = Some(value?.parse()?),
            _ => bail!("unknown argument {arg}; usage: [--bands N] [--seconds N]"),
        }
    }
    log::set_logger(&LOG).map_err(|e| anyhow::anyhow!("{e}"))?;
    log::set_max_level(log::LevelFilter::Info);

    let (tx, rx) = mpsc::channel();
    let capture = Capture::start(config, move |frame| {
        let _ = tx.send(frame.clone());
    })?;
    let result = measure(&capture, &rx, seconds);

    let start = Instant::now();
    drop(capture);
    let took = start.elapsed();
    while rx.try_recv().is_ok() {}
    // The callback owned the sender, so it is gone when the thread has ended.
    let ended = rx.recv_timeout(Duration::from_millis(500)) == Err(RecvTimeoutError::Disconnected);
    for line in take_log() {
        println!("{line}");
    }
    println!(
        "dropped in {:.1} ms, thread ended: {ended}",
        took.as_secs_f64() * 1000.0
    );
    result
}
