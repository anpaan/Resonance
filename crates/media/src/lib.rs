//! Now-playing info and playback control through Windows SMTC (ADR-003).
//!
//! [`MediaHandle::start`] runs one worker thread that owns every WinRT object.

mod smtc;
mod text;
mod timeline;

use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

use serde::{Deserialize, Serialize};

/// Start of Apple Music's app id.
const APPLE_MUSIC: &str = "AppleInc.AppleMusicWin";
const MAX_COVER_BYTES: usize = 10 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum MediaError {
    #[error("Windows media error: {0}")]
    Windows(#[from] windows::core::Error),
    #[error("could not start the media thread: {0}")]
    Thread(#[from] std::io::Error),
    #[error("the media thread has stopped")]
    Stopped,
    #[error("no media session")]
    NoSession,
    #[error("the player did not answer in time")]
    Timeout,
    #[error("the player refused the command")]
    Refused,
}

/// The current track and playback state.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MediaSnapshot {
    pub app_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Artist and album exactly as the player published them.
    pub raw_artist: String,
    pub raw_album: String,
    /// `None` while the player has not published it.
    pub duration_ms: Option<u64>,
    /// Position at `position_ts`. While `position_moving`, the position now is
    /// `position_ms + (now - position_ts)`; otherwise it stands still.
    pub position_ms: u64,
    /// Unix time in ms.
    pub position_ts: i64,
    /// Playing, and not waiting for a new track to start.
    pub position_moving: bool,
    pub playing: bool,
    pub can_prev: bool,
    pub can_toggle: bool,
    pub can_next: bool,
    /// Matches [`Cover::hash`]. Just after a track change this can still be the previous
    /// track's cover; the right one follows in the next change.
    pub cover_hash: Option<String>,
}

fn is_apple_music(app_id: &str) -> bool {
    app_id.starts_with(APPLE_MUSIC)
}

/// With nothing loaded, Apple Music publishes a placeholder track. Its title may be localised,
/// so this looks at the other fields.
fn is_idle_apple_music(snapshot: &MediaSnapshot) -> bool {
    is_apple_music(&snapshot.app_id)
        && snapshot.raw_artist.is_empty()
        && snapshot.duration_ms.is_none()
        && !snapshot.playing
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaAction {
    Prev,
    Toggle,
    Next,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cover {
    pub hash: String,
    pub mime: &'static str,
    pub bytes: Vec<u8>,
}

impl Cover {
    /// `None` if the bytes are too large or not a known image format.
    fn new(bytes: Vec<u8>) -> Option<Self> {
        if bytes.len() > MAX_COVER_BYTES {
            return None;
        }
        Some(Self {
            hash: format!("{:016x}", fnv1a(&bytes)),
            mime: image_mime(&bytes)?,
            bytes,
        })
    }
}

/// 64-bit FNV-1a: small, and stable between builds, unlike the standard library's hasher.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn image_mime(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n', ..] => Some("image/png"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        [b'B', b'M', ..] => Some("image/bmp"),
        _ => None,
    }
}

/// What the worker last published.
#[derive(Default)]
struct Shared {
    snapshot: Option<MediaSnapshot>,
    cover: Option<Arc<Cover>>,
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Watches the system media session until dropped.
pub struct MediaHandle {
    tx: Sender<smtc::Msg>,
    shared: Arc<Mutex<Shared>>,
    thread: Option<JoinHandle<()>>,
}

impl MediaHandle {
    /// Starts watching. `on_change` runs on the worker thread each time the snapshot changes,
    /// with `None` when there is no media any more. It must not call
    /// [`control`](Self::control) or drop the handle: both wait for that thread.
    pub fn start<F>(on_change: F) -> Result<Self, MediaError>
    where
        F: FnMut(Option<MediaSnapshot>) + Send + 'static,
    {
        let (tx, rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let thread = std::thread::Builder::new().name("media".into()).spawn({
            let (tx, shared) = (tx.clone(), shared.clone());
            move || smtc::run(tx, rx, shared, on_change, ready_tx)
        })?;
        ready_rx.recv().map_err(|_| MediaError::Stopped)??;
        Ok(Self {
            tx,
            shared,
            thread: Some(thread),
        })
    }

    /// The latest snapshot; `None` if there is no session or Apple Music is idle. In the idle
    /// case [`control`](Self::control) still works.
    pub fn snapshot(&self) -> Option<MediaSnapshot> {
        lock(&self.shared).snapshot.clone()
    }

    /// The latest cover; its hash equals `cover_hash` in the latest snapshot.
    pub fn cover(&self) -> Option<Arc<Cover>> {
        lock(&self.shared).cover.clone()
    }

    /// Sends a command to the player and waits for its answer, which can take a few seconds
    /// if the player hangs. Do not call it on a UI thread.
    pub fn control(&self, action: MediaAction) -> Result<(), MediaError> {
        let (reply, answer) = mpsc::channel();
        self.tx
            .send(smtc::Msg::Control(action, reply))
            .map_err(|_| MediaError::Stopped)?;
        answer.recv().map_err(|_| MediaError::Stopped)?
    }
}

impl Drop for MediaHandle {
    fn drop(&mut self) {
        let _ = self.tx.send(smtc::Msg::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_type_comes_from_the_bytes() {
        let mime = |bytes: &[u8]| Cover::new(bytes.to_vec()).map(|c| c.mime);
        assert_eq!(mime(b"\xFF\xD8\xFF\xE0rest"), Some("image/jpeg"));
        assert_eq!(mime(b"\x89PNG\r\n\x1A\nrest"), Some("image/png"));
        assert_eq!(mime(b"GIF89a"), Some("image/gif"));
        assert_eq!(mime(b"RIFF\x01\x02\x03\x04WEBPVP8 "), Some("image/webp"));
        assert_eq!(mime(b"BMrest"), Some("image/bmp"));
        assert_eq!(mime(b"<svg>"), None);
        assert_eq!(mime(b""), None);
    }

    #[test]
    fn cover_size_is_limited() {
        let mut bytes = vec![0; MAX_COVER_BYTES];
        bytes[..3].copy_from_slice(b"\xFF\xD8\xFF");
        assert!(Cover::new(bytes.clone()).is_some());
        bytes.push(0);
        assert!(Cover::new(bytes).is_none());
    }

    #[test]
    fn hash_matches_the_fnv1a_reference() {
        assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a(b"foobar"), 0x8594_4171_f739_67e8);
    }

    #[test]
    fn idle_apple_music_is_no_media() {
        let idle = MediaSnapshot {
            app_id: "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App".into(),
            title: "Not Playing".into(),
            artist: String::new(),
            album: String::new(),
            raw_artist: String::new(),
            raw_album: String::new(),
            duration_ms: None,
            position_ms: 0,
            position_ts: 0,
            position_moving: false,
            playing: false,
            can_prev: true,
            can_toggle: true,
            can_next: true,
            cover_hash: Some("0".into()),
        };
        let check = |change: fn(&mut MediaSnapshot)| {
            let mut snapshot = idle.clone();
            change(&mut snapshot);
            is_idle_apple_music(&snapshot)
        };
        assert!(check(|_| ()));
        assert!(check(|s| s.title = "Another language".into()));
        assert!(!check(|s| s.app_id = "Brave".into()));
        assert!(!check(|s| s.raw_artist = "Muse".into()));
        assert!(!check(|s| s.duration_ms = Some(1)));
        assert!(!check(|s| s.playing = true));
    }

    #[test]
    fn handle_can_be_shared_between_threads() {
        fn check<T: Send + Sync>() {}
        check::<MediaHandle>();
    }
}
