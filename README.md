# spam

An unofficial fork of [slot](https://github.com/slot-cfw/slot), the Game Boy-centric
frontend for the Anbernic RG SP.

spam is not affiliated with or endorsed by slot. Please do not send spam bug reports
to the slot project.

## Status

Early development, based on slot v1.16.0. Nothing has been released.

- **RetroAchievements:** ported, under test on a device. See
  [crates/slot-achievements/README.md](crates/slot-achievements/README.md) for setup.
- **Bluetooth audio:** built in, under test on a device. Pairing is done over SSH for
  now. See [docs/bluetooth-audio.md](docs/bluetooth-audio.md).
- **Deep sleep and CPU scaling:** built in, under test on a device. Closing the lid
  suspends, and POWER wakes. See [docs/sleep-and-battery.md](docs/sleep-and-battery.md).

## Goals

- **Bluetooth audio** for headphones and speakers.
- **RetroAchievements** for GB, GBC and GBA.
- A codebase that is easy for others to build on: features in their own crates,
  tests for everything, and pull requests welcome.

## How it fits together

spam is a frontend application, not an operating system. It runs on
[BaseOS](https://github.com/pvaibhav/BaseOS), which provides the kernel, drivers
and system services. See [ARCHITECTURE.md](ARCHITECTURE.md).

## Building and contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).

## Credits

- [slot](https://github.com/slot-cfw/slot) by Brandon Kowalski, with art by
  [Markus](https://github.com/MarkusMaribu). spam exists because slot's README
  invites forks. slot's original README is kept at
  [docs/UPSTREAM_README.md](docs/UPSTREAM_README.md).
- [mGBA](https://mgba.io), [gpSP](https://github.com/libretro/gpsp) and
  [Gambatte](https://github.com/libretro/gambatte-libretro), the emulator cores.
- [BaseOS](https://github.com/pvaibhav/BaseOS) by pvaibhav, whose
  [slot fork](https://github.com/pvaibhav/slot) is the source of the
  RetroAchievements support.
- [rcheevos](https://github.com/RetroAchievements/rcheevos) by RetroAchievements.

## License

GPL-3.0-or-later, the same as slot. See [LICENSE](LICENSE) and [licenses/](licenses/)
for the bundled components.
