# CLAUDE.md — rules for Claude Code

Project: **Resonance**, a Windows desktop music companion (Rust + Tauri 2 + Svelte).
Owner: Ân. Planning/review happens in a Claude chat project; you (Claude Code) implement.

## Every session — do exactly this
1. Read `devbook/STATE.md`.
2. Read the ONE task card named by the user (`devbook/tasks/T-xxx.md`). Do only that task.
3. Read only the files the card lists under "Context" / "Files". Do NOT scan the whole repo or read all of `docs/` unless the card says so.
4. Implement. Keep the change inside the card's scope. If you find extra work, note it in the report; don't do it.
5. Verify with the card's "Done when" checks (build, test, manual step).
6. Write `devbook/sessions/YYYY-MM-DD-T-xxx.md` from `devbook/sessions/_TEMPLATE.md`.
7. Update `devbook/STATE.md` (status table, "Next up", known issues). Keep it under ~80 lines.
8. Commit with message `T-xxx: <summary>` on branch `task/T-xxx`, then use the `push-task` skill to push it. Never push to or merge into `main`; Ân merges on GitHub.
9. Stop. Tell the user the session is done so they can `/clear`.

If the task is bigger than one session: stop at a clean point, mark the card `partial`, write what's left in the report.
If blocked or a decision is needed: stop, write the question in the report under "Decisions needed". Don't guess on architecture.

## Commands
- Frontend dev: `pnpm tauri dev`
- Build: `pnpm tauri build`
- Rust tests: `cargo test --workspace`
- UI tests: `pnpm test:ui`
- Lint: `cargo clippy --workspace -- -D warnings`, `cargo fmt --all`, `pnpm lint`
- Spikes live in `spikes/<name>/` (standalone cargo bins, not in the workspace).

## Tooling (plugins available in Claude Code)
- rust-analyzer LSP: use its diagnostics, types and go-to-definition before running full `cargo build`. Especially for `windows` crate feature flags and WinRT types.
- GitHub MCP: may read issues/PRs. Never merge. Push only through the `push-task` skill.
- Code review: the project chat reviews the pushed branch; `/code-review` is optional, for larger PRs (M1+).
- UI tasks (M1+): when a card says so, use the design / frontend-design / ui-design-review skills. Follow the theme-token rules in "Code conventions"; no UI component library.
- Do not install other plugins or MCP servers on your own; note the need in the session report.

## Code conventions
- Rust 2021, `thiserror` for library errors, `anyhow` only in binaries/spikes.
- No `unwrap()` in library crates except tests.
- Windows APIs via the `windows` crate; keep all `unsafe`/COM code inside the platform crates (`media`, `audio-capture`, `devices`).
- Frontend: Svelte + TS strict. No UI component library; styles via CSS variables (theme tokens).
- Backend → frontend streaming (spectrum) uses `tauri::ipc::Channel`, not events.
- Never write to `C:\Program Files\EqualizerAPO\config\config.txt` from code except the setup, repair and restore flows (see ADR-002).

## Where things are
- Requirements IDs: `docs/02-requirements.md` (FR-xx, NFR-xx) — cite them in commits/reports.
- Architecture: `docs/03-architecture.md`. Decisions: `docs/adr/`.
