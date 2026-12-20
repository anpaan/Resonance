# STATE — read this first

_Last updated: 2026-12-20 by Claude Code (T-001)_

## Milestone
**M0 — Spikes.** Goal: prove SMTC, loopback+FFT, APO include, AutoEQ/LRCLIB before building the app.

## Task status
| ID | Title | Status |
|---|---|---|
| T-001 | SMTC spike | review (branch task/T-001, report sessions/2026-12-20-T-001.md) |
| T-002 | Loopback + FFT spike | ready |
| T-003 | APO include spike | ready |
| T-004 | AutoEQ + LRCLIB spike | ready |

Status values: `todo` (no card yet) · `ready` (card written) · `in-progress` · `partial` · `review` · `done`.

## Next up
T-003 (biggest remaining risk), then T-002 / T-004 (any order).

## Decisions in force
ADR-001 accepted. ADR-002 proposed. ADR-003 proposed; T-001 supports accepting it (decision for project chat).

## Known issues / open questions
- Apple Music SMTC app id: `AppleInc.AppleMusicWin_nzyj5cx40ttqa!App` (T-001).
- Apple Music packs `"<artist> — <album>"` into Artist; AlbumTitle empty. Parsing rule needs a decision (T-001).
- Cover: JPEG 1200×1200. First MediaPropertiesChanged after a track change can carry the old cover (T-001).
- Timeline: ~1 Hz, whole-second resolution, no wall-clock drift; stale pos re-published for 1–2 s after
  track start/resume → extrapolate monotonically (T-001). Direct comparison with the Apple Music UI still open.
- `windows` 0.61 needs `windows-future` as a direct dep; crate version for crates/media undecided (T-001).
- Whether loopback captures Apple Music audio: assumed yes (T-002).
- AutoEQ index format: assumed `results/INDEX.md` (T-004).

## Environment notes
- Dev machine: Windows laptop (HP Victus). APO installed with Peace; presets for Moondrop Old Fashioned exist.
- Toolchain: rustc 1.100.1 (x86_64-pc-windows-msvc), VS Build Tools 2022 17.14 (MSVC 14.44), Windows SDK 10.0.26100.
