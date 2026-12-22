// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accent;
mod commands;
mod media;

fn main() {
    tauri::Builder::default()
        .manage(media::Media::default())
        .register_uri_scheme_protocol("cover", media::cover_protocol)
        .setup(|app| {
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
