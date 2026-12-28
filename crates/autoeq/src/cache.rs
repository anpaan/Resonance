//! The files. A damaged file counts as missing. Problems are only logged, because everything in
//! the cache can be downloaded again.

use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use serde::{Deserialize, Serialize};

pub(crate) const INDEX: &str = "index.md";
pub(crate) const INDEX_INFO: &str = "index.json";
pub(crate) const RESULTS: &str = "results.json";

const RENAME_TRIES: u32 = 5;
const RENAME_PAUSE: Duration = Duration::from_millis(20);

/// The content of `index.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct IndexInfo {
    pub etag: Option<String>,
    /// When the index was last known to be current, in seconds since 1970.
    pub date: u64,
    /// Size of the `index.md` that this belongs to.
    pub bytes: usize,
}

/// Path in the index → text of the EQ.
pub(crate) type Results = BTreeMap<String, String>;

pub(crate) struct Cache(PathBuf);

impl Cache {
    pub(crate) fn new(dir: PathBuf) -> Self {
        Self(dir)
    }

    /// Without the info if that is missing or belongs to another `index.md`: with a wrong ETag, a
    /// damaged index would never be replaced.
    pub(crate) fn index(&self) -> Option<(String, Option<IndexInfo>)> {
        let text = String::from_utf8(self.read(INDEX)?).ok()?;
        let info = self
            .json::<IndexInfo>(INDEX_INFO)
            .filter(|info| info.bytes == text.len());
        Some((text, info))
    }

    pub(crate) fn save_index(&self, text: &str, info: &IndexInfo) {
        if self.write(INDEX, text.as_bytes()) {
            self.save_index_info(info);
        }
    }

    pub(crate) fn save_index_info(&self, info: &IndexInfo) {
        self.write_json(INDEX_INFO, info);
    }

    pub(crate) fn results(&self) -> Results {
        self.json(RESULTS).unwrap_or_default()
    }

    pub(crate) fn save_results(&self, results: &Results) {
        self.write_json(RESULTS, results);
    }

    fn read(&self, file: &str) -> Option<Vec<u8>> {
        match fs::read(self.0.join(file)) {
            Ok(bytes) => Some(bytes),
            Err(e) => {
                if e.kind() != io::ErrorKind::NotFound {
                    log::warn!("cannot read the AutoEQ cache {file}: {e}");
                }
                None
            }
        }
    }

    fn json<T: for<'a> Deserialize<'a>>(&self, file: &str) -> Option<T> {
        let value = serde_json::from_slice(&self.read(file)?);
        if value.is_err() {
            // Without the cause: serde's message can quote the content.
            log::warn!("the AutoEQ cache {file} is damaged");
        }
        value.ok()
    }

    fn write_json(&self, file: &str, value: &impl Serialize) {
        match serde_json::to_vec(value) {
            Ok(json) => {
                self.write(file, &json);
            }
            Err(_) => log::warn!("cannot make the AutoEQ cache {file}"),
        }
    }

    /// False if it failed.
    fn write(&self, file: &str, bytes: &[u8]) -> bool {
        let result = replace(&self.0, file, bytes);
        if let Err(e) = &result {
            log::warn!("cannot write the AutoEQ cache {file}: {e}");
        }
        result.is_ok()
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
