---
name: release
description: Checklist for publishing a spam release (tester pre-release or stable) through the release workflow. Use when the owner wants to cut a version.
argument-hint: "[version, e.g. 0.1.0]"
disable-model-invocation: true
---

Version: $ARGUMENTS. Releases go through `.github/workflows/release.yml` (from PR 12); sessions
cannot push tags, so the owner starts the run.

## Before the release
1. `main` holds exactly what should ship, and that build passed `/device-test` on the
   handheld. Do not release an untested build.
2. CI (`lint`, `build`) is green on that `main` commit.
3. `CHANGELOG.md` has a `## [X.Y.Z]` section in plain language, and `USER_GUIDE.md`
   covers every user-facing change. Land these in a small PR first.
4. Run `/review-pr` on that PR and fix what it finds.
5. Check nothing private is in the release notes or changelog (no IPs, emails, passwords).

## Run it (owner, on GitHub)
- Actions > **release** > Run workflow, branch `main`, version `X.Y.Z` (no `v`).
- Leave **pre-release** ticked for tester builds. The in-app updater only offers the
  latest non-pre-release, so testers' builds never reach other users by accident.
- The workflow makes tag `vX.Y.Z` and publishes `spam-vX.Y.Z-h700.zip` and `versions.json`.

## After
- Open the release page: the zip and `versions.json` are attached and the notes read right.
- For a stable release, check the in-app update check on the handheld finds it.
- Note the version and result in project memory.
