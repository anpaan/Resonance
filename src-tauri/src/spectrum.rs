//! The live spectrum (FR-40): sends the frames of `crates/audio-capture` to the page, only while
//! somebody can see them.
//!
//! Commands and window events only change what is wanted. One thread starts and drops the
//! captures, because dropping one waits for its thread.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;

use audio_capture::{Capture, Config, Frame};
use serde::{Deserialize, Serialize};
use tauri::{ipc::Channel, AppHandle, Manager, Runtime, State, Webview, Window, WindowEvent};

/// How the page wants its frames. `Capture::start` checks the values.
#[derive(Debug, Clone, Deserialize)]
pub struct SpectrumConfig {
    bands: usize,
    /// dB per second.
    decay: f32,
    peak_hold: bool,
}

impl From<SpectrumConfig> for Config {
    fn from(config: SpectrumConfig) -> Self {
        Self {
            bands: config.bands,
            decay: config.decay,
            peak_hold: config.peak_hold,
        }
    }
}

/// Levels in tenths of a dBFS, lowest band first. Short, so that Tauri sends it directly.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SpectrumFrame {
    bands: Vec<i16>,
    /// One for each band, or empty.
    peaks: Vec<i16>,
    /// Unix time in ms at which the capture had the frame. Only for measurements.
    #[serde(skip_serializing_if = "Option::is_none")]
    sent_ms: Option<f64>,
}

impl SpectrumFrame {
    fn new(frame: &Frame) -> Self {
        let tenths = |levels: &[f32]| levels.iter().map(|db| (db * 10.0).round() as i16).collect();
        Self {
            sent_ms: timing::now(),
            bands: tenths(&frame.bands),
            peaks: tenths(&frame.peaks),
        }
    }
}

/// Debug builds put the time in every frame if `RESONANCE_SPECTRUM_TIMING` is set.
mod timing {
    #[cfg(debug_assertions)]
    pub fn now() -> Option<f64> {
        use std::sync::LazyLock;
        use std::time::UNIX_EPOCH;
        static WANTED: LazyLock<bool> =
            LazyLock::new(|| std::env::var_os("RESONANCE_SPECTRUM_TIMING").is_some());
        let now = WANTED.then(|| UNIX_EPOCH.elapsed().ok()).flatten()?;
        Some(now.as_secs_f64() * 1000.0)
    }

    #[cfg(not(debug_assertions))]
    pub fn now() -> Option<f64> {
        None
    }
}

/// Who wants frames, and whether anybody can see them. `C` is what a capture for the subscriber
/// needs.
struct Wanted<C> {
    last_id: u32,
    subscriber: Option<(u32, C)>,
    minimised: bool,
}

struct Shared<C> {
    wanted: Mutex<Wanted<C>>,
    changed: Condvar,
}

impl<C: Clone> Shared<C> {
    fn new() -> Self {
        Self {
            wanted: Mutex::new(Wanted {
                last_id: 0,
                subscriber: None,
                minimised: false,
            }),
            changed: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Wanted<C>> {
        self.wanted.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Replaces the subscriber there was.
    fn subscribe(&self, to: C) -> u32 {
        let mut wanted = self.lock();
        wanted.last_id += 1;
        let id = wanted.last_id;
        let old = wanted.subscriber.replace((id, to));
        drop(wanted);
        self.changed.notify_all();
        // Not under the lock: dropping a channel sends a message to the page.
        drop(old);
        id
    }

    /// Does nothing if another one has subscribed since.
    fn unsubscribe(&self, id: u32) {
        self.remove(|current| current == id);
    }

    fn remove(&self, which: impl FnOnce(u32) -> bool) {
        let old = self.lock().subscriber.take_if(|(id, _)| which(*id));
        if old.is_some() {
            self.changed.notify_all();
        }
    }

    fn set_minimised(&self, minimised: bool) {
        let mut wanted = self.lock();
        if wanted.minimised != minimised {
            wanted.minimised = minimised;
            drop(wanted);
            self.changed.notify_all();
        }
    }

    /// Waits until something else than `running` is wanted.
    fn next(&self, running: Option<u32>) -> Option<(u32, C)> {
        let same = |wanted: &mut Wanted<C>| wanted.visible().map(|(id, _)| *id) == running;
        self.changed
            .wait_while(self.lock(), same)
            .unwrap_or_else(PoisonError::into_inner)
            .visible()
            .cloned()
    }

    /// Keeps the capture that `start` returns for as long as its subscriber is the wanted one.
    /// The lock is free while a capture starts or is dropped.
    fn run<R>(&self, start: impl Fn(u32, C) -> R) -> ! {
        let mut running = None;
        loop {
            let next = self.next(running.as_ref().map(|(id, _)| *id));
            drop(running.take());
            running = next.map(|(id, to)| (id, start(id, to)));
        }
    }
}

impl<C> Wanted<C> {
    fn visible(&self) -> Option<&(u32, C)> {
        self.subscriber.as_ref().filter(|_| !self.minimised)
    }
}

/// What frames to send, and the way to the page.
type Subscriber = (SpectrumConfig, Channel<SpectrumFrame>);

pub struct Spectrum(Arc<Shared<Subscriber>>);

impl Default for Spectrum {
    fn default() -> Self {
        Self(Arc::new(Shared::new()))
    }
}

/// Logs the end of a capture when dropped.
struct Running {
    id: u32,
    capture: Option<Capture>,
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(capture) = self.capture.take() {
            drop(capture);
            log::debug!("spectrum {}: capture ended", self.id);
        }
    }
}

/// Starts the thread that owns the capture. Without it the app works, but shows no spectrum.
pub fn start(app: &AppHandle) {
    let shared = app.state::<Spectrum>().0.clone();
    let spawned = thread::Builder::new()
        .name("spectrum".into())
        .spawn(move || shared.run(|id, to| capture(&shared, id, to)));
    if let Err(error) = spawned {
        log::error!("spectrum unavailable: {error}");
    }
}

fn capture(shared: &Arc<Shared<Subscriber>>, id: u32, (config, channel): Subscriber) -> Running {
    let shared = shared.clone();
    let mut failed = false;
    let started = Capture::start(config.into(), move |frame| {
        if failed {
            return;
        }
        if let Err(error) = channel.send(SpectrumFrame::new(frame)) {
            log::warn!("spectrum {id}: could not send a frame: {error}");
            failed = true;
            shared.unsubscribe(id);
        }
    });
    match started {
        Ok(capture) => {
            log::debug!("spectrum {id}: capture started");
            Running {
                id,
                capture: Some(capture),
            }
        }
        Err(error) => {
            log::error!("spectrum {id}: {error}");
            Running { id, capture: None }
        }
    }
}

/// Frames go to `channel` until `spectrum_unsubscribe`, or until another one subscribes. None come
/// if the capture refuses `config`; the log says why.
#[tauri::command]
pub fn spectrum_subscribe(
    spectrum: State<'_, Spectrum>,
    config: SpectrumConfig,
    channel: Channel<SpectrumFrame>,
) -> u32 {
    spectrum.0.subscribe((config, channel))
}

#[tauri::command]
pub fn spectrum_unsubscribe(spectrum: State<'_, Spectrum>, id: u32) {
    spectrum.0.unsubscribe(id);
}

/// The page cannot tell that it is minimised: `document.visibilityState` stays "visible".
pub fn on_window_event<R: Runtime>(window: &Window<R>, event: &WindowEvent) {
    if window.label() != "main" || !matches!(event, WindowEvent::Resized(_)) {
        return;
    }
    match window.is_minimized() {
        Ok(minimised) => window.state::<Spectrum>().0.set_minimised(minimised),
        Err(error) => log::warn!("spectrum: is the window minimised? {error}"),
    }
}

/// A reload takes the page away without an unsubscribe, and may come back on another tab.
pub fn on_page_start<R: Runtime>(webview: &Webview<R>) {
    if webview.label() == "main" {
        webview.state::<Spectrum>().0.remove(|_| true);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::time::Duration;

    use super::*;

    #[derive(Debug, PartialEq)]
    enum Event {
        Started(u32, &'static str),
        Ended(u32),
    }
    use Event::{Ended, Started};

    struct FakeCapture(u32, Sender<Event>);

    impl Drop for FakeCapture {
        fn drop(&mut self) {
            let _ = self.1.send(Ended(self.0));
        }
    }

    /// The thread stays until the test process ends.
    fn run() -> (Arc<Shared<&'static str>>, Receiver<Event>) {
        let shared = Arc::new(Shared::new());
        let (tx, rx) = mpsc::channel();
        let runner = shared.clone();
        thread::spawn(move || {
            runner.run(|id, to| {
                let _ = tx.send(Started(id, to));
                FakeCapture(id, tx.clone())
            })
        });
        (shared, rx)
    }

    fn next(events: &Receiver<Event>) -> Event {
        events.recv_timeout(Duration::from_secs(10)).unwrap()
    }

    fn assert_quiet(events: &Receiver<Event>) {
        assert!(events.recv_timeout(Duration::from_millis(100)).is_err());
    }

    #[test]
    fn a_new_subscriber_replaces_the_old_one() {
        let (shared, events) = run();
        let old = shared.subscribe("old");
        assert_eq!(next(&events), Started(old, "old"));
        let new = shared.subscribe("new");
        assert_eq!(next(&events), Ended(old));
        assert_eq!(next(&events), Started(new, "new"));

        // The old page part goes away after the new one came.
        shared.unsubscribe(old);
        assert_quiet(&events);

        shared.unsubscribe(new);
        assert_eq!(next(&events), Ended(new));
        shared.unsubscribe(new);
        assert_quiet(&events);
    }

    #[test]
    fn a_reload_ends_the_capture() {
        let (shared, events) = run();
        let id = shared.subscribe("page");
        assert_eq!(next(&events), Started(id, "page"));
        shared.remove(|_| true);
        assert_eq!(next(&events), Ended(id));
        assert_quiet(&events);
    }

    #[test]
    fn nothing_runs_while_minimised() {
        let (shared, events) = run();
        let id = shared.subscribe("page");
        assert_eq!(next(&events), Started(id, "page"));
        shared.set_minimised(true);
        assert_eq!(next(&events), Ended(id));
        assert_quiet(&events);
        shared.set_minimised(false);
        assert_eq!(next(&events), Started(id, "page"));

        shared.set_minimised(true);
        assert_eq!(next(&events), Ended(id));
        let other = shared.subscribe("other");
        assert_quiet(&events);
        shared.set_minimised(false);
        assert_eq!(next(&events), Started(other, "other"));

        shared.set_minimised(true);
        assert_eq!(next(&events), Ended(other));
        shared.unsubscribe(other);
        shared.set_minimised(false);
        assert_quiet(&events);
    }

    #[test]
    fn quick_changes_end_in_the_right_state() {
        for minimised_last in [false, true] {
            let (shared, events) = run();
            let id = shared.subscribe("page");
            for _ in 0..500 {
                shared.set_minimised(true);
                shared.set_minimised(false);
            }
            shared.set_minimised(minimised_last);

            let mut running = false;
            while let Ok(event) = events.recv_timeout(Duration::from_millis(200)) {
                // Never two at the same time.
                assert_eq!(
                    event,
                    if running {
                        Ended(id)
                    } else {
                        Started(id, "page")
                    }
                );
                running = !running;
            }
            assert_eq!(running, !minimised_last);
        }
    }

    /// `on_frame` does this when sending fails, and dropping the capture waits for `on_frame`.
    #[test]
    fn the_lock_is_free_while_a_capture_is_dropped() {
        struct Waits(Arc<Shared<()>>, Sender<()>);
        impl Drop for Waits {
            fn drop(&mut self) {
                let shared = self.0.clone();
                thread::spawn(move || shared.unsubscribe(1)).join().unwrap();
                let _ = self.1.send(());
            }
        }
        let shared = Arc::new(Shared::new());
        let (tx, dropped) = mpsc::channel();
        let runner = shared.clone();
        thread::spawn(move || runner.run(|_, ()| Waits(runner.clone(), tx.clone())));
        let id = shared.subscribe(());
        assert_eq!(id, 1);
        thread::sleep(Duration::from_millis(50));
        shared.subscribe(());
        dropped.recv_timeout(Duration::from_secs(10)).unwrap();
    }

    #[test]
    fn a_frame_is_small_and_in_tenths() {
        let frame = Frame {
            bands: vec![-90.0; 128],
            peaks: vec![-33.96; 128],
        };
        let sent = SpectrumFrame {
            sent_ms: None,
            ..SpectrumFrame::new(&frame)
        };
        assert_eq!((sent.bands[0], sent.peaks[127]), (-900, -340));
        let json = serde_json::to_string(&sent).unwrap();
        assert!(json.starts_with(r#"{"bands":[-900,"#));
        assert!(json.ends_with("-340]}"));
        // Tauri sends less than 8192 bytes directly.
        assert!(json.len() < 2000, "{} bytes", json.len());
    }
}
