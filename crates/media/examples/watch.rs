//! Console check for the media crate: prints every change and controls the player.
//!
//! `cargo run -p media --example watch`, then type a letter and Enter:
//! `p` previous, `t` play/pause, `n` next, `s` show the state and save the cover, `q` quit.

use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use media::{MediaAction, MediaError, MediaHandle, MediaSnapshot};

/// Prints a line with the seconds since the start.
fn say(text: &str) {
    static START: OnceLock<Instant> = OnceLock::new();
    let seconds = START.get_or_init(Instant::now).elapsed().as_secs_f64();
    println!("[{seconds:8.3}] {text}");
}

fn main() -> Result<(), MediaError> {
    say("p = previous, t = play/pause, n = next, s = state, q = quit (then Enter)");
    let mut last = None;
    let media = MediaHandle::start(move |now| {
        say(&describe(last.as_ref(), now.as_ref()));
        last = now;
    })?;

    for line in std::io::stdin().lines() {
        let action = match line?.trim() {
            "p" => MediaAction::Prev,
            "t" => MediaAction::Toggle,
            "n" => MediaAction::Next,
            "s" => {
                say(&describe(None, media.snapshot().as_ref()));
                if let Some(cover) = media.cover() {
                    let name = format!("resonance-cover.{}", cover.mime.replace("image/", ""));
                    let path = std::env::temp_dir().join(name);
                    std::fs::write(&path, &cover.bytes)?;
                    say(&format!("cover {} saved to {}", cover.hash, path.display()));
                }
                continue;
            }
            "q" => break,
            _ => continue,
        };
        say(&format!("> {action:?}"));
        match media.control(action) {
            Ok(()) => say(&format!("> {action:?} accepted")),
            Err(e) => say(&format!("> {action:?} failed: {e}")),
        }
    }
    drop(media);
    say("stopped");
    Ok(())
}

/// The whole snapshot when the track, cover or session changed, else only the playback state.
fn describe(old: Option<&MediaSnapshot>, new: Option<&MediaSnapshot>) -> String {
    let Some(new) = new else {
        return "NO MEDIA".into();
    };
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    let state = format!(
        "{} pos={} (set {} ms ago) duration={}",
        match (new.playing, new.position_moving) {
            (true, true) => "playing",
            (true, false) => "HELD   ",
            _ => "paused ",
        },
        clock(new.position_ms),
        now_ms - new.position_ts,
        new.duration_ms.map_or("unknown".into(), clock),
    );
    let same = old.is_some_and(|old| {
        old.app_id == new.app_id
            && old.title == new.title
            && old.raw_artist == new.raw_artist
            && old.raw_album == new.raw_album
            && old.cover_hash == new.cover_hash
    });
    if same {
        return state;
    }
    format!(
        "TRACK title={:?} artist={:?} album={:?} raw=({:?}, {:?}) cover={} prev={} toggle={} next={} app={} | {state}",
        new.title,
        new.artist,
        new.album,
        new.raw_artist,
        new.raw_album,
        new.cover_hash.as_deref().unwrap_or("none"),
        new.can_prev,
        new.can_toggle,
        new.can_next,
        new.app_id,
    )
}

fn clock(ms: u64) -> String {
    format!("{}:{:06.3}", ms / 60_000, (ms % 60_000) as f64 / 1000.0)
}
