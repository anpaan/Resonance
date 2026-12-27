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

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AppSettings {
    pub theme: Theme,
    pub accent: Accent,
}

impl AppSettings {
    /// A missing or unknown value gives the default for that field only.
    fn from_json(json: &Value) -> Self {
        fn field<T: DeserializeOwned + Default>(json: &Value, name: &str) -> T {
            json.get(name)
                .and_then(|value| T::deserialize(value).ok())
                .unwrap_or_default()
        }
        Self {
            theme: field(json, "theme"),
            accent: field(json, "accent"),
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

    const LIGHT_ROSE: AppSettings = AppSettings {
        theme: Theme::Light,
        accent: Accent::Rose,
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
                accent: Accent::Cover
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
                let settings = AppSettings { theme, accent };
                tmp.open().set(settings.clone()).unwrap();
                assert_eq!(
                    serde_json::from_str::<Value>(&tmp.text()).unwrap(),
                    json!({ "version": 1, "theme": theme_text, "accent": accent_text })
                );
                let store = tmp.open();
                assert_eq!(*store.settings(), settings);
                assert!(store.problem().is_none());
            }
        }
        assert_eq!(tmp.names(), [FILE]);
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
                AppSettings { theme, accent },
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
        assert_eq!(*store.settings(), LIGHT_ROSE);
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
            store.set(LIGHT_ROSE).unwrap();
            assert_eq!(*tmp.open().settings(), LIGHT_ROSE);
            assert_eq!(tmp.names(), [FILE]);
        }
    }

    fn assert_not_saved(mut store: AppSettingsStore) {
        assert_eq!(*store.settings(), AppSettings::default());
        assert!(matches!(
            store.set(LIGHT_ROSE),
            Err(AppSaveError::LeftAlone)
        ));
        assert_eq!(*store.settings(), LIGHT_ROSE);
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
            store.set(LIGHT_ROSE),
            Err(AppSaveError::Write { .. })
        ));
        assert_eq!(*store.settings(), LIGHT_ROSE);
        assert_eq!(tmp.text(), before);
        assert_eq!(tmp.names(), [FILE]);

        drop(reader);
        store.set(LIGHT_ROSE).unwrap();
        assert_eq!(*tmp.open().settings(), LIGHT_ROSE);
    }
}
