//! T-005: does rewriting a file in a subfolder of APO's config dir, as a normal
//! user, make APO reload?
//!
//! Only ever writes `<ConfigPath>\Resonance\active.txt` (and its `.tmp`).
//! It never touches APO's `config.txt`.

use std::{
    env,
    ffi::OsString,
    fs, io,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use anyhow::{bail, Context, Result};
use windows::{
    core::w,
    Win32::System::Registry::{
        RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6464KEY,
    },
};

const BOOST: &str = "Preamp: -10 dB\r\nFilter 1: ON PK Fc 1000 Hz Gain 10 dB Q 1.0\r\n";
const QUIET: &str = "Preamp: -10 dB\r\n";
const STATES: [(&str, &str); 2] = [("BOOST (+10 dB @ 1 kHz)", BOOST), ("QUIET", QUIET)];

const TOGGLE_INTERVAL: Duration = Duration::from_secs(3);
const STRESS_INTERVAL: Duration = Duration::from_millis(100);
const STRESS_DURATION: Duration = Duration::from_secs(30);
const RENAME_ATTEMPTS: u32 = 100;
const RENAME_BACKOFF: Duration = Duration::from_millis(5);

const USAGE: &str = "usage:
  apo-include-spike init             create the subfolder and a QUIET active.txt
  apo-include-spike toggle [count]   alternate BOOST / QUIET every 3 s (Ctrl+C to stop)
  apo-include-spike stress           alternate every 100 ms for 30 s, end on QUIET";

fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let command = match args.as_slice() {
        ["init"] => Command::Init,
        ["toggle"] => Command::Toggle(None),
        ["toggle", count] => Command::Toggle(Some(count.parse().context("bad [count]")?)),
        ["stress"] => Command::Stress,
        _ => bail!("{USAGE}"),
    };

    let dir = config_path()?.join("Resonance");
    // No elevation on failure: whether a normal user can do this is the question.
    fs::create_dir_all(&dir).with_context(|| format!("create {}", dir.display()))?;
    let target = dir.join("active.txt");
    println!("target: {}", target.display());

    match command {
        Command::Init => report(&target, "QUIET", QUIET.as_bytes()),
        Command::Toggle(count) => toggle(&target, count),
        Command::Stress => stress(&target),
    }
}

enum Command {
    Init,
    Toggle(Option<u32>),
    Stress,
}

/// APO's config dir, from `HKLM\SOFTWARE\EqualizerAPO\ConfigPath` (64-bit view).
fn config_path() -> Result<PathBuf> {
    let mut buf = [0u16; 1024];
    let mut bytes = size_of_val(&buf) as u32;
    // SAFETY: `buf` is writable for `bytes` bytes and both outlive the call.
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"SOFTWARE\EqualizerAPO"),
            w!("ConfigPath"),
            RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    }
    .ok()
    .context(r"read HKLM\SOFTWARE\EqualizerAPO\ConfigPath (is APO installed?)")?;

    // `bytes` includes the terminating NUL.
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    if len == 0 {
        bail!("ConfigPath is empty");
    }
    Ok(PathBuf::from(OsString::from_wide(&buf[..len])))
}

fn toggle(target: &Path, count: Option<u32>) -> Result<()> {
    let start = Instant::now();
    for (i, (name, text)) in STATES.iter().cycle().enumerate() {
        if count.is_some_and(|c| i >= c as usize) {
            break;
        }
        if i > 0 {
            thread::sleep(TOGGLE_INTERVAL);
        }
        print!("[{:7.2}s] ", start.elapsed().as_secs_f32());
        report(target, name, text.as_bytes())?;
    }
    Ok(())
}

fn stress(target: &Path) -> Result<()> {
    let mut tally = Tally::default();
    let start = Instant::now();
    for (_, text) in STATES.iter().cycle() {
        if start.elapsed() >= STRESS_DURATION {
            break;
        }
        tally.write(target, text.as_bytes());
        thread::sleep(STRESS_INTERVAL);
    }
    tally.write(target, QUIET.as_bytes());

    println!(
        "{:.1} s: {} writes, {} rename retries, {} failures, slowest write {:.1} ms",
        start.elapsed().as_secs_f32(),
        tally.writes,
        tally.retries,
        tally.failures,
        tally.slowest.as_secs_f64() * 1000.0
    );
    if tally.failures > 0 {
        bail!("{} writes failed", tally.failures);
    }
    Ok(())
}

#[derive(Default)]
struct Tally {
    writes: u32,
    retries: u32,
    failures: u32,
    slowest: Duration,
}

impl Tally {
    /// A failed write is printed and counted; the run goes on.
    fn write(&mut self, target: &Path, bytes: &[u8]) {
        let started = Instant::now();
        self.writes += 1;
        match write_atomic(target, bytes) {
            Ok(retries) => self.retries += retries,
            Err(e) => {
                self.failures += 1;
                eprintln!("write {} failed: {e:#}", self.writes);
            }
        }
        self.slowest = self.slowest.max(started.elapsed());
    }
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
        write_atomic(&target, QUIET.as_bytes()).unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), QUIET);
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
        let retries = write_atomic(&target, QUIET.as_bytes()).unwrap();
        release.join().unwrap();
        assert!(retries > 0, "rename should have been blocked by the reader");
        assert_eq!(fs::read_to_string(&target).unwrap(), QUIET);
        fs::remove_dir_all(target.parent().unwrap()).unwrap();
    }
}
