//! Atomic file replacement that copes with APO reading the target.

use std::{
    ffi::OsString,
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use crate::{Error, Result};

const RENAME_TIMEOUT: Duration = Duration::from_millis(500);
const RENAME_BACKOFF: Duration = Duration::from_millis(5);

const ERROR_ACCESS_DENIED: i32 = 5;
const ERROR_SHARING_VIOLATION: i32 = 32;

/// Writes `<target>.tmp` next to `target`, then renames it over `target`.
///
/// APO opens config files with `FILE_SHARE_READ` only, so the rename fails while
/// it is reading; that is retried for a short time. On failure `target` is
/// unchanged and the `.tmp` is removed.
///
/// `flush` forces the data to disk before the rename, so that a power cut cannot
/// leave an empty `target`.
pub(crate) fn write_atomic(target: &Path, bytes: &[u8], flush: bool) -> Result<()> {
    let tmp = tmp_path(target);
    let result = write(&tmp, bytes, flush)
        .map_err(|e| Error::io(&tmp, e))
        .and_then(|()| rename(&tmp, target).map_err(|e| Error::io(target, e)));
    if result.is_err() {
        // Best effort: the first error is the one worth reporting.
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Creates `path` with `bytes` and flushes it to disk. Fails if it exists.
pub(crate) fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = File::create_new(path)?;
    let result = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if result.is_err() {
        // Ours, and incomplete: it must not pass for a good copy later.
        let _ = fs::remove_file(path);
    }
    result
}

fn tmp_path(target: &Path) -> PathBuf {
    let mut name = OsString::from(target);
    name.push(".tmp");
    name.into()
}

fn write(path: &Path, bytes: &[u8], flush: bool) -> io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(bytes)?;
    if flush {
        file.sync_all()?;
    }
    Ok(())
}

fn rename(from: &Path, to: &Path) -> io::Result<()> {
    let deadline = Instant::now() + RENAME_TIMEOUT;
    loop {
        match fs::rename(from, to) {
            Err(e) if is_in_use(&e) && Instant::now() < deadline => thread::sleep(RENAME_BACKOFF),
            Err(e) => return Err(sharing_violation(to).unwrap_or(e)),
            Ok(()) => return Ok(()),
        }
    }
}

/// The error if `path` is held open by another program.
///
/// A rename over an open file fails with ERROR_ACCESS_DENIED, the same as missing
/// permissions. Opening the file for writing (which changes nothing) tells them apart.
fn sharing_violation(path: &Path) -> Option<io::Error> {
    let error = File::options().write(true).open(path).err()?;
    (error.raw_os_error() == Some(ERROR_SHARING_VIOLATION)).then_some(error)
}

fn is_in_use(e: &io::Error) -> bool {
    matches!(
        e.raw_os_error(),
        Some(ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{open_like_apo, TempDir};

    #[test]
    fn replaces_the_file_and_leaves_no_tmp() {
        let dir = TempDir::new();
        let target = dir.path().join("active.txt");
        write_atomic(&target, b"one", false).unwrap();
        write_atomic(&target, b"two", true).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"two");
        assert_eq!(dir.files(), ["active.txt"]);
    }

    #[test]
    fn waits_for_a_reader() {
        let dir = TempDir::new();
        let target = dir.path().join("active.txt");
        fs::write(&target, "old").unwrap();
        let reader = open_like_apo(&target);
        let started = Instant::now();
        let release = thread::spawn(move || {
            thread::sleep(Duration::from_millis(80));
            drop(reader);
        });
        write_atomic(&target, b"new", false).unwrap();
        assert!(started.elapsed() >= Duration::from_millis(50));
        release.join().unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new");
    }

    #[test]
    fn gives_up_on_a_reader_that_never_closes() {
        let dir = TempDir::new();
        let target = dir.path().join("active.txt");
        fs::write(&target, "old").unwrap();
        let reader = open_like_apo(&target);
        let started = Instant::now();
        let error = write_atomic(&target, b"new", false).unwrap_err();
        assert!(started.elapsed() >= RENAME_TIMEOUT);
        assert!(started.elapsed() < RENAME_TIMEOUT * 4);
        // A busy file is not a permission problem.
        assert!(
            matches!(&error, Error::Io { path, .. } if *path == target),
            "{error:?}"
        );
        drop(reader);
        assert_eq!(fs::read(&target).unwrap(), b"old");
        assert_eq!(dir.files(), ["active.txt"]);
    }

    #[test]
    fn write_new_never_overwrites() {
        let dir = TempDir::new();
        let path = dir.path().join("backup.txt");
        write_new(&path, b"first").unwrap();
        let error = write_new(&path, b"second").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&path).unwrap(), b"first");
    }
}
