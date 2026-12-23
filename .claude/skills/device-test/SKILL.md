---
name: device-test
description: Install a spam build onto the RG SP's SD card and walk the owner through the on-device test checklist. Use when a build is ready for the handheld.
argument-hint: "[build name, e.g. spam-0b28351]"
---

Build to install: $ARGUMENTS (default: the latest `build` workflow run on `main`).

## 1. Get the build
- CI builds every push: Actions > **build** > the run > artifact `spam-<sha>`.
  Cloud sessions cannot download artifacts; the owner downloads it in their browser
  (or a Remote Control session on their PC does). It is a zip inside a zip: unzip twice
  to get a folder `spam-<sha>` holding `System` and `README.txt`.
- Only install builds from `main` unless the owner asked to test a PR branch.

## 2. Install on the card
1. **Power the handheld fully off: hold POWER about 10 seconds.** Never remove or swap
   the card while it sleeps; that has corrupted the card (read-only banner).
2. Card into the computer (Windows PC: usually `G:`; MacBook: `/Volumes/<card>`).
3. Back up `Saves` and `States` to the computer, then copy only the `System` folder onto
   the top level of the card. Never copy or delete `Games`, `Saves`, `States` or `Config`.
   - Windows (PowerShell): `robocopy "<unzipped>\spam-<sha>\System" G:\System /E`
   - macOS: `ditto "<unzipped>/spam-<sha>/System" "/Volumes/<card>/System"`
4. Eject safely, card back in, power on. A new build only takes effect after a full
   power-off, not after sleep.
- With Remote Control live on the owner's PC, run the copy there instead of asking
  them to paste commands. Give single-line, non-interactive commands, no `...`.

- With the handheld on a USB-C cable instead, `tools/rig/rig.py install <zip>` does the
  backup, copy and check, and `boots 20` looks for startup failures (`tools/rig/README.md`).
  It does not replace the checklist below.

## 3. Test checklist (owner does this on the handheld)
Ask for a pass/fail on each line, and note the build name:
- [ ] Boots, shows the boot logo, shelf loads
- [ ] A GB/GBC and a GBA game launch and save
- [ ] RetroAchievements: logged in, an unlock shows, list and shelf progress update
- [ ] Bluetooth: headset pairs, plays, volume buttons work
- [ ] Bluetooth reconnects after lid close, and after a full power-off
- [ ] Lid sleep and wake; game resumes
- [ ] Battery drain over sleep looks normal
- [ ] Anything the change under test touched

## 4. If something fails
- Logs on the card: `Logs/` (e.g. `Logs/btaudio.log`). Over SSH (`root@<handheld IP>`,
  Wi-Fi stays up only on the Wi-Fi Networks screen) use read-only commands first.
- Add logging and fix from evidence; do not guess. Never put the handheld's IP or
  password in the repo.
- Say plainly what was and was not device-tested in the PR and reply.
