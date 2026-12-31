//! Manual check with real songs: `cargo run -p lyrics --example lookup -- <cache folder>`.
//! A second run with the same folder must not ask LRCLIB. Prints no lyrics.

use std::{
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};

use log::{LevelFilter, Log, Metadata, Record};
use lyrics::{Client, Lyrics, Track};

const USER_AGENT: &str = concat!(
    "Resonance/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/anpaan/Resonance)"
);
const PAUSE: Duration = Duration::from_secs(1);

/// Title, artist, album, seconds.
const SONGS: [(&str, &str, &str, u64); 8] = [
    ("Upside Down", "54 Ultra", "Upside Down - Single", 196),
    ("Ode To The Mets", "The Strokes", "The New Abnormal", 352),
    ("Nơi Này Có Anh", "Sơn Tùng M-TP", "m-tp M-TP", 260),
    ("夜に駆ける", "YOASOBI", "THE BOOK", 261),
    (
        "Get Lucky (feat. Pharrell Williams & Nile Rodgers)",
        "Daft Punk",
        "Random Access Memories",
        369,
    ),
    // An album that does not exist.
    ("Die For You", "The Weeknd", "Resonance Test Album", 260),
    ("Time", "Hans Zimmer", "Inception", 275),
    (
        "Resonance Test Song That Does Not Exist",
        "Nobody At All",
        "",
        123,
    ),
];

/// Prints the steps of the crate. It also waits before each request, because the crate itself
/// makes the requests of one lookup without a pause.
struct Steps;

static PAUSED_MS: AtomicU64 = AtomicU64::new(0);

impl Log for Steps {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.target().starts_with("lyrics")
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let text = record.args().to_string();
        println!("    {text}");
        if text.ends_with("asking LRCLIB") {
            thread::sleep(PAUSE);
            PAUSED_MS.fetch_add(PAUSE.as_millis() as u64, Ordering::Relaxed);
        }
    }

    fn flush(&self) {}
}

fn main() {
    let Some(folder) = std::env::args_os().nth(1) else {
        eprintln!("usage: lookup <cache folder>");
        std::process::exit(2);
    };
    log::set_logger(&Steps).expect("the only logger");
    log::set_max_level(LevelFilter::Debug);

    let client = Client::new(folder, USER_AGENT);
    for (title, artist, album, seconds) in SONGS {
        println!("{artist} - {title}");
        let track = Track {
            title: title.into(),
            artist: artist.into(),
            album: album.into(),
            duration: Duration::from_secs(seconds),
        };
        PAUSED_MS.store(0, Ordering::Relaxed);
        let start = Instant::now();
        let result = client.lookup(&track);
        let ms = start.elapsed().as_millis() as u64 - PAUSED_MS.load(Ordering::Relaxed);
        let result = match result {
            Ok(Lyrics::Synced(lines)) => format!("synced, {} lines", lines.len()),
            Ok(Lyrics::Plain(text)) => format!("plain, {} lines", text.lines().count()),
            Ok(Lyrics::Instrumental) => "instrumental".into(),
            Ok(Lyrics::NotFound) => "not found".into(),
            Err(e) => format!("error: {e}"),
        };
        println!("  => {result}, {ms} ms without the pauses");
    }
}
