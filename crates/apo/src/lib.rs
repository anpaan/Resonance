//! Equalizer APO's config folder (ADR-002): find it, report its state, set up,
//! repair and restore `config.txt`, and write `Resonance\active.txt`.
//!
//! `config.txt` is changed only by [`ApoConfig::setup`] and [`ApoConfig::restore`].

mod file;

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde::Serialize;
use windows_registry::LOCAL_MACHINE;

const REGISTRY_KEY: &str = r"SOFTWARE\EqualizerAPO";
const REGISTRY_VALUE: &str = "ConfigPath";

const CONFIG_FILE: &str = "config.txt";
const OUR_DIR: &str = "Resonance";
const ACTIVE_FILE: &str = "active.txt";
const BACKUP_PREFIX: &str = "config-backup-";
const BACKUP_SUFFIX: &str = ".txt";

const INCLUDE_PATH: &str = r"Resonance\active.txt";
/// The comment has no `:`, so APO ignores the line whatever it says.
const OUR_CONFIG: &str =
    "# Managed by Resonance. The previous config is saved in the Resonance folder.\r\n\
                          Include: Resonance\\active.txt\r\n";

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("access denied: {}", path.display())]
    AccessDenied { path: PathBuf },
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error(r"cannot read HKLM\SOFTWARE\EqualizerAPO\ConfigPath: {0}")]
    Registry(#[source] io::Error),
    /// Another app has replaced `config.txt` since setup.
    #[error("config.txt does not include Resonance, so it was not restored")]
    NotIncluded,
    #[error("there is no backup of config.txt to restore")]
    NoBackup,
}

impl Error {
    fn io(path: &Path, source: io::Error) -> Self {
        let path = path.to_path_buf();
        if source.kind() == io::ErrorKind::PermissionDenied {
            Self::AccessDenied { path }
        } else {
            Self::Io { path, source }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Status {
    pub config: ConfigState,
    /// Without `active.txt` our Include line does nothing.
    pub active_exists: bool,
}

/// What APO's `config.txt` does. A missing file counts as empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ConfigState {
    /// Our line is missing. `has_backup` means it was set up before.
    NoInclude { has_backup: bool },
    /// Our line and other active lines, so two EQs may stack.
    OtherContent,
    /// Our line is the only active one.
    Ready,
}

/// APO's config folder. Calls that write must not overlap.
#[derive(Debug, Clone)]
pub struct ApoConfig {
    dir: PathBuf,
}

impl ApoConfig {
    /// Uses `dir` as APO's config folder.
    pub fn at(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// Finds the config folder through the registry; `None` if APO is not installed.
    pub fn locate() -> Result<Option<Self>> {
        let path = read_registry(REGISTRY_KEY, REGISTRY_VALUE).map_err(Error::Registry)?;
        Ok(path.filter(|p| p.is_dir()).map(Self::at))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn status(&self) -> Result<Status> {
        let content = scan(&self.read_config()?.unwrap_or_default());
        let config = if content.is_ready() {
            ConfigState::Ready
        } else if content.has_ours() {
            ConfigState::OtherContent
        } else {
            ConfigState::NoInclude {
                has_backup: !self.backups()?.is_empty(),
            }
        };
        Ok(Status {
            config,
            active_exists: self.active_exists()?,
        })
    }

    /// Makes `config.txt` include only our file; also the repair.
    ///
    /// An existing `active.txt` is kept, otherwise it gets `initial_text`. The old
    /// `config.txt` is backed up first and replaced last, so a failure at any point
    /// leaves the old sound working.
    pub fn setup(&self, initial_text: &str) -> Result<()> {
        self.create_our_dir()?;
        if !self.active_exists()? {
            file::write_atomic(&self.active_path(), initial_text.as_bytes(), true)?;
        }

        if let Some(old) = self.read_config()? {
            if scan(&old).is_ready() {
                return Ok(());
            }
            self.back_up(&old)?;
        }
        file::write_atomic(&self.config_path(), OUR_CONFIG.as_bytes(), true)
    }

    /// Puts back the newest backup that does not include our file.
    ///
    /// Refused when our line is gone from `config.txt`: another app owns it now.
    /// The backups and `active.txt` are kept.
    pub fn restore(&self) -> Result<()> {
        let current = self.read_config()?.unwrap_or_default();
        if !scan(&current).has_ours() {
            return Err(Error::NotIncluded);
        }
        for (_, path) in self.backups()?.into_iter().rev() {
            let bytes = fs::read(&path).map_err(|e| Error::io(&path, e))?;
            if !scan(&bytes).has_ours() {
                return file::write_atomic(&self.config_path(), &bytes, true);
            }
        }
        Err(Error::NoBackup)
    }

    /// Replaces `active.txt` atomically; APO applies it at once.
    pub fn write_active(&self, text: &str) -> Result<()> {
        self.create_our_dir()?;
        // Not flushed to disk: this runs often while the user edits the EQ.
        file::write_atomic(&self.active_path(), text.as_bytes(), false)
    }

    /// The bytes of `active.txt`; `None` if there is no such file.
    pub fn read_active(&self) -> Result<Option<Vec<u8>>> {
        read_if_exists(&self.active_path())
    }

    fn config_path(&self) -> PathBuf {
        self.dir.join(CONFIG_FILE)
    }

    fn our_dir(&self) -> PathBuf {
        self.dir.join(OUR_DIR)
    }

    fn active_path(&self) -> PathBuf {
        self.our_dir().join(ACTIVE_FILE)
    }

    fn active_exists(&self) -> Result<bool> {
        let path = self.active_path();
        path.try_exists().map_err(|e| Error::io(&path, e))
    }

    /// Creates only our folder: a missing APO folder is an error.
    fn create_our_dir(&self) -> Result<()> {
        let dir = self.our_dir();
        match fs::create_dir(&dir) {
            Err(_) if dir.is_dir() => Ok(()),
            result => result.map_err(|e| Error::io(&dir, e)),
        }
    }

    fn read_config(&self) -> Result<Option<Vec<u8>>> {
        read_if_exists(&self.config_path())
    }

    /// Number and path of every backup, lowest number first.
    fn backups(&self) -> Result<Vec<(u32, PathBuf)>> {
        let dir = self.our_dir();
        let entries = match fs::read_dir(&dir) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            result => result.map_err(|e| Error::io(&dir, e))?,
        };
        let mut backups = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|e| Error::io(&dir, e))?;
            if let Some(number) = entry.file_name().to_str().and_then(backup_number) {
                backups.push((number, entry.path()));
            }
        }
        backups.sort();
        Ok(backups)
    }

    /// Numbers go up from the highest one, so the highest is always the newest,
    /// even if the user has deleted some.
    fn back_up(&self, bytes: &[u8]) -> Result<()> {
        let mut number = self.backups()?.last().map_or(0, |(n, _)| *n) + 1;
        loop {
            let name = format!("{BACKUP_PREFIX}{number:03}{BACKUP_SUFFIX}");
            let path = self.our_dir().join(name);
            match file::write_new(&path, bytes) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => number += 1,
                result => return result.map_err(|e| Error::io(&path, e)),
            }
        }
    }
}

fn read_if_exists(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::io(path, e)),
    }
}

/// At most 9 digits, so the next number always fits.
fn backup_number(file_name: &str) -> Option<u32> {
    let digits = file_name
        .strip_prefix(BACKUP_PREFIX)?
        .strip_suffix(BACKUP_SUFFIX)?;
    let valid = (3..=9).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit());
    digits.parse().ok().filter(|_| valid)
}

/// The active lines of a `config.txt`.
struct Content {
    ours: usize,
    others: usize,
}

impl Content {
    fn has_ours(&self) -> bool {
        self.ours > 0
    }

    /// Exactly once: a second Include would apply our EQ twice.
    fn is_ready(&self) -> bool {
        self.ours == 1 && self.others == 0
    }
}

/// Reads `config.txt` as APO does: a line without `:` is ignored, spaces around
/// the command and the path are allowed, the command is case-sensitive.
///
/// The file may be ANSI; the lossy conversion is only for these checks.
fn scan(bytes: &[u8]) -> Content {
    let mut content = Content { ours: 0, others: 0 };
    for line in String::from_utf8_lossy(bytes).lines() {
        let Some((command, value)) = line.split_once(':') else {
            continue;
        };
        let command = command.trim();
        if command.starts_with('#') {
            continue;
        }
        if command == "Include" && value.trim().eq_ignore_ascii_case(INCLUDE_PATH) {
            content.ours += 1;
        } else {
            content.others += 1;
        }
    }
    content
}

/// A string value under HKLM (64-bit view); `None` if the key or value is missing.
fn read_registry(key: &str, value: &str) -> io::Result<Option<PathBuf>> {
    const KEY_WOW64_64KEY: u32 = 0x0100;
    /// `HRESULT_FROM_WIN32(ERROR_FILE_NOT_FOUND)`
    const NOT_FOUND: u32 = 0x8007_0002;

    let result = LOCAL_MACHINE
        .options()
        .read()
        .access(KEY_WOW64_64KEY)
        .open(key)
        .and_then(|key| key.get_hstring(value));
    match result {
        Ok(text) => Ok(Some(text.to_os_string().into())),
        Err(e) if e.code().0 as u32 == NOT_FOUND => Ok(None),
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
mod testing {
    use std::{
        env,
        fs::{self, File, OpenOptions},
        os::windows::fs::OpenOptionsExt,
        path::{Path, PathBuf},
        process,
        sync::atomic::{AtomicU32, Ordering},
    };

    /// A new empty folder, removed on drop.
    pub struct TempDir(PathBuf);

    impl TempDir {
        pub fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = env::temp_dir().join(format!("resonance-apo-{}-{id}", process::id()));
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }

        pub fn path(&self) -> &Path {
            &self.0
        }

        /// Sorted names of the entries in the folder.
        pub fn files(&self) -> Vec<String> {
            names(&self.0)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    pub fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    /// Opens a file the way APO does, which blocks a rename over it.
    pub fn open_like_apo(path: &Path) -> File {
        const FILE_SHARE_READ: u32 = 1;
        OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(path)
            .unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{names, open_like_apo, TempDir};
    use super::*;

    const PEACE: &[u8] = b"Include: peace.txt\r\n";
    const FLAT: &str = "Preamp: 0 dB\r\n";

    /// A temp folder in place of APO's config folder.
    struct Fixture {
        tmp: TempDir,
        apo: ApoConfig,
    }

    impl Fixture {
        /// Without a `config.txt`.
        fn empty() -> Self {
            let tmp = TempDir::new();
            let apo = ApoConfig::at(tmp.path());
            Self { tmp, apo }
        }

        fn with(config: &[u8]) -> Self {
            let fixture = Self::empty();
            fixture.set_config(config);
            fixture
        }

        fn set_config(&self, bytes: &[u8]) {
            fs::write(self.apo.config_path(), bytes).unwrap();
        }

        fn config(&self) -> Vec<u8> {
            fs::read(self.apo.config_path()).unwrap()
        }

        fn state(&self) -> ConfigState {
            self.apo.status().unwrap().config
        }

        fn ours(&self, name: &str) -> PathBuf {
            self.apo.our_dir().join(name)
        }
    }

    fn state_of(config: &str) -> ConfigState {
        Fixture::with(config.as_bytes()).state()
    }

    const NOT_SET_UP: ConfigState = ConfigState::NoInclude { has_backup: false };

    #[test]
    fn no_include() {
        assert_eq!(Fixture::empty().state(), NOT_SET_UP);
        for config in [
            "",
            "Include: peace.txt\r\n",
            "# Include: Resonance\\active.txt\r\n",
            "  # Include: Resonance\\active.txt\r\n",
            "include: Resonance\\active.txt\r\n",
            "Include Resonance\\active.txt\r\n",
            "Include: Resonance\\active.txt.bak\r\n",
        ] {
            assert_eq!(state_of(config), NOT_SET_UP, "{config:?}");
        }
    }

    #[test]
    fn ready() {
        for config in [
            OUR_CONFIG,
            "Include: Resonance\\active.txt",
            "  Include :   resonance\\ACTIVE.TXT  \n",
            "# Include: peace.txt\r\nno colon here\r\n\r\nInclude: Resonance\\active.txt\r\n",
        ] {
            assert_eq!(state_of(config), ConfigState::Ready, "{config:?}");
        }
    }

    #[test]
    fn other_content() {
        for config in [
            "Include: Resonance\\active.txt\r\nInclude: peace.txt\r\n",
            "Preamp: -6 dB\nInclude: Resonance\\active.txt\n",
            "Include: Resonance\\active.txt\r\nInclude: Resonance\\active.txt\r\n",
        ] {
            assert_eq!(state_of(config), ConfigState::OtherContent, "{config:?}");
        }
    }

    #[test]
    fn status_reports_active_file_and_serialises() {
        let f = Fixture::with(OUR_CONFIG.as_bytes());
        assert!(!f.apo.status().unwrap().active_exists);
        f.apo.write_active(FLAT).unwrap();
        let json = serde_json::to_value(f.apo.status().unwrap()).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "config": { "state": "ready" }, "active_exists": true })
        );
        let json = serde_json::to_value(NOT_SET_UP).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "state": "no_include", "has_backup": false })
        );
    }

    #[test]
    fn our_comment_line_is_ignored_by_apo() {
        let lines: Vec<_> = OUR_CONFIG.split_terminator("\r\n").collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].starts_with('#') && !lines[0].contains(':'));
        assert_eq!(lines[1], format!("Include: {INCLUDE_PATH}"));
    }

    #[test]
    fn setup_replaces_peace_and_restore_brings_it_back() {
        let f = Fixture::with(PEACE);
        f.apo.setup(FLAT).unwrap();
        assert_eq!(f.config(), OUR_CONFIG.as_bytes());
        assert_eq!(f.state(), ConfigState::Ready);
        assert_eq!(fs::read(f.ours("config-backup-001.txt")).unwrap(), PEACE);
        assert_eq!(fs::read_to_string(f.ours("active.txt")).unwrap(), FLAT);
        assert_eq!(f.tmp.files(), ["Resonance", "config.txt"]);

        f.apo.restore().unwrap();
        assert_eq!(f.config(), PEACE);
        assert_eq!(f.state(), ConfigState::NoInclude { has_backup: true });
        assert_eq!(
            names(&f.apo.our_dir()),
            ["active.txt", "config-backup-001.txt"]
        );
    }

    #[test]
    fn setup_twice_changes_nothing() {
        let f = Fixture::with(PEACE);
        f.apo.setup(FLAT).unwrap();
        // A hand-edited but ready file shows whether config.txt is written again.
        let edited = b"Include: resonance\\active.txt\n# mine";
        f.set_config(edited);
        f.apo.setup("Preamp: -9 dB\r\n").unwrap();
        assert_eq!(f.config(), edited);
        assert_eq!(fs::read_to_string(f.ours("active.txt")).unwrap(), FLAT);
        assert_eq!(
            names(&f.apo.our_dir()),
            ["active.txt", "config-backup-001.txt"]
        );
    }

    #[test]
    fn setup_without_config_makes_no_backup() {
        let f = Fixture::empty();
        f.apo.setup(FLAT).unwrap();
        assert_eq!(f.state(), ConfigState::Ready);
        assert_eq!(names(&f.apo.our_dir()), ["active.txt"]);
        assert!(matches!(f.apo.restore(), Err(Error::NoBackup)));
        assert_eq!(f.config(), OUR_CONFIG.as_bytes());
    }

    #[test]
    fn setup_keeps_an_existing_active_file() {
        let f = Fixture::with(PEACE);
        f.apo.write_active("Preamp: -3 dB\r\n").unwrap();
        f.apo.setup(FLAT).unwrap();
        assert_eq!(
            fs::read_to_string(f.ours("active.txt")).unwrap(),
            "Preamp: -3 dB\r\n"
        );
    }

    #[test]
    fn repair_makes_a_second_backup_and_restore_uses_it() {
        let f = Fixture::with(b"Preamp: -1 dB\r\n");
        f.apo.setup(FLAT).unwrap();
        f.set_config(PEACE);
        assert_eq!(f.state(), ConfigState::NoInclude { has_backup: true });

        f.apo.setup(FLAT).unwrap();
        assert_eq!(f.state(), ConfigState::Ready);
        assert_eq!(
            fs::read(f.ours("config-backup-001.txt")).unwrap(),
            b"Preamp: -1 dB\r\n"
        );
        assert_eq!(fs::read(f.ours("config-backup-002.txt")).unwrap(), PEACE);

        f.apo.restore().unwrap();
        assert_eq!(f.config(), PEACE);
    }

    #[test]
    fn restore_skips_backups_with_our_line() {
        let f = Fixture::with(PEACE);
        f.apo.setup(FLAT).unwrap();
        let stacked = b"Include: Resonance\\active.txt\r\nPreamp: -2 dB\r\n";
        f.set_config(stacked);
        f.apo.setup(FLAT).unwrap();
        assert_eq!(fs::read(f.ours("config-backup-002.txt")).unwrap(), stacked);

        f.apo.restore().unwrap();
        assert_eq!(f.config(), PEACE);
    }

    #[test]
    fn restore_without_a_fitting_backup_changes_nothing() {
        let stacked = b"Include: Resonance\\active.txt\r\nPreamp: -2 dB\r\n";
        let f = Fixture::with(stacked);
        f.apo.setup(FLAT).unwrap();
        assert!(matches!(f.apo.restore(), Err(Error::NoBackup)));
        assert_eq!(f.config(), OUR_CONFIG.as_bytes());
    }

    #[test]
    fn restore_is_refused_when_our_line_is_gone() {
        let f = Fixture::with(b"Preamp: -1 dB\r\n");
        f.apo.setup(FLAT).unwrap();
        f.set_config(PEACE);
        assert!(matches!(f.apo.restore(), Err(Error::NotIncluded)));
        assert_eq!(f.config(), PEACE);
    }

    #[test]
    fn ansi_bytes_survive_backup_and_restore() {
        // Windows-1252 "é", not valid UTF-8, and mixed line endings.
        let ansi = b"# caf\xe9\nInclude: \xe9galiseur.txt\r\n\r\n  \t";
        let f = Fixture::with(ansi);
        f.apo.setup(FLAT).unwrap();
        assert_eq!(fs::read(f.ours("config-backup-001.txt")).unwrap(), ansi);
        f.apo.restore().unwrap();
        assert_eq!(f.config(), ansi);
    }

    #[test]
    fn a_new_backup_gets_the_highest_number() {
        let f = Fixture::with(PEACE);
        fs::create_dir(f.apo.our_dir()).unwrap();
        fs::write(f.ours("config-backup-1000.txt"), "Preamp: -1 dB").unwrap();
        fs::write(f.ours("config-backup-999.txt"), "Preamp: -2 dB").unwrap();
        fs::write(f.ours("config-backup-mine.txt"), "Preamp: -3 dB").unwrap();
        f.apo.setup(FLAT).unwrap();
        assert_eq!(fs::read(f.ours("config-backup-1001.txt")).unwrap(), PEACE);
        f.apo.restore().unwrap();
        assert_eq!(f.config(), PEACE);
    }

    #[test]
    fn backup_numbers() {
        assert_eq!(backup_number("config-backup-007.txt"), Some(7));
        assert_eq!(backup_number("config-backup-1000.txt"), Some(1000));
        for name in [
            "config-backup-.txt",
            "config-backup-7.txt",
            "config-backup-+07.txt",
            "config-backup-0000000001.txt",
            "config-backup-001.txt.tmp",
            "active.txt",
        ] {
            assert_eq!(backup_number(name), None, "{name}");
        }
    }

    #[test]
    fn failed_setup_leaves_the_old_config() {
        let f = Fixture::with(PEACE);
        let reader = open_like_apo(&f.apo.config_path());
        assert!(f.apo.setup(FLAT).is_err());
        drop(reader);
        assert_eq!(f.config(), PEACE);
        assert_eq!(f.tmp.files(), ["Resonance", "config.txt"]);
    }

    #[test]
    fn denied_write_is_its_own_error() {
        let f = Fixture::empty();
        // Windows refuses to replace a folder with a file: ERROR_ACCESS_DENIED.
        fs::create_dir_all(f.ours("active.txt")).unwrap();
        let error = f.apo.write_active(FLAT).unwrap_err();
        assert!(
            matches!(&error, Error::AccessDenied { path } if *path == f.ours("active.txt")),
            "{error:?}"
        );
        assert_eq!(names(&f.apo.our_dir()), ["active.txt"]);
    }

    #[test]
    fn read_active_returns_the_bytes_or_none() {
        let f = Fixture::empty();
        assert_eq!(f.apo.read_active().unwrap(), None);
        fs::create_dir(f.apo.our_dir()).unwrap();
        assert_eq!(f.apo.read_active().unwrap(), None);
        // Not valid UTF-8.
        fs::write(f.ours("active.txt"), b"# caf\xe9\r\n").unwrap();
        assert_eq!(f.apo.read_active().unwrap().unwrap(), b"# caf\xe9\r\n");

        fs::remove_file(f.ours("active.txt")).unwrap();
        // Windows denies reading a folder as a file.
        fs::create_dir(f.ours("active.txt")).unwrap();
        assert!(matches!(
            f.apo.read_active(),
            Err(Error::AccessDenied { .. })
        ));
    }

    #[test]
    fn a_missing_apo_folder_is_not_created() {
        let tmp = TempDir::new();
        let apo = ApoConfig::at(tmp.path().join("gone"));
        assert!(matches!(apo.setup(FLAT), Err(Error::Io { .. })));
        assert!(tmp.files().is_empty());
    }

    /// Reads the registry only; passes with and without APO installed.
    #[test]
    fn locate_finds_an_existing_folder_or_nothing() {
        if let Some(apo) = ApoConfig::locate().unwrap() {
            assert!(apo.dir().is_dir());
        }
    }

    #[test]
    fn registry_strings() {
        let windows = read_registry(
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
            "SystemRoot",
        );
        assert!(windows.unwrap().unwrap().is_dir());
        assert_eq!(
            read_registry(r"SOFTWARE\Microsoft", "ResonanceNoSuchValue").unwrap(),
            None
        );
        assert_eq!(
            read_registry(r"SOFTWARE\ResonanceNoSuchKey", "ConfigPath").unwrap(),
            None
        );
    }
}
