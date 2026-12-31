# STATE — read this first

_Last updated: 2027-01-01 by Claude Code (T-050)_

## Milestone
**M5 — Lyrics & devices.** M0 closed 2026-12-21, M1 (Skeleton + Now Playing) closed 2026-12-22, M2 (EQ) closed 2026-12-28: Ân checked it with real sound (`peace.txt` import, dragging with music, mouse wheel, second start of a release build). M3 (AutoEQ) closed 2026-12-28: Ân tested it with real sound (import, switching back to the old profile, offline search). M4 (Visualizer) closed 2027-01-01: Ân tested it with a release build and real music (bars, tooltip, panel, settings, minimise, resize, restart).

## Task status
| ID | Title | Status |
|---|---|---|
| T-001 | SMTC spike | done |
| T-002 | Loopback + FFT spike | done |
| T-003 | APO include spike | done |
| T-004 | AutoEQ + LRCLIB spike | done |
| T-005 | APO config-subfolder include spike | done |
| T-010 | Tauri 2 + Svelte scaffold, workspace, CI (fmt, clippy, test, build) | done |
| T-011 | Theme tokens + app shell: tabs, window chrome, dark/light fixed themes | done |
| T-012 | `crates/media` from spike: snapshot, cover, controls, tests | done |
| T-015 | Wire `crates/media` into the app: commands, `media_changed` event, cover delivery (runs before T-013) | done |
| T-013 | Now Playing view: cover, meta, controls, progress | done |
| T-014 | Cover accent extraction + contrast fix + transitions (FR-72..74) | done |
| T-020 | `crates/eq`: model, biquad response, APO parse/write + unit tests | done |
| T-021 | `crates/apo`: detection, setup, repair, restore, atomic write | done |
| T-027 | File logging | done |
| T-026 | Connect the app to Equalizer APO: setup and repair in the EQ tab, restore in Settings | done |
| T-022 | `crates/settings`: profile storage; commands | done |
| T-029 | No separate title bar: own window buttons | done |
| T-023 | EQ view: filter table + response curve (read-only) | done |
| T-032 | Manage profiles: create, rename, duplicate, delete; EQ buttons in the player bar and Now Playing | done |
| T-033 | Say when the selected profile is not applied | done |
| T-024 | Edit filters and preamp in the EQ table | done |
| T-034 | Drag filters on the response curve (FR-23), with a fast path that writes only `active.txt` while dragging | done |
| T-028 | Save theme and accent; only one running copy | done |
| T-025 | Import an EQ from an Equalizer APO text file | done |
| T-035 | Export a profile as Equalizer APO text | done |
| T-030 | `crates/autoeq`: index, search, download, cache | done |
| T-031 | Add an EQ from AutoEQ: search, preview, import | done |
| T-040 | `crates/audio-capture`: loopback, spectrum, motion | done |
| T-041 | Spectrum view in the Visualizer tab | done |
| T-043 | Spectrum panel in Now Playing | done |
| T-042 | Visualizer settings: bands, range, fall speed, peak hold | done |
| T-044 | Perf pass: CPU and memory in a release build | done |
| T-050 | `crates/lyrics`: LRCLIB lookup, LRC parser, cache | review |
| T-052 | Lyrics panel in Now Playing: synced highlight, auto-scroll, plain fallback, offset | todo |
| T-051 | `crates/devices` + device→profile mapping + auto-apply | todo |

Status values: `todo` (no card yet) · `ready` (card written) · `in-progress` · `partial` · `review` · `done`.

## Next up
M5: review T-050. Then write the card for T-052, then T-051.

## Decisions in force
ADR-001, ADR-002, ADR-003 accepted.

## Known issues / open questions
- Use `windows` 0.62 in all crates (matches Tauri 2.13 and cpal 0.18).
- The visualizer's estimated latency is 42 ms at 48 kHz until the bars are drawn, without the screen. Frames come every 8 ms; 16 ms would cost about 3 ms more and save about 1 % CPU of the machine (T-041).
- NFR-1 is met in an optimised build (T-044). CPU of the machine: idle 0.0 %, Lyrics with music 0.2 %, spectrum 2.7-3.5 % (panel and tab the same, 64 and 128 bands), minimised 0.0-0.1 %.
- Memory (T-044): idle 100 MB, spectrum 130-184 MB, no growth after about 4 minutes. Resizing the window takes it to about 225 MB for some seconds, which NFR-1 allows (up to 250 MB).
- `lyrics` is not in `OWN_CRATES` in `src-tauri/src/logging.rs` yet, so only its warnings would be logged; add it in T-052 (T-050).
- A lyrics lookup can take up to 45 s on a bad network (three requests of 15 s) and blocks other lookups that need LRCLIB; cached tracks do not wait (T-050).
- For measurements: a release build with `CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true` still uses the test folders; also set `WEBVIEW2_USER_DATA_FOLDER`. Read RAM in the first 5 minutes after a start, later Windows may have trimmed it (T-044). `RESONANCE_SPECTRUM_TIMING` adds times to the spectrum frames (T-041).
- Loopback is post-APO and ignores Windows volume and mute; an EQ preamp lowers the bars (T-002).
- `Capture` calls `on_frame` on its own thread; the callback must not drop the `Capture` (T-040).
- Live tests of the capture were at 48 kHz only; not tested: no output device, sleep and wake-up (T-040).
- Peace overwrites `config.txt` (after asking) and drops our Include line (T-005).
- Debug builds use the folder in `RESONANCE_APO_DIR` instead of the real APO; use it for every test that writes (T-026). `RESONANCE_DATA_DIR` does the same for the data folder (T-022), and lets the build run next to another copy unless `RESONANCE_SINGLE_INSTANCE=1` (T-028).
- Every write in APO's folder, `active.txt` included, must hold `eq_setup::WriteLock` (T-026). Lock the profiles first, with `eq_profiles::with` (T-022).
- Fresh clone: `pnpm install` and `pnpm build:ui` before any cargo command (Tauri reads `ui/dist` at compile time).
- CSP applies only to built apps, not `tauri dev`; check CSP-sensitive UI with `pnpm tauri build --debug --no-bundle` or a release build.
- To test slow or no network: `ureq` uses `HTTPS_PROXY`, so a local proxy can delay or cut it (T-031).
- The snap layout menu does not open when hovering our maximise button; Win+Z and dragging to an edge do the same (T-029).
- After a damaged `eq.json` profile ids start at 1 again, so a device mapping could point to the wrong profile (T-022, for T-051).
- While Svelte removes a component, `$state` values read there are the old ones. Start changes after it, with `queueMicrotask` (T-034).
- `--accent-soft` is 10 % accent; more takes text or accent below 4.5:1 in the light theme (T-014).
- Minimising does not set `document.visibilityState` to hidden, so UI refresh loops keep running (T-013). The spectrum is paused from Rust (T-041).
- `settings_set` replaces all settings: change them in the page only through `ui/src/lib/settings.svelte.ts` (T-042).

## Environment notes
- Dev machine: Windows laptop (HP Victus). APO installed with Peace; presets for Moondrop Old Fashioned exist. UAC is on, so a normal process is not elevated.
- Toolchain: Rust 1.101.0 (x86_64-pc-windows-msvc) with rust-analyzer, pinned in `rust-toolchain.toml` for this machine and CI; update it on purpose, not automatically. VS Build Tools 2022 17.14 (MSVC 14.44), Windows SDK 10.0.26100, Node 26.15.1, pnpm 12.30.1. Restart VS Code after installing tools (PATH).
