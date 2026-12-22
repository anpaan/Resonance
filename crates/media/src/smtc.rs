//! All WinRT code. Everything here runs on the worker thread, except the event handlers,
//! which run on the WinRT thread pool and only send a message.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows::core::{Interface, RuntimeType};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionMediaProperties as MediaProperties,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::DataReader;
use windows_future::{AsyncOperationCompletedHandler, IAsyncOperation};

use crate::timeline::{Reading, Timeline};
use crate::{
    is_apple_music, is_idle_apple_music, lock, text, Cover, MediaAction, MediaError, MediaSnapshot,
    Shared, MAX_COVER_BYTES,
};

/// Events come in pairs; wait this long for the rest before reading.
const BURST: Duration = Duration::from_millis(20);
/// A player that hangs must not block the worker for ever.
const ASYNC_TIMEOUT: Duration = Duration::from_secs(3);

pub(crate) enum Msg {
    /// The list of sessions or the current session changed.
    Sessions,
    /// Title, artist, album or cover changed.
    Media,
    /// Playback info or timeline changed.
    Playback,
    Control(MediaAction, Sender<Result<(), MediaError>>),
    Stop,
}

pub(crate) fn run<F>(
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    shared: Arc<Mutex<Shared>>,
    on_change: F,
    ready: Sender<Result<(), MediaError>>,
) where
    F: FnMut(Option<MediaSnapshot>),
{
    let mut worker = match Worker::new(tx, shared, on_change) {
        Ok(worker) => worker,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    let _ = ready.send(Ok(()));
    drop(ready);
    worker.attach();
    worker.publish();

    while let Ok(first) = rx.recv() {
        if !matches!(first, Msg::Control(..) | Msg::Stop) {
            std::thread::sleep(BURST);
        }
        let (mut sessions, mut changed) = (false, false);
        let mut next = Some(first);
        while let Some(msg) = next {
            match msg {
                Msg::Sessions => sessions = true,
                Msg::Media => {
                    worker.media_dirty = true;
                    changed = true;
                }
                Msg::Playback => changed = true,
                Msg::Control(action, reply) => {
                    let _ = reply.send(worker.control(action));
                }
                Msg::Stop => return,
            }
            next = rx.try_recv().ok();
        }
        if sessions {
            worker.attach();
        }
        if sessions || changed {
            worker.publish();
        }
    }
}

struct Track {
    title: String,
    raw_artist: String,
    raw_album: String,
}

struct Worker<F> {
    manager: Manager,
    manager_tokens: Vec<Token>,
    tx: Sender<Msg>,
    shared: Arc<Mutex<Shared>>,
    on_change: F,
    attached: Option<Attached>,
    /// Kept while the app id stays the same, also over a re-attach.
    app_id: String,
    track: Option<Track>,
    cover: Option<Arc<Cover>>,
    timeline: Timeline,
    /// Track and cover must be read again; stays set until that works.
    media_dirty: bool,
}

/// Removes one event handler when dropped.
struct Token(Option<Box<dyn FnOnce()>>);

impl Token {
    fn new(remove: impl FnOnce() + 'static) -> Self {
        Self(Some(Box::new(remove)))
    }
}

impl Drop for Token {
    fn drop(&mut self) {
        if let Some(remove) = self.0.take() {
            remove();
        }
    }
}

struct Attached {
    session: Session,
    _tokens: [Token; 3],
}

impl<F: FnMut(Option<MediaSnapshot>)> Worker<F> {
    fn new(tx: Sender<Msg>, shared: Arc<Mutex<Shared>>, on_change: F) -> Result<Self, MediaError> {
        let manager = wait(&Manager::RequestAsync()?)?;
        let mut worker = Self {
            manager,
            manager_tokens: Vec::new(),
            tx,
            shared,
            on_change,
            attached: None,
            app_id: String::new(),
            track: None,
            cover: None,
            timeline: Timeline::default(),
            media_dirty: false,
        };

        let tx = worker.tx.clone();
        let token = worker
            .manager
            .SessionsChanged(&TypedEventHandler::new(move |_, _| {
                let _ = tx.send(Msg::Sessions);
                Ok(())
            }))?;
        let m = worker.manager.clone();
        worker.manager_tokens.push(Token::new(move || {
            let _ = m.RemoveSessionsChanged(token);
        }));

        let tx = worker.tx.clone();
        let token = worker
            .manager
            .CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
                let _ = tx.send(Msg::Sessions);
                Ok(())
            }))?;
        let m = worker.manager.clone();
        worker.manager_tokens.push(Token::new(move || {
            let _ = m.RemoveCurrentSessionChanged(token);
        }));
        Ok(worker)
    }

    /// Always takes a new session object, even for the same app: after a player restart the
    /// old one is dead.
    fn attach(&mut self) {
        self.attached = None;
        let picked = pick_session(&self.manager);
        let app_id = picked.as_ref().map_or("", |(_, id)| id.as_str());
        if app_id != self.app_id {
            self.app_id = app_id.to_owned();
            self.track = None;
            self.cover = None;
            self.timeline = Timeline::default();
        }
        self.media_dirty = true;
        self.attached = picked.and_then(|(session, _)| subscribe(session, &self.tx).ok());
    }

    /// Reads the session and reports the snapshot if it changed.
    fn publish(&mut self) {
        let snapshot = self.read();
        let cover = snapshot.as_ref().and(self.cover.clone());
        {
            let mut shared = lock(&self.shared);
            if shared.snapshot == snapshot {
                return;
            }
            shared.snapshot = snapshot.clone();
            shared.cover = cover;
        }
        (self.on_change)(snapshot);
    }

    /// `None` if there is no session, it cannot be read, or Apple Music is idle.
    fn read(&mut self) -> Option<MediaSnapshot> {
        let session = self.attached.as_ref()?.session.clone();
        if self.media_dirty {
            if let Ok((track, cover)) = read_media(&session) {
                let changed = self.track.as_ref().is_some_and(|old| {
                    (&old.title, &old.raw_artist, &old.raw_album)
                        != (&track.title, &track.raw_artist, &track.raw_album)
                });
                if changed {
                    let hold = is_apple_music(&self.app_id);
                    self.timeline.track_changed(hold, now_ms());
                }
                self.track = Some(track);
                self.cover = cover.map(Arc::new);
                self.media_dirty = false;
            }
        }
        let track = self.track.as_ref()?;
        let playback = read_playback(&session).ok()?;
        let position = self
            .timeline
            .update(playback.reading, playback.playing, now_ms());
        let (artist, album) = text::artist_album(&track.raw_artist, &track.raw_album);
        let snapshot = MediaSnapshot {
            app_id: self.app_id.clone(),
            title: track.title.clone(),
            artist,
            album,
            raw_artist: track.raw_artist.clone(),
            raw_album: track.raw_album.clone(),
            duration_ms: playback.reading.duration_ms.map(|ms| ms.max(0) as u64),
            position_ms: position.position_ms.max(0) as u64,
            position_ts: position.at_ms,
            position_moving: self.timeline.moving(),
            playing: playback.playing,
            can_prev: playback.can_prev,
            can_toggle: playback.can_toggle,
            can_next: playback.can_next,
            cover_hash: self.cover.as_ref().map(|c| c.hash.clone()),
        };
        (!is_idle_apple_music(&snapshot)).then_some(snapshot)
    }

    fn control(&self, action: MediaAction) -> Result<(), MediaError> {
        let session = &self.attached.as_ref().ok_or(MediaError::NoSession)?.session;
        let operation = match action {
            MediaAction::Prev => session.TrySkipPreviousAsync()?,
            MediaAction::Toggle => session.TryTogglePlayPauseAsync()?,
            MediaAction::Next => session.TrySkipNextAsync()?,
        };
        if wait(&operation)? {
            Ok(())
        } else {
            Err(MediaError::Refused)
        }
    }
}

/// Apple Music if it has a session, else the session Windows considers current.
fn pick_session(manager: &Manager) -> Option<(Session, String)> {
    let with_id = |session: Session| {
        let id = session.SourceAppUserModelId().ok()?.to_string();
        Some((session, id))
    };
    let apple_music = manager.GetSessions().ok().and_then(|sessions| {
        sessions
            .into_iter()
            .filter_map(with_id)
            .find(|(_, id)| is_apple_music(id))
    });
    // With no session, GetCurrentSession returns null, which arrives here as an error.
    apple_music.or_else(|| manager.GetCurrentSession().ok().and_then(with_id))
}

fn subscribe(session: Session, tx: &Sender<Msg>) -> windows::core::Result<Attached> {
    let t = tx.clone();
    let token = session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
        let _ = t.send(Msg::Media);
        Ok(())
    }))?;
    let s = session.clone();
    let media = Token::new(move || {
        let _ = s.RemoveMediaPropertiesChanged(token);
    });

    let t = tx.clone();
    let token = session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
        let _ = t.send(Msg::Playback);
        Ok(())
    }))?;
    let s = session.clone();
    let playback = Token::new(move || {
        let _ = s.RemovePlaybackInfoChanged(token);
    });

    let t = tx.clone();
    let token = session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
        let _ = t.send(Msg::Playback);
        Ok(())
    }))?;
    let s = session.clone();
    let timeline = Token::new(move || {
        let _ = s.RemoveTimelinePropertiesChanged(token);
    });

    Ok(Attached {
        session,
        _tokens: [media, playback, timeline],
    })
}

fn read_media(session: &Session) -> Result<(Track, Option<Cover>), MediaError> {
    let properties = wait(&session.TryGetMediaPropertiesAsync()?)?;
    let track = Track {
        title: properties.Title()?.to_string(),
        raw_artist: properties.Artist()?.to_string(),
        raw_album: properties.AlbumTitle()?.to_string(),
    };
    Ok((track, read_cover(&properties).ok().flatten()))
}

fn read_cover(properties: &MediaProperties) -> Result<Option<Cover>, MediaError> {
    let stream = wait(&properties.Thumbnail()?.OpenReadAsync()?)?;
    let size = match u32::try_from(stream.Size()?) {
        Ok(size) if size as usize <= MAX_COVER_BYTES => size,
        _ => return Ok(None),
    };
    let reader = DataReader::CreateDataReader(&stream)?;
    let loaded = wait(&reader.LoadAsync(size)?.cast::<IAsyncOperation<u32>>()?)?;
    let mut bytes = vec![0; loaded as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(Cover::new(bytes))
}

struct Playback {
    playing: bool,
    can_prev: bool,
    can_toggle: bool,
    can_next: bool,
    reading: Reading,
}

fn read_playback(session: &Session) -> windows::core::Result<Playback> {
    let info = session.GetPlaybackInfo()?;
    let controls = info.Controls()?;
    let timeline = session.GetTimelineProperties()?;
    Ok(Playback {
        playing: info.PlaybackStatus()? == Status::Playing,
        can_prev: controls.IsPreviousEnabled()?,
        can_toggle: controls.IsPlayPauseToggleEnabled()?,
        can_next: controls.IsNextEnabled()?,
        reading: Reading::from_ticks(
            timeline.StartTime()?.Duration,
            timeline.EndTime()?.Duration,
            timeline.Position()?.Duration,
            timeline.LastUpdatedTime()?.UniversalTime,
        ),
    })
}

/// Like `operation.join()`, but gives up after [`ASYNC_TIMEOUT`].
fn wait<T: RuntimeType + 'static>(operation: &IAsyncOperation<T>) -> Result<T, MediaError> {
    let (tx, rx) = mpsc::channel();
    operation.SetCompleted(&AsyncOperationCompletedHandler::new(move |_, _| {
        let _ = tx.send(());
        Ok(())
    }))?;
    if rx.recv_timeout(ASYNC_TIMEOUT).is_err() {
        let _ = operation.Cancel();
        return Err(MediaError::Timeout);
    }
    Ok(operation.GetResults()?)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}
