//! T-003: can a normal-user process change APO's EQ by rewriting an Included file?
//!
//! Only ever writes `%APPDATA%\Resonance\apo\active.txt` (and its `.tmp`).
//! It never touches APO's `config.txt`.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use anyhow::{bail, Context, Result};

const BOOST: &str = "Preamp: -10 dB\r\nFilter 1: ON PK Fc 1000 Hz Gain 10 dB Q 1.0\r\n";
const FLAT: &str = "Preamp: 0 dB\r\n";

const INTERVAL: Duration = Duration::from_secs(3);
const RENAME_ATTEMPTS: u32 = 100;
const RENAME_BACKOFF: Duration = Duration::from_millis(5);

const USAGE: &str = "usage:
  apo-include-spike                      alternate BOOST / FLAT every 3 s (Ctrl+C to stop)
  apo-include-spike toggle <count>       same, stop after <count> writes
  apo-include-spike apply boost|flat     write one state and exit
  apo-include-spike apply <file>         write <file> verbatim and exit";

fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();

    let appdata = env::var_os("APPDATA").context("APPDATA is not set")?;
    let dir = PathBuf::from(appdata).join("Resonance").join("apo");
    fs::create_dir_all(&dir).with_context(|| format!("create {}", dir.display()))?;
    let target = dir.join("active.txt");
    println!("target: {}", target.display());

    match args.as_slice() {
        [] => toggle(&target, None),
        ["toggle", count] => toggle(&target, Some(count.parse().context("bad <count>")?)),
        ["apply", "boost"] => report(&target, "BOOST", BOOST.as_bytes()),
        ["apply", "flat"] => report(&target, "FLAT", FLAT.as_bytes()),
        ["apply", file] => {
            let bytes = fs::read(file).with_context(|| format!("read {file}"))?;
            report(&target, file, &bytes)
        }
        _ => bail!("{USAGE}"),
    }
}

fn toggle(target: &Path, count: Option<u32>) -> Result<()> {
    let start = Instant::now();
    let states = [("BOOST (+10 dB @ 1 kHz)", BOOST), ("FLAT", FLAT)];
    for (i, (name, text)) in states.iter().cycle().enumerate() {
        if count.is_some_and(|c| i >= c as usize) {
            break;
        }
        if i > 0 {
            thread::sleep(INTERVAL);
        }
        print!("[{:7.2}s] ", start.elapsed().as_secs_f32());
        report(target, name, text.as_bytes())?;
    }
    Ok(())
}

fn report(target: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    let started = Instant::now();
    let retries = write_atomic(target, bytes)?;
    println!(
        "wrote {name} ({} bytes, {:.1} ms, {retries} rename retries)",
        bytes.len(),
        started.elapsed().as_secs_f64() * 1000.0
    );
    Ok(())
}

/// Write `<target>.tmp` next to `target`, then rename over it.
///
/// APO opens config files with `FILE_SHARE_READ` only, so the rename fails while
/// it is reading; retry briefly. Returns the number of retries.
fn write_atomic(target: &Path, bytes: &[u8]) -> Result<u32> {
    let tmp = target.with_extension("txt.tmp");
    fs::write(&tmp, bytes).with_context(|| format!("write {}", tmp.display()))?;

    let mut retries = 0;
    loop {
        match fs::rename(&tmp, target) {
            Ok(()) => return Ok(retries),
            Err(e) if is_in_use(&e) && retries + 1 < RENAME_ATTEMPTS => {
                retries += 1;
                thread::sleep(RENAME_BACKOFF);
            }
            Err(e) => {
                return Err(e).with_context(|| format!("rename over {}", target.display()));
            }
        }
    }
}

/// ERROR_ACCESS_DENIED (5) or ERROR_SHARING_VIOLATION (32).
fn is_in_use(e: &io::Error) -> bool {
    matches!(e.raw_os_error(), Some(5 | 32))
}

#[cfg(test)]
mod tests {
    use std::os::windows::fs::OpenOptionsExt;

    use super::*;

    const FILE_SHARE_READ: u32 = 1;

    fn scratch(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("apo-spike-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir.join("active.txt")
    }

    #[test]
    fn replaces_existing_file_and_leaves_no_tmp() {
        let target = scratch("replace");
        write_atomic(&target, BOOST.as_bytes()).unwrap();
        write_atomic(&target, FLAT.as_bytes()).unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), FLAT);
        assert!(!target.with_extension("txt.tmp").exists());
        fs::remove_dir_all(target.parent().unwrap()).unwrap();
    }

    #[test]
    fn waits_for_a_reader_that_shares_read_only() {
        let target = scratch("reader");
        fs::write(&target, BOOST).unwrap();
        let reader = fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&target)
            .unwrap();
        let release = thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            drop(reader);
        });
        let retries = write_atomic(&target, FLAT.as_bytes()).unwrap();
        release.join().unwrap();
        assert!(retries > 0, "rename should have been blocked by the reader");
        assert_eq!(fs::read_to_string(&target).unwrap(), FLAT);
        fs::remove_dir_all(target.parent().unwrap()).unwrap();
    }
}
