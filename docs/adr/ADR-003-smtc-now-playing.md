# ADR-003 — Now playing via Windows SMTC

- Status: Proposed (confirm after spike T-001)

## Context
Apple Music for Windows has no public API, but it integrates with Windows media controls (media keys, Windows media flyout).

## Decision
Use `Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager` (crate `windows`) for metadata, thumbnail, timeline and transport controls. Prefer the Apple Music session; allow others.

## Consequences
- + Player-agnostic (Spotify, browsers, foobar also work).
- − Limited to what the player publishes: cover may be low-res; timeline may be coarse or missing → lyrics sync quality depends on it. Spike T-001 measures both.
- − No queue/library access.
