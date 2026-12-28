//! Commands to find a headphone's EQ at AutoEQ (FR-30, FR-31, FR-32). `eq_import` adds it.
//!
//! The log must not contain a query, a headphone's name or its path.

use std::sync::{Mutex, PoisonError};

use ::eq::{apo::ParsedEq, Filter};
use autoeq::{AutoEq, Entry, Error, IndexStatus};
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::{eq_import::Skipped, eq_profiles::data_dir};

const USER_AGENT: &str = concat!(
    "Resonance/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/anpaan/Resonance)"
);

const OFFLINE: &str = "No connection to AutoEQ. Check your internet connection and try again.";
const NOT_FOUND: &str = "This is not available at AutoEQ.";
const FAILED: &str = "Could not read the answer from AutoEQ. Try again later.";

/// Opened by the first command, which comes when the user opens the search (NFR-6). It is locked
/// during a download, so never take another lock while holding it.
#[derive(Default)]
pub struct Shared(Mutex<Option<AutoEq>>);

/// Like `eq_import::Picked`, without a name.
#[derive(Debug, PartialEq, Serialize)]
pub struct Found {
    preamp_db: Option<f64>,
    filters: Vec<Filter>,
    skipped: Vec<Skipped>,
}

impl From<ParsedEq> for Found {
    fn from(eq: ParsedEq) -> Self {
        Self {
            preamp_db: eq.preamp_db,
            filters: eq.filters,
            skipped: eq.skipped.into_iter().map(Skipped::from).collect(),
        }
    }
}

#[tauri::command]
pub async fn autoeq_load(app: AppHandle, refresh: bool) -> Result<IndexStatus, String> {
    run(app, move |autoeq| autoeq.load(refresh)).await
}

#[tauri::command]
pub async fn autoeq_search(app: AppHandle, query: String) -> Result<Vec<Entry>, String> {
    run(app, move |autoeq| autoeq.search(&query)).await
}

#[tauri::command]
pub async fn autoeq_fetch(app: AppHandle, path: String) -> Result<Found, String> {
    run(app, move |autoeq| autoeq.fetch(&path).map(Found::from)).await
}

/// Runs `f` on a worker thread, because it can wait for a download.
async fn run<T: Send + 'static>(
    app: AppHandle,
    f: impl FnOnce(&mut AutoEq) -> autoeq::Result<T> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = data_dir(&app).map_err(|error| {
            log::error!("no data folder for AutoEQ: {error}");
            FAILED.to_string()
        })?;
        let shared = app.state::<Shared>();
        let mut guard = shared.0.lock().unwrap_or_else(PoisonError::into_inner);
        let autoeq = guard.get_or_insert_with(|| AutoEq::open(dir.join("autoeq"), USER_AGENT));
        f(autoeq).map_err(|error| {
            log::warn!("AutoEQ: {error}");
            error_text(&error).to_string()
        })
    })
    .await
    .map_err(|_| FAILED.to_string())?
}

fn error_text(error: &Error) -> &'static str {
    match error {
        Error::Unreachable(_) => OFFLINE,
        Error::NotFound => NOT_FOUND,
        Error::Status(_) | Error::NotInIndex | Error::BadData(_) | Error::TooLarge(_) => FAILED,
    }
}

#[cfg(test)]
mod tests {
    use std::{env, fs, process};

    use serde_json::json;

    use super::*;

    #[test]
    fn errors_become_texts() {
        for (error, text) in [
            (Error::Unreachable("timeout".into()), OFFLINE),
            (Error::NotFound, NOT_FOUND),
            (Error::Status(500), FAILED),
            (Error::NotInIndex, FAILED),
            (Error::BadData("not UTF-8"), FAILED),
            (Error::TooLarge(5), FAILED),
        ] {
            assert_eq!(error_text(&error), text, "{error}");
        }
    }

    /// Neither the text for the user nor the one for the log.
    #[test]
    fn errors_do_not_say_what_was_asked_for() {
        let dir = env::temp_dir().join(format!("resonance-auto-eq-{}", process::id()));
        fs::create_dir_all(&dir).unwrap();
        let lines: String = (0..1000)
            .map(|i| format!("- [Test {i}](./tester/in-ear/Test%20{i}) by tester\n"))
            .collect();
        fs::write(dir.join("index.md"), &lines).unwrap();
        // A current index, so that nothing is downloaded.
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let info = json!({ "etag": null, "date": now, "bytes": lines.len() });
        fs::write(dir.join("index.json"), info.to_string()).unwrap();

        let error = AutoEq::open(&dir, USER_AGENT)
            .fetch("someone/in-ear/Secret%20Phone")
            .unwrap_err();
        fs::remove_dir_all(&dir).unwrap();
        assert!(matches!(error, Error::NotInIndex), "{error}");
        for text in [error.to_string(), error_text(&error).to_string()] {
            assert!(!text.contains("Secret") && !text.contains("in-ear"));
        }
    }

    #[test]
    fn the_answers_as_json() {
        let text = "Preamp: -6.2 dB\nFilter 1: ON PK Fc 100 Hz Gain 3 dB Q 1.5\nInclude: x.txt";
        assert_eq!(
            serde_json::to_value(Found::from(::eq::apo::parse(text))).unwrap(),
            json!({
                "preamp_db": -6.2,
                "filters": [{ "enabled": true, "kind": "pk", "fc": 100.0, "gain_db": 3.0, "q": 1.5 }],
                "skipped": [{
                    "line": 3, "text": "Include: x.txt", "reason": "command Include is not supported"
                }],
            })
        );
        let status = IndexStatus {
            entries: 1000,
            date: None,
            stale: true,
        };
        assert_eq!(
            serde_json::to_value(status).unwrap(),
            json!({ "entries": 1000, "date": null, "stale": true })
        );
    }
}
