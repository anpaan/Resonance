# STATE — read this first

_Last updated: 2026-12-21 by Claude Code (T-004 ready for review)_

## Milestone
**M0 — Spikes.** Goal: prove SMTC, loopback+FFT, APO include, AutoEQ/LRCLIB before building the app.

## Task status
| ID | Title | Status |
|---|---|---|
| T-001 | SMTC spike | done |
| T-002 | Loopback + FFT spike | done |
| T-003 | APO include spike | done |
| T-004 | AutoEQ + LRCLIB spike | review |
| T-005 | APO config-subfolder include spike | done |

Status values: `todo` (no card yet) · `ready` (card written) · `in-progress` · `partial` · `review` · `done`.

## Next up
Review T-004, then the M0 gate review.

## Decisions in force
ADR-001, ADR-002, ADR-003 accepted.

## Known issues / open questions
- `windows` crate version for crates/media: decide in T-010 (align with Tauri's via `cargo tree -i windows`; cpal 0.18.2 uses 0.62).
- Asymmetric FFT window is simulated only; verify in T-040.
- Loopback is post-APO and ignores Windows volume and mute; an EQ preamp lowers the bars (T-002).
- cpal ends the loopback stream when the output device changes, and once did so for an unknown reason; the app must rebuild it (T-002, for T-040).
- LRCLIB docs require a User-Agent with app name, version and link; app value not decided (T-004).
- Peace overwrites `config.txt` (after asking) and drops our Include line (T-005).

## Environment notes
- Dev machine: Windows laptop (HP Victus). APO installed with Peace; presets for Moondrop Old Fashioned exist. **UAC is off**: every process is elevated; test non-admin behaviour with `runas /trustlevel:0x20000`.
- Toolchain: rustc/cargo 1.100.1 (x86_64-pc-windows-msvc), rust-analyzer, VS Build Tools 2022 17.14 (MSVC 14.44), Windows SDK 10.0.26100. Restart VS Code after installing tools (PATH).
