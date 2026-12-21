# Resonance

A Windows desktop companion for listening to music: headphone EQ (driving Equalizer APO), AutoEQ search, a spectrum visualizer, now-playing from any player (Apple Music first), synced lyrics, and per-device EQ profiles.

> "Resonance" is a working codename. Rename freely.

## Status
**M0 (spikes)** done → now **M1 (skeleton + Now Playing)**. See `devbook/STATE.md`.

## Stack
- Core: Rust (Cargo workspace)
- Shell/UI: Tauri 2 + Svelte + TypeScript (Vite)
- Audio engine: Equalizer APO (external, must be installed)
- Platform: Windows 10/11 only

## Docs
| File | Purpose |
|---|---|
| `docs/01-vision.md` | Goals, scope, non-goals |
| `docs/02-requirements.md` | Functional / non-functional requirements (IDs) |
| `docs/03-architecture.md` | Modules, data flow, interfaces |
| `docs/04-delivery.md` | Milestones and task list |
| `docs/05-workflow.md` | How Claude (project chat) and Claude Code work together; usage rules |
| `docs/adr/` | Architecture decision records |
| `devbook/` | Live state, task cards, session reports |
| `CLAUDE.md` | Instructions Claude Code reads every session |

## Prerequisites (dev)
- Windows 11, Rust stable (MSVC toolchain), Node.js LTS, pnpm
- Equalizer APO installed on the output device(s) you test with
- Apple Music (Microsoft Store) for now-playing tests
