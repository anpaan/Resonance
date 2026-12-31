# 03 — Architecture

## Overview

```
 Apple Music / any player          Windows audio (post-APO)        Equalizer APO
        │ SMTC                              │ WASAPI loopback             ▲ reads
        ▼                                   ▼                             │ config file
 ┌─────────────┐   ┌───────────────┐  ┌──────────────────┐   ┌──────────────────┐
 │ crates/media│   │crates/devices │  │crates/audio-     │   │   crates/eq      │
 │ SMTC session│   │ default output│  │capture: loopback │   │ model, biquad    │
 │ meta, cover,│   │ device watch  │  │→ FFT → log bands │   │ response, APO    │
 │ controls    │   │               │  │                  │   │ writer/parser    │
 └──────┬──────┘   └──────┬────────┘  └────────┬─────────┘   └────────▲─────────┘
        │                 │                    │                      │
        ▼                 ▼                    ▼                      │
 ┌────────────────────────────────────────────────────────────────────┴───────┐
 │ src-tauri (app core): state, commands, event bus, settings, theme extract  │
 │  uses: crates/autoeq, crates/lyrics, crates/settings                       │
 └──────────────┬─────────────────────────────────────────────┬──────────────┘
                │ commands + events (JSON)                    │ ipc::Channel (Float32 bands, ~60 Hz)
                ▼                                             ▼
 ┌──────────────────────────────────────────────────────────────────────────┐
 │ ui/ (Svelte + TS): tabs, mini player, EQ canvas, spectrum canvas, lyrics │
 └──────────────────────────────────────────────────────────────────────────┘
```

## Repo layout
```
resonance/
├── Cargo.toml                 # workspace
├── crates/
│   ├── media/                 # SMTC (windows crate), MediaSnapshot, controls
│   ├── audio-capture/         # WASAPI loopback, FFT (rustfft), band mapping, smoothing
│   ├── eq/                    # EqProfile, Filter, biquad magnitude, APO text read/write
│   ├── apo/                   # Equalizer APO config folder: detect, setup, restore, active.txt
│   ├── autoeq/                # index fetch/cache, search (fuzzy), ParametricEQ.txt parse
│   ├── lyrics/                # LRCLIB client, LRC parser, cache
│   ├── devices/               # default render device + change notifications (IMMNotificationClient)
│   └── settings/              # app settings + profiles persistence (JSON in %APPDATA%)
├── src-tauri/                 # Tauri app: commands, state, tray, windows (main + mini)
├── ui/                        # Svelte frontend
├── spikes/                    # M0 throwaway experiments (not in workspace)
├── docs/  devbook/  CLAUDE.md
```

## Key designs

### Logging
- `tauri-plugin-log` writes to `%LOCALAPPDATA%\io.github.anpaan.resonance\logs\Resonance.log` (1 MB per file, 3 old files kept). Never log listening data (titles, artists, …).
- The panic hook logs only the location, never the message, because a message can quote a title.

### Data folder (crates/settings)
- `%APPDATA%\io.github.anpaan.resonance\` (Tauri's `app_data_dir()`). Debug builds use the folder in `RESONANCE_DATA_DIR` instead, if it is set.
- `eq.json`: `{ version: 1, next_id, selected, bypass, profiles }`, written at the first change, atomically. Always at least one profile. Ids come from `next_id` and are never used again.
- A damaged file is renamed to `eq-damaged-NNN.json` and a new store started. A file with a newer version, or one that cannot be read, is left alone and changes stay in memory.
- `settings.json`: `{ version: 1, theme: dark|light, accent: cover|teal|amber|blue|rose, visualizer: { bands: 32|64|96|128, range: 60|75|90, decay: 20|40|80, peak_hold } }`, written like `eq.json`. A missing or unknown value gives the default for that field, so a new field needs no new version. A damaged file gives the defaults and is replaced at the next change. A file with a newer version, or one that cannot be read, is never overwritten; `settings_set` then rejects, but the settings stay in use until the app closes.
- One running copy, because two would overwrite each other's files: `tauri-plugin-single-instance`, registered before every other plugin. A second copy ends before it touches a file, and the first one shows its window. Debug builds with `RESONANCE_DATA_DIR` skip this unless `RESONANCE_SINGLE_INSTANCE=1`.

### Now playing (crates/media)
- `GlobalSystemMediaTransportControlsSessionManager::RequestAsync()`; subscribe to `SessionsChanged`, `CurrentSessionChanged`, and per-session `MediaPropertiesChanged`, `PlaybackInfoChanged`, `TimelinePropertiesChanged`.
- Session choice: prefer app ids starting with `AppleInc.AppleMusicWin`, else current session.
- Thumbnail: `IRandomAccessStreamReference` → bytes → cache by hash; served to the UI through the `cover` URI scheme.
- Timeline: SMTC position is a snapshot (+ `LastUpdatedTime`); UI extrapolates position locally only while `position_moving`.
- `MediaSnapshot { app_id, title, artist, album, raw_artist, raw_album, duration_ms?, position_ms, position_ts, position_moving, playing, can_prev, can_toggle, can_next, cover_hash? }`.

### EQ (crates/eq) — see ADR-002
- `Filter { enabled, kind: Pk|Lsc|Hsc|Lp|Hp, fc, gain_db, q }`, `EqProfile { id, name, preamp_db, auto_preamp, filters }`.
- Response curve: RBJ cookbook biquads, magnitude evaluated at ~512 log-spaced points, 48 kHz reference. The same biquads drive the UI curve and the auto preamp; the auto preamp searches 1 Hz–24 kHz and refines each peak. Auto preamp rounds away from zero to 0.1 dB. Manual preamp: −60…+12 dB.
- Output text (APO syntax): `Preamp: -6.3 dB` / `Filter 1: ON PK Fc 105 Hz Gain 3.0 dB Q 0.71`. LP/HP are written as `LPQ`/`HPQ`; frequencies never have three decimals (APO reads them as thousands).
- Writer is `crates/apo`: it targets `<ConfigPath>\Resonance\active.txt` (`ConfigPath` read from the registry); APO's `config.txt` has one active line `Include: Resonance\active.txt` (relative path, set at first run). Earlier versions of `config.txt` are kept as `Resonance\config-backup-NNN.txt`. No elevation unless a write is denied.
- Atomic write: write `active.txt.tmp` → rename.
- Bypass = write a file with only `Preamp: 0 dB`.
- `src-tauri/src/eq_profiles.rs` writes the profile in effect at app start and after each change that can alter it, but only while our Include line is in `config.txt`. The start writes only when the profiles were loaded from a valid `eq.json`; without one (missing, damaged, newer, unreadable) it leaves `active.txt` alone, because the new "Flat" profile would remove the old preamp and the sound could get louder. Setup and repair write it before they change `config.txt`. This start work runs when the profiles are first opened, by a command or in the background; `unapplied` in the answer means that the start left an older, different `active.txt` in use, until the next successful write, setup or restore.
- While a point on the curve is dragged or its Q turned, the UI sends each new state with `eq_preview`, which writes only `active.txt` (not while bypassed, and only for the selected profile). The end is one `eq_save`; if that fails, the UI previews the saved profile again. Previews and saves share one queue in the UI, so none overtakes another.
- Lock order: the profiles (`eq_profiles::with`) first, then `eq_setup::WriteLock`.

### Visualizer (crates/audio-capture)
- WASAPI shared-mode loopback on the default render device (follow device changes).
- `Capture::start(config, on_frame)` runs one worker thread that owns the `cpal` stream (input stream on the default output device); dropping it ends both. It starts without a device too.
- Any error except `Xrun`, `DeviceChanged` and `RealtimeDenied` ends the stream; a new one opens after 100 ms, then 200 ms, up to 2 s between tries. No packet for 50 ms = silence.
- Mono downmix → ring buffer → every 8 ms: FFT over about 85–93 ms at every sample rate (4096 at 44.1/48 kHz, 8192 at 88.2/96, 16384 at 176.4/192), magnitude → dBFS (full-scale sine = 0, floor −90).
- Window: asymmetric, half-cosine rise over the first 3/4, half-cosine fall over the newest 1/4. A new sound reaches −6 dB after 32 ms (48 kHz) or 35 ms (44.1 kHz); latency with real audio about 42 ms at 48 kHz until the bars are drawn, without the screen (NFR-2, T-041).
- Loopback is post-APO and ignores Windows volume and mute. Bars show the true post-EQ level: no preamp compensation, and they keep moving when muted.
- Band mapping: 32, 64, 96 or 128 log-spaced bands 20 Hz–20 kHz; each band = max of its bins; bands narrower than a bin interpolate; bands above half the sample rate stay at the floor.
- Motion in Rust, by elapsed time: a rise is shown at once (the window smooths it, more would miss NFR-2), a fall goes at the set dB/s, a peak holds 1 s and then falls at the same speed. UI only draws.
- `src-tauri/src/spectrum.rs` sends the frames through `tauri::ipc::Channel`, in tenths of a dBFS as whole numbers (about 650 bytes with 64 bands, far below the 8 KB that Tauri sends directly). There is one subscriber; a new one replaces it.
- The capture runs only while the spectrum is on the page and the window is not minimised. Commands and window events only change what is wanted; the thread `spectrum` starts and drops the `Capture`. A page load removes the subscriber.
- `ui/src/lib/Spectrum.svelte`: canvas for bars and caps, SVG for the axes. `compact`, for Now Playing, has no axes and fills its container from edge to edge. A frame is drawn when it arrives, at most once per display frame. `RESONANCE_SPECTRUM_TIMING` in debug builds adds `sent_ms` to each frame; the page then fires `spectrum-drawn` after drawing it.
- Everything at the floor, peaks too → 5 frames a second to save CPU (NFR-1); the first audible packet wakes the thread.

### AutoEQ (crates/autoeq)
- Index: `https://raw.githubusercontent.com/jaakkopasanen/AutoEq/master/results/INDEX.md` (~8,850 entries). Line: `- [Name](./path) by Source on Rig` ("on Rig" optional). Split at the first `](./` and the first `) by `; paths may contain literal parentheses. Show source and rig in results.
- Fetch `<path>/<last path segment>%20ParametricEQ.txt`, reusing the already-encoded segment → parse with crates/eq parser (types seen: PK, LSC, HSC).
- Cache: the folder `autoeq` in the data folder, with `index.md`, `index.json` (ETag, date, size) and `results.json` (path → text of the EQ). Damaged files count as missing. An EQ is downloaded only once.
- The index is downloaded again after 30 days or on request, with `If-None-Match`; a 304 only renews the date. If that fails, or the download has fewer than 1,000 entries, the old index stays in use and the status says `stale`, with its date.
- Search over name, source and rig, at most 50 results: exact name, start of the name, all words found, then the score of `nucleo-matcher`. Letters and digits are separate words, so "hd600" is "HD 600". Where only the source differs: oratory1990, crinacle, then the others by name.
- HTTP: `ureq` with Windows' own TLS and certificate store, HTTPS only, no retries. Everything blocks, so call it on a worker thread, and only when the user opens the AutoEQ search (NFR-6).

### Lyrics (crates/lyrics)
- LRCLIB lookup, one request at a time, until there is a synced result: `/api/get` with album (if there is one) → `/api/get` without album → `/api/search`. From the search only records within ±2 s whose title and artist fit ours (ignoring case, one may contain the other), the closest duration first. Without a synced result the first plain one counts, then "instrumental", then "not found". "Instrumental" from `/api/get` ends the lookup. Tracks over an hour are only searched, because `/api/get` refuses them.
- Errors are not "not found": offline, timeout (15 s for a whole request), bad answer and 429 are told apart. After a 429 no request goes out until `Retry-After` is over (60 s without the header). No automatic retries. If a later step fails after plain lyrics were found, those are returned but not stored.
- User-Agent for LRCLIB and AutoEQ: `Resonance/<version> (https://github.com/anpaan/Resonance)`.
- LRC parser → lines with ms and text, sorted. Lines without text are pauses. `[offset:]` is applied, word times are removed; without a usable line the lyrics count as not synced.
- Cache: one JSON file per track, named by the FNV-1a hash of artist, title, album (lower case, single spaces) and duration in whole seconds. The file repeats these values, so a hash collision counts as missing, as does a damaged file. Synced and instrumental results stay. "Not found" and plain are asked again after 7 days; if that fails, or plain lyrics are no longer found, the old result is used. Errors are never stored.
- Everything blocks, so call it on a worker thread. Log lines and errors never say which song it is.

### Devices (crates/devices)
- `IMMDeviceEnumerator::RegisterEndpointNotificationCallback`; on default render device change → event `device_changed { id, name }`.
- Profile map `device_id → profile_id` in settings; core applies profile. Restart loopback capture on change.
- APO-installed check: read registry/`DeviceSelector` state (approach to confirm) — otherwise warn heuristically.

### Theme
- `src-tauri/src/accent.rs`: cover → 64×64 → OKLCH hue histogram weighted by chroma → strongest hue; a grey cover gives none, so Teal.
- One colour per theme: lightness moves until contrast is ≥ 4.5:1 against `--bg` and `--raised` (FR-73). The UI asks with `cover_accent { hash }`.
- UI: CSS variables in `ui/src/app.css` (`--bg`, `--surface`, `--raised`, `--line`, `--fg`, `--fg-muted`, `--accent`, `--accent-soft`, …), transitions 400 ms.
- No flash at the start: the window has `"create": false` in `tauri.conf.json`. `app_settings::start` builds it with the saved theme, the matching background and a script that sets `data-theme` and `window.__RESONANCE_SETTINGS__` before the page is read.

## Frontend structure (ui/)
- Plain Svelte 5 + Vite, no SvelteKit; tabs are components, not URL routes.
- `routes/` → tabs: `NowPlaying` (lyrics / spectrum switch), `Visualizer`, `Eq` (with "Add from AutoEQ"), `Settings`; `MiniPlayer` separate window.
- `lib/stores/` (media, eq, settings, theme), `lib/canvas/` (spectrum renderer, eq curve editor), `lib/api.ts` (typed wrappers over `invoke`).
- Canvas 2D first; WebGL only if 60 fps is not reached.

## Commands / events (initial contract)
| Kind | Name | Payload |
|---|---|---|
| cmd | `media_get` / `media_control` | → `MediaSnapshot \| null` / `{action: prev\|toggle\|next}` |
| evt | `media_changed` | `MediaSnapshot \| null` |
| cmd | `eq_status` `eq_setup` `eq_restore` | → `{state: not_installed\|no_include\|other_content\|ready}`, plus `has_backup` with `no_include` and `active_exists` with `ready`. All writes in APO's folder hold `eq_setup::WriteLock` |
| cmd | `eq_profiles` `eq_create` `eq_save` `eq_delete` `eq_select` `eq_bypass` | none / `{name, from?}` / `{profile}` / `{id}` / `{id}` / `{on}` → `{profiles, selected, bypass, notice, apply_error, unapplied}` |
| cmd | `eq_import_pick` | none → `null` if cancelled, else `{name, preamp_db: number\|null, filters, skipped: [{line, text, reason}]}`. Opens the file dialog and reads the file (up to 1 MB and 100 filters); changes nothing |
| cmd | `eq_import` | `{name, preamp_db: number\|null, filters}` → like `eq_profiles`. Adds the profile and selects it in one save; without a preamp it gets the automatic one |
| cmd | `eq_export` | `{profile}` → `false` if cancelled, `true` if written. Opens the save dialog and writes the text that `active.txt` would get without bypass, with CRLF. The profile does not have to be saved; files in APO's config folder are refused |
| cmd | `eq_preview` | `{profile}` → nothing. Not saved |
| cmd | `eq_response` | `{profile}` → `{points: [{freq, gain_db}], preamp_db}` |
| cmd | `spectrum_subscribe` | `{config: {bands, decay, peak_hold}, channel}` → id. `config` comes from the page, because its save of the settings can still be on its way; a value the capture refuses is logged and gives no frames. The channel gets `{bands: [number], peaks: [number]}` in tenths of a dBFS, `peaks` empty without peak hold |
| cmd | `spectrum_unsubscribe` | `{id}` → nothing. An older id does nothing |
| cmd | `autoeq_load` | `{refresh}` → `{entries, date: number\|null, stale}`. Only when the AutoEQ search opens or the user asks. The three `autoeq_*` commands share one mutex, so each can wait for a download of another; no other lock is taken while it is held |
| cmd | `autoeq_search` | `{query}` → `[{name, source, rig: string\|null, path}]` |
| cmd | `autoeq_fetch` | `{path}` → `{preamp_db: number\|null, filters, skipped}`, like `eq_import_pick`. Changes nothing; `eq_import` adds the profile |
| cmd | `lyrics_get` | track key → lyrics |
| evt | `device_changed` | `{id, name, profile_id?}` |
| cmd | `settings_get` `settings_set` | none → `{theme, accent, visualizer}` / `{settings: {theme, accent, visualizer}}` → nothing. Always all settings |
