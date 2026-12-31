//! Finds the lyrics of a song on [LRCLIB](https://lrclib.net) and keeps them in a folder.
//!
//! Everything blocks, for up to three requests of 15 s: call it on a worker thread. Log lines and
//! errors never say which song it is.

mod cache;
mod http;
mod lrc;

use std::{
    path::PathBuf,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use cache::{normalise, Cache, Entry, Key};
use http::{Http, Https};

/// LRCLIB's own tolerance in `/api/get`, in seconds.
const TOLERANCE: f64 = 2.0;
/// `/api/get` refuses longer durations, in seconds.
const MAX_GET_DURATION: u64 = 3600;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    pub title: String,
    pub artist: String,
    /// May be empty.
    pub album: String,
    pub duration: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    /// Start of the line, from the start of the song.
    pub ms: u32,
    /// Empty in a pause.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Lyrics {
    /// Sorted by time, with at least one line that has text.
    Synced(Vec<Line>),
    Plain(String),
    Instrumental,
    NotFound,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("title, artist or duration is missing")]
    IncompleteTrack,
    #[error("LRCLIB cannot be reached: {0}")]
    Offline(String),
    #[error("LRCLIB did not answer in time")]
    Timeout,
    #[error("LRCLIB answered with status {0}")]
    Status(u16),
    #[error("LRCLIB's answer cannot be used: {0}")]
    BadAnswer(&'static str),
    /// No request goes out before this time is over.
    #[error("LRCLIB allows no more requests for {} s", .0.as_secs_f32().ceil())]
    RateLimited(Duration),
}

pub type Result<T> = std::result::Result<T, Error>;

trait Clock: Send + Sync {
    /// Seconds since 1970.
    fn date(&self) -> u64;
    /// Does not jump when the clock is set.
    fn instant(&self) -> Instant;
}

struct SystemClock;

impl Clock for SystemClock {
    fn date(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
    }

    fn instant(&self) -> Instant {
        Instant::now()
    }
}

pub struct Client {
    cache: Cache,
    clock: Box<dyn Clock>,
    /// Locked during a whole lookup, so there is one request at a time.
    server: Mutex<Server>,
}

impl Client {
    /// `user_agent` must name the app, its version and its website, LRCLIB asks for that.
    pub fn new(cache_dir: impl Into<PathBuf>, user_agent: &str) -> Self {
        Self::with(
            cache_dir.into(),
            Box::new(Https::new(user_agent)),
            Box::new(SystemClock),
        )
    }

    fn with(cache_dir: PathBuf, http: Box<dyn Http>, clock: Box<dyn Clock>) -> Self {
        Self {
            cache: Cache::new(cache_dir),
            clock,
            server: Mutex::new(Server {
                http,
                blocked_until: None,
            }),
        }
    }

    /// From the cache if possible, else from LRCLIB. An error never means that there are no lyrics.
    pub fn lookup(&self, track: &Track) -> Result<Lyrics> {
        let key = Key::new(track);
        if key.title.is_empty() || key.artist.is_empty() || key.seconds == 0 {
            return Err(Error::IncompleteTrack);
        }
        if let Some(entry) = self.current(&key) {
            return Ok(entry.lyrics);
        }
        let mut server = self.server.lock().unwrap_or_else(PoisonError::into_inner);
        // The lookup that we waited for may have been for the same track.
        if let Some(entry) = self.current(&key) {
            return Ok(entry.lyrics);
        }
        let old = self.cache.load(&key).map(|entry| entry.lyrics);
        let answer = match server.find(track, &key, self.clock.as_ref()) {
            Ok(answer) => answer,
            Err(e) => {
                log::warn!("lyrics lookup failed: {e}");
                return old.ok_or(e);
            }
        };
        let lyrics = match (answer.lyrics, old) {
            // Lyrics that were found stay.
            (Lyrics::NotFound, Some(old)) => old,
            (new, _) => new,
        };
        if answer.complete {
            self.cache.save(&Entry {
                key,
                date: self.clock.date(),
                lyrics: lyrics.clone(),
            });
        }
        Ok(lyrics)
    }

    fn current(&self, key: &Key) -> Option<Entry> {
        let entry = self.cache.load(key)?;
        entry.is_current(self.clock.date()).then(|| {
            log::debug!("lyrics from the cache: {}", entry.lyrics.kind());
            entry
        })
    }
}

impl Lyrics {
    fn kind(&self) -> &'static str {
        match self {
            Self::Synced(_) => "synced",
            Self::Plain(_) => "plain",
            Self::Instrumental => "instrumental",
            Self::NotFound => "not found",
        }
    }
}

/// A record of LRCLIB. `id` is not used, but without it the answer is something else.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    #[serde(rename = "id")]
    _id: u64,
    track_name: Option<String>,
    artist_name: Option<String>,
    duration: Option<f64>,
    #[serde(default)]
    instrumental: bool,
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
}

impl Record {
    fn lyrics(self) -> Lyrics {
        if let Some(lines) = self.synced_lyrics.as_deref().and_then(lrc::parse) {
            return Lyrics::Synced(lines);
        }
        match self.plain_lyrics {
            Some(text) if !text.trim().is_empty() => Lyrics::Plain(text),
            _ if self.instrumental => Lyrics::Instrumental,
            _ => Lyrics::NotFound,
        }
    }

    /// How far the duration is from ours in seconds, `None` if this is another song.
    fn distance(&self, key: &Key) -> Option<f64> {
        let fits = |theirs: &Option<String>, ours: &str| {
            let theirs = normalise(theirs.as_deref().unwrap_or_default());
            !theirs.is_empty() && (theirs.contains(ours) || ours.contains(&theirs))
        };
        let distance = (self.duration? - key.seconds as f64).abs();
        (distance <= TOLERANCE
            && fits(&self.track_name, &key.title)
            && fits(&self.artist_name, &key.artist))
        .then_some(distance)
    }
}

struct Answer {
    lyrics: Lyrics,
    /// False if a later step failed, which could have found synced lyrics.
    complete: bool,
}

struct Server {
    http: Box<dyn Http>,
    /// Set by a 429.
    blocked_until: Option<Instant>,
}

impl Server {
    fn find(&mut self, track: &Track, key: &Key, clock: &dyn Clock) -> Result<Answer> {
        let mut best = Lyrics::NotFound;
        let complete = match self.steps(track, key, clock, &mut best) {
            Ok(()) => true,
            Err(e) if matches!(best, Lyrics::Plain(_)) => {
                log::warn!("lyrics lookup ended early with plain lyrics: {e}");
                false
            }
            Err(e) => return Err(e),
        };
        Ok(Answer {
            lyrics: best,
            complete,
        })
    }

    fn steps(
        &mut self,
        track: &Track,
        key: &Key,
        clock: &dyn Clock,
        best: &mut Lyrics,
    ) -> Result<()> {
        let title = ("track_name", track.title.trim());
        let artist = ("artist_name", track.artist.trim());
        let album = ("album_name", track.album.trim());
        let seconds = key.seconds.to_string();
        let duration = ("duration", seconds.as_str());

        if key.seconds <= MAX_GET_DURATION {
            let with_album: &[_] = &[title, artist, album, duration];
            let without_album: &[_] = &[title, artist, duration];
            for (step, query) in [
                ("get with album", with_album),
                ("get without album", without_album),
            ] {
                if key.album.is_empty() && query.len() == with_album.len() {
                    continue;
                }
                let lyrics = match self.request(step, "/api/get", query, clock)? {
                    Some(text) => json::<Record>(&text)?.lyrics(),
                    None => Lyrics::NotFound,
                };
                log::debug!("lyrics, {step}: {}", lyrics.kind());
                let last = matches!(lyrics, Lyrics::Synced(_) | Lyrics::Instrumental);
                improve(best, lyrics);
                if last {
                    return Ok(());
                }
            }
        }

        let text = self
            .request("search", "/api/search", &[title, artist], clock)?
            .ok_or(Error::Status(404))?;
        let mut records: Vec<_> = json::<Vec<Record>>(&text)?
            .into_iter()
            .filter_map(|record| Some((record.distance(key)?, record)))
            .collect();
        records.sort_by(|(a, _), (b, _)| a.total_cmp(b));
        let mut found = Lyrics::NotFound;
        for (_, record) in records {
            improve(&mut found, record.lyrics());
        }
        log::debug!("lyrics, search: {}", found.kind());
        improve(best, found);
        Ok(())
    }

    /// `None` for a 404.
    fn request(
        &mut self,
        step: &str,
        path: &str,
        query: &[(&str, &str)],
        clock: &dyn Clock,
    ) -> Result<Option<String>> {
        if let Some(until) = self.blocked_until {
            let wait = until.saturating_duration_since(clock.instant());
            if !wait.is_zero() {
                return Err(Error::RateLimited(wait));
            }
            self.blocked_until = None;
        }
        log::debug!("lyrics, {step}: asking LRCLIB");
        let result = self.http.get(path, query);
        if let Err(Error::RateLimited(wait)) = result {
            self.blocked_until = Some(clock.instant() + wait);
        }
        result
    }
}

/// Synced is better than plain, plain than instrumental. Of two equal ones the first counts.
fn improve(best: &mut Lyrics, new: Lyrics) {
    let rank = |lyrics: &Lyrics| match lyrics {
        Lyrics::Synced(_) => 3,
        Lyrics::Plain(_) => 2,
        Lyrics::Instrumental => 1,
        Lyrics::NotFound => 0,
    };
    if rank(&new) > rank(best) {
        *best = new;
    }
}

fn json<'a, T: Deserialize<'a>>(text: &'a str) -> Result<T> {
    // Without the cause: serde's message can quote the content.
    serde_json::from_str(text).map_err(|_| Error::BadAnswer("not the expected JSON"))
}

#[cfg(test)]
mod tests;
