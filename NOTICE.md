# Notice

spam is an unofficial fork of [slot](https://github.com/slot-cfw/slot). It is not
affiliated with, endorsed by or supported by the slot project. slot's maintainer asks
that forks with other features use another name, and has chosen not to add Bluetooth
headsets or RetroAchievements to slot. spam respects both: it has its own name, and its
problems belong in [spam's issues](https://github.com/AJL713/spam/issues), not slot's.

## Copyright and license

- slot is copyright Brandon T. Kowalski and its contributors, with art by Markus, and is
  licensed GPL-3.0-or-later.
- spam's changes are copyright the spam contributors and are licensed GPL-3.0-or-later.
- The whole work is distributed under GPL-3.0-or-later. See [LICENSE](LICENSE).

"slot", the slot logo and slot's artwork remain the slot project's. They appear in spam
only where slot's own code, assets and documents carry them.

## What spam changed

spam was forked from slot 1.16.0 in December 2026. Since then it has added:

- Bluetooth audio (`card/System/btaudio.sh`, `crates/slot/src/audio/bt.rs`)
- RetroAchievements (`crates/slot-achievements`, ported from
  [pvaibhav/slot](https://github.com/pvaibhav/slot), GPL-3.0-or-later)
- Deep sleep and CPU scaling (`card/System/sleep.sh`, `crates/slot-power`)
- Settings menus and a boot logo picker (`crates/spam-settings`)
- Its own update channel (`crates/slot/src/update.rs`)

The full list of changes, with dates, is the git history of this repository.

## Bundled components

| Component | License | Text and source |
| --- | --- | --- |
| mGBA | MPL-2.0 | `licenses/mgba-MPL-2.0.txt`, patches in `cores/mgba` |
| gpSP | GPL-2.0 | `licenses/gpsp-GPL-2.0.txt`, patches in `cores/gpsp` |
| Gambatte | GPL-2.0 | `licenses/gambatte-GPL-2.0.txt`, patches in `cores/gambatte` |
| rcheevos | MIT | `licenses/rcheevos-MIT.txt` |
| exfatprogs | GPL-2.0 | `licenses/exfatprogs-GPL-2.0.txt` |
| Bezel art | CC BY-SA 4.0 | `licenses/bezel-CC-BY-SA-4.0.txt` |
| Shaders | see file | `licenses/shaders.txt` |

Every build carries these texts in `System/licenses/`, together with the source
archives and patches of the cores it was built from.

## Parts of slot that spam does not run

`site/` (slot's website), `tools/badges` and `.github/upstream-workflows/` are kept
unchanged so merges from slot stay simple. spam does not deploy them.
