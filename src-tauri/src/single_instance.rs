//! Only one running copy, because two would overwrite each other's files (NFR-3).

use tauri::{plugin::TauriPlugin, AppHandle, Manager, Runtime};

/// Debug builds on their own data folder run next to another copy, unless
/// `RESONANCE_SINGLE_INSTANCE` is `1`.
pub fn wanted() -> bool {
    #[cfg(debug_assertions)]
    if std::env::var_os("RESONANCE_DATA_DIR").is_some() {
        return std::env::var_os("RESONANCE_SINGLE_INSTANCE").is_some_and(|value| value == "1");
    }
    true
}

/// Ends a second copy while it starts, and shows the window of the first one.
pub fn plugin<R: Runtime>() -> TauriPlugin<R> {
    tauri_plugin_single_instance::init(|app, _args, _dir| {
        if let Err(error) = show_window(app) {
            log::error!("could not show the window for a second start: {error}");
        }
    })
}

fn show_window<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    // Without one, the app is still starting and shows it soon.
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };
    window.unminimize()?;
    window.show()?;
    window.set_focus()
}
