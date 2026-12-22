# 01 — Vision

## One line
A good-looking Windows app to keep open while listening: it shows what's playing, makes the headphones sound right, and draws the music.

## Why
- Peace + Equalizer APO work, but the UI is dated and EQ is a row of sliders without a curve.
- Apple Music on Windows has no visualizer and limited now-playing display.
- Personal fun project; also a portfolio piece (Rust + desktop + DSP).

## Goals
1. **Now playing:** title, artist, album, cover, progress, prev / play-pause / next for whatever app is playing (Apple Music first) via Windows media controls (SMTC).
2. **EQ:** parametric EQ editor with live frequency-response curve, profiles per headphone, applied through Equalizer APO.
3. **AutoEQ:** search the AutoEQ database and import a headphone's parametric EQ in one click.
4. **Visualizer:** real-time bar spectrum of what's playing, with frequency (Hz) and level (dB) axes.
5. **Lyrics:** synced lyrics when available (LRCLIB), plain lyrics otherwise.
6. **Per-device profiles:** automatically switch EQ profile when the output device changes (e.g. IEM dongle vs. laptop speakers).
7. **Looks:** modern and calm — not flashy. Accent colour taken from the album cover, or a fixed theme.

## Layout modes (user-switchable in Settings)
- **Full window, 4 tabs:** Now Playing (with lyrics) · Visualizer · EQ (with AutoEQ import) · Settings.
- **Mini player:** small always-on-top window (cover, title, controls, compact spectrum).

## Non-goals (v1)
- Writing our own audio DSP / APO replacement.
- Playing music ourselves or reading Apple Music's library/catalog.
- macOS / Linux.
- Streaming-service accounts, scrobbling, cloud sync.

## Success
- Ân uses it instead of Peace daily.
- Idle CPU < 3 %, visualizer smooth at 60 fps on the HP Victus.
