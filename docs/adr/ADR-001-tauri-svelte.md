# ADR-001 — Tauri 2 + Svelte for UI, Rust core

- Status: Accepted (2026-12-20)

## Context
Goal is a modern, calm, good-looking UI with smooth visuals, plus a fast native core touching Windows APIs. Options: Tauri (web UI), iced/Slint (pure Rust), egui.

## Decision
Tauri 2 with Svelte + TypeScript frontend. All platform/audio/EQ logic in Rust crates. Spectrum frames streamed via `tauri::ipc::Channel`.

## Consequences
- + Fast to build polished UI (CSS, blur, transitions, canvas).
- + Rust crates are testable without the UI.
- − Two languages; IPC boundary must be kept small and typed.
- − WebView2 memory overhead (~100 MB) — acceptable under NFR-1.
- Revisit if canvas cannot hold 60 fps (then try WebGL before changing framework).
