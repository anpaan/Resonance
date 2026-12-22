//! Now playing: runs `crates/media` for the UI (FR-10..12).

use std::sync::OnceLock;

use ::media::{Cover, MediaAction, MediaHandle, MediaSnapshot};
use tauri::{http, AppHandle, Emitter, Manager, Runtime, State, UriSchemeContext};

use crate::accent::{self, Accent};

/// Empty while the media thread is starting, and for good if it could not start.
#[derive(Default)]
pub struct Media(OnceLock<MediaHandle>);

/// Starts watching on a background thread, so the window does not wait for Windows (NFR-7).
pub fn start(app: AppHandle) {
    tauri::async_runtime::spawn_blocking(move || {
        let events = app.clone();
        let started = MediaHandle::start(move |snapshot| {
            // The first change can come before `start` returns. The UI must not hear of a
            // cover until the handle that serves it is in place.
            events.state::<Media>().0.wait();
            if let Err(error) = events.emit("media_changed", snapshot) {
                log::error!("could not send media_changed: {error}");
            }
        });
        match started {
            // Set only here, so it cannot be taken.
            Ok(handle) => drop(app.state::<Media>().0.set(handle)),
            Err(error) => log::error!("media unavailable: {error}"),
        }
    });
}

#[tauri::command]
pub fn media_get(media: State<'_, Media>) -> Option<MediaSnapshot> {
    media.0.get().and_then(MediaHandle::snapshot)
}

#[tauri::command]
pub async fn media_control(app: AppHandle, action: MediaAction) -> Result<(), String> {
    // `control` waits for the player, which can take seconds.
    tauri::async_runtime::spawn_blocking(move || {
        let media = app.state::<Media>();
        let handle = media.0.get().ok_or("media is not available")?;
        handle.control(action).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// The accent of the latest cover, if it is the one asked for. `None` for a grey cover.
#[tauri::command]
pub async fn cover_accent(app: AppHandle, hash: String) -> Result<Option<Accent>, String> {
    let cover = app
        .state::<Media>()
        .0
        .get()
        .and_then(MediaHandle::cover)
        .filter(|cover| cover.hash == hash)
        .ok_or("not the latest cover")?;
    tauri::async_runtime::spawn_blocking(move || accent::from_cover(&cover.bytes))
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())
}

/// `cover://<hash>`: the latest cover, if it is the one asked for.
pub fn cover_protocol<R: Runtime>(
    context: UriSchemeContext<'_, R>,
    request: http::Request<Vec<u8>>,
) -> http::Response<Vec<u8>> {
    let media = context.app_handle().state::<Media>();
    let cover = media.0.get().and_then(MediaHandle::cover);
    cover_response(cover.as_deref(), request.uri().path())
}

fn cover_response(cover: Option<&Cover>, path: &str) -> http::Response<Vec<u8>> {
    let wanted = path.strip_prefix('/').unwrap_or(path);
    match cover.filter(|cover| cover.hash == wanted) {
        Some(cover) => {
            let mut response = http::Response::new(cover.bytes.clone());
            response.headers_mut().insert(
                http::header::CONTENT_TYPE,
                http::HeaderValue::from_static(cover.mime),
            );
            response
        }
        None => {
            let mut response = http::Response::new(Vec::new());
            *response.status_mut() = http::StatusCode::NOT_FOUND;
            response
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_latest_cover_is_served() {
        let cover = Cover {
            hash: "00ff".into(),
            mime: "image/png",
            bytes: vec![1, 2, 3],
        };

        let found = cover_response(Some(&cover), "/00ff");
        assert_eq!(found.status(), http::StatusCode::OK);
        assert_eq!(found.headers()[http::header::CONTENT_TYPE], "image/png");
        assert_eq!(found.body(), &cover.bytes);

        for (cover, path) in [(Some(&cover), "/0000"), (None, "/00ff")] {
            let missing = cover_response(cover, path);
            assert_eq!(missing.status(), http::StatusCode::NOT_FOUND);
            assert!(missing.body().is_empty());
        }
    }
}
