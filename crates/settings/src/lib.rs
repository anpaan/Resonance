//! The EQ profiles on disk (FR-24): `eq.json` in the app's data folder. The app's own settings are
//! in [`app`].
//!
//! No error or problem here contains a profile name, so all of them can be logged.

pub mod app;

use std::{
    collections::HashSet,
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use eq::{check_preamp, EqProfile, Field, OutOfRange};
use serde::{Deserialize, Serialize};

pub const NAME_MAX_CHARS: usize = 60;

const VERSION: u64 = 1;
const FILE: &str = "eq.json";
const FIRST_PROFILE: &str = "Flat";

const RENAME_TRIES: u32 = 5;
const RENAME_PAUSE: Duration = Duration::from_millis(20);

pub type Result<T> = std::result::Result<T, Error>;

/// Why an operation was refused. The profiles are then as they were before.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the profile does not exist")]
    NoSuchProfile,
    #[error("the name is empty or longer than {NAME_MAX_CHARS} characters")]
    BadName,
    #[error(transparent)]
    OutOfRange(#[from] OutOfRange),
    #[error("the last profile cannot be deleted")]
    LastProfile,
    #[error("there are no profile ids left")]
    NoIdsLeft,
    #[error("could not save {}: {source}", path.display())]
    Save { path: PathBuf, source: io::Error },
}

/// Why the saved profiles are not in use.
#[derive(Debug, thiserror::Error)]
pub enum Problem {
    /// The file was renamed and a new store started.
    #[error("eq.json is damaged ({cause}), renamed to {renamed_to}")]
    Damaged { cause: Damage, renamed_to: String },
    /// The file is left alone and nothing is saved.
    #[error("eq.json has the newer version {0}")]
    NewerVersion(u64),
    /// The file is left alone and nothing is saved.
    #[error("cannot use eq.json: {0}")]
    Unreadable(#[source] io::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Damage {
    /// Only the place: serde's message can quote a profile name.
    #[error("not valid at line {line}, column {column}")]
    Json { line: usize, column: usize },
    #[error("unknown version")]
    Version,
    #[error("no profiles")]
    NoProfiles,
    #[error("bad profile id")]
    Id,
    #[error("bad profile name")]
    Name,
    #[error(transparent)]
    Value(#[from] OutOfRange),
    #[error("the selected profile does not exist")]
    Selected,
}

impl From<serde_json::Error> for Damage {
    fn from(error: serde_json::Error) -> Self {
        Self::Json {
            line: error.line(),
            column: error.column(),
        }
    }
}

/// The content of `eq.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Data {
    version: u64,
    /// Above every id ever given out, so that no id is used twice.
    next_id: u64,
    selected: String,
    bypass: bool,
    profiles: Vec<EqProfile>,
}

impl Data {
    fn new() -> Self {
        Self {
            version: VERSION,
            next_id: 2,
            selected: "1".into(),
            bypass: false,
            profiles: vec![EqProfile {
                id: "1".into(),
                name: FIRST_PROFILE.into(),
                preamp_db: 0.0,
                auto_preamp: true,
                filters: Vec::new(),
            }],
        }
    }

    fn position(&self, id: &str) -> Result<usize> {
        self.profiles
            .iter()
            .position(|p| p.id == id)
            .ok_or(Error::NoSuchProfile)
    }

    /// Adds the profile at the end and returns its new id.
    fn push(&mut self, mut profile: EqProfile) -> Result<String> {
        let id = self.next_id.to_string();
        self.next_id = self.next_id.checked_add(1).ok_or(Error::NoIdsLeft)?;
        profile.id = id.clone();
        self.profiles.push(profile);
        Ok(id)
    }

    fn check(&self) -> std::result::Result<(), Damage> {
        if self.profiles.is_empty() {
            return Err(Damage::NoProfiles);
        }
        let mut ids = HashSet::new();
        for profile in &self.profiles {
            // Compared as numbers, or "01" and "1" would count as different.
            let id = profile.id.parse::<u64>().map_err(|_| Damage::Id)?;
            if id.to_string() != profile.id || id >= self.next_id || !ids.insert(id) {
                return Err(Damage::Id);
            }
            clean_name(&profile.name).map_err(|_| Damage::Name)?;
            check_values(profile)?;
        }
        if self.position(&self.selected).is_err() {
            return Err(Damage::Selected);
        }
        Ok(())
    }
}

/// The EQ profiles, saved on every change. There is always at least one profile.
#[derive(Debug)]
pub struct EqStore {
    data: Data,
    /// `None` keeps the changes in memory only.
    dir: Option<PathBuf>,
    problem: Option<Problem>,
    loaded_from_file: bool,
}

impl EqStore {
    /// Loads the profiles from `dir`. A first start creates no file; the first change does.
    pub fn open(dir: impl Into<PathBuf>) -> Self {
        let dir = dir.into();
        let path = dir.join(FILE);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Self {
                    data: Data::new(),
                    dir: Some(dir),
                    problem: None,
                    loaded_from_file: false,
                }
            }
            Err(e) => return Self::in_memory(Problem::Unreadable(e)),
        };
        match parse(&bytes) {
            Ok(Loaded::Data(data)) => Self {
                data,
                dir: Some(dir),
                problem: None,
                loaded_from_file: true,
            },
            Ok(Loaded::Newer(version)) => Self::in_memory(Problem::NewerVersion(version)),
            Err(cause) => match set_aside(&dir) {
                Ok(renamed_to) => Self {
                    data: Data::new(),
                    dir: Some(dir),
                    problem: Some(Problem::Damaged { cause, renamed_to }),
                    loaded_from_file: false,
                },
                Err(e) => Self::in_memory(Problem::Unreadable(e)),
            },
        }
    }

    /// A new store that is never saved.
    pub fn in_memory(problem: Problem) -> Self {
        Self {
            data: Data::new(),
            dir: None,
            problem: Some(problem),
            loaded_from_file: false,
        }
    }

    pub fn problem(&self) -> Option<&Problem> {
        self.problem.as_ref()
    }

    /// False if `open` found no valid `eq.json`. Later saves do not change it.
    pub fn loaded_from_file(&self) -> bool {
        self.loaded_from_file
    }

    pub fn profiles(&self) -> &[EqProfile] {
        &self.data.profiles
    }

    /// Id of the selected profile.
    pub fn selected(&self) -> &str {
        &self.data.selected
    }

    pub fn selected_profile(&self) -> Option<&EqProfile> {
        self.data
            .profiles
            .iter()
            .find(|p| p.id == self.data.selected)
    }

    pub fn bypass(&self) -> bool {
        self.data.bypass
    }

    /// Adds a profile at the end: empty, or a copy of the profile `from`. Does not select it.
    pub fn create(&mut self, name: &str, from: Option<&str>) -> Result<()> {
        let name = clean_name(name)?;
        self.change(|data| {
            let mut profile = match from {
                Some(id) => data.profiles[data.position(id)?].clone(),
                None => EqProfile {
                    id: String::new(),
                    name: String::new(),
                    preamp_db: 0.0,
                    auto_preamp: true,
                    filters: Vec::new(),
                },
            };
            profile.name = name;
            data.push(profile)?;
            Ok(())
        })
    }

    /// Adds a profile with its values at the end and selects it, in one save. It gets a new id.
    pub fn add_selected(&mut self, mut profile: EqProfile) -> Result<()> {
        profile.name = clean_name(&profile.name)?;
        check_values(&profile)?;
        self.change(|data| {
            data.selected = data.push(profile)?;
            Ok(())
        })
    }

    /// Replaces the profile that has the same id.
    pub fn save(&mut self, mut profile: EqProfile) -> Result<()> {
        profile.name = clean_name(&profile.name)?;
        check_values(&profile)?;
        self.change(|data| {
            let i = data.position(&profile.id)?;
            data.profiles[i] = profile;
            Ok(())
        })
    }

    /// Deleting the selected profile selects the next one, or the new last one.
    pub fn delete(&mut self, id: &str) -> Result<()> {
        self.change(|data| {
            let i = data.position(id)?;
            if data.profiles.len() == 1 {
                return Err(Error::LastProfile);
            }
            data.profiles.remove(i);
            if data.selected == id {
                let neighbour = i.min(data.profiles.len() - 1);
                data.selected = data.profiles[neighbour].id.clone();
            }
            Ok(())
        })
    }

    pub fn select(&mut self, id: &str) -> Result<()> {
        self.change(|data| {
            data.position(id)?;
            data.selected = id.to_owned();
            Ok(())
        })
    }

    pub fn set_bypass(&mut self, on: bool) -> Result<()> {
        self.change(|data| {
            data.bypass = on;
            Ok(())
        })
    }

    /// Changes a copy, which takes effect only once it is saved.
    fn change(&mut self, action: impl FnOnce(&mut Data) -> Result<()>) -> Result<()> {
        let mut data = self.data.clone();
        action(&mut data)?;
        if let Some(dir) = &self.dir {
            write_json(dir, FILE, &data).map_err(|source| Error::Save {
                path: dir.join(FILE),
                source,
            })?;
        }
        self.data = data;
        Ok(())
    }
}

/// The trimmed name.
fn clean_name(name: &str) -> Result<String> {
    let name = name.trim();
    if (1..=NAME_MAX_CHARS).contains(&name.chars().count()) {
        Ok(name.to_owned())
    } else {
        Err(Error::BadName)
    }
}

fn check_values(profile: &EqProfile) -> std::result::Result<(), OutOfRange> {
    // Also with the auto preamp on, because the value is saved anyway.
    check_preamp(profile.preamp_db)?;
    for filter in &profile.filters {
        filter.check()?;
        // `check` ignores the gain of LP and HP, but JSON has no NaN: the file would be damaged.
        if !filter.gain_db.is_finite() {
            return Err(OutOfRange(Field::Gain));
        }
    }
    Ok(())
}

enum Loaded {
    Data(Data),
    Newer(u64),
}

fn parse(bytes: &[u8]) -> std::result::Result<Loaded, Damage> {
    /// Read first: the rest of a newer file can look different.
    #[derive(Deserialize)]
    struct Head {
        version: u64,
    }
    let Head { version } = serde_json::from_slice(bytes)?;
    if version > VERSION {
        return Ok(Loaded::Newer(version));
    }
    if version != VERSION {
        return Err(Damage::Version);
    }
    let data: Data = serde_json::from_slice(bytes)?;
    data.check()?;
    Ok(Loaded::Data(data))
}

/// Replaces `file` in `dir` in one step: after a crash it is the old one or the new one.
fn write_json(dir: &Path, file: &str, data: &impl Serialize) -> io::Result<()> {
    let json = serde_json::to_vec_pretty(data)?;
    fs::create_dir_all(dir)?;
    let temp = dir.join(format!("{file}.tmp"));
    let result = write_flushed(&temp, &json).and_then(|()| rename(&temp, &dir.join(file)));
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

/// Renames `eq.json` to the first free `eq-damaged-NNN.json` and returns that name.
fn set_aside(dir: &Path) -> io::Result<String> {
    let mut number = 1;
    loop {
        let name = format!("eq-damaged-{number:03}.json");
        let path = dir.join(&name);
        // A rename replaces an existing file, so first take the name with an empty file.
        match File::create_new(&path) {
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                number += 1;
                continue;
            }
            Err(e) => return Err(e),
        }
        let result = rename(&dir.join(FILE), &path);
        if result.is_err() {
            let _ = fs::remove_file(&path);
        }
        return result.map(|()| name);
    }
}

#[cfg(test)]
mod tests {
    use std::{
        env,
        fs::OpenOptions,
        os::windows::fs::OpenOptionsExt,
        process,
        sync::atomic::{AtomicU32, Ordering},
    };

    use eq::{Filter, FilterKind};
    use serde_json::{json, Value};

    use super::*;

    /// A data folder that does not exist yet, removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            Self(env::temp_dir().join(format!("resonance-settings-{}-{id}", process::id())))
        }

        /// With this `eq.json`.
        fn with(content: impl AsRef<[u8]>) -> Self {
            let tmp = Self::new();
            fs::create_dir(&tmp.0).unwrap();
            fs::write(tmp.file(), content).unwrap();
            tmp
        }

        fn open(&self) -> EqStore {
            EqStore::open(&self.0)
        }

        fn file(&self) -> PathBuf {
            self.0.join(FILE)
        }

        fn names(&self) -> Vec<String> {
            let mut names: Vec<_> = fs::read_dir(&self.0)
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const PK: Filter = Filter {
        enabled: true,
        kind: FilterKind::Pk,
        fc: 105.3,
        gain_db: 3.0,
        q: 0.71,
    };

    fn ids(store: &EqStore) -> Vec<&str> {
        store.profiles().iter().map(|p| p.id.as_str()).collect()
    }

    /// Flat, A and B with the ids 1, 2 and 3.
    fn three(tmp: &TempDir) -> EqStore {
        let mut store = tmp.open();
        store.create("A", None).unwrap();
        store.create("B", None).unwrap();
        store
    }

    /// The operation fails and changes neither the memory nor the file.
    fn rejected(
        tmp: &TempDir,
        store: &mut EqStore,
        action: impl FnOnce(&mut EqStore) -> Result<()>,
    ) -> Error {
        let data = store.data.clone();
        let file = fs::read(tmp.file()).unwrap();
        let error = action(store).unwrap_err();
        assert_eq!(store.data, data);
        assert_eq!(fs::read(tmp.file()).unwrap(), file);
        error
    }

    #[test]
    fn first_start_has_one_flat_profile() {
        let tmp = TempDir::new();
        let store = tmp.open();
        assert!(store.problem().is_none());
        assert!(!store.loaded_from_file());
        assert!(!store.bypass());
        assert_eq!(store.profiles().len(), 1);
        let flat = store.selected_profile().unwrap();
        assert_eq!(flat.name, "Flat");
        assert!(flat.auto_preamp && flat.filters.is_empty());
        assert_eq!(store.data.check(), Ok(()));
        assert!(!tmp.0.exists());
    }

    #[test]
    fn everything_is_there_after_loading_again() {
        let tmp = TempDir::new();
        let mut store = three(&tmp);
        store
            .save(EqProfile {
                id: "2".into(),
                name: " Tai nghe Ân ".into(),
                preamp_db: -6.3,
                auto_preamp: false,
                filters: vec![
                    PK,
                    // Needs all its digits.
                    Filter {
                        gain_db: 0.1 + 0.2,
                        q: 1.0 / 3.0,
                        ..PK
                    },
                ],
            })
            .unwrap();
        store.select("2").unwrap();
        store.set_bypass(true).unwrap();
        assert_eq!(store.selected_profile().unwrap().name, "Tai nghe Ân");

        let loaded = tmp.open();
        assert!(loaded.problem().is_none());
        assert!(loaded.loaded_from_file() && !store.loaded_from_file());
        assert_eq!(loaded.data, store.data);
        assert_eq!(tmp.names(), [FILE]);
    }

    #[test]
    fn the_file_format() {
        let tmp = TempDir::new();
        tmp.open().set_bypass(true).unwrap();
        let file: Value = serde_json::from_slice(&fs::read(tmp.file()).unwrap()).unwrap();
        assert_eq!(
            file,
            json!({
                "version": 1,
                "next_id": 2,
                "selected": "1",
                "bypass": true,
                "profiles": [{
                    "id": "1", "name": "Flat", "preamp_db": 0.0, "auto_preamp": true, "filters": []
                }],
            })
        );
    }

    #[test]
    fn create_adds_an_empty_profile_or_a_copy() {
        let tmp = TempDir::new();
        let mut store = three(&tmp);
        assert_eq!(ids(&store), ["1", "2", "3"]);
        assert_eq!(store.selected(), "1");
        let mut source = store.profiles()[1].clone();
        source.preamp_db = -2.0;
        source.auto_preamp = false;
        source.filters.push(PK);
        store.save(source.clone()).unwrap();

        store.create("  Copy ", Some("2")).unwrap();
        let copy = store.profiles().last().unwrap();
        assert_eq!((copy.id.as_str(), copy.name.as_str()), ("4", "Copy"));
        assert_eq!(
            (copy.preamp_db, copy.auto_preamp, &copy.filters),
            (source.preamp_db, source.auto_preamp, &source.filters)
        );

        let error = rejected(&tmp, &mut store, |s| s.create("C", Some("9")));
        assert!(matches!(error, Error::NoSuchProfile));
    }

    /// The id must be ignored.
    fn imported(name: &str) -> EqProfile {
        EqProfile {
            id: "1".into(),
            name: name.into(),
            preamp_db: -6.2,
            auto_preamp: false,
            filters: vec![PK],
        }
    }

    #[test]
    fn add_selected_adds_the_values_and_selects() {
        let tmp = TempDir::new();
        let mut store = three(&tmp);
        store.add_selected(imported(" Peace ")).unwrap();
        assert_eq!(ids(&store), ["1", "2", "3", "4"]);
        let expected = EqProfile {
            id: "4".into(),
            ..imported("Peace")
        };
        assert_eq!(store.selected_profile(), Some(&expected));
        assert_eq!(tmp.open().data, store.data);
    }

    #[test]
    fn a_failed_add_selected_changes_nothing() {
        let tmp = TempDir::new();
        let mut store = three(&tmp);
        let error = rejected(&tmp, &mut store, |s| s.add_selected(imported(" ")));
        assert!(matches!(error, Error::BadName));
        let bad = EqProfile {
            preamp_db: 13.0,
            ..imported("A")
        };
        let error = rejected(&tmp, &mut store, |s| s.add_selected(bad));
        assert!(matches!(error, Error::OutOfRange(_)));

        let reader = hold(&tmp.file());
        let error = rejected(&tmp, &mut store, |s| s.add_selected(imported("A")));
        assert!(matches!(error, Error::Save { .. }));
        drop(reader);
    }

    #[test]
    fn names_are_checked() {
        let tmp = TempDir::new();
        let mut store = three(&tmp);
        for name in ["", " \t", &"é".repeat(61)] {
            let error = rejected(&tmp, &mut store, |s| s.create(name, None));
            assert!(matches!(error, Error::BadName), "{name:?}");
            let mut profile = store.profiles()[0].clone();
            profile.name = name.into();
            let error = rejected(&tmp, &mut store, |s| s.save(profile));
            assert!(matches!(error, Error::BadName), "{name:?}");
        }
        // Characters, not bytes, and two profiles can have the same name.
        for _ in 0..2 {
            store
                .create(&format!(" {} ", "é".repeat(60)), None)
                .unwrap();
        }
    }

    #[test]
    fn save_rejects_bad_profiles() {
        let tmp = TempDir::new();
        let mut store = three(&tmp);
        let good = store.profiles()[1].clone();
        let lp = Filter {
            kind: FilterKind::Lp,
            gain_db: f64::NAN,
            ..PK
        };
        for (preamp_db, filter, field) in [
            (12.1, PK, Field::Preamp),
            (f64::NAN, PK, Field::Preamp),
            (0.0, Filter { fc: 9.0, ..PK }, Field::Fc),
            (0.0, Filter { q: 0.0, ..PK }, Field::Q),
            (0.0, lp, Field::Gain),
        ] {
            let bad = EqProfile {
                preamp_db,
                filters: vec![PK, filter],
                ..good.clone()
            };
            let error = rejected(&tmp, &mut store, |s| s.save(bad));
            assert!(
                matches!(error, Error::OutOfRange(OutOfRange(f)) if f == field),
                "{error:?}"
            );
        }
        let unknown = EqProfile {
            id: "9".into(),
            ..good
        };
        let error = rejected(&tmp, &mut store, |s| s.save(unknown));
        assert!(matches!(error, Error::NoSuchProfile));
    }

    #[test]
    fn delete_selects_a_neighbour_and_keeps_the_last_profile() {
        let tmp = TempDir::new();
        let mut store = three(&tmp);
        let error = rejected(&tmp, &mut store, |s| s.delete("9"));
        assert!(matches!(error, Error::NoSuchProfile));

        store.select("2").unwrap();
        store.delete("2").unwrap();
        assert_eq!(store.selected(), "3");
        store.create("C", None).unwrap();
        store.delete("1").unwrap();
        assert_eq!(store.selected(), "3");
        store.select("4").unwrap();
        store.delete("4").unwrap();
        assert_eq!(store.selected(), "3");

        let error = rejected(&tmp, &mut store, |s| s.delete("3"));
        assert!(matches!(error, Error::LastProfile));
    }

    #[test]
    fn select_needs_an_existing_profile() {
        let tmp = TempDir::new();
        let mut store = three(&tmp);
        store.select("3").unwrap();
        let error = rejected(&tmp, &mut store, |s| s.select("9"));
        assert!(matches!(error, Error::NoSuchProfile));
        assert_eq!(store.selected(), "3");
    }

    #[test]
    fn ids_are_never_used_again() {
        let tmp = TempDir::new();
        let mut store = three(&tmp);
        store.delete("3").unwrap();
        store.create("C", None).unwrap();
        assert_eq!(ids(&store), ["1", "2", "4"]);
        store.delete("4").unwrap();

        let mut store = tmp.open();
        store.create("D", None).unwrap();
        assert_eq!(ids(&store), ["1", "2", "5"]);
    }

    #[test]
    fn damaged_files_are_set_aside() {
        let good = serde_json::to_value(Data::new()).unwrap();
        let with = |pointer: &str, value: Value| {
            let mut file = good.clone();
            *file.pointer_mut(pointer).unwrap() = value;
            file.to_string()
        };
        let profile = |id: &str| json!({ "id": id, "name": "A", "preamp_db": 0.0, "auto_preamp": true, "filters": [] });
        let bad_filter =
            json!([{ "enabled": true, "kind": "pk", "fc": 5.0, "gain_db": 0.0, "q": 1.0 }]);
        for content in [
            String::new(),
            "{".into(),
            "{}".into(),
            with("/version", json!(0)),
            with("/version", json!("1")),
            with("/profiles", json!([])),
            with("/profiles", json!([profile("1"), profile("1")])),
            with("/profiles", json!([profile("1"), profile("01")])),
            with("/profiles", json!([profile("1"), profile("x")])),
            // The next new profile would get this id again.
            with("/profiles", json!([profile("1"), profile("2")])),
            with("/profiles/0/name", json!(" ")),
            with("/profiles/0/preamp_db", json!(13)),
            with("/profiles/0/filters", bad_filter),
            with("/selected", json!("7")),
        ] {
            let tmp = TempDir::with(&content);
            // An older damaged file must stay.
            fs::write(tmp.0.join("eq-damaged-001.json"), "older").unwrap();
            let mut store = tmp.open();
            assert!(
                matches!(store.problem(), Some(Problem::Damaged { renamed_to, .. })
                    if renamed_to == "eq-damaged-002.json"),
                "{content}"
            );
            assert_eq!(store.data, Data::new());
            assert_eq!(tmp.names(), ["eq-damaged-001.json", "eq-damaged-002.json"]);
            let read = |name| fs::read_to_string(tmp.0.join(name)).unwrap();
            assert_eq!(read("eq-damaged-001.json"), "older");
            assert_eq!(read("eq-damaged-002.json"), content);

            store.create("A", None).unwrap();
            let loaded = tmp.open();
            assert!(loaded.problem().is_none());
            assert_eq!(loaded.data, store.data);
        }
    }

    #[test]
    fn problems_do_not_quote_names() {
        let mut file = serde_json::to_value(Data::new()).unwrap();
        file["profiles"][0]["auto_preamp"] = json!("Secret");
        let tmp = TempDir::with(file.to_string());
        let text = tmp.open().problem().unwrap().to_string();
        assert!(
            text.contains("line 1") && !text.contains("Secret"),
            "{text}"
        );
    }

    /// Changes work, but only in memory.
    fn assert_not_saved(mut store: EqStore) {
        assert_eq!(store.data, Data::new());
        store.create("A", None).unwrap();
        store.select("2").unwrap();
        assert_eq!(store.selected_profile().unwrap().name, "A");
    }

    #[test]
    fn a_newer_file_is_left_alone() {
        let content = r#"{ "version": 2, "profiles": "different" }"#;
        let tmp = TempDir::with(content);
        let store = tmp.open();
        assert!(matches!(store.problem(), Some(Problem::NewerVersion(2))));
        assert_not_saved(store);
        assert_eq!(fs::read_to_string(tmp.file()).unwrap(), content);
        assert_eq!(tmp.names(), [FILE]);
    }

    #[test]
    fn an_unreadable_file_is_left_alone() {
        let tmp = TempDir::new();
        // Windows denies reading a folder as a file.
        fs::create_dir_all(tmp.file()).unwrap();
        let store = tmp.open();
        assert!(matches!(store.problem(), Some(Problem::Unreadable(_))));
        assert_not_saved(store);
        assert!(tmp.file().is_dir());
        assert_eq!(tmp.names(), [FILE]);
    }

    /// Lets others read, but not rename or replace.
    fn hold(path: &Path) -> File {
        const FILE_SHARE_READ: u32 = 1;
        OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(path)
            .unwrap()
    }

    #[test]
    fn a_damaged_file_that_cannot_be_renamed_is_left_alone() {
        let tmp = TempDir::with("{");
        let reader = hold(&tmp.file());
        let store = tmp.open();
        assert!(matches!(store.problem(), Some(Problem::Unreadable(_))));
        assert_not_saved(store);
        drop(reader);
        assert_eq!(fs::read_to_string(tmp.file()).unwrap(), "{");
        assert_eq!(tmp.names(), [FILE]);
    }

    #[test]
    fn a_failed_save_keeps_the_old_state() {
        let tmp = TempDir::new();
        let mut store = three(&tmp);
        let reader = hold(&tmp.file());
        let error = rejected(&tmp, &mut store, |s| s.create("C", None));
        assert!(matches!(error, Error::Save { .. }));
        assert_eq!(tmp.names(), [FILE]);

        drop(reader);
        store.create("C", None).unwrap();
        assert_eq!(ids(&store), ["1", "2", "3", "4"]);
    }
}
