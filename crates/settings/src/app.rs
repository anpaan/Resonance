//! The app's own settings on disk (FR-72): `settings.json` in the app's data folder.

use std::{fs, io, path::PathBuf};

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;

use super::write_json;

/// Only for changes that an older app would read wrongly. A new field does not need a new one.
const VERSION: u64 = 1;
const FILE: &str = "settings.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    /// From the album cover.
    #[default]
    Cover,
    Teal,
    Amber,
    Blue,
    Rose,
}

/// An enum that is one of a few numbers in JSON.
macro_rules! number_choice {
    ($(#[$meta:meta])* $name:ident {
        $($(#[$variant_meta:meta])* $variant:ident = $number:literal,)+
    }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
        #[serde(into = "u16", try_from = "u16")]
        pub enum $name {
            $($(#[$variant_meta])* $variant = $number,)+
        }

        impl From<$name> for u16 {
            fn from(value: $name) -> Self {
                value as u16
            }
        }

        impl TryFrom<u16> for $name {
            type Error = String;

            fn try_from(number: u16) -> Result<Self, String> {
                match number {
                    $($number => Ok(Self::$variant),)+
                    _ => Err(format!("{number} is not one of the choices")),
                }
            }
        }
    };
}

number_choice! {
    /// How many bars there are.
    Bands {
        B32 = 32,
        #[default]
        B64 = 64,
        B96 = 96,
        B128 = 128,
    }
}

number_choice! {
    /// How far down the dB axis goes from 0 dBFS.
    Range {
        Db60 = 60,
        Db75 = 75,
        #[default]
        Db90 = 90,
    }
}

number_choice! {
    /// How fast bars and peaks fall, in dB per second.
    Decay {
        Slow = 20,
        #[default]
        Normal = 40,
        Fast = 80,
    }
}

/// How the spectrum looks (FR-44).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Visualizer {
    pub bands: Bands,
    pub range: Range,
    pub decay: Decay,
    pub peak_hold: bool,
}

impl Default for Visualizer {
    fn default() -> Self {
        Self {
            bands: Bands::default(),
            range: Range::default(),
            decay: Decay::default(),
            peak_hold: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AppSettings {
    pub theme: Theme,
    pub accent: Accent,
    pub visualizer: Visualizer,
}

impl AppSettings {
    /// A missing or unknown value gives the default for that field only.
    fn from_json(json: &Value) -> Self {
        fn field<T: DeserializeOwned>(json: &Value, name: &str, default: T) -> T {
            json.get(name)
                .and_then(|value| T::deserialize(value).ok())
                .unwrap_or(default)
        }
        let default = Self::default();
        let visualizer = json.get("visualizer").unwrap_or(&Value::Null);
        Self {
            theme: field(json, "theme", default.theme),
            accent: field(json, "accent", default.accent),
            visualizer: Visualizer {
                bands: field(visualizer, "bands", default.visualizer.bands),
                range: field(visualizer, "range", default.visualizer.range),
                decay: field(visualizer, "decay", default.visualizer.decay),
                peak_hold: field(visualizer, "peak_hold", default.visualizer.peak_hold),
            },
        }
    }
}

/// Why the saved settings are not in use.
#[derive(Debug, thiserror::Error)]
pub enum AppProblem {
    /// The next change replaces the file.
    #[error("settings.json is damaged: {0}")]
    Damaged(#[source] serde_json::Error),
    /// The file is left alone and nothing is saved.
    #[error("settings.json has the newer version {0}")]
    NewerVersion(Value),
    /// The file is left alone and nothing is saved.
    #[error("cannot read settings.json: {0}")]
    Unreadable(#[source] io::Error),
}

#[derive(Debug, thiserror::Error)]
pub enum AppSaveError {
    #[error("settings.json is left alone, see the problem found when it was loaded")]
    LeftAlone,
    #[error("could not save {}: {source}", path.display())]
    Write { path: PathBuf, source: io::Error },
}

/// The settings in use, saved on every change.
#[derive(Debug)]
pub struct AppSettingsStore {
    settings: AppSettings,
    /// `None` keeps the changes in memory only.
    dir: Option<PathBuf>,
    problem: Option<AppProblem>,
}

impl AppSettingsStore {
    /// Loads the settings from `dir`. A first start creates no file; the first change does.
    pub fn open(dir: impl Into<PathBuf>) -> Self {
        let dir = dir.into();
        let bytes = match fs::read(dir.join(FILE)) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Self {
                    settings: AppSettings::default(),
                    dir: Some(dir),
                    problem: None,
                }
            }
            Err(e) => return Self::in_memory(AppProblem::Unreadable(e)),
        };
        match serde_json::from_slice::<Value>(&bytes) {
            Ok(json) => match json.get("version") {
                Some(version) if version.as_f64().is_some_and(|v| v > VERSION as f64) => {
                    Self::in_memory(AppProblem::NewerVersion(version.clone()))
                }
                _ => Self {
                    settings: AppSettings::from_json(&json),
                    dir: Some(dir),
                    problem: None,
                },
            },
            Err(e) => Self {
                settings: AppSettings::default(),
                dir: Some(dir),
                problem: Some(AppProblem::Damaged(e)),
            },
        }
    }

    /// The defaults, never saved.
    pub fn in_memory(problem: AppProblem) -> Self {
        Self {
            settings: AppSettings::default(),
            dir: None,
            problem: Some(problem),
        }
    }

    pub fn problem(&self) -> Option<&AppProblem> {
        self.problem.as_ref()
    }

    pub fn settings(&self) -> &AppSettings {
        &self.settings
    }

    /// The new settings are in use even if saving them fails.
    pub fn set(&mut self, settings: AppSettings) -> Result<(), AppSaveError> {
        #[derive(Serialize)]
        struct Content<'a> {
            version: u64,
            #[serde(flatten)]
            settings: &'a AppSettings,
        }

        self.settings = settings;
        let dir = self.dir.as_ref().ok_or(AppSaveError::LeftAlone)?;
        let content = Content {
            version: VERSION,
            settings: &self.settings,
        };
        write_json(dir, FILE, &content).map_err(|source| AppSaveError::Write {
            path: dir.join(FILE),
            source,
        })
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

    use serde_json::json;

    use super::*;

    /// No value is the default.
    const CHANGED: AppSettings = AppSettings {
        theme: Theme::Light,
        accent: Accent::Rose,
        visualizer: Visualizer {
            bands: Bands::B128,
            range: Range::Db60,
            decay: Decay::Fast,
            peak_hold: false,
        },
    };

    /// A data folder that does not exist yet, removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            Self(env::temp_dir().join(format!("resonance-app-settings-{}-{id}", process::id())))
        }

        /// With this `settings.json`.
        fn with(content: &str) -> Self {
            let tmp = Self::new();
            fs::create_dir(&tmp.0).unwrap();
            fs::write(tmp.file(), content).unwrap();
            tmp
        }

        fn open(&self) -> AppSettingsStore {
            AppSettingsStore::open(&self.0)
        }

        fn file(&self) -> PathBuf {
            self.0.join(FILE)
        }

        fn text(&self) -> String {
            fs::read_to_string(self.file()).unwrap()
        }

        fn names(&self) -> Vec<String> {
            fs::read_dir(&self.0)
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect()
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn no_file_gives_the_defaults_and_creates_nothing() {
        let tmp = TempDir::new();
        let store = tmp.open();
        assert_eq!(
            *store.settings(),
            AppSettings {
                theme: Theme::Dark,
                accent: Accent::Cover,
                visualizer: Visualizer {
                    bands: Bands::B64,
                    range: Range::Db90,
                    decay: Decay::Normal,
                    peak_hold: true,
                },
            }
        );
        assert!(store.problem().is_none());
        assert!(!tmp.0.exists());
    }

    #[test]
    fn every_value_is_there_after_loading_again() {
        let tmp = TempDir::new();
        for (theme, theme_text) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
            for (accent, accent_text) in [
                (Accent::Cover, "cover"),
                (Accent::Teal, "teal"),
                (Accent::Amber, "amber"),
                (Accent::Blue, "blue"),
                (Accent::Rose, "rose"),
            ] {
                let settings = AppSettings {
                    theme,
                    accent,
                    ..CHANGED
                };
                tmp.open().set(settings.clone()).unwrap();
                assert_eq!(
                    serde_json::from_str::<Value>(&tmp.text()).unwrap(),
                    json!({
                        "version": 1,
                        "theme": theme_text,
                        "accent": accent_text,
                        "visualizer": { "bands": 128, "range": 60, "decay": 80, "peak_hold": false },
                    })
                );
                let store = tmp.open();
                assert_eq!(*store.settings(), settings);
                assert!(store.problem().is_none());
            }
        }
        assert_eq!(tmp.names(), [FILE]);
    }

    #[test]
    fn every_visualizer_value_is_there_after_loading_again() {
        fn check(name: &str, value: Value, change: impl FnOnce(&mut Visualizer)) {
            let tmp = TempDir::new();
            let mut settings = CHANGED;
            change(&mut settings.visualizer);
            tmp.open().set(settings.clone()).unwrap();
            let json: Value = serde_json::from_str(&tmp.text()).unwrap();
            assert_eq!(json["visualizer"][name], value);
            assert_eq!(*tmp.open().settings(), settings);
        }
        check("bands", json!(32), |v| v.bands = Bands::B32);
        check("bands", json!(64), |v| v.bands = Bands::B64);
        check("bands", json!(96), |v| v.bands = Bands::B96);
        check("bands", json!(128), |v| v.bands = Bands::B128);
        check("range", json!(60), |v| v.range = Range::Db60);
        check("range", json!(75), |v| v.range = Range::Db75);
        check("range", json!(90), |v| v.range = Range::Db90);
        check("decay", json!(20), |v| v.decay = Decay::Slow);
        check("decay", json!(40), |v| v.decay = Decay::Normal);
        check("decay", json!(80), |v| v.decay = Decay::Fast);
        check("peak_hold", json!(true), |v| v.peak_hold = true);
        check("peak_hold", json!(false), |v| v.peak_hold = false);
    }

    /// Loads a file with this `visualizer`. The theme and accent in it must be kept.
    fn load_visualizer(visualizer: Option<Value>) -> Visualizer {
        let mut json = json!({ "version": 1, "theme": "light", "accent": "rose" });
        if let Some(visualizer) = visualizer {
            json["visualizer"] = visualizer;
        }
        let store = TempDir::with(&json.to_string()).open();
        assert!(store.problem().is_none(), "{json}");
        let settings = store.settings().clone();
        assert_eq!(settings.theme, Theme::Light, "{json}");
        assert_eq!(settings.accent, Accent::Rose, "{json}");
        settings.visualizer
    }

    #[test]
    fn a_missing_visualizer_gives_its_defaults_only() {
        for visualizer in [None, Some(json!(null)), Some(json!(7)), Some(json!({}))] {
            assert_eq!(load_visualizer(visualizer), Visualizer::default());
        }
    }

    #[test]
    fn a_bad_visualizer_value_gives_the_default_for_that_field_only() {
        let good = json!({ "bands": 128, "range": 60, "decay": 80, "peak_hold": false });
        assert_eq!(load_visualizer(Some(good.clone())), CHANGED.visualizer);
        for name in ["bands", "range", "decay", "peak_hold"] {
            let mut expected = CHANGED.visualizer;
            match name {
                "bands" => expected.bands = Bands::B64,
                "range" => expected.range = Range::Db90,
                "decay" => expected.decay = Decay::Normal,
                _ => expected.peak_hold = true,
            }
            let mut without = good.clone();
            without.as_object_mut().unwrap().remove(name);
            assert_eq!(load_visualizer(Some(without)), expected, "no {name}");
            for bad in ["null", "0", "65", "-60", "64.5", "1e9", "\"64\"", "[]"] {
                let mut with_bad = good.clone();
                with_bad[name] = serde_json::from_str(bad).unwrap();
                assert_eq!(load_visualizer(Some(with_bad)), expected, "{name}: {bad}");
            }
        }
    }

    #[test]
    fn an_unknown_or_missing_value_gives_the_default_for_that_field_only() {
        for (content, theme, accent) in [
            (
                r#"{ "version": 1, "theme": "sepia", "accent": "rose" }"#,
                Theme::Dark,
                Accent::Rose,
            ),
            (
                r#"{ "version": 1, "theme": "light", "accent": 7 }"#,
                Theme::Light,
                Accent::Cover,
            ),
            (
                r#"{ "version": 1, "theme": "light" }"#,
                Theme::Light,
                Accent::Cover,
            ),
            (r#"{ "accent": "blue" }"#, Theme::Dark, Accent::Blue),
            ("[]", Theme::Dark, Accent::Cover),
        ] {
            let store = TempDir::with(content).open();
            assert_eq!(
                *store.settings(),
                AppSettings {
                    theme,
                    accent,
                    ..AppSettings::default()
                },
                "{content}"
            );
            assert!(store.problem().is_none(), "{content}");
        }
    }

    #[test]
    fn an_extra_field_does_not_matter() {
        let tmp =
            TempDir::with(r#"{ "version": 1, "theme": "light", "accent": "rose", "tray": true }"#);
        let mut store = tmp.open();
        assert_eq!(store.settings().theme, Theme::Light);
        assert_eq!(store.settings().accent, Accent::Rose);
        assert!(store.problem().is_none());
        store.set(AppSettings::default()).unwrap();
        assert_eq!(*tmp.open().settings(), AppSettings::default());
    }

    #[test]
    fn a_damaged_file_is_replaced_by_the_next_change() {
        for content in ["", "{", r#"{ "version": 1, "theme": "light" "#] {
            let tmp = TempDir::with(content);
            let mut store = tmp.open();
            assert!(matches!(store.problem(), Some(AppProblem::Damaged(_))));
            assert_eq!(*store.settings(), AppSettings::default());
            assert_eq!(tmp.text(), content);
            store.set(CHANGED).unwrap();
            assert_eq!(*tmp.open().settings(), CHANGED);
            assert_eq!(tmp.names(), [FILE]);
        }
    }

    fn assert_not_saved(mut store: AppSettingsStore) {
        assert_eq!(*store.settings(), AppSettings::default());
        assert!(matches!(store.set(CHANGED), Err(AppSaveError::LeftAlone)));
        assert_eq!(*store.settings(), CHANGED);
    }

    #[test]
    fn a_newer_file_is_never_overwritten() {
        for version in ["2", "1.5", "99999999999999999999"] {
            let content = format!(r#"{{ "version": {version}, "theme": "light" }}"#);
            let tmp = TempDir::with(&content);
            let store = tmp.open();
            assert!(matches!(store.problem(), Some(AppProblem::NewerVersion(_))));
            assert_not_saved(store);
            assert_eq!(tmp.text(), content);
            assert_eq!(tmp.names(), [FILE]);
        }
    }

    #[test]
    fn an_unreadable_file_is_never_overwritten() {
        let tmp = TempDir::new();
        // Windows denies reading a folder as a file.
        fs::create_dir_all(tmp.file()).unwrap();
        let store = tmp.open();
        assert!(matches!(store.problem(), Some(AppProblem::Unreadable(_))));
        assert_not_saved(store);
        assert!(tmp.file().is_dir());
        assert_eq!(tmp.names(), [FILE]);
    }

    #[test]
    fn a_failed_save_keeps_the_file_and_the_next_one_can_work() {
        const FILE_SHARE_READ: u32 = 1;
        let tmp = TempDir::new();
        let mut store = tmp.open();
        store.set(AppSettings::default()).unwrap();
        let before = tmp.text();
        // Lets others read, but not replace.
        let reader = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(tmp.file())
            .unwrap();
        assert!(matches!(
            store.set(CHANGED),
            Err(AppSaveError::Write { .. })
        ));
        assert_eq!(*store.settings(), CHANGED);
        assert_eq!(tmp.text(), before);
        assert_eq!(tmp.names(), [FILE]);

        drop(reader);
        store.set(CHANGED).unwrap();
        assert_eq!(*tmp.open().settings(), CHANGED);
    }
}
