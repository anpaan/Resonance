//! T-001 spike: read now-playing info from Windows SMTC and control playback.
//!
//! Keys: `p` previous, `space` play/pause, `n` next, `t` print timeline now, `q` quit.
//! While a session is attached, the timeline is also printed every 5 s so the
//! extrapolated position can be compared with the player's own UI.

use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::terminal;
use windows::core::Interface;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::{DataReader, IInputStream, IRandomAccessStreamReference};
use windows_future::IAsyncOperation;

static START: OnceLock<Instant> = OnceLock::new();

fn elapsed() -> f64 {
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

/// println with a timestamp; uses \r\n so output stays aligned in raw mode.
macro_rules! say {
    ($($arg:tt)*) => {{
        print!("[{:8.3}] {}\r\n", elapsed(), format_args!($($arg)*));
        let _ = std::io::stdout().flush();
    }};
}

/// Messages from WinRT event handlers (thread pool) to the main loop.
#[derive(Clone, Copy)]
enum Msg {
    Sessions,
    Media,
    Playback,
    Timeline,
}

/// The session we are watching plus the closures that unregister its handlers.
struct Attached {
    session: Session,
    app_id: String,
    removers: Vec<Box<dyn FnOnce()>>,
}

impl Attached {
    fn detach(self) {
        for r in self.removers {
            r();
        }
    }
}

struct RawMode;

impl RawMode {
    fn enable() -> Result<Self> {
        terminal::enable_raw_mode().context("enable raw mode")?;
        Ok(Self)
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        let _ = terminal::disable_raw_mode();
    }
}

fn main() -> Result<()> {
    START.get_or_init(Instant::now);
    let out_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("out");

    let mgr = Manager::RequestAsync()?.get().context("RequestAsync")?;
    let (tx, rx) = mpsc::channel::<Msg>();

    let tx_s = tx.clone();
    mgr.SessionsChanged(&TypedEventHandler::new(move |_, _| {
        let _ = tx_s.send(Msg::Sessions);
        Ok(())
    }))?;
    let tx_c = tx.clone();
    mgr.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        let _ = tx_c.send(Msg::Sessions);
        Ok(())
    }))?;

    let mut current: Option<Attached> = None;
    log_err(
        "select session",
        reselect(&mgr, &mut current, &tx, &out_dir),
    );

    say!("keys: p = prev, space = play/pause, n = next, t = timeline, q = quit");
    let _raw = RawMode::enable()?;

    let mut last_tick = Instant::now();
    let mut timeline_events: u32 = 0;
    let mut last_timeline_event: Option<Instant> = None;

    loop {
        // Drain handler messages; coalesce bursts so each kind is handled once.
        let (mut sessions, mut media, mut playback, mut timeline) = (false, false, false, false);
        while let Ok(m) = rx.try_recv() {
            match m {
                Msg::Sessions => sessions = true,
                Msg::Media => media = true,
                Msg::Playback => playback = true,
                Msg::Timeline => {
                    timeline = true;
                    timeline_events += 1;
                }
            }
        }
        if sessions {
            say!("event: sessions changed");
            log_err(
                "select session",
                reselect(&mgr, &mut current, &tx, &out_dir),
            );
        }
        if let Some(a) = &current {
            if media {
                say!("event: media properties changed");
                log_err("media", print_media(&a.session, &out_dir));
            }
            if playback {
                say!("event: playback info changed");
                log_err("playback", print_playback(&a.session));
            }
            if timeline {
                let gap = last_timeline_event
                    .map(|t| format!("{:.2}s", t.elapsed().as_secs_f64()))
                    .unwrap_or_else(|| "-".into());
                last_timeline_event = Some(Instant::now());
                say!("event: timeline changed (total {timeline_events}, gap since previous {gap})");
                log_err("timeline", print_timeline(&a.session, "event"));
            }
        }

        if event::poll(Duration::from_millis(100))? {
            if let Event::Key(k) = event::read()? {
                if k.kind != KeyEventKind::Press {
                    continue;
                }
                let quit = matches!(k.code, KeyCode::Char('q') | KeyCode::Esc)
                    || (k.code == KeyCode::Char('c')
                        && k.modifiers.contains(KeyModifiers::CONTROL));
                if quit {
                    break;
                }
                if let Some(a) = &current {
                    match k.code {
                        KeyCode::Char('p') => {
                            log_err("prev", control("prev", a.session.TrySkipPreviousAsync()?))
                        }
                        KeyCode::Char(' ') => log_err(
                            "toggle",
                            control("toggle", a.session.TryTogglePlayPauseAsync()?),
                        ),
                        KeyCode::Char('n') => {
                            log_err("next", control("next", a.session.TrySkipNextAsync()?))
                        }
                        KeyCode::Char('t') => {
                            log_err("timeline", print_timeline(&a.session, "key"))
                        }
                        _ => {}
                    }
                } else {
                    say!("no session attached");
                }
            }
        }

        if last_tick.elapsed() >= Duration::from_secs(5) {
            last_tick = Instant::now();
            if let Some(a) = &current {
                log_err("timeline", print_timeline(&a.session, "tick"));
            }
        }
    }

    if let Some(a) = current.take() {
        a.detach();
    }
    say!("bye");
    Ok(())
}

fn log_err(what: &str, r: Result<()>) {
    if let Err(e) = r {
        say!("error ({what}): {e:#}");
    }
}

fn control(name: &str, op: IAsyncOperation<bool>) -> Result<()> {
    let ok = op.get()?;
    say!("{name} -> {ok}");
    Ok(())
}

/// List sessions, prefer Apple Music, else the current session.
fn pick_session(mgr: &Manager) -> Result<Option<Session>> {
    let sessions = mgr.GetSessions()?;
    let n = sessions.Size()?;
    say!("sessions: {n}");
    let mut apple = None;
    for i in 0..n {
        let s = sessions.GetAt(i)?;
        let id = s.SourceAppUserModelId()?.to_string();
        say!("  [{i}] {id}");
        if apple.is_none() && id.to_ascii_lowercase().contains("applemusic") {
            apple = Some(s);
        }
    }
    if apple.is_some() {
        return Ok(apple);
    }
    Ok(mgr.GetCurrentSession().ok())
}

fn reselect(
    mgr: &Manager,
    current: &mut Option<Attached>,
    tx: &Sender<Msg>,
    out_dir: &Path,
) -> Result<()> {
    let picked = pick_session(mgr)?;
    let picked_id = match &picked {
        Some(s) => Some(s.SourceAppUserModelId()?.to_string()),
        None => None,
    };
    if picked_id.as_deref() == current.as_ref().map(|a| a.app_id.as_str()) {
        return Ok(());
    }
    if let Some(old) = current.take() {
        say!("detaching from {}", old.app_id);
        old.detach();
    }
    let (Some(session), Some(app_id)) = (picked, picked_id) else {
        say!("no session to attach to");
        return Ok(());
    };
    say!("attached to: {app_id}");
    let attached = attach(session, app_id, tx)?;
    log_err("media", print_media(&attached.session, out_dir));
    log_err("playback", print_playback(&attached.session));
    log_err("timeline", print_timeline(&attached.session, "attach"));
    *current = Some(attached);
    Ok(())
}

fn attach(session: Session, app_id: String, tx: &Sender<Msg>) -> Result<Attached> {
    let mut removers: Vec<Box<dyn FnOnce()>> = Vec::new();

    let t = tx.clone();
    let tok = session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
        let _ = t.send(Msg::Media);
        Ok(())
    }))?;
    let s = session.clone();
    removers.push(Box::new(move || {
        let _ = s.RemoveMediaPropertiesChanged(tok);
    }));

    let t = tx.clone();
    let tok = session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
        let _ = t.send(Msg::Playback);
        Ok(())
    }))?;
    let s = session.clone();
    removers.push(Box::new(move || {
        let _ = s.RemovePlaybackInfoChanged(tok);
    }));

    let t = tx.clone();
    let tok = session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
        let _ = t.send(Msg::Timeline);
        Ok(())
    }))?;
    let s = session.clone();
    removers.push(Box::new(move || {
        let _ = s.RemoveTimelinePropertiesChanged(tok);
    }));

    Ok(Attached {
        session,
        app_id,
        removers,
    })
}

fn print_media(s: &Session, out_dir: &Path) -> Result<()> {
    let p = s.TryGetMediaPropertiesAsync()?.get()?;
    say!(
        "media: title={:?} artist={:?} album={:?} album_artist={:?} track#={}",
        p.Title()?.to_string(),
        p.Artist()?.to_string(),
        p.AlbumTitle()?.to_string(),
        p.AlbumArtist()?.to_string(),
        p.TrackNumber()?
    );
    match p.Thumbnail() {
        Ok(thumb) => save_cover(&thumb, out_dir)?,
        Err(_) => say!("cover: none"),
    }
    Ok(())
}

fn save_cover(r: &IRandomAccessStreamReference, out_dir: &Path) -> Result<()> {
    let stream = r.OpenReadAsync()?.get().context("open thumbnail")?;
    let content_type = stream.ContentType()?.to_string();
    let size = u32::try_from(stream.Size()?).context("thumbnail too large")?;
    let input: IInputStream = stream.cast()?;
    let reader = DataReader::CreateDataReader(&input)?;
    let load: IAsyncOperation<u32> = reader.LoadAsync(size)?.cast()?;
    let loaded = load.get()?;
    let mut buf = vec![0u8; loaded as usize];
    reader.ReadBytes(&mut buf)?;

    let ext = match image::guess_format(&buf) {
        Ok(image::ImageFormat::Png) => "png",
        Ok(image::ImageFormat::Jpeg) => "jpg",
        Ok(image::ImageFormat::Bmp) => "bmp",
        Ok(image::ImageFormat::Gif) => "gif",
        Ok(image::ImageFormat::WebP) => "webp",
        _ => "bin",
    };
    let dims = image::ImageReader::new(Cursor::new(&buf))
        .with_guessed_format()?
        .into_dimensions()
        .map(|(w, h)| format!("{w}x{h}"))
        .unwrap_or_else(|e| format!("unknown ({e})"));

    std::fs::create_dir_all(out_dir)?;
    let path = out_dir.join(format!("cover.{ext}"));
    std::fs::write(&path, &buf)?;
    say!(
        "cover: {} bytes, content-type={content_type:?}, {dims}, saved {}",
        buf.len(),
        path.display()
    );
    Ok(())
}

fn status_name(st: Status) -> &'static str {
    if st == Status::Playing {
        "Playing"
    } else if st == Status::Paused {
        "Paused"
    } else if st == Status::Stopped {
        "Stopped"
    } else if st == Status::Changing {
        "Changing"
    } else if st == Status::Opened {
        "Opened"
    } else if st == Status::Closed {
        "Closed"
    } else {
        "Unknown"
    }
}

fn print_playback(s: &Session) -> Result<()> {
    let info = s.GetPlaybackInfo()?;
    let c = info.Controls()?;
    say!(
        "playback: status={} controls: prev={} play_pause={} next={}",
        status_name(info.PlaybackStatus()?),
        c.IsPreviousEnabled()?,
        c.IsPlayPauseToggleEnabled()?,
        c.IsNextEnabled()?
    );
    Ok(())
}

/// Current time in Windows FILETIME units (100 ns since 1601-01-01), the epoch of WinRT DateTime.
fn now_filetime() -> i64 {
    const UNIX_TO_1601: i64 = 116_444_736_000_000_000;
    let d = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    UNIX_TO_1601 + (d.as_nanos() / 100) as i64
}

fn mmss(secs: f64) -> String {
    let m = (secs / 60.0).floor();
    format!("{}:{:04.1}", m as i64, secs - m * 60.0)
}

fn print_timeline(s: &Session, label: &str) -> Result<()> {
    let t = s.GetTimelineProperties()?;
    let start = t.StartTime()?.Duration as f64 / 1e7;
    let end = t.EndTime()?.Duration as f64 / 1e7;
    let pos = t.Position()?.Duration as f64 / 1e7;
    let updated = t.LastUpdatedTime()?.UniversalTime;
    let playing = s.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing;

    let (age, est) = if updated > 0 {
        let age = (now_filetime() - updated) as f64 / 1e7;
        let est = if playing { pos + age } else { pos };
        (format!("{age:.2}s ago"), mmss(est))
    } else {
        ("never".into(), "-".into())
    };
    say!(
        "timeline[{label}]: start={} end={} pos={} last_updated={age} est_now={est} playing={playing}",
        mmss(start),
        mmss(end),
        mmss(pos)
    );
    Ok(())
}
