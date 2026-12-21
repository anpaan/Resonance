# STATE — read this first

_Last updated: 2026-12-21 by Claude Code (T-002 in review)_

## Milestone
**M0 — Spikes.** Goal: prove SMTC, loopback+FFT, APO include, AutoEQ/LRCLIB before building the app.

## Task status
| ID | Title | Status |
|---|---|---|
| T-001 | SMTC spike | done |
| T-002 | Loopback + FFT spike | review |
| T-003 | APO include spike | done |
| T-004 | AutoEQ + LRCLIB spike | ready |
| T-005 | APO config-subfolder include spike | done |

Status values: `todo` (no card yet) · `ready` (card written) · `in-progress` · `partial` · `review` · `done`.

## Next up
Review T-002 (FFT size decision), then T-004.

## Decisions in force
ADR-001, ADR-002, ADR-003 accepted.

## Known issues / open questions
- `windows` crate version for crates/media: decide in T-010 (align with Tauri's via `cargo tree -i windows`; cpal 0.18.2 uses 0.62).
- FFT size: 4096 gives ~56 ms (misses NFR-2), 2048 gives ~35 ms but blurs the bass. Decision needed (T-002).
- Loopback is post-APO and ignores Windows volume and mute; an EQ preamp lowers the bars (T-002).
- cpal ends the loopback stream when the output device changes, and once did so for an unknown reason; the app must rebuild it (T-002, for T-040).
- AutoEQ index format: assumed `results/INDEX.md` (T-004).
- Peace overwrites `config.txt` (after asking) and drops our Include line (T-005).

## Environment notes
- Dev machine: Windows laptop (HP Victus). APO installed with Peace; presets for Moondrop Old Fashioned exist. **UAC is off**: every process is elevated; test non-admin behaviour with `runas /trustlevel:0x20000`.
- Toolchain: rustc/cargo 1.100.1 (x86_64-pc-windows-msvc), rust-analyzer, VS Build Tools 2022 17.14 (MSVC 14.44), Windows SDK 10.0.26100. Restart VS Code after installing tools (PATH).
