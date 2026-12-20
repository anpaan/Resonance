# STATE — read this first

_Last updated: 2026-12-20 by project chat (planning)_

## Milestone
**M0 — Spikes.** Goal: prove SMTC, loopback+FFT, APO include, AutoEQ/LRCLIB before building the app.

## Task status
| ID | Title | Status |
|---|---|---|
| T-001 | SMTC spike | ready |
| T-002 | Loopback + FFT spike | ready |
| T-003 | APO include spike | ready |
| T-004 | AutoEQ + LRCLIB spike | ready |

Status values: `todo` (no card yet) · `ready` (card written) · `in-progress` · `partial` · `review` · `done`.

## Next up
T-001 (any order works for M0; T-001 and T-003 are the biggest risks).

## Decisions in force
ADR-001 accepted. ADR-002, ADR-003 proposed (spikes confirm).

## Known issues / open questions
- Apple Music SMTC app id: unknown (T-001).
- Cover resolution and timeline accuracy from Apple Music: unknown (T-001).
- Whether loopback captures Apple Music audio: assumed yes (T-002).
- AutoEQ index format: assumed `results/INDEX.md` (T-004).

## Environment notes
- Dev machine: Windows laptop (HP Victus). APO installed with Peace; presets for Moondrop Old Fashioned exist.
