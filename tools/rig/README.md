# rig: testing spam over a USB-C cable

`rig.py` drives a real RG SP from a computer: it installs a build, restarts the handheld over
and over, presses buttons, takes pictures of the screen and collects the logs. BaseOS already
runs adb over USB, so nothing is added to spam and Wi-Fi is not used.

**Not yet tried on a handheld.** The tests here use a fake one.

## Set up

1. Install Python 3.9 or later and [Android platform-tools](https://developer.android.com/tools/releases/platform-tools)
   (for `adb`).
2. Leave any game, then power the handheld fully off: hold POWER about 10 seconds.
3. Connect a USB-C cable that carries data. Then turn the handheld on. adb does not come back
   if the cable is unplugged, so restart with it connected if that happens.
4. `python3 tools/rig/rig.py status` (on Windows: `py tools\rig\rig.py status`).

## Commands

| Command | What it does | Changes on the handheld |
| --- | --- | --- |
| `status` | Versions, battery, lid sensor, card speed | Nothing |
| `logs` | Copies `Logs` and the kernel log | Nothing |
| `shot NAME` | Saves the screen as a PNG | Nothing |
| `press A B MENU` | Presses buttons in software | Whatever the buttons do |
| `walk [FILE]` | Presses and takes pictures by a list of steps | Whatever the buttons do |
| `boots 50` | Restarts 50 times, counts starts where spam drew nothing, crashes and Bluetooth failures | Restarts |
| `install BUILD.zip` | Copies saves off, puts the build on, restarts, checks it took | `System` only |
| `nap rtc1` | Sleeps, and tells whether that clock's alarm wakes it | Sleeps |

Each run saves its files and a `result.json` in `rig-out/`. The exit code is 0 only when
everything passed. Results can hold saves and logs, so git ignores that folder: never commit it.

A walk file has one step a line: `press DOWN A`, `wait 2`, `shot settings`.

## Good to know

- `boots` judges Bluetooth from the new lines of `Logs/btaudio.log`. It never asks
  `bluetoothctl`, because asking too early is one of the faults being looked for. It needs a
  paired headset, otherwise the result says Bluetooth was "not judged". It cannot see a dark
  panel: it knows only that spam drew its first picture.
- `install` uses the same path as Check for Updates. The files are checked on the card before
  anything is swapped, so a pulled cable leaves the old build working.
- Leave any game before `boots`, `install` and `nap`: they do not ask spam to save first.
- `nap` sets the clock under test, and every other clock a minute later as a rescue. Have
  someone near for the first run: if no clock wakes it, it needs a POWER press. If USB does
  not come back after the sleep, the answer is still in `Logs/rig-nap.txt` on the card.
- USB power may change how the handheld sleeps, so a sleep test on the cable does not replace
  one on battery.
- spam's repository is public. Do not make a computer with a handheld on it a GitHub runner:
  anyone's pull request could then run code there.

## Tests

`python3 tools/rig/test_rig.py` runs on Linux or macOS. It installs a build with the real
`launch_frontend.sh` on a fake card and checks that saves, states, games and settings are
untouched.
