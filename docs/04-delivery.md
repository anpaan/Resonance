# 04 — Delivery plan

Each task = one Claude Code session (aim: ≤ ~1–2 h of agent work). Task cards live in `devbook/tasks/`. Cards are written just-in-time by the project chat; this list is the roadmap.

## M0 — Spikes (de-risk) — standalone bins in `spikes/`
| ID | Task | Req | Exit |
|---|---|---|---|
| T-001 | SMTC spike: print current session (app id, title, artist, album, timeline), save cover to file, prev/next via keys | FR-10..13 | Works with Apple Music; app id + cover resolution recorded |
| T-002 | Loopback + FFT spike: capture default output, print 32 log bands as ASCII bars | FR-40 | Works while Apple Music plays; CPU noted |
| T-003 | APO spike: write `Include` file, toggle a +10 dB PK at 1 kHz every 3 s | FR-25 | Audible change ≤ 1 s, no admin needed after setup |
| T-004 | AutoEQ + LRCLIB spike: fetch index, find "Moondrop" entries, download ParametricEQ; fetch lyrics for current track | FR-30, FR-50 | Index format + lyrics availability for Apple Music tracks recorded |

**Gate:** project chat reviews spike reports → confirm/adjust ADRs before M1.

## M1 — Skeleton + Now Playing
| ID | Task |
|---|---|
| T-010 | Tauri 2 + Svelte scaffold, workspace, CI (fmt, clippy, test, build) |
| T-011 | Theme tokens + app shell: tabs, window chrome, dark/light fixed themes |
| T-012 | `crates/media` from spike: snapshot, cover, controls, tests |
| T-015 | Wire `crates/media` into the app: commands, `media_changed` event, cover delivery (runs before T-013) |
| T-013 | Now Playing view: cover, meta, controls, progress |
| T-014 | Cover accent extraction + contrast fix + transitions (FR-72..74) |

## M2 — EQ
| ID | Task |
|---|---|
| T-020 | `crates/eq`: model, biquad response, APO parse/write + unit tests |
| T-021 | `crates/apo`: detection, setup, repair, restore, atomic write |
| T-027 | File logging |
| T-026 | Wire setup into the app: first-run screen, Repair/Restore in Settings; test with UAC on |
| T-022 | `crates/settings`: profile storage; commands |
| T-029 | No separate title bar: window buttons on the app's own background (FR-78) |
| T-023 | EQ view: filter table + response curve (read-only) |
| T-032 | Manage profiles: create, rename, duplicate, delete; EQ buttons in the player bar and Now Playing |
| T-033 | Say when the selected profile is not applied |
| T-024 | Edit filters and preamp in the EQ table |
| T-034 | Drag filters on the response curve (FR-23), with a fast path that writes only `active.txt` while dragging |
| T-028 | Save app settings (theme, accent) |
| T-025 | Import an EQ from an Equalizer APO text file |
| T-035 | Export a profile as Equalizer APO text |

## M3 — AutoEQ
| ID | Task |
|---|---|
| T-030 | `crates/autoeq`: index cache, search, fetch, parse |
| T-031 | AutoEQ import inside the EQ tab: search UI, preview curve, import to profile |

## M4 — Visualizer
| ID | Task |
|---|---|
| T-040 | `crates/audio-capture`: loopback thread, FFT, bands, motion, peaks; asymmetric window, verify latency (NFR-2) and bass separation; rebuild stream on device change |
| T-041 | Command and Channel for the frames; spectrum view: canvas bars, Hz axis, dB axis, grid, hover tooltip; stop drawing while the window is minimised (T-013) |
| T-043 | Spectrum panel in Now Playing |
| T-042 | Visualizer settings (bands, range, fall speed, peaks) |
| T-044 | Perf pass: CPU and memory in a release build (NFR-1/2) |

## M5 — Lyrics & devices
| ID | Task |
|---|---|
| T-050 | `crates/lyrics`: LRCLIB lookup, LRC parser, cache |
| T-052 | Lyrics panel in Now Playing: synced highlight, auto-scroll, plain fallback, offset |
| T-051 | `crates/devices` + device→profile mapping + auto-apply |

## M6 — Polish & release
| ID | Task |
|---|---|
| T-060 | Mini player window |
| T-061 | Tray, autostart, hotkeys |
| T-062 | Installer (Tauri bundler, MSI/NSIS), README screenshots, v1.0.0 tag |
| T-063 | Optional: import `.peace` files (FR-28); `peace.txt` already works through T-025 |

## Git flow
- `main` always builds. One branch per task: `task/T-xxx`. PR → project chat reviews → Ân uses Squash and merge.
- Tags per milestone: `v0.1.0` (M1) … `v1.0.0` (M6).
- GitHub Issues optional: one issue per task card, title `T-xxx …`, linked in PR.
