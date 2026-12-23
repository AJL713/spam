# spam

An unofficial fork of [slot](https://github.com/slot-cfw/slot), the Game Boy-centric
frontend for the Anbernic RG SP.

spam is not affiliated with or endorsed by slot. Please do not send spam bug reports
to the slot project.

## Status

Early testing, based on slot v1.16.0. Bluetooth headsets, RetroAchievements, deep
sleep and a boot logo picker work on the author's Anbernic RG SP with BaseOS 1.5.5.
Other H700 handhelds get the same build but have not been tried. Expect bugs, and
back up your saves first.

## Get it

1. Download `spam-v…-h700.zip` from [Releases](https://github.com/AJL713/spam/releases).
2. Follow the [user guide](USER_GUIDE.md) to copy its `System` folder, and only that, onto a
   card that already runs slot. Every build also carries the guide as `README.txt`.

Found a problem or have an idea? [Open an issue](https://github.com/AJL713/spam/issues/new/choose).
Changes per version are in the [changelog](CHANGELOG.md).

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

GPL-3.0-or-later, the same as slot. See [LICENSE](LICENSE), [NOTICE.md](NOTICE.md)
for what spam changed and who owns what, and [licenses/](licenses/) for the bundled
components. The source for every release is this repository at the release's tag.

"slot", its logo and its artwork belong to the slot project. spam uses them only where
slot's own code and assets still show them, and does not claim them as its own.
