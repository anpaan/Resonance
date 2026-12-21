---
name: push-task
description: Push the current finished task or chore branch and give Ân the PR link. Use after the final commit of a task, and after review fixes are committed.
---
1. Get the current branch. If it is `main`, stop.
2. Run `git status --short`. If anything is uncommitted, stop and report it.
3. Check `git diff --stat origin/main...HEAD`: no secrets, tokens, `.env` files or build output. This repo is PUBLIC. If unsure, stop and ask.
4. Run `git push -u origin <branch>`. Never force-push. If rejected, stop and report.
5. If `gh` is installed and logged in and no PR exists, run `gh pr create --base main` with the commit title and a 3-line summary. Otherwise print:
   https://github.com/anpaan/Resonance/compare/main...<branch>?expand=1
6. Never merge. End with: branch, commit hash, PR link, and a short report Ân can paste into the project chat.
