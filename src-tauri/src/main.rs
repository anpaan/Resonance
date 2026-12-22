// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accent;
mod commands;
mod logging;
mod media;

fn main() {
    logging::log_panics();
    tauri::Builder::default()
        // First, so the other parts can log.
        .plugin(logging::plugin())
        .manage(media::Media::default())
        .register_uri_scheme_protocol("cover", media::cover_protocol)
        .setup(|app| {
            log::info!("Resonance {} started", app.package_info().version);
            media::start(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            media::media_get,
            media::media_control,
            media::cover_accent
        ])
        .run(tauri::generate_context!())
        .expect("error while running Resonance");
}
