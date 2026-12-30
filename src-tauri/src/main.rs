// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accent;
mod app_settings;
mod auto_eq;
mod commands;
mod eq_export;
mod eq_import;
mod eq_profiles;
mod eq_setup;
mod logging;
mod media;
mod single_instance;
mod spectrum;

use tauri::webview::PageLoadEvent;

fn main() {
    logging::log_panics();
    let mut builder = tauri::Builder::default();
    // Before every other plugin: a second copy ends here, before it touches a file.
    if single_instance::wanted() {
        builder = builder.plugin(single_instance::plugin());
    }
    let result = builder
        // Before the other parts, so that they can log.
        .plugin(logging::plugin())
        .plugin(tauri_plugin_dialog::init())
        .manage(media::Media::default())
        .manage(eq_profiles::Profiles::default())
        .manage(eq_setup::WriteLock::default())
        .manage(auto_eq::Shared::default())
        .manage(spectrum::Spectrum::default())
        .register_uri_scheme_protocol("cover", media::cover_protocol)
        .setup(|app| {
            log::info!("Resonance {} started", app.package_info().version);
            app_settings::start(app)
                .inspect_err(|error| log::error!("could not open the window: {error}"))?;
            media::start(app.handle().clone());
            spectrum::start(app.handle());
            eq_profiles::start(app.handle().clone());
            Ok(())
        })
        .on_window_event(spectrum::on_window_event)
        .on_page_load(|webview, payload| {
            if payload.event() == PageLoadEvent::Started {
                spectrum::on_page_start(webview);
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            app_settings::settings_get,
            app_settings::settings_set,
            media::media_get,
            media::media_control,
            media::cover_accent,
            eq_setup::eq_status,
            eq_setup::eq_setup,
            eq_setup::eq_restore,
            eq_profiles::eq_profiles,
            eq_profiles::eq_create,
            eq_import::eq_import_pick,
            eq_profiles::eq_import,
            eq_profiles::eq_save,
            eq_profiles::eq_preview,
            eq_profiles::eq_delete,
            eq_profiles::eq_select,
            eq_profiles::eq_bypass,
            eq_profiles::eq_response,
            eq_export::eq_export,
            auto_eq::autoeq_load,
            auto_eq::autoeq_search,
            auto_eq::autoeq_fetch,
            spectrum::spectrum_subscribe,
            spectrum::spectrum_unsubscribe
        ])
        .run(tauri::generate_context!());
    if let Err(error) = result {
        log::error!("could not run Resonance: {error}");
        std::process::exit(1);
    }
}
