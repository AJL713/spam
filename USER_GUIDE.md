# spam user guide

spam is an unofficial fork of [slot](https://github.com/slot-cfw/slot) that adds Bluetooth
headsets, RetroAchievements, deep sleep, a boot logo picker and extra wallpapers. Everything else works as
in slot, so slot's guide at https://slot-cfw.fyi/guide/ covers games, saves, bezels and
the rest. Please do not send spam problems to the slot project.

Tested on the Anbernic RG SP with BaseOS 1.5.5. The other H700 handhelds slot supports
get the same build but have not been tried.

> **Power off fully before you remove or insert the card.** Closing the lid only puts the
> handheld to sleep, and swapping the card while it sleeps can corrupt it. Hold POWER for
> about 10 seconds, until the screen and the LED are off, then take the card out.
> If you forget, spam checks the card when it wakes and restarts if it was changed. That
> is a safety net: it can miss small edits, and it needs Deep Sleep to be on.

## Install or update a build

You need a card that already runs slot on BaseOS. spam replaces slot's files on it and
leaves your games, saves and settings alone.

1. Download `spam-v…-h700.zip` from https://github.com/AJL713/spam/releases and unzip
   it. You get a folder named like `spam-v0.1.2`. (A test build from GitHub Actions is a
   zip inside a zip: unzip twice.)
2. Power the handheld off fully (see the warning above) and put its card in your
   computer. Use the card that holds your `Games` folder.
3. Copy `Saves` and `States` from the card to your computer. spam is early software, so
   keep this backup.
4. Copy **only the `System` folder** from the `spam-…` folder onto the top level of the
   card, next to `Games`. Choose Replace on a Mac, or "Replace the files" on Windows.
   `System` holds only the program, so nothing of yours is in it. (Slot older than 1.4.0
   kept settings there: update slot first.)
5. Eject the card safely, put it back and power on.

> **Never copy a `Games`, `Saves`, `States` or `Config` folder from a download onto your
> card.** On a Mac, Replace deletes the folder on the card and everything in it. The
> 0.1.0 and 0.1.1 downloads, and slot's own, contain these folders with nothing of yours
> in them. From 0.1.2 on, spam's download holds only `System` and this guide.

To go back to slot, copy only the `System` folder of a slot release the same way.

**Updates:** Check for Updates in Settings looks at spam's releases, never slot's. It
needs Wi-Fi. Test builds marked "Pre-release" on GitHub are not offered there; install
those by hand as above.

## Bluetooth headsets

Settings > System > Bluetooth Audio.

- **Pair:** put the headset in pairing mode, open Headsets and press A on Search for
  Headsets. After about 15 seconds the headsets found are listed. Press A on yours.
- **Use:** a paired headset reconnects by itself, also after the lid was shut. In the
  Headsets list A connects or disconnects one, and X twice forgets it.
- **In a game:** the menu button's Settings > Bluetooth has the switch, Headset
  (A connects or disconnects) and Pair New Headset.
- **Volume:** the volume buttons move the headset's own volume. If yours is too quiet
  or does not respond, add `bluetooth_volume=software` to `Config/spam.conf`.
- **Trouble:** `Logs/btaudio.log` on the card records every startup, search, pairing
  and connect. It includes headset names, so read it before you share it.
- **Sound goes silent:** disconnect the headset in the menu before you restart the
  handheld. That saves the last minute of the connection to `Logs/btwatch.log`.

Only audio devices are listed. Controllers and keyboards are not supported.

## RetroAchievements

Softcore achievements for GB, GBC and GBA. You need a free account at
https://retroachievements.org and Wi-Fi (Network, in the shelf menu).

Sign in under Settings > Tools > RetroAchievements: turn the switch on, enter Username
and Password, then restart. Status shows Signed In when it worked.

To sign in from a computer instead, copy `System/retroachievements.toml.example` to
`Config/retroachievements.toml` and fill that copy in. **The file must end in `.toml`.
spam does not read the `.example` file**, and filling that one in is the usual reason
achievements stay off.

```toml
enabled = true
username = "your-ra-username"
password = "your-ra-password"
```

- **First time:** leave spam on the shelf with Wi-Fi connected until the sync icon by
  the clock goes away. Each game downloads its achievements once, then works offline.
- **Offline:** achievements earned without Wi-Fi are kept and sent on the next
  connection.
- **View Achievements** lists your downloaded games with earned over total. A opens a
  game: each achievement is Earned, To Upload or Locked.
- **Progress on Shelf** prints the count, such as `12/75`, under the selected game.
- **Sync Before Sleep** (on by default) keeps Wi-Fi up after the lid closes until the
  sync finishes, for 10 minutes at most.
- Hardcore mode and leaderboards are not supported. A game only counts if your ROM is a
  version RetroAchievements knows.
- Keep `Saves/RetroAchievements` when you back up or move the card. It holds unlocks
  that have not been sent yet.

## Sleep and battery

Closing the lid puts the handheld into deep sleep. Press POWER to wake it. It powers
off by itself after the time in Power Off After. Settings > System > Sleep has Deep Sleep, Power Off After, Wake on Lid
Open (uses more power asleep) and CPU Scaling (needs a restart).

If the handheld restarts when you wake it, the card was changed or could not be read. Your
game was saved when the lid closed.

If the handheld will not wake, or games stutter, and you cannot reach the menu, put the
card in a computer and create `Config/power.conf` with one or both of these lines:

```
suspend=off
cpu_scaling=off
```

`suspend=off` brings back slot's behaviour, awake with the screen off. Other lines the
file takes: `off_after_min=120`, `lid_wake=on`, `sync_before_sleep=off`. Delete a line
to return to the default.

## Boot logo

Settings > System > Boot Logo. Left and right change the logo. A opens a full-screen
preview: left and right browse, A uses the logo shown, B goes back without changing
anything. The new logo shows at the next power-on.

**Your own logo:** open slot's Server web page from a computer, choose Boot Logo and
upload a `.bmp`. Or copy the file to `Config/bootlogo.bmp` on the card. Then set Boot
Logo to Custom. Use a 24-bit BMP the size of the screen (720 x 480 on the RG SP). A
smaller image is centred on black, so its background shows as a box unless it is black.

## Wallpapers

spam adds seven wallpapers: Spam Blueprint, Spam Carbon, Spam Felt, Spam Night Grid,
Spam Slate, Spam Sunset and Spam Topo. Pick one in Settings > Shelf > Wallpaper, next to
slot's own. They are copied into the card's `Wallpapers` folder the first time a build
that has them starts. Delete one you don't want and it won't come back.

**Your own wallpaper:** copy a `.png` into `Wallpapers` (720 x 480 on the RG SP) and pick
it the same way.

## Report a problem

Open an issue at https://github.com/AJL713/spam/issues and say which build, which
handheld and BaseOS version, and the steps that cause it. Please do not report spam
problems to slot.

The `Logs` folder on the card helps a lot. Before you attach a log, open it in a text
editor and look through it: logs can name your Wi-Fi network and your Bluetooth
headsets. Never attach `Config/retroachievements.toml` or `Config/wifi.conf`. They hold
your passwords.

## Files spam adds to the card

| File | Holds |
| --- | --- |
| `Config/spam.conf` | Bluetooth switch, boot logo choice, shelf progress, wallpapers already added |
| `Wallpapers/Spam *.png` | spam's wallpapers, yours to keep or delete |
| `Config/power.conf` | Sleep settings |
| `Config/retroachievements.toml` | Your RetroAchievements account. Treat it as a password |
| `Saves/RetroAchievements` | Downloaded achievements and unlocks |
| `Logs/btaudio.log` | Bluetooth log |
| `Logs/btwatch.log` | The last minute before a headset stopped playing |
