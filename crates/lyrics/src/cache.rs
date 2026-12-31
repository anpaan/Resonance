//! One file per track. A damaged file counts as missing. Problems are only logged, because the
//! lyrics can be downloaded again.

use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use serde::{Deserialize, Serialize};

use crate::{Lyrics, Track};

const RENAME_TRIES: u32 = 5;
const RENAME_PAUSE: Duration = Duration::from_millis(20);
/// In seconds.
const ASK_AGAIN_AFTER: u64 = 7 * 24 * 60 * 60;

/// What makes two tracks the same.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Key {
    pub artist: String,
    pub title: String,
    pub album: String,
    pub seconds: u64,
}

impl Key {
    pub(crate) fn new(track: &Track) -> Self {
        Self {
            artist: normalise(&track.artist),
            title: normalise(&track.title),
            album: normalise(&track.album),
            seconds: (track.duration + Duration::from_millis(500)).as_secs(),
        }
    }

    /// The hash must never change, or the files are not found again: FNV-1a with 64 bits.
    fn file(&self) -> String {
        let Self {
            artist,
            title,
            album,
            seconds,
        } = self;
        // Normalised text has no line breaks.
        let hash = format!("{artist}\n{title}\n{album}\n{seconds}")
            .bytes()
            .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
            });
        format!("{hash:016x}.json")
    }
}

/// Lower case, with single spaces.
pub(crate) fn normalise(text: &str) -> String {
    let words: Vec<_> = text.split_whitespace().collect();
    words.join(" ").to_lowercase()
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Entry {
    pub key: Key,
    /// When LRCLIB gave this answer, in seconds since 1970.
    pub date: u64,
    pub lyrics: Lyrics,
}

impl Entry {
    /// False if LRCLIB may have something better by now.
    pub(crate) fn is_current(&self, now: u64) -> bool {
        match self.lyrics {
            Lyrics::Synced(_) | Lyrics::Instrumental => true,
            // A date in the future comes from a wrong clock.
            Lyrics::Plain(_) | Lyrics::NotFound => now
                .checked_sub(self.date)
                .is_some_and(|age| age < ASK_AGAIN_AFTER),
        }
    }
}

pub(crate) struct Cache(PathBuf);

impl Cache {
    pub(crate) fn new(dir: PathBuf) -> Self {
        Self(dir)
    }

    pub(crate) fn load(&self, key: &Key) -> Option<Entry> {
        let bytes = match fs::read(self.0.join(key.file())) {
            Ok(bytes) => bytes,
            Err(e) => {
                if e.kind() != io::ErrorKind::NotFound {
                    log::warn!("cannot read a file of the lyrics cache: {e}");
                }
                return None;
            }
        };
        match serde_json::from_slice::<Entry>(&bytes) {
            Ok(entry) => Some(entry).filter(|entry| entry.key == *key),
            Err(_) => {
                // Without the cause: serde's message can quote the content.
                log::warn!("a file of the lyrics cache is damaged");
                None
            }
        }
    }

    pub(crate) fn save(&self, entry: &Entry) {
        let result = serde_json::to_vec(entry)
            .map_err(io::Error::from)
            .and_then(|json| replace(&self.0, &entry.key.file(), &json));
        if let Err(e) = result {
            log::warn!("cannot write a file of the lyrics cache: {e}");
        }
    }
}

/// Replaces `file` in `dir` in one step: after a crash it is the old one or the new one.
fn replace(dir: &Path, file: &str, bytes: &[u8]) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let temp = dir.join(format!("{file}.tmp"));
    let result = write_flushed(&temp, bytes).and_then(|()| rename(&temp, &dir.join(file)));
    if result.is_err() {
        // The first error is the one that matters.
        let _ = fs::remove_file(&temp);
    }
    result
}

fn write_flushed(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// Replaces `to`. Tries again for a moment, because a virus scanner or a backup can hold the file.
fn rename(from: &Path, to: &Path) -> io::Result<()> {
    let mut tries = 1;
    loop {
        match fs::rename(from, to) {
            Err(_) if tries < RENAME_TRIES => {
                tries += 1;
                thread::sleep(RENAME_PAUSE);
            }
            result => return result,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(title: &str) -> Key {
        Key::new(&Track {
            title: title.into(),
            artist: "Artist".into(),
            album: String::new(),
            duration: Duration::from_millis(199_600),
        })
    }

    #[test]
    fn keys_ignore_case_and_spaces() {
        assert_eq!(key("  Nơi  NÀY "), key("nơi này"));
        assert_ne!(key("a"), key("b"));
        assert_eq!(key("a").seconds, 200);
    }

    #[test]
    fn the_file_name_is_stable() {
        // Calculated outside this crate. If it changes, all stored lyrics are lost.
        assert_eq!(key("Title").file(), "3219dc1b19509d14.json");
    }

    #[test]
    fn damaged_files_and_collisions_count_as_missing() {
        let dir = tempfile::tempdir().unwrap();
        let cache = Cache::new(dir.path().join("new"));
        assert_eq!(cache.load(&key("a")), None);
        let entry = Entry {
            key: key("a"),
            date: 1,
            lyrics: Lyrics::Instrumental,
        };
        cache.save(&entry);
        assert_eq!(cache.load(&key("a")), Some(entry));

        let file = |title| cache.0.join(key(title).file());
        fs::copy(file("a"), file("b")).unwrap();
        assert_eq!(cache.load(&key("b")), None);

        fs::write(file("a"), "{\"key\":").unwrap();
        assert_eq!(cache.load(&key("a")), None);
    }
}
