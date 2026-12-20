# STATE — read this first

_Last updated: 2026-12-20 by Claude Code (T-003 code + dry run)_

## Milestone
**M0 — Spikes.** Goal: prove SMTC, loopback+FFT, APO include, AutoEQ/LRCLIB before building the app.

## Task status
| ID | Title | Status |
|---|---|---|
| T-001 | SMTC spike | done |
| T-002 | Loopback + FFT spike | ready |
| T-003 | APO include spike | partial (Ân's listening test) |
| T-004 | AutoEQ + LRCLIB spike | ready |

Status values: `todo` (no card yet) · `ready` (card written) · `in-progress` · `partial` · `review` · `done`.

## Next up
Ân runs `spikes/apo-include/SETUP.md` to close T-003 (on branch task/T-003), then T-002 / T-004 (any order).

## Decisions in force
ADR-001, ADR-003 accepted. ADR-002 proposed.

## Known issues / open questions
- `windows` crate version for crates/media: decide in T-010 (align with Tauri's via `cargo tree -i windows`).
- Whether loopback captures Apple Music audio: assumed yes (T-002).
- AutoEQ index format: assumed `results/INDEX.md` (T-004).
- ADR-002 at risk (T-003, unconfirmed): APO likely does not reload includes outside its config dir, and LOCAL SERVICE likely cannot read `%APPDATA%`.

## Environment notes
- Dev machine: Windows laptop (HP Victus). APO installed with Peace; presets for Moondrop Old Fashioned exist.
- Toolchain: rustc/cargo 1.100.1 (x86_64-pc-windows-msvc), rust-analyzer, VS Build Tools 2022 17.14 (MSVC 14.44), Windows SDK 10.0.26100. Restart VS Code after installing tools (PATH).
