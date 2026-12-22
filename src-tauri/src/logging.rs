//! The log file in the app log folder (NFR-4). Listening data (titles, artists, …) is never logged.

use std::panic;

use log::LevelFilter;
use tauri::{plugin::TauriPlugin, Runtime};
use tauri_plugin_log::{RotationStrategy, Target, TargetKind, TimezoneStrategy};

/// Our crates; everything else logs warnings and errors only.
const OWN_CRATES: [&str; 4] = ["resonance", "apo", "eq", "media"];

pub fn plugin<R: Runtime>() -> TauriPlugin<R> {
    let own_level = if cfg!(debug_assertions) {
        LevelFilter::Debug
    } else {
        LevelFilter::Info
    };
    let mut targets = vec![Target::new(TargetKind::LogDir { file_name: None })];
    if cfg!(debug_assertions) {
        targets.push(Target::new(TargetKind::Stdout));
    }

    let mut builder = tauri_plugin_log::Builder::new()
        .targets(targets)
        .timezone_strategy(TimezoneStrategy::UseLocal)
        .max_file_size(1_000_000)
        .rotation_strategy(RotationStrategy::KeepSome(3))
        .level(LevelFilter::Warn);
    for name in OWN_CRATES {
        builder = builder.level_for(name, own_level);
    }
    builder.build()
}

/// Puts panics in the log, then runs the hook that was there before.
pub fn log_panics() {
    let previous = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let message = info.payload_as_str().unwrap_or("no message");
        match info.location() {
            Some(location) => log::error!("panic at {location}: {message}"),
            None => log::error!("panic: {message}"),
        }
        previous(info);
    }));
}
