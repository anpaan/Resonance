# 05 — Workflow: Claude (project chat) ↔ Claude Code, and usage

## Roles
| Who | Does | Doesn't |
|---|---|---|
| **Claude – project chat** | Plans, writes task cards, reviews session reports/diffs, updates docs & ADRs, answers design questions | Write large amounts of code |
| **Claude Code – VS Code** | Implements one task card per session, tests, writes session report, updates STATE, commits | Make architecture decisions, start a second task |
| **Ân** | Picks next task, runs Claude Code, merges PRs, syncs repo to the project, final say | — |

## The loop
```
[Project chat] read STATE + last report ──► write devbook/tasks/T-xxx.md
        ▲                                              │ (Ân commits card or pastes it)
        │                                              ▼
[Ân] sync GitHub → project / paste report   [Claude Code] new session:
        ▲                                     /start-task T-xxx → CLAUDE.md steps 1–9
        │                                              │
        │                                              ▼
        │                                   [Claude Code] pushes task/T-xxx (push-task skill)
        │                                              │   then /clear
        │                                              ▼
        │                                   [Project chat] reviews the pushed branch
        │                                              │
        │                                              ▼
        └──────── session report + STATE.md ◄─ [Ân] Squash and merge
```

Prompt to start a Claude Code session (copy):
```
/start-task T-xxx
```

Prompt to start a review in the project chat (copy):
```
Review T-xxx: report is devbook/sessions/<file>. Check against the card, then write the next card.
```

## Usage rules (keep tokens low)
1. **One task per session, then `/clear`.** Long sessions re-send the whole history every turn — the main usage sink.
2. **Small cards.** If a card lists > ~6 files to touch or > 3 "Done when" items, split it.
3. **Memory lives in files, not chat.** STATE.md, task cards, reports. A fresh session needs nothing else.
4. **Point, don't paste.** Cards name exact files/sections ("docs/03 § Visualizer") instead of "read the docs".
5. **CLAUDE.md stays short** (< ~100 lines). Details go in docs, referenced only when needed.
6. **STATE.md stays short** (< ~80 lines). Old detail moves to session reports.
7. **Don't let it explore.** If Claude Code starts reading lots of files, stop it and add the missing context to the card.
8. **Use `/compact` only as a rescue**; prefer finishing at a clean point and starting fresh.
9. **Model choice:** routine implementation can run on a cheaper model; switch to the strongest model for tricky COM/WASAPI/DSP work or debugging.
10. **Project chat:** one review per message; ask for the next card in the same message. Start a new chat per milestone and keep the project's knowledge = docs + STATE.

## Definition of Done (every task)
- Builds; `cargo clippy -D warnings` and `cargo fmt` clean; tests for new logic in library crates.
- Card's "Done when" all checked.
- Session report written, STATE.md updated, commit on `task/T-xxx`.
