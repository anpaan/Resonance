//! The app settings (FR-72): commands, and the main window, which starts with them.

use std::{
    io,
    sync::{Mutex, PoisonError},
};

use settings::app::{AppProblem, AppSettings, AppSettingsStore, Theme};
use tauri::{window::Color, App, AppHandle, Manager, WebviewWindowBuilder};

use crate::eq_profiles::data_dir;

const NOT_SAVED: &str = "Could not save the settings.";

/// `--bg` in `ui/src/app.css`: the window shows it until the page is there.
const DARK_BACKGROUND: Color = Color(0x13, 0x15, 0x18, 0xff);
const LIGHT_BACKGROUND: Color = Color(0xf6, 0xf7, 0xf8, 0xff);

pub struct Settings(Mutex<AppSettingsStore>);

impl Settings {
    fn with<T>(&self, f: impl FnOnce(&mut AppSettingsStore) -> T) -> T {
        f(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// Loads the settings and opens the main window in the saved theme.
pub fn start(app: &App) -> Result<(), Box<dyn std::error::Error>> {
    let store = match data_dir(app.handle()) {
        Ok(dir) => AppSettingsStore::open(dir),
        Err(error) => AppSettingsStore::in_memory(AppProblem::Unreadable(io::Error::other(error))),
    };
    if let Some(problem) = store.problem() {
        log::error!("app settings: {problem}");
    }
    let settings = store.settings().clone();
    // Before the window, whose page calls the commands.
    app.manage(Settings(Mutex::new(store)));

    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == "main")
        .ok_or("no main window in the config")?;
    let (theme, background) = match settings.theme {
        Theme::Dark => (tauri::Theme::Dark, DARK_BACKGROUND),
        Theme::Light => (tauri::Theme::Light, LIGHT_BACKGROUND),
    };
    WebviewWindowBuilder::from_config(app.handle(), config)?
        .theme(Some(theme))
        .background_color(background)
        .initialization_script(start_script(&settings)?)
        .build()?;
    Ok(())
}

/// Runs before the page is read. The page's own script would set the theme too late: the empty
/// page can be drawn before it runs.
fn start_script(settings: &AppSettings) -> serde_json::Result<String> {
    let json = serde_json::to_string(settings)?;
    Ok(format!(
        "(() => {{
  const settings = {json}
  window.__RESONANCE_SETTINGS__ = settings
  const setTheme = () => {{
    const root = document.documentElement
    if (root) root.dataset.theme = settings.theme
    return root !== null
  }}
  if (setTheme()) return
  const observer = new MutationObserver(() => {{
    if (setTheme()) observer.disconnect()
  }})
  observer.observe(document, {{ childList: true }})
}})()"
    ))
}

#[tauri::command]
pub fn settings_get(settings: tauri::State<'_, Settings>) -> AppSettings {
    settings.with(|store| store.settings().clone())
}

/// Saves all settings. They are in use until the app closes even if this fails.
#[tauri::command]
pub async fn settings_set(app: AppHandle, settings: AppSettings) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Settings>().with(|store| store.set(settings))
    })
    .await
    .map_err(|_| NOT_SAVED.to_string())?
    .map_err(|error| {
        log::error!("app settings not saved: {error}");
        NOT_SAVED.to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_backgrounds_are_those_of_the_page() {
        let css = include_str!("../../ui/src/app.css");
        let (dark, light) = css.split_once(":root[data-theme='light']").unwrap();
        for (part, Color(r, g, b, _)) in [(dark, DARK_BACKGROUND), (light, LIGHT_BACKGROUND)] {
            let value = part.split_once("--bg: ").unwrap().1;
            assert!(value.starts_with(&format!("#{r:02x}{g:02x}{b:02x};")));
        }
    }
}
