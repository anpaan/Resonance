# STATE — read this first

_Last updated: 2026-12-21 by Claude Code (T-003 results)_

## Milestone
**M0 — Spikes.** Goal: prove SMTC, loopback+FFT, APO include, AutoEQ/LRCLIB before building the app.

## Task status
| ID | Title | Status |
|---|---|---|
| T-001 | SMTC spike | done |
| T-002 | Loopback + FFT spike | ready |
| T-003 | APO include spike | review |
| T-004 | AutoEQ + LRCLIB spike | ready |

Status values: `todo` (no card yet) · `ready` (card written) · `in-progress` · `partial` · `review` · `done`.

## Next up
Ân reviews task/T-003 and revises ADR-002 in the project chat; T-002 / T-004 (any order).

## Decisions in force
ADR-001, ADR-003 accepted. ADR-002 proposed.

## Known issues / open questions
- `windows` crate version for crates/media: decide in T-010 (align with Tauri's via `cargo tree -i windows`).
- Whether loopback captures Apple Music audio: assumed yes (T-002).
- AutoEQ index format: assumed `results/INDEX.md` (T-004).
- **ADR-002 needs revision before T-021** (T-003): APO does not reload when only an include outside its config dir changes, and LOCAL SERVICE cannot read `%APPDATA%` without a grant.

## Environment notes
- Dev machine: Windows laptop (HP Victus). APO installed with Peace; presets for Moondrop Old Fashioned exist.
- Toolchain: rustc/cargo 1.100.1 (x86_64-pc-windows-msvc), rust-analyzer, VS Build Tools 2022 17.14 (MSVC 14.44), Windows SDK 10.0.26100. Restart VS Code after installing tools (PATH).
