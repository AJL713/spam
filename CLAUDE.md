# CLAUDE.md

spam is a fork of slot (a Rust frontend for the Anbernic RG SP handheld, running on BaseOS). Read this first; it is loaded by every session. Keep it short and current.

## Rules
- One narrow goal per thread. Branch from `main`, small PRs straight to `main`, with a plain-language summary of what changed and why that a non-programmer can review.
- Bugs: add logging first, then fix from evidence. No guess-fixes.
- Bigger than a small fix: post a short plan and wait for the owner's OK before coding.
- Never edit the same files in two threads at once.
- Never commit secrets: no RetroAchievements credentials (`retroachievements.toml`), no Wi-Fi passwords, no home IPs, no device passwords. Only `*.toml.example` files are committed. Enforced by a hook (`.claude/hooks/block-secrets.sh`, set up in `.claude/settings.json`) that blocks Claude's `git commit`/`git push`; never bypass it, fix the content.
- Before asking the owner to merge, run `/review-pr` (a fresh-context review for bugs, not style) and fix or answer what it finds.
- Keep this file, `CONTRIBUTING.md` and `USER_GUIDE.md` current when conventions or user-facing features change.

## Commands (see `taskfile.yml`, `task --list`)
- `task fmt:check`, `task lint`, `task lint:device`, `task test`: all must pass (CI runs lint).
- `task test:card`, `task test:hooks`: tests for the card shell scripts and the secret-blocking hook (run anywhere).
- `task dist:device`: builds the SD card tree. `build:device` uses an arm64 Docker container, which is slow under emulation, so prefer CI builds from Windows or Linux.
- On Linux only these run: fmt, `lint:device`, `test:card`, per-crate unit tests. Host `task lint`/`task test` need macOS (macOS-gated code, built cores).

## Layout
- `crates/slot`: the app. `src/spam_menu.rs` holds spam's settings rows; slot's own menu code only forwards to it.
- `crates/spam-settings`: files and config for spam's menus (`Config/spam.conf`, `power.conf`). Its README lists every row.
- `crates/slot-achievements`: RetroAchievements (vendored rcheevos).
- `crates/slot-ui`: menus and drawing. `card/System/*.sh`: scripts shipped on the SD card (Bluetooth `btaudio.sh`, sleep, lid, boot).
- New features go in their own crate with a small hook into slot code; do not rename slot crates, files or identifiers (keeps upstream merges cheap). Merge from `upstream` (slot) at release tags only, in a dedicated PR.

## Gotchas
- `/docs/` is gitignored: write docs in crate READMEs or `USER_GUIDE.md`, not `docs/`.
- Adding or changing a `QuickRow` needs `QuickRow::ALL` (and its array length), the per-row arrays, and the tests in `crates/slot-ui/tests/quick_menu.rs` updated together, or the build/tests fail.
- A build holds only `System` and `README.txt` (`card/check-tree.sh` enforces it). Any other folder, even empty, wipes the player's own when Finder replaces it. slot creates its folders at startup.
- The SD card is mounted `noexec`: scripts must be run as `sh script.sh`, not executed directly.
- Bluetooth radio has one owner: slot's `rtk_hciattach`. Never run BaseOS `setBluetooth.sh` alongside it.
- `sleep.sh` pauses slot (SIGSTOP) and sums up the card before a suspend (`cardcheck.sh`). Between that and the check after the wake, nothing may write to the card, not even a log line.
- User-facing change means update `USER_GUIDE.md` (shipped on the card as README.txt).
- `Config/bootlogo.bmp` is shown as-is on black, so use a full 720x480 image.

## Skills (`.claude/skills/`, run as slash commands)
- `/review-pr [PR or branch]`: fresh-eyes correctness review.
- `/device-test [build]`: install a build on the SD card and the on-device test checklist.
- `/release [version]`: release checklist.

## Testing on the device
- Nothing hardware-related is "done" until Alberto has tested it on the handheld (`/device-test`); say clearly what was and was not device-tested.
- Power the handheld fully off (hold POWER ~10 s) before removing or swapping the SD card. Never swap it while asleep: it corrupts FAT.
