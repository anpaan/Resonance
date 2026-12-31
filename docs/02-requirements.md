# 02 — Requirements

Priority: **M** = must (v1), **S** = should, **C** = could (later).

## Functional

### Now playing (FR-1x)
| ID | Pri | Requirement |
|---|---|---|
| FR-10 | M | Show title, artist, album of the current SMTC session; update within 1 s of a track change. |
| FR-11 | M | Show album cover (thumbnail from SMTC). Placeholder when none. |
| FR-12 | M | Prev / Play-Pause / Next buttons that control the session. |
| FR-13 | S | Progress bar + elapsed/total time (if the player reports a timeline). |
| FR-14 | S | When several sessions exist, prefer Apple Music; allow picking another session. |
| FR-15 | C | Seek by clicking the progress bar (if the player supports it). |

### EQ (FR-2x)
| ID | Pri | Requirement |
|---|---|---|
| FR-20 | M | Parametric EQ with filter types PK, LSC, HSC (Q-based), LP, HP; per filter: on/off, Fc, gain, Q. |
| FR-21 | M | Preamp control; "auto preamp" option = −(max positive gain of the curve). |
| FR-22 | M | Live frequency-response curve (20 Hz–20 kHz, log axis) computed from the filters. |
| FR-23 | M | Drag filter handles on the curve (Fc ↔ x, gain ↔ y, Q via scroll wheel). |
| FR-24 | M | Profiles: create, rename, duplicate, delete, select. Stored as app data. |
| FR-25 | M | Applying a profile writes Equalizer APO config (see ADR-002); change is audible within ~1 s. |
| FR-26 | M | Global EQ bypass toggle. |
| FR-27 | S | Import/export profiles as APO-format text (compatible with Peace/AutoEQ `ParametricEQ.txt`). |
| FR-28 | S | Import existing Peace presets (`.peace` files) — best effort. |
| FR-29 | C | A/B compare two profiles with a hotkey. |

### AutoEQ (FR-3x)
| ID | Pri | Requirement |
|---|---|---|
| FR-30 | M | Search headphones by name (fuzzy), show source/target (e.g. oratory1990, crinacle). |
| FR-31 | M | Import a result's parametric EQ into a new profile. |
| FR-32 | S | Cache the index locally; refresh on demand; works offline after first fetch. |
| FR-33 | C | Overlay the AutoEQ curve against the current profile. |

### Visualizer (FR-4x)
| ID | Pri | Requirement |
|---|---|---|
| FR-40 | M | Bar spectrum of system output (WASAPI loopback), 20 Hz–20 kHz on log scale. |
| FR-41 | M | Frequency axis with labels (e.g. 50, 100, 200, 500, 1k, 2k, 5k, 10k, 20k Hz). |
| FR-42 | M | dB axis with labels (e.g. 0 to −90 dBFS) and grid lines. |
| FR-43 | M | Smooth motion: fast attack, slower decay; peak-hold caps that fall. |
| FR-44 | S | Settings: band count (32/64/96/128), dB range, decay speed, peak hold on/off. |
| FR-45 | S | Bars use the current accent colour. |
| FR-46 | S | Hover a bar → tooltip with its centre frequency and level. |

### Lyrics (FR-5x)
| ID | Pri | Requirement |
|---|---|---|
| FR-50 | S | Fetch lyrics for the current track from LRCLIB (artist, title, album, duration). |
| FR-51 | S | Synced lyrics: highlight and auto-scroll the current line using SMTC position. |
| FR-52 | S | Fallback to plain lyrics; "No lyrics found" state. |
| FR-53 | C | Manual offset (±0.5 s steps) when sync drifts. |
| FR-54 | S | Cache lyrics locally per track. |

### Devices (FR-6x)
| ID | Pri | Requirement |
|---|---|---|
| FR-60 | S | Detect the default output device and changes to it. |
| FR-61 | S | Map device → profile; auto-apply on device change. |
| FR-62 | S | Show a warning if APO is not installed on the current device. |

### UI & settings (FR-7x)
| ID | Pri | Requirement |
|---|---|---|
| FR-70 | M | Full window with 4 tabs: Now Playing (includes lyrics), Visualizer, EQ (includes AutoEQ import), Settings. |
| FR-71 | S | Mini player mode (always-on-top, compact); switch in Settings and via button. |
| FR-72 | M | Theme dark or light. Accent "From album cover" (extracted from the cover) or fixed (Teal, Amber, Blue, Rose). |
| FR-73 | M | Extracted accent must keep text contrast ≥ 4.5:1 (adjust lightness if needed). |
| FR-74 | S | Smooth colour transition (~400 ms) on track change. |
| FR-75 | S | Tray icon (show/hide, bypass EQ, quit); start with Windows (optional). |
| FR-76 | C | Global hotkeys (bypass EQ, next profile, mini mode). |
| FR-77 | M | First-run setup: detect APO, set up the Include file (ADR-002), explain what happens. |
| FR-78 | S | No separate title bar: the app background reaches the top edge, with its own window buttons. |

## Non-functional
| ID | Requirement |
|---|---|
| NFR-1 | Idle CPU < 3 %, visualizer running < 8 % on a mid-range laptop; RAM < 200 MB as the steady value; peaks of a few seconds (resizing, track change) may reach 250 MB. All Resonance and WebView2 processes together; CPU as a share of the whole machine, as in Task Manager; RAM as private working set, in a release build. |
| NFR-2 | Visualizer 60 fps, end-to-end latency < 50 ms (audio → bars). |
| NFR-3 | App never leaves APO in a broken state: write configs atomically (temp file + rename). |
| NFR-4 | App works if no media session exists, if APO is missing (EQ disabled with explanation), and offline. |
| NFR-5 | Windows 10 22H2+ and Windows 11. |
| NFR-6 | No telemetry. Network only for AutoEQ index/results and LRCLIB. |
| NFR-7 | Startup to visible window < 1.5 s. |
