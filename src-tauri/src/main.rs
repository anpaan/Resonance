// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accent;
mod commands;
mod eq_profiles;
mod eq_setup;
mod logging;
mod media;

fn main() {
    logging::log_panics();
    let result = tauri::Builder::default()
        // First, so the other parts can log.
        .plugin(logging::plugin())
        .manage(media::Media::default())
        .manage(eq_profiles::Profiles::default())
        .manage(eq_setup::WriteLock::default())
        .register_uri_scheme_protocol("cover", media::cover_protocol)
        .setup(|app| {
            log::info!("Resonance {} started", app.package_info().version);
            media::start(app.handle().clone());
            eq_profiles::start(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            media::media_get,
            media::media_control,
            media::cover_accent,
            eq_setup::eq_status,
            eq_setup::eq_setup,
            eq_setup::eq_restore,
            eq_profiles::eq_profiles,
            eq_profiles::eq_create,
            eq_profiles::eq_save,
            eq_profiles::eq_preview,
            eq_profiles::eq_delete,
            eq_profiles::eq_select,
            eq_profiles::eq_bypass,
            eq_profiles::eq_response
        ])
        .run(tauri::generate_context!());
    if let Err(error) = result {
        log::error!("could not run Resonance: {error}");
        std::process::exit(1);
    }
}
