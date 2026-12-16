---
name: review-pr
description: Fresh-eyes review of a spam pull request or branch for real bugs and broken CLAUDE.md rules, run in a clean context. Use before asking the owner to merge.
argument-hint: "[PR number or branch, default: current branch]"
context: fork
background: false
---

You are reviewing a change to spam with fresh eyes. You did not write it and have
not seen the conversation that did, so judge only the code. Target: $ARGUMENTS
(empty means the current branch against `origin/main`).

## Get the change
- Branch or empty: `git fetch -q origin main && git diff origin/main...HEAD` (use the
  branch name instead of HEAD if one was given, after `git fetch -q origin <branch>`).
- PR number: `gh api repos/AJL713/spam/pulls/<n>` for the title, body and head branch,
  then fetch that branch and diff it as above. (`gh pr` commands may not work; `gh api` does.)
- Read `CLAUDE.md`, then the full files around each change, not just the diff lines.

## What to report
Only things that would make the change wrong, unsafe or break the project's rules:
1. Bugs: logic errors, missed edge cases, crashes, wrong file paths on the card,
   shell scripts that break under BusyBox `sh` or on the `noexec` card mount.
2. Device risk: anything touching Bluetooth radio ownership, sleep/suspend, the SD
   card filesystem, boot, or the updater. Say what could go wrong on the handheld.
3. Broken CLAUDE.md rules: secrets or home IPs committed, slot code renamed, a
   user-facing change without a `USER_GUIDE.md` update, a `QuickRow` change missing
   its arrays or tests, a feature not in its own crate.
4. Missing tests for new logic that can be tested on Linux.
5. Does the PR summary match what the code does? Flag anything it leaves out.

Skip style, naming, formatting and "could be cleaner" remarks unless they hide a bug.
If you are not sure something is a bug, say how sure you are and how to check it.

## Output
- One line verdict: **Ready to merge**, **Needs fixes**, or **Needs a device test first**.
- Then a numbered list, most serious first: `file:line`, what is wrong, why it matters,
  the suggested fix. Plain language; the owner is not a programmer.
- If you found nothing, say so plainly. Do not invent findings to fill the list.
- Do not edit files, commit, push or comment on GitHub. Report only.
