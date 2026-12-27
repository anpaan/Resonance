//! Connecting to Equalizer APO: status, setup or repair, restore (FR-25, FR-77).

use std::sync::{Mutex, PoisonError};

use ::apo::{ApoConfig, ConfigState, Error};
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::eq_profiles;

const CHECK_FAILED: &str = "Could not read Equalizer APO's config.";
const CHANGE_FAILED: &str = "Could not change Equalizer APO's config. Try again.";

/// Held during every write in APO's config folder, `active.txt` included.
///
/// Lock order: the profiles (`eq_profiles::with`) first, then this.
#[derive(Default)]
pub struct WriteLock(Mutex<()>);

/// `apo::Status` for the UI, plus `not_installed`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum EqStatus {
    NotInstalled,
    NoInclude {
        has_backup: bool,
    },
    OtherContent,
    /// Without `active.txt` the connection does nothing.
    Ready {
        active_exists: bool,
    },
}

impl From<::apo::Status> for EqStatus {
    fn from(status: ::apo::Status) -> Self {
        match status.config {
            ConfigState::NoInclude { has_backup } => Self::NoInclude { has_backup },
            ConfigState::OtherContent => Self::OtherContent,
            ConfigState::Ready => Self::Ready {
                active_exists: status.active_exists,
            },
        }
    }
}

#[tauri::command]
pub async fn eq_status() -> Result<EqStatus, String> {
    tauri::async_runtime::spawn_blocking(|| check(find()?.as_ref()))
        .await
        .map_err(|_| CHECK_FAILED.to_string())?
}

/// Sets up or repairs, with the EQ profile in effect.
#[tauri::command]
pub async fn eq_setup(app: AppHandle) -> Result<EqStatus, String> {
    change_locked(app, "setup", set_up).await
}

#[tauri::command]
pub async fn eq_restore(app: AppHandle) -> Result<EqStatus, String> {
    change_locked(app, "restore", |apo, _| apo.restore()).await
}

/// `setup` keeps an existing `active.txt`, which can be old, so it is written first.
pub fn set_up(apo: &ApoConfig, text: &str) -> ::apo::Result<()> {
    apo.write_active(text)?;
    apo.setup(text)
}

/// Gets the text of the EQ profile in effect.
type Change = fn(&ApoConfig, &str) -> ::apo::Result<()>;

async fn change_locked(
    app: AppHandle,
    name: &'static str,
    action: Change,
) -> Result<EqStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        eq_profiles::with(&app, |profiles| {
            profiles.change_connection(|text| {
                locked(&app, || change(find()?.as_ref(), name, action, text))
            })
        })
    })
    .await
    .map_err(|_| CHANGE_FAILED.to_string())?
}

fn locked<T>(app: &AppHandle, write: impl FnOnce() -> T) -> T {
    let lock = app.state::<WriteLock>();
    // The lock guards no data, so a panic elsewhere does not matter.
    let _guard = lock.0.lock().unwrap_or_else(PoisonError::into_inner);
    write()
}

/// Writes `active.txt` if APO uses it. Call it with the profiles locked.
pub fn write_active(app: &AppHandle, text: &str) -> Result<(), String> {
    locked(app, || write_if_connected(find()?.as_ref(), text))
}

/// Not connected or not installed is no error: setup writes the text later.
pub fn write_if_connected(apo: Option<&ApoConfig>, text: &str) -> Result<(), String> {
    let Some(apo) = apo else { return Ok(()) };
    let status = apo.status().map_err(|error| check_failed(&error))?;
    if matches!(status.config, ConfigState::NoInclude { .. }) {
        return Ok(());
    }
    apo.write_active(text).map_err(|error| {
        log::error!("writing the EQ to Equalizer APO failed: {error}");
        apply_error(&error).to_string()
    })
}

/// Whether APO uses an `active.txt` with another text. Call it with the profiles locked:
/// every write holds that lock too.
pub fn active_differs(text: &str) -> Result<bool, String> {
    differs_if_connected(find()?.as_ref(), text)
}

/// Not connected, not installed or no `active.txt` is `false`: then no other EQ of ours plays.
pub fn differs_if_connected(apo: Option<&ApoConfig>, text: &str) -> Result<bool, String> {
    let Some(apo) = apo else { return Ok(false) };
    let status = apo.status().map_err(|error| check_failed(&error))?;
    if matches!(status.config, ConfigState::NoInclude { .. }) {
        return Ok(false);
    }
    let active = apo.read_active().map_err(|error| check_failed(&error))?;
    Ok(active.is_some_and(|active| active != text.as_bytes()))
}

/// APO's config folder, `None` if APO is not installed.
pub fn find() -> Result<Option<ApoConfig>, String> {
    // Lets a developer try setup without touching the real APO.
    #[cfg(debug_assertions)]
    if let Some(dir) = std::env::var_os("RESONANCE_APO_DIR") {
        let apo = ApoConfig::at(dir);
        return Ok(apo.dir().is_dir().then_some(apo));
    }
    ApoConfig::locate().map_err(|error| check_failed(&error))
}

fn check(apo: Option<&ApoConfig>) -> Result<EqStatus, String> {
    match apo {
        Some(apo) => apo
            .status()
            .map(EqStatus::from)
            .map_err(|error| check_failed(&error)),
        None => Ok(EqStatus::NotInstalled),
    }
}

fn change(
    apo: Option<&ApoConfig>,
    name: &str,
    action: Change,
    text: &str,
) -> Result<EqStatus, String> {
    if let Some(apo) = apo {
        action(apo, text).map_err(|error| {
            log::error!("Equalizer APO {name} failed: {error}");
            change_error(&error).to_string()
        })?;
        log::info!("Equalizer APO {name} done");
    } else {
        log::warn!("Equalizer APO {name} skipped: not installed");
    }
    check(apo)
}

fn check_failed(error: &Error) -> String {
    log::error!("Equalizer APO status check failed: {error}");
    check_error(error).to_string()
}

fn check_error(error: &Error) -> &'static str {
    match error {
        Error::AccessDenied { .. } => "Windows did not allow reading Equalizer APO's config.",
        Error::Registry(_) => "Could not check whether Equalizer APO is installed.",
        Error::Io { .. } | Error::NotIncluded | Error::NoBackup => CHECK_FAILED,
    }
}

fn apply_error(error: &Error) -> &'static str {
    match error {
        Error::AccessDenied { .. } => "Windows did not allow writing the EQ to Equalizer APO.",
        _ => "Could not write the EQ to Equalizer APO.",
    }
}

/// `config.txt` is replaced last, so after any of these it is unchanged.
fn change_error(error: &Error) -> &'static str {
    match error {
        Error::AccessDenied { .. } => "Windows did not allow the change. Nothing was changed.",
        Error::NotIncluded => {
            "Another app has replaced the config since, so it was not restored. Nothing was changed."
        }
        Error::NoBackup => "There is no previous config to restore. Nothing was changed.",
        Error::Io { .. } | Error::Registry(_) => CHANGE_FAILED,
    }
}

#[cfg(test)]
pub mod testing {
    use std::{
        env, fs,
        path::{Path, PathBuf},
        process,
    };

    pub const PEACE: &str = "Include: peace.txt\r\n";

    /// A temp folder in place of APO's config folder, removed on drop.
    pub struct TempApo(PathBuf);

    impl TempApo {
        pub fn new(name: &str) -> Self {
            let dir = env::temp_dir().join(format!("resonance-eq-setup-{}-{name}", process::id()));
            fs::create_dir(&dir).unwrap();
            fs::write(dir.join("config.txt"), PEACE).unwrap();
            Self(dir)
        }

        pub fn path(&self) -> &Path {
            &self.0
        }

        pub fn config(&self) -> PathBuf {
            self.0.join("config.txt")
        }

        pub fn active(&self) -> PathBuf {
            self.0.join(r"Resonance\active.txt")
        }
    }

    impl Drop for TempApo {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, io, path::PathBuf};

    use serde_json::json;

    use super::{
        testing::{TempApo, PEACE},
        *,
    };

    const TEXT: &str = "Preamp: -6.0 dB\n";

    fn setup(apo: &ApoConfig, text: &str) -> Result<EqStatus, String> {
        change(Some(apo), "setup", set_up, text)
    }

    fn restore(apo: &ApoConfig) -> Result<EqStatus, String> {
        change(Some(apo), "restore", |apo, _| apo.restore(), TEXT)
    }

    #[test]
    fn statuses_reach_the_ui() {
        let status = |config, active_exists| {
            EqStatus::from(::apo::Status {
                config,
                active_exists,
            })
        };
        for (status, expected) in [
            (EqStatus::NotInstalled, json!({ "state": "not_installed" })),
            (
                status(ConfigState::NoInclude { has_backup: false }, false),
                json!({ "state": "no_include", "has_backup": false }),
            ),
            (
                status(ConfigState::NoInclude { has_backup: true }, true),
                json!({ "state": "no_include", "has_backup": true }),
            ),
            (
                status(ConfigState::OtherContent, true),
                json!({ "state": "other_content" }),
            ),
            (
                status(ConfigState::Ready, true),
                json!({ "state": "ready", "active_exists": true }),
            ),
            (
                status(ConfigState::Ready, false),
                json!({ "state": "ready", "active_exists": false }),
            ),
        ] {
            assert_eq!(serde_json::to_value(status).unwrap(), expected);
        }
    }

    #[test]
    fn without_apo_nothing_is_done() {
        assert_eq!(check(None), Ok(EqStatus::NotInstalled));
        assert_eq!(
            change(None, "setup", set_up, TEXT),
            Ok(EqStatus::NotInstalled)
        );
    }

    #[test]
    fn changes_return_the_new_status() {
        let tmp = TempApo::new("changes");
        let config = tmp.config();
        let apo = ApoConfig::at(tmp.path());
        let ready = Ok(EqStatus::Ready {
            active_exists: true,
        });
        let not_connected = |has_backup| Ok(EqStatus::NoInclude { has_backup });
        assert_eq!(check(Some(&apo)), not_connected(false));

        assert_eq!(setup(&apo, TEXT), ready);
        let active = || fs::read_to_string(tmp.active()).unwrap();
        assert_eq!(active(), TEXT);

        // Peace takes over.
        fs::write(&config, PEACE).unwrap();
        assert_eq!(check(Some(&apo)), not_connected(true));
        assert_eq!(
            restore(&apo),
            Err(change_error(&Error::NotIncluded).to_string())
        );

        // The profile was changed meanwhile, which is not written while not connected.
        let changed = "Preamp: -3.0 dB\n";
        write_if_connected(Some(&apo), changed).unwrap();
        assert_eq!(active(), TEXT);
        assert_eq!(setup(&apo, changed), ready);
        assert_eq!(active(), changed);
        assert_eq!(restore(&apo), not_connected(true));
        assert_eq!(fs::read_to_string(&config).unwrap(), PEACE);
    }

    #[test]
    fn a_failed_check_is_an_error_not_a_missing_apo() {
        let tmp = TempApo::new("failed-check");
        let config = tmp.config();
        fs::remove_file(&config).unwrap();
        // Windows denies reading a folder as a file.
        fs::create_dir(&config).unwrap();
        assert_eq!(
            check(Some(&ApoConfig::at(tmp.path()))),
            Err("Windows did not allow reading Equalizer APO's config.".into())
        );
    }

    #[test]
    fn error_texts() {
        let path = || PathBuf::from("config.txt");
        let io_error = || io::Error::other("details");
        let denied = Error::AccessDenied { path: path() };
        let io = Error::Io {
            path: path(),
            source: io_error(),
        };
        let registry = Error::Registry(io_error());

        assert_eq!(
            change_error(&denied),
            "Windows did not allow the change. Nothing was changed."
        );
        assert_eq!(change_error(&io), CHANGE_FAILED);
        assert!(apply_error(&denied).contains("did not allow writing"));
        assert!(apply_error(&io).starts_with("Could not write"));
        assert!(change_error(&Error::NotIncluded).contains("Another app"));
        assert!(change_error(&Error::NoBackup).contains("no previous config"));

        // Reading changes nothing, so it must not talk about a change.
        assert!(check_error(&denied).contains("did not allow reading"));
        assert_eq!(check_error(&io), CHECK_FAILED);
        assert!(check_error(&registry).contains("is installed"));
    }
}
