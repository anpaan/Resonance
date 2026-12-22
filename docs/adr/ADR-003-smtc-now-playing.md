# ADR-003 — Now playing via Windows SMTC

- Status: Accepted (2026-12-20, confirmed by spike T-001)

## Context
Apple Music for Windows has no public API, but it integrates with Windows media controls (media keys, Windows media flyout).

## Decision
Use `Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager` (crate `windows`) for metadata, thumbnail, timeline and transport controls. Prefer the Apple Music session; allow others.

## Consequences
- + Player-agnostic (Spotify, browsers, foobar also work).
- − Limited to what the player publishes: cover may be low-res; timeline may be coarse or missing → lyrics sync quality depends on it. Spike T-001 measures both.
- − No queue/library access.

## Findings (T-001)
- Apple Music app id: `AppleInc.AppleMusicWin_nzyj5cx40ttqa!App` (match prefix `AppleInc.AppleMusicWin`).
- Cover: JPEG 1200×1200. On track change the cover can lag the title by ~0.1 s → re-read the thumbnail on every MediaPropertiesChanged.
- Artist field holds "Artist — Album" (U+2014), album empty. Rule: only if album is empty and artist contains " — ", split at the LAST " — " (left = artist, right = album). Strip trailing " - Single" / " - EP" from album for display and lookups; keep raw values. Implement + unit-test in T-012.
- Timeline: ~1 s updates, whole seconds, no drift over 60 s. Apple Music starts playing ~1–3.5 s after the title changes and repeats the start position until then (T-012): hold the position after a track change until it moves forward (Apple Music only). After a resume, ignore backward jumps < 3 s within 2 s. Otherwise, while playing, position = pos + (now − LastUpdatedTime).
- Idle Apple Music publishes a placeholder track (no artist, unknown duration): treat it as no media.
- Prev restarts the track unless near its start (player behaviour, no workaround).
