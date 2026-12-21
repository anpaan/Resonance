---
name: start-task
description: Start a Resonance task card on a fresh branch from the latest main. Use when Ân types /start-task T-xxx.
disable-model-invocation: true
---
Task: $ARGUMENTS (the card text may be pasted after the ID).

1. Run `git status --short`. If anything is uncommitted, other than this task's card file, stop and ask.
2. Run `git fetch --prune origin`, `git switch main`, `git pull --ff-only`. If any fails, stop and report. Never reset or force.
3. For each local `task/*` or `chore/*` branch whose upstream is gone: if `git merge-tree --write-tree main <branch>` exits 0 and prints exactly the same hash as `git rev-parse "main^{tree}"`, its work is already in main, so delete it with `git branch -D`. Otherwise keep it and mention it.
4. Run `git switch -c task/T-xxx`. If the branch exists, switch to it instead.
5. If a card was pasted, save it verbatim as `devbook/tasks/T-xxx.md`. If there is no card, stop and ask.
6. In STATE.md and their cards, change tasks from `review` to `done` if their session report is already on main. Set this task to `in-progress`.
7. Do the task, following CLAUDE.md.
