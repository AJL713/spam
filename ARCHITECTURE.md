# Architecture

## Layers

| Layer | What it is | Source |
| --- | --- | --- |
| Bootloader, kernel 4.9.170, drivers | Anbernic's stock H700 binaries | Anbernic |
| BaseOS | Minimal BusyBox Linux. Brings up display, sound, Wi-Fi, SSH and adb, then runs `System/launch_frontend.sh` from the SD card | [pvaibhav/BaseOS](https://github.com/pvaibhav/BaseOS) |
| spam | This repo. A Rust application plus shell scripts and a web app | Fork of [slot](https://github.com/slot-cfw/slot) |
| Emulator cores | mGBA, gpSP and Gambatte as libretro `.so` files | `cores/` holds the patches |

spam does not build or ship a kernel or an operating system.

## Repo layout

| Path | Contents |
| --- | --- |
| `crates/slot` | The application: emulation loop, audio, input, Wi-Fi, link play, web server |
| `crates/slot-ui` | Menus and drawing |
| `crates/slot-gfx` | OpenGL ES layer |
| `crates/slot-retro` | Loads and talks to libretro cores |
| `crates/slot-store` | Settings, game library and files on the card |
| `crates/slot-input` | Buttons and gestures |
| `crates/slot-power` | Battery, lid, sleep and sound card detection |
| `crates/slot-achievements` | RetroAchievements (spam only) |
| `crates/slot-android` | Android wrapper for one non-Linux device |
| `card/System` | Shell scripts that run on the device, each with a test in `card/` |
| `cores/` | Patches for the emulator cores |
| `web/` | Gamebit, the web app served to a phone or computer |
| `site/` | slot's documentation site, not yet adapted |
| `taskfile.yml` | Every build, test and deploy command |

## Where spam differs from slot

- `crates/slot-achievements`: RetroAchievements through the vendored
  [rcheevos](https://github.com/RetroAchievements/rcheevos) library (MIT). Ported
  from [pvaibhav/slot](https://github.com/pvaibhav/slot). It wraps the running
  core, reads its memory each frame, and queues unlocks to disk so they survive
  being offline. Hooks: `Session` starts the service and wraps the core,
  `crates/slot/src/achievement_ui.rs` draws the unlock banner and the footer
  sync icon, and `slot-retro` exposes core memory through
  `RetroCore::achievement_memory`. Its own notes are in
  `crates/slot-achievements/README.md`.

Planned:

- `slot-bluetooth`: pairing and Bluetooth audio output. BaseOS already ships
  BlueZ and BlueALSA. slot already uses the radio for link-play invites
  (`crates/slot/src/ble.rs`, `card/System/slotlink.sh`), so one owner must
  arbitrate the radio between link play and audio.

## Design rules

- Existing crates keep the `slot-` prefix so merges from slot stay clean.
- A spam feature lives in its own crate and touches the core only through a
  small, named hook.
- Hardware access sits behind a trait with a fake, so it can be tested on a
  computer.
- Three build flavours exist as Cargo features: `host` (a window on a computer),
  `device` (the handheld) and `android`.
